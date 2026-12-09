//! Self-updates from GitHub Releases.
//!
//! VYBE reads `latest.json` from the *latest published* GitHub release, so an
//! update only appears once a new release is out. Every installer is verified
//! against the public key in tauri.conf.json (minisign) before it runs.
//!
//! Gaming-friendly auto mode: check on start and every 6 h, download in the
//! background, and install only when the user quits VYBE or clicks
//! "Restart to update" — never in the middle of a session.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::db::now_ms;
use crate::error::{AppResult, LockExt};
use crate::AppState;

pub const EVT_UPDATE: &str = "vybe://update";
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    Ready,
    Installing,
    Error,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UpdateState {
    pub status: Status,
    pub current: String,
    pub latest: Option<String>,
    pub notes: Option<String>,
    /// 0..1 while downloading.
    pub progress: Option<f64>,
    pub error: Option<String>,
    pub checked_at: Option<i64>,
}

#[derive(Default)]
pub struct Updates {
    state: Mutex<UpdateState>,
    pending: Mutex<Option<Update>>,
    bytes: Mutex<Option<Vec<u8>>>,
    busy: AtomicBool,
}

fn updates(app: &AppHandle) -> &Updates {
    &app.state::<AppState>().inner().updates
}

pub fn snapshot(app: &AppHandle) -> UpdateState {
    let mut s = updates(app).state.lock_safe().clone();
    s.current = app.package_info().version.to_string();
    s
}

fn set(app: &AppHandle, f: impl FnOnce(&mut UpdateState)) {
    {
        let mut s = updates(app).state.lock_safe();
        f(&mut s);
    }
    let snap = snapshot(app);
    #[cfg(debug_assertions)]
    eprintln!(
        "[vybe] update {:?} latest={:?} progress={:?} error={:?}",
        snap.status, snap.latest, snap.progress, snap.error
    );
    let _ = app.emit_to("main", EVT_UPDATE, snap);
}

fn friendly(e: &tauri_plugin_updater::Error) -> String {
    let m = e.to_string();
    let l = m.to_ascii_lowercase();
    if l.contains("404") || l.contains("not found") || l.contains("release json") {
        "No update information published yet.".into()
    } else if l.contains("signature") || l.contains("tampered") || l.contains("signed for version") {
        "Update rejected: its signature doesn't match VYBE's key.".into()
    } else if l.contains("dns") || l.contains("connect") || l.contains("timed out") || l.contains("network") {
        "Couldn't reach GitHub. Check your internet connection.".into()
    } else {
        format!("Update check failed: {m}")
    }
}

fn updater(app: &AppHandle) -> Result<tauri_plugin_updater::Updater, tauri_plugin_updater::Error> {
    #[allow(unused_mut)]
    let mut b = app.updater_builder().timeout(Duration::from_secs(30));
    // Debug-only: test against a local latest.json.
    #[cfg(debug_assertions)]
    if let Some(u) = std::env::var("VYBE_UPDATE_URL").ok().and_then(|u| u.parse().ok()) {
        b = b.endpoints(vec![u])?;
    }
    b.build()
}

/// Ask GitHub for a newer release.
pub async fn check(app: &AppHandle) -> AppResult<UpdateState> {
    let u = updates(app);
    if u.busy.swap(true, Ordering::SeqCst) {
        return Ok(snapshot(app));
    }
    // A downloaded update stays ready; nothing to check.
    if snapshot(app).status == Status::Ready {
        u.busy.store(false, Ordering::SeqCst);
        return Ok(snapshot(app));
    }
    set(app, |s| {
        s.status = Status::Checking;
        s.error = None;
    });
    let result = match updater(app) {
        Ok(up) => up.check().await,
        Err(e) => Err(e),
    };
    match result {
        Ok(Some(update)) => {
            let (v, notes) = (update.version.clone(), update.body.clone());
            *u.pending.lock_safe() = Some(update);
            set(app, |s| {
                s.status = Status::Available;
                s.latest = Some(v);
                s.notes = notes;
                s.checked_at = Some(now_ms());
            });
        }
        Ok(None) => {
            let cur = app.package_info().version.to_string();
            set(app, |s| {
                s.status = Status::UpToDate;
                s.latest = Some(cur);
                s.checked_at = Some(now_ms());
            });
        }
        Err(e) => {
            eprintln!("[vybe] update check: {e}");
            let msg = friendly(&e);
            set(app, |s| {
                s.status = Status::Error;
                s.error = Some(msg);
                s.checked_at = Some(now_ms());
            });
        }
    }
    u.busy.store(false, Ordering::SeqCst);
    Ok(snapshot(app))
}

/// Download (and verify) the pending update in the background.
pub async fn download(app: &AppHandle) -> AppResult<()> {
    let u = updates(app);
    let Some(update) = u.pending.lock_safe().clone() else {
        return Err("No update to download".into());
    };
    if u.bytes.lock_safe().is_some() {
        return Ok(());
    }
    if u.busy.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    set(app, |s| {
        s.status = Status::Downloading;
        s.progress = Some(0.0);
    });
    let mut got: u64 = 0;
    let mut last_emit = 0.0;
    let app2 = app.clone();
    let res = update
        .download(
            |chunk, total| {
                got += chunk as u64;
                if let Some(t) = total.filter(|t| *t > 0) {
                    let p = (got as f64 / t as f64).min(1.0);
                    if p - last_emit >= 0.02 || p >= 1.0 {
                        last_emit = p;
                        set(&app2, |s| s.progress = Some(p));
                    }
                }
            },
            || {},
        )
        .await;
    u.busy.store(false, Ordering::SeqCst);
    match res {
        Ok(bytes) => {
            *u.bytes.lock_safe() = Some(bytes);
            set(app, |s| {
                s.status = Status::Ready;
                s.progress = Some(1.0);
            });
            Ok(())
        }
        Err(e) => {
            eprintln!("[vybe] update download: {e}");
            let msg = friendly(&e);
            set(app, |s| {
                s.status = Status::Error;
                s.error = Some(msg.clone());
                s.progress = None;
            });
            Err(msg.into())
        }
    }
}

/// Install now and restart VYBE (the "Update now" button).
pub async fn install_now(app: &AppHandle) -> AppResult<()> {
    if updates(app).pending.lock_safe().is_none() {
        check(app).await?;
    }
    if updates(app).pending.lock_safe().is_none() {
        return Err("VYBE is already up to date".into());
    }
    download(app).await?;
    run_installer(app, true)
}

/// Called on quit: install a downloaded update without relaunching.
pub fn install_on_quit(app: &AppHandle) {
    let auto = app.state::<AppState>().settings.lock_safe().auto_update;
    if auto && updates(app).bytes.lock_safe().is_some()
        && let Err(e) = run_installer(app, false) {
            eprintln!("[vybe] update on quit: {e}");
        }
}

fn run_installer(app: &AppHandle, restart: bool) -> AppResult<()> {
    let u = updates(app);
    let update = u.pending.lock_safe().clone().ok_or("No update ready")?;
    let bytes = u.bytes.lock_safe().take().ok_or("Update not downloaded")?;
    set(app, |s| s.status = Status::Installing);
    crate::prepare_exit(app);
    // Runs the signed NSIS installer in passive mode, then exits this process.
    update
        .restart_after_install(restart)
        .install(bytes)
        .map_err(|e| format!("Could not start the installer: {e}").into())
}

/// Background loop for automatic updates (own thread, sleeps between checks).
pub fn start_auto(app: AppHandle) {
    let _ = std::thread::Builder::new().name("vybe-updater".into()).spawn(move || {
        // Let the app (and any game) settle first.
        std::thread::sleep(Duration::from_secs(20));
        loop {
            let auto = app.state::<AppState>().settings.lock_safe().auto_update;
            if auto {
                tauri::async_runtime::block_on(async {
                    if let Ok(s) = check(&app).await
                        && s.status == Status::Available {
                            let _ = download(&app).await;
                        }
                });
            }
            std::thread::sleep(CHECK_EVERY);
        }
    });
}
