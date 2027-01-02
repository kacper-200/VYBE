//! IPC commands exposed to the VYBE UI (main + overlay windows) and the
//! single reporting command available to the YouTube Music bridge.
//!
//! Commands that may create windows are `async` so they never run on the
//! main thread (creating a WebView from a sync command deadlocks on Windows).

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use crate::db::{FavoriteEntry, HistoryEntry, PlaylistEntry, Playlist, Track};
use crate::error::{AppResult, LockExt};
use crate::player::{self, ytm, Action, PlayerState, EVT_LIBRARY};
use crate::settings::{OverlayPosition, Settings};
use crate::{overlay, shortcuts, AppState, SettingsPayload};

fn library_changed(app: &AppHandle, what: &str) {
    let _ = app.emit_to("main", EVT_LIBRARY, what);
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub settings: SettingsPayload,
    pub player: PlayerState,
    pub overlay_visible: bool,
}

#[tauri::command]
pub fn get_bootstrap(app: AppHandle) -> Bootstrap {
    let mut settings = crate::settings_payload(&app);
    settings.warnings.extend(crate::DB_NOTICE.get().cloned());
    Bootstrap {
        settings,
        player: player::snapshot(&app),
        overlay_visible: overlay::is_shown(&app),
    }
}

#[tauri::command]
pub async fn update_settings(app: AppHandle, settings: Settings) -> AppResult<SettingsPayload> {
    crate::apply_settings(&app, settings)
}

#[tauri::command]
pub fn validate_shortcut(accelerator: String) -> Result<(), String> {
    shortcuts::parse(&accelerator).map(|_| ())
}

// ---------------- player ----------------

#[tauri::command]
pub async fn player_command(app: AppHandle, action: String, value: Option<f64>) -> AppResult<()> {
    player::command(&app, Action::parse(&action, value)?)
}

#[tauri::command]
pub fn toggle_favorite(app: AppHandle) -> AppResult<bool> {
    player::toggle_favorite(&app)
}

#[tauri::command]
pub async fn play_track(app: AppHandle, track: Track) -> AppResult<()> {
    player::play_track(&app, &track)
}

#[tauri::command]
pub async fn play_playlist(app: AppHandle, id: i64, start: usize) -> AppResult<()> {
    let state = app.state::<AppState>();
    let (name, tracks) = {
        let db = state.db.lock_safe();
        let name = db
            .list_playlists()?
            .into_iter()
            .find(|p| p.id == id)
            .map(|p| p.name)
            .ok_or("Playlist not found")?;
        let tracks = db.playlist_tracks(id)?.into_iter().map(|e| e.track).collect();
        (name, tracks)
    };
    player::play_queue(&app, name, tracks, start)
}

#[tauri::command]
pub async fn play_favorites(app: AppHandle, start: usize) -> AppResult<()> {
    let tracks = {
        let state = app.state::<AppState>();
        let db = state.db.lock_safe();
        db.list_favorites()?.into_iter().map(|f| f.track).collect()
    };
    player::play_queue(&app, "Favorites".into(), tracks, start)
}

#[tauri::command]
pub fn clear_queue(app: AppHandle) {
    player::clear_queue(&app);
}

// ---------------- YouTube Music window ----------------

#[tauri::command]
pub async fn ytm_show(app: AppHandle, path: Option<String>) -> AppResult<()> {
    match path {
        Some(p) => ytm::navigate(&app, &p),
        None => ytm::ensure_window(&app, true).map(|_| ()),
    }
}

#[tauri::command]
pub async fn ytm_search(app: AppHandle, query: String) -> AppResult<()> {
    ytm::search(&app, &query)
}

#[tauri::command]
pub async fn ytm_reload(app: AppHandle) -> AppResult<()> {
    ytm::reload(&app)
}

#[tauri::command]
pub fn ytm_confirm_still_there(app: AppHandle) -> AppResult<()> {
    ytm::confirm_still_there(&app)
}

/// Called only by the bridge script inside the YouTube Music window.
#[tauri::command]
pub fn ytm_report(app: AppHandle, window: WebviewWindow, report: ytm::YtmReport) -> AppResult<()> {
    if window.label() != ytm::LABEL {
        return Err("Not allowed".into());
    }
    ytm::handle_report(&app, report);
    Ok(())
}

/// Open the Spotify desktop app, optionally on a search.
#[tauri::command]
pub fn open_spotify(app: AppHandle, query: Option<String>) -> AppResult<()> {
    use tauri_plugin_opener::OpenerExt;
    let uri = match query.as_deref().map(str::trim).filter(|q| !q.is_empty()) {
        Some(q) => player::spotify_search_uri(&Track {
            id: String::new(),
            video_id: None,
            title: q.chars().take(200).collect(),
            artist: None,
            album: None,
            artwork: None,
            duration: None,
        }),
        None => "spotify:".to_string(),
    };
    app.opener()
        .open_url(uri, None::<&str>)
        .map_err(|_| "Could not open Spotify. Is the Spotify app installed?".into())
}

// ---------------- updates ----------------

#[tauri::command]
pub fn update_state(app: AppHandle) -> crate::updater::UpdateState {
    crate::updater::snapshot(&app)
}

/// Manual "Check now".
#[tauri::command]
pub async fn update_check(app: AppHandle) -> AppResult<crate::updater::UpdateState> {
    crate::updater::check(&app).await
}

/// "Update now": download if needed, install and restart.
#[tauri::command]
pub async fn update_install_now(app: AppHandle) -> AppResult<()> {
    crate::updater::install_now(&app).await
}

// ---------------- lyrics ----------------

/// Lyrics read by the bridge script inside the YouTube Music window.
#[tauri::command]
pub fn ytm_lyrics(app: AppHandle, window: WebviewWindow, lyrics: crate::player::lyrics::LyricsReport) -> AppResult<()> {
    if window.label() != ytm::LABEL {
        return Err("Not allowed".into());
    }
    crate::player::lyrics::handle_report(&app, lyrics);
    Ok(())
}

#[tauri::command]
pub fn get_lyrics(app: AppHandle) -> Option<crate::player::lyrics::Lyrics> {
    crate::player::lyrics::current(&app)
}

// ---------------- playlist import ----------------

#[tauri::command]
pub async fn import_ytm_playlist(app: AppHandle, url: String) -> AppResult<()> {
    crate::player::ytm_import::start(&app, &url)
}

/// Tracks read by the bridge script in the hidden import window.
#[tauri::command]
pub fn ytm_import(app: AppHandle, window: WebviewWindow, result: crate::player::ytm_import::ImportResult) -> AppResult<()> {
    if window.label() != crate::player::ytm_import::LABEL {
        return Err("Not allowed".into());
    }
    crate::player::ytm_import::handle_result(&app, result);
    Ok(())
}

// ---------------- overlay ----------------

#[tauri::command]
pub async fn overlay_toggle(app: AppHandle) -> AppResult<()> {
    overlay::toggle(&app)
}

#[tauri::command]
pub async fn overlay_set_visible(app: AppHandle, visible: bool) -> AppResult<()> {
    overlay::set_visible(&app, visible)
}

#[tauri::command]
pub async fn overlay_set_position(app: AppHandle, position: OverlayPosition) -> AppResult<()> {
    crate::mutate_settings(&app, |s| {
        s.overlay.position = position;
        if position != OverlayPosition::Custom {
            s.overlay.x = None;
            s.overlay.y = None;
        }
    })?;
    overlay::apply(&app)
}

/// Move the overlay during a drag. Driven by pointer events inside the
/// overlay so the window is never activated (the OS move loop would steal
/// focus from the game).
#[tauri::command]
pub fn overlay_move(app: AppHandle, x: i32, y: i32) -> AppResult<()> {
    #[cfg(debug_assertions)]
    eprintln!("[vybe] overlay_move {x},{y}");
    if let Some(w) = overlay::window(&app) {
        w.set_position(tauri::PhysicalPosition::new(x, y))?;
    }
    Ok(())
}

// ---------------- library ----------------

#[tauri::command]
pub fn list_favorites(app: AppHandle) -> AppResult<Vec<FavoriteEntry>> {
    app.state::<AppState>().db.lock_safe().list_favorites()
}

#[tauri::command]
pub fn set_track_favorite(app: AppHandle, track: Track, favorite: bool) -> AppResult<()> {
    app.state::<AppState>()
        .db
        .lock_safe()
        .set_favorite(&track, favorite)?;
    player::refresh_favorite(&app);
    Ok(())
}

#[tauri::command]
pub fn remove_favorite(app: AppHandle, track_id: String) -> AppResult<()> {
    app.state::<AppState>().db.lock_safe().remove_favorite(&track_id)?;
    player::refresh_favorite(&app);
    Ok(())
}

#[tauri::command]
pub fn list_playlists(app: AppHandle) -> AppResult<Vec<Playlist>> {
    app.state::<AppState>().db.lock_safe().list_playlists()
}

#[tauri::command]
pub fn create_playlist(app: AppHandle, name: String) -> AppResult<i64> {
    let id = app.state::<AppState>().db.lock_safe().create_playlist(&name)?;
    library_changed(&app, "playlists");
    Ok(id)
}

#[tauri::command]
pub fn rename_playlist(app: AppHandle, id: i64, name: String) -> AppResult<()> {
    app.state::<AppState>().db.lock_safe().rename_playlist(id, &name)?;
    library_changed(&app, "playlists");
    Ok(())
}

#[tauri::command]
pub fn delete_playlist(app: AppHandle, id: i64) -> AppResult<()> {
    app.state::<AppState>().db.lock_safe().delete_playlist(id)?;
    library_changed(&app, "playlists");
    Ok(())
}

#[tauri::command]
pub fn get_playlist_tracks(app: AppHandle, id: i64) -> AppResult<Vec<PlaylistEntry>> {
    app.state::<AppState>().db.lock_safe().playlist_tracks(id)
}

#[tauri::command]
pub fn add_to_playlist(app: AppHandle, id: i64, track: Track) -> AppResult<()> {
    app.state::<AppState>().db.lock_safe().add_to_playlist(id, &track)?;
    library_changed(&app, "playlists");
    Ok(())
}

#[tauri::command]
pub fn add_current_to_playlist(app: AppHandle, id: i64) -> AppResult<()> {
    let track = player::snapshot(&app).track.ok_or("Nothing is playing")?;
    add_to_playlist(app, id, track)
}

#[tauri::command]
pub fn remove_from_playlist(app: AppHandle, id: i64, entry_id: i64) -> AppResult<()> {
    app.state::<AppState>()
        .db
        .lock_safe()
        .remove_from_playlist(id, entry_id)?;
    library_changed(&app, "playlists");
    Ok(())
}

#[tauri::command]
pub fn move_playlist_entry(app: AppHandle, id: i64, entry_id: i64, delta: i64) -> AppResult<()> {
    app.state::<AppState>()
        .db
        .lock_safe()
        .move_entry(id, entry_id, delta)?;
    library_changed(&app, "playlists");
    Ok(())
}

#[tauri::command]
pub fn list_history(app: AppHandle, limit: Option<i64>) -> AppResult<Vec<HistoryEntry>> {
    app.state::<AppState>()
        .db
        .lock_safe()
        .list_history(limit.unwrap_or(100))
}

#[tauri::command]
pub fn clear_history(app: AppHandle) -> AppResult<()> {
    app.state::<AppState>().db.lock_safe().clear_history()?;
    library_changed(&app, "history");
    Ok(())
}

/// `period`: "week", "month" or "all".
#[tauri::command]
pub fn get_stats(app: AppHandle, period: String) -> AppResult<crate::db::Stats> {
    const DAY: i64 = 86_400_000;
    let now = crate::db::now_ms();
    let since = match period.as_str() {
        "week" => Some(now - 7 * DAY),
        "month" => Some(now - 30 * DAY),
        "all" => None,
        other => return Err(format!("Unknown period: {other}").into()),
    };
    crate::player::stats::flush(&app);
    // The chart shows the last 7 or 30 days (all time: the last 30).
    let chart_from = now - if period == "week" { 7 } else { 30 } * DAY;
    app.state::<AppState>().db.lock_safe().stats(since, chart_from)
}

#[tauri::command]
pub fn clear_stats(app: AppHandle) -> AppResult<()> {
    let state = app.state::<AppState>();
    {
        let mut tr = state.listen.lock_safe();
        let db = state.db.lock_safe();
        // Forget the play in progress so it isn't written to a deleted row.
        tr.finish(&db);
        db.clear_stats()?;
    }
    library_changed(&app, "stats");
    Ok(())
}

#[tauri::command]
pub fn obs_status() -> crate::obs::ObsStatus {
    crate::obs::status()
}

#[tauri::command]
pub async fn obs_list_inputs() -> AppResult<Vec<crate::obs::ObsInput>> {
    tauri::async_runtime::spawn_blocking(crate::obs::list_inputs)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn obs_create_source() -> AppResult<String> {
    tauri::async_runtime::spawn_blocking(crate::obs::create_source)
        .await
        .map_err(|e| e.to_string())?
}

/// Ask where to save and write the library there. `None`: cancelled.
#[tauri::command]
pub async fn export_library(app: AppHandle) -> AppResult<Option<String>> {
    blocking(move || {
        let Some(path) = library_dialog(&app).set_file_name("vybe-library.json").blocking_save_file() else {
            return Ok(None);
        };
        let path = path.into_path().map_err(|e| e.to_string())?;
        crate::player::stats::flush(&app);
        let text = crate::library_file::export(&app.state::<AppState>().db.lock_safe())?;
        std::fs::write(&path, text).map_err(|e| format!("Couldn't save the file: {e}"))?;
        Ok(Some(path.display().to_string()))
    })
    .await
}

/// Ask for a library file and add what it contains. `None`: cancelled.
#[tauri::command]
pub async fn import_library(app: AppHandle) -> AppResult<Option<crate::library_file::Imported>> {
    blocking(move || {
        let Some(path) = library_dialog(&app).blocking_pick_file() else {
            return Ok(None);
        };
        let path = path.into_path().map_err(|e| e.to_string())?;
        let read = |e: std::io::Error| format!("Couldn't read the file: {e}");
        if std::fs::metadata(&path).map_err(read)?.len() > crate::library_file::MAX_BYTES {
            return Err("This isn't a VYBE library file".into());
        }
        let bytes = std::fs::read(&path).map_err(read)?;
        let done = crate::library_file::import(
            &mut app.state::<AppState>().db.lock_safe(),
            &String::from_utf8_lossy(&bytes),
        )?;
        // The song playing now may have become a favorite.
        if let Some(t) = player::snapshot(&app).track {
            let favorite = app.state::<AppState>().db.lock_safe().is_favorite(&t.id).unwrap_or(false);
            player::update(&app, |p| p.favorite = favorite);
        }
        library_changed(&app, "imported");
        Ok(Some(done))
    })
    .await
}

fn library_dialog(app: &AppHandle) -> tauri_plugin_dialog::FileDialogBuilder<tauri::Wry> {
    use tauri_plugin_dialog::DialogExt;
    let d = app.dialog().file().add_filter("VYBE", &["json"]);
    match app.get_webview_window("main") {
        Some(w) => d.set_parent(&w),
        None => d,
    }
}

/// Dialogs and file work must stay off the main thread.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> AppResult<T> + Send + 'static) -> AppResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

// ---------------- app / window ----------------

#[tauri::command]
pub fn main_minimize(app: AppHandle) -> AppResult<()> {
    let to_tray = app.state::<AppState>().settings.lock_safe().minimize_to_tray;
    if let Some(w) = app.get_webview_window("main") {
        if to_tray {
            w.hide()?;
        } else {
            w.minimize()?;
        }
    }
    Ok(())
}

/// Restart to apply settings that are fixed at startup (GPU acceleration).
#[tauri::command]
pub fn restart_app(app: AppHandle) {
    crate::save_now_pub(&app);
    app.restart();
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    crate::quit(&app);
}
