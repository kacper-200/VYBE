//! VYBE — a compact Windows music companion for YouTube Music with an
//! optional gaming overlay.

mod commands;
mod db;
mod discord;
mod error;
mod i18n;
mod library_file;
mod obs;
mod overlay;
mod player;
mod settings;
mod shortcuts;
mod tray;
mod updater;
#[cfg(windows)]
mod win_perf;

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

use db::Db;
use error::{AppResult, LockExt};
use player::{PlayerState, Queue};
use settings::Settings;

static BROWSER_ARGS: OnceLock<String> = OnceLock::new();
/// Shown once at start when the library had to be recovered.
pub static DB_NOTICE: OnceLock<String> = OnceLock::new();

/// Every WebView in VYBE shares one WebView2 environment, so they must all
/// use identical browser arguments, fixed at startup:
/// - Tauri's defaults + media autoplay (a track VYBE starts plays at once);
/// - no background/occlusion throttling: a fullscreen game covers the hidden
///   YouTube Music window, and Chromium would otherwise deprioritise it
///   (lower priority, Efficiency mode, throttled timers) until it starves the
///   audio buffer — heard as stutter that stops when Start is opened;
/// - audio played by the WebView2 browser process itself (a direct child of
///   VYBE) instead of Edge's sandboxed audio service, which OBS "Application
///   Audio Capture" can't record;
/// - optionally no GPU, so the player never competes with the game's GPU.
pub fn browser_args() -> &'static str {
    BROWSER_ARGS.get_or_init(|| build_browser_args(true))
}

fn build_browser_args(hardware_acceleration: bool) -> String {
    let mut a = String::from(
        "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion,IntensiveWakeUpThrottling,UseEcoQoSForBackgroundProcess,AudioServiceOutOfProcess --autoplay-policy=no-user-gesture-required --disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows",
    );
    if !hardware_acceleration {
        a.push_str(" --disable-gpu --disable-gpu-compositing");
    }
    a
}

pub const EVT_SETTINGS: &str = "vybe://settings";

/// Default and minimum logical size of the main window for a layout.
fn layout_size(layout: &str) -> ((f64, f64), (f64, f64)) {
    match layout {
        "wide" => ((1120.0, 720.0), (900.0, 580.0)),
        "split" => ((1000.0, 680.0), (820.0, 560.0)),
        _ => ((420.0, 680.0), (360.0, 520.0)),
    }
}

/// Resize the main window when the layout changes (keeps it on screen).
fn apply_layout(app: &AppHandle, layout: &str) {
    let Some(w) = app.get_webview_window("main") else { return };
    let ((width, height), (min_w, min_h)) = layout_size(layout);
    if w.is_maximized().unwrap_or(false) {
        let _ = w.unmaximize();
    }
    let _ = w.set_min_size(Some(tauri::LogicalSize::new(min_w, min_h)));
    let _ = w.set_size(tauri::LogicalSize::new(width, height));
    let _ = w.center();
}

pub struct AppState {
    pub db: Mutex<Db>,
    pub settings: Mutex<Settings>,
    pub player: Mutex<PlayerState>,
    pub queue: Mutex<Option<Queue>>,
    #[cfg(windows)]
    pub gsmtc: Mutex<Option<player::gsmtc::GsmtcHandle>>,
    pub shortcut_map: Mutex<HashMap<u32, shortcuts::HotAction>>,
    pub shortcut_errors: Mutex<BTreeMap<String, String>>,
    pub overlay_expected: Mutex<Option<(i32, i32)>>,
    pub discord: Mutex<Option<discord::DiscordHandle>>,
    pub updates: updater::Updates,
    pub lyrics: Mutex<Option<player::lyrics::Lyrics>>,
    pub import: Mutex<Option<player::ytm_import::Pending>>,
    pub listen: Mutex<player::stats::ListenTracker>,
    pub save_gen: AtomicU64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPayload {
    pub settings: Settings,
    pub shortcut_errors: BTreeMap<String, String>,
    pub warnings: Vec<String>,
    pub version: String,
}

pub fn settings_payload(app: &AppHandle) -> SettingsPayload {
    let state = app.state::<AppState>();
    SettingsPayload {
        settings: state.settings.lock_safe().clone(),
        shortcut_errors: state.shortcut_errors.lock_safe().clone(),
        warnings: vec![],
        version: app.package_info().version.to_string(),
    }
}

fn broadcast_settings(app: &AppHandle, payload: &SettingsPayload) {
    let _ = app.emit_to("main", EVT_SETTINGS, payload);
    let _ = app.emit_to(overlay::LABEL, EVT_SETTINGS, payload);
}

pub fn save_now_pub(app: &AppHandle) {
    save_now(app);
}

fn save_now(app: &AppHandle) {
    let state = app.state::<AppState>();
    let s = state.settings.lock_safe().clone();
    if let Err(e) = state.db.lock_safe().save_settings(&s) {
        eprintln!("[vybe] saving settings failed: {e}");
    }
}

/// Mutate settings in place, persist and broadcast (no side effects applied).
pub fn mutate_settings(app: &AppHandle, f: impl FnOnce(&mut Settings)) -> AppResult<()> {
    {
        let state = app.state::<AppState>();
        let mut s = state.settings.lock_safe();
        let mut next = s.clone();
        f(&mut next);
        *s = next.sanitize();
    }
    save_now(app);
    broadcast_settings(app, &settings_payload(app));
    Ok(())
}

/// Debounced save for high-frequency changes (dragging the overlay).
pub fn schedule_save(app: &AppHandle) {
    let state = app.state::<AppState>();
    let ticket = state.save_gen.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(700));
        if app.state::<AppState>().save_gen.load(Ordering::SeqCst) == ticket {
            save_now(&app);
            broadcast_settings(&app, &settings_payload(&app));
        }
    });
}

/// Replace all settings from the UI and apply every side effect.
pub fn apply_settings(app: &AppHandle, incoming: Settings) -> AppResult<SettingsPayload> {
    let state = app.state::<AppState>();
    let mut new = incoming.sanitize();
    let old = state.settings.lock_safe().clone();
    let mut warnings = Vec::new();

    if old.start_with_windows != new.start_with_windows {
        let al = app.autolaunch();
        let res = if new.start_with_windows { al.enable() } else { al.disable() };
        if let Err(e) = res {
            warnings.push(format!("Could not change \"Start with Windows\": {e}"));
            new.start_with_windows = old.start_with_windows;
        }
    }
    *state.settings.lock_safe() = new.clone();
    save_now(app);

    if old.always_on_top != new.always_on_top
        && let Some(w) = app.get_webview_window("main") {
            let _ = w.set_always_on_top(new.always_on_top);
        }
    if old.shortcuts != new.shortcuts {
        shortcuts::apply(app, &new.shortcuts);
    }
    if old.source != new.source {
        player::activate_source(app, new.source);
    }
    if old.lyrics != new.lyrics && new.lyrics {
        let t = player::snapshot(app).track;
        player::lyrics::request(app, t.as_ref());
    }
    if old.language != new.language {
        tray::refresh_labels(app);
    }
    if old.obs.connection_key() != new.obs.connection_key() {
        obs::reconfigure();
    } else if old.obs != new.obs {
        obs::sync();
    }
    if old.layout != new.layout {
        apply_layout(app, &new.layout);
    }
    if old.discord != new.discord {
        discord::sync(app, &player::snapshot(app));
    }
    if old.overlay != new.overlay
        && let Err(e) = overlay::apply(app) {
            warnings.push(format!("Overlay: {e}"));
        }
    let mut payload = settings_payload(app);
    broadcast_settings(app, &payload);
    payload.warnings = warnings;
    Ok(payload)
}

pub fn show_main(app: &AppHandle, page: Option<&str>) -> AppResult<()> {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        w.show()?;
        w.set_focus()?;
        if let Some(p) = page {
            let _ = app.emit_to("main", "vybe://navigate", p);
        }
    }
    Ok(())
}

/// Persist state and stop background workers before the process ends.
pub fn prepare_exit(app: &AppHandle) {
    save_now(app);
    player::stats::flush(app);
    obs::stop();
    app.state::<AppState>().db.lock_safe().checkpoint();
    if let Some(d) = app.state::<AppState>().discord.lock_safe().as_ref() {
        d.stop();
    }
    #[cfg(windows)]
    {
        let handle = app.state::<AppState>().gsmtc.lock_safe().take();
        if let Some(h) = handle {
            h.stop();
        }
    }
}

pub fn quit(app: &AppHandle) {
    prepare_exit(app);
    // A downloaded update installs now (the installer exits this process).
    updater::install_on_quit(app);
    app.exit(0);
}

/// The user's library. Debug builds never open it: they work on their own
/// copy in `dev/`, seeded once from the last backup (a self-contained file,
/// unlike the live database with its journal). Delete `dev/` to reseed.
fn library_path(dir: &std::path::Path) -> std::io::Result<std::path::PathBuf> {
    if !cfg!(debug_assertions) {
        return Ok(dir.join("vybe.db"));
    }
    let dev = dir.join("dev");
    std::fs::create_dir_all(&dev)?;
    let path = dev.join("vybe.db");
    let backup = dir.join("vybe.backup.db");
    if !path.exists() && backup.exists() {
        std::fs::copy(&backup, &path)?;
    }
    Ok(path)
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle().clone();
    // %APPDATA%\pl.veltrona.vybe — per Windows user, never a hardcoded path.
    let dir = app.path().app_data_dir()?;
    std::fs::create_dir_all(&dir)?;
    let (db, db_notice) = Db::open_or_recover(&library_path(&dir)?)?;
    if let Some(n) = db_notice {
        let _ = DB_NOTICE.set(n);
    }
    let mut settings = db.load_settings();
    let _ = BROWSER_ARGS.set(build_browser_args(settings.hardware_acceleration));
    // Created here (not in tauri.conf.json) so it gets the same runtime
    // browser arguments as the other windows.
    let ((win_w, win_h), (min_w, min_h)) = layout_size(&settings.layout);
    tauri::WebviewWindowBuilder::new(app, "main", tauri::WebviewUrl::App("index.html".into()))
        .title("VYBE")
        .inner_size(win_w, win_h)
        .min_inner_size(min_w, min_h)
        .resizable(true)
        .decorations(false)
        .visible(false)
        .center()
        .background_color(tauri::window::Color(11, 11, 14, 255))
        .browser_accelerator_keys(false)
        .zoom_hotkeys_enabled(false)
        .additional_browser_args(browser_args())
        .build()?;

    // Keep the "Start with Windows" toggle truthful (registry may have changed).
    if let Ok(enabled) = handle.autolaunch().is_enabled() {
        settings.start_with_windows = enabled;
    }

    app.manage(AppState {
        db: Mutex::new(db),
        settings: Mutex::new(settings.clone()),
        player: Mutex::new(PlayerState::new(settings.source)),
        queue: Mutex::new(None),
        #[cfg(windows)]
        gsmtc: Mutex::new(None),
        shortcut_map: Mutex::new(HashMap::new()),
        shortcut_errors: Mutex::new(BTreeMap::new()),
        overlay_expected: Mutex::new(None),
        discord: Mutex::new(Some(discord::start())),
        updates: updater::Updates::default(),
        lyrics: Mutex::new(None),
        import: Mutex::new(None),
        listen: Mutex::new(player::stats::ListenTracker::default()),
        save_gen: AtomicU64::new(0),
    });

    tray::build(&handle)?;
    player::stats::start_heartbeat(handle.clone());
    obs::start(handle.clone());
    for (k, e) in shortcuts::apply(&handle, &settings.shortcuts) {
        eprintln!("[vybe] shortcut {k}: {e}");
    }

    if let Some(main) = handle.get_webview_window("main") {
        let _ = main.set_always_on_top(settings.always_on_top);
        if !settings.start_minimized {
            main.show()?;
            let _ = main.set_focus();
        }
    }

    player::activate_source(&handle, settings.source);
    if let Err(e) = overlay::apply(&handle) {
        eprintln!("[vybe] overlay: {e}");
    }
    updater::start_auto(handle.clone());
    // First run: show the YouTube Music window so the user can sign in.
    if !settings.onboarded && settings.source == settings::Source::Embedded {
        let _ = player::ytm::ensure_window(&handle, true);
        let _ = mutate_settings(&handle, |s| s.onboarded = true);
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        // Must be first: a second launch just focuses the running instance.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            let _ = show_main(app, None);
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(shortcuts::handle)
                .build(),
        )
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(setup)
        .on_window_event(|window, event| {
            let app = window.app_handle();
            match (window.label(), event) {
                ("main", WindowEvent::CloseRequested { api, .. }) => {
                    api.prevent_close();
                    let to_tray = app.state::<AppState>().settings.lock_safe().minimize_to_tray;
                    if to_tray {
                        let _ = window.hide();
                    } else {
                        quit(app);
                    }
                }
                (player::ytm::LABEL, WindowEvent::CloseRequested { api, .. }) => {
                    // Closing the player window keeps the music session alive.
                    api.prevent_close();
                    let _ = window.hide();
                }
                (overlay::LABEL, WindowEvent::Moved(pos)) => overlay::on_moved(app, *pos),
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap,
            commands::update_settings,
            commands::validate_shortcut,
            commands::player_command,
            commands::toggle_favorite,
            commands::play_track,
            commands::play_playlist,
            commands::play_favorites,
            commands::clear_queue,
            commands::ytm_show,
            commands::ytm_search,
            commands::ytm_reload,
            commands::ytm_confirm_still_there,
            commands::ytm_report,
            commands::overlay_toggle,
            commands::overlay_set_visible,
            commands::overlay_set_position,
            commands::overlay_move,
            commands::list_favorites,
            commands::set_track_favorite,
            commands::remove_favorite,
            commands::list_playlists,
            commands::create_playlist,
            commands::rename_playlist,
            commands::delete_playlist,
            commands::get_playlist_tracks,
            commands::add_to_playlist,
            commands::add_current_to_playlist,
            commands::remove_from_playlist,
            commands::move_playlist_entry,
            commands::list_history,
            commands::clear_history,
            commands::get_stats,
            commands::obs_status,
            commands::obs_list_inputs,
            commands::obs_create_source,
            commands::clear_stats,
            commands::export_library,
            commands::import_library,
            commands::main_minimize,
            commands::quit_app,
            commands::restart_app,
            commands::open_spotify,
            commands::update_state,
            commands::update_check,
            commands::update_install_now,
            commands::ytm_lyrics,
            commands::get_lyrics,
            commands::import_ytm_playlist,
            commands::ytm_import,
        ])
        .build(tauri::generate_context!())
        .expect("error while building VYBE");

    app.run(|_app, event| {
        // Keep running in the tray when windows are closed; only an explicit
        // exit (tray menu / quit) ends the process.
        if let RunEvent::ExitRequested { code: None, api, .. } = event {
            api.prevent_exit();
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn debug_builds_use_their_own_library_copy() {
        let dir = std::env::temp_dir().join(format!("vybe-test-dev-{}", crate::db::now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("vybe.db"), b"live").unwrap();
        std::fs::write(dir.join("vybe.backup.db"), b"backup").unwrap();
        let p = super::library_path(&dir).unwrap();
        assert_eq!(p, dir.join("dev").join("vybe.db"));
        assert_eq!(std::fs::read(&p).unwrap(), b"backup");
        // Seeded once: later starts keep the test library.
        std::fs::write(&p, b"changed").unwrap();
        assert_eq!(std::fs::read(super::library_path(&dir).unwrap()).unwrap(), b"changed");
        assert_eq!(std::fs::read(dir.join("vybe.db")).unwrap(), b"live");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn browser_args_disable_throttling_and_optionally_gpu() {
        let on = super::build_browser_args(true);
        assert!(on.contains("--disable-renderer-backgrounding"));
        assert!(on.contains("--disable-backgrounding-occluded-windows"));
        assert!(on.contains("CalculateNativeWinOcclusion"));
        assert!(!on.contains("--disable-gpu"));
        let off = super::build_browser_args(false);
        assert!(off.contains("--disable-gpu"));
    }
}
