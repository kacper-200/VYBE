//! Import a YouTube Music playlist into the VYBE library.
//!
//! The playlist opens in a separate hidden YouTube Music window (same browser
//! profile, so the user's sign-in applies) so the music that is playing keeps
//! playing. The bridge script scrolls the page until every row has loaded and
//! reports the tracks back; VYBE stores references (ids + metadata) only.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Emitter, Manager, Url, WebviewUrl, WebviewWindowBuilder};

use crate::db::Track;
use crate::error::{AppResult, LockExt};
use crate::AppState;

pub const LABEL: &str = "ytm-import";
pub const EVT_IMPORT: &str = "vybe://import";
const INJECT: &str = include_str!("ytm_inject.js");
const TIMEOUT: Duration = Duration::from_secs(4 * 60);

static TICKET: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum ImportStatus {
    Running { list_id: String },
    Done { name: String, count: usize, playlist_id: i64 },
    Failed { error: String },
}

#[derive(Debug, Clone)]
pub struct Pending {
    pub list_id: String,
    pub ticket: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportedTrack {
    pub video_id: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub artwork: Option<String>,
    pub duration: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub list_id: String,
    pub title: Option<String>,
    pub tracks: Vec<ImportedTrack>,
    #[serde(default)]
    pub debug: Option<String>,
}

/// Accept a playlist link (music.youtube.com / youtube.com, any `list=`) or a bare id.
pub fn parse_list_id(input: &str) -> Option<String> {
    let s = input.trim();
    let valid = |id: &str| (10..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if valid(s) {
        return Some(s.to_string());
    }
    let url = Url::parse(s).ok()?;
    let host = url.host_str()?.to_ascii_lowercase();
    if !(host == "youtube.com" || host.ends_with(".youtube.com") || host == "youtu.be") {
        return None;
    }
    url.query_pairs()
        .find(|(k, _)| k == "list")
        .map(|(_, v)| v.into_owned())
        .filter(|id| valid(id))
}

fn emit(app: &AppHandle, s: ImportStatus) {
    #[cfg(debug_assertions)]
    eprintln!("[vybe] import status {s:?}");
    let _ = app.emit_to("main", EVT_IMPORT, s);
}

fn finish(app: &AppHandle, status: ImportStatus) {
    *app.state::<AppState>().import.lock_safe() = None;
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.destroy();
    }
    emit(app, status);
}

pub fn start(app: &AppHandle, input: &str) -> AppResult<()> {
    let list_id = parse_list_id(input).ok_or("That doesn't look like a YouTube Music playlist link")?;
    let state = app.state::<AppState>();
    if state.import.lock_safe().is_some() {
        return Err("An import is already running".into());
    }
    let ticket = TICKET.fetch_add(1, Ordering::SeqCst) + 1;
    *state.import.lock_safe() = Some(Pending { list_id: list_id.clone(), ticket });
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.destroy();
    }
    let url = Url::parse_with_params("https://music.youtube.com/playlist", &[("list", list_id.as_str())])
        .map_err(|e| e.to_string())?;
    let app_load = app.clone();
    let built = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(url))
        .title("VYBE · Import")
        .inner_size(1100.0, 900.0)
        .visible(false)
        .focused(false)
        .skip_taskbar(true)
        .initialization_script(INJECT)
        .additional_browser_args(crate::browser_args())
        .on_navigation(|url| url.scheme() == "https" && url.host_str().is_some_and(|h| h.ends_with("youtube.com") || h.ends_with("google.com")))
        .on_page_load(move |w, p| {
            if p.event() != PageLoadEvent::Finished || p.url().path() != "/playlist" {
                return;
            }
            let pending = app_load.state::<AppState>().import.lock_safe().clone();
            if let Some(pending) = pending {
                let arg = serde_json::to_string(&pending.list_id).unwrap_or_default();
                let _ = w.eval(format!("window.__vybe&&window.__vybe.cmd('import-playlist',{arg})"));
            }
        })
        .build();
    if let Err(e) = built {
        *state.import.lock_safe() = None;
        return Err(format!("Could not open YouTube Music for the import: {e}").into());
    }
    emit(app, ImportStatus::Running { list_id });
    // Watchdog.
    let app2 = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(TIMEOUT);
        let still = app2.state::<AppState>().import.lock_safe().as_ref().is_some_and(|p| p.ticket == ticket);
        if still {
            finish(&app2, ImportStatus::Failed { error: "The import took too long. Check the link and your connection.".into() });
        }
    });
    Ok(())
}

pub fn handle_result(app: &AppHandle, r: ImportResult) {
    #[cfg(debug_assertions)]
    eprintln!(
        "[vybe] import {} rows[{}] title={:?} tracks={} first={:?}",
        r.list_id,
        r.debug.as_deref().unwrap_or("-"),
        r.title,
        r.tracks.len(),
        r.tracks.first().map(|t| (&t.title, &t.artist, &t.duration))
    );
    let pending = app.state::<AppState>().import.lock_safe().clone();
    if !pending.is_some_and(|p| p.list_id == r.list_id) {
        return;
    }
    let tracks: Vec<Track> = r
        .tracks
        .into_iter()
        .filter(|t| super::ytm::valid_video_id(&t.video_id))
        .filter_map(|t| {
            let clip = |s: Option<String>| s.map(|s| s.chars().take(300).collect::<String>()).filter(|s| !s.trim().is_empty());
            Some(Track {
                id: t.video_id.clone(),
                video_id: Some(t.video_id),
                title: clip(t.title)?,
                artist: clip(t.artist),
                album: clip(t.album),
                artwork: t.artwork.filter(|a| a.starts_with("https://") && a.len() <= 2000),
                duration: t.duration.filter(|d| d.is_finite() && *d > 0.0),
            })
        })
        .collect();
    if tracks.is_empty() {
        finish(app, ImportStatus::Failed {
            error: "No tracks found. If the playlist is private, sign in to YouTube Music in VYBE first.".into(),
        });
        return;
    }
    let name: String = r
        .title
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| "YouTube Music playlist".into())
        .chars()
        .take(80)
        .collect();
    let res = {
        let state = app.state::<AppState>();
        let mut db = state.db.lock_safe();
        db.create_playlist(&name).and_then(|id| db.add_many_to_playlist(id, &tracks).map(|_| id))
    };
    match res {
        Ok(id) => {
            let _ = app.emit_to("main", super::EVT_LIBRARY, "playlists");
            finish(app, ImportStatus::Done { name, count: tracks.len(), playlist_id: id });
        }
        Err(e) => finish(app, ImportStatus::Failed { error: e.to_string() }),
    }
}

#[cfg(test)]
mod tests {
    use super::parse_list_id;

    #[test]
    fn playlist_links() {
        let id = "PLx0sYbCqOb8TBPRdmBHs5Iftvv9TPboYG";
        assert_eq!(parse_list_id(&format!("https://music.youtube.com/playlist?list={id}")).as_deref(), Some(id));
        assert_eq!(parse_list_id(&format!("https://www.youtube.com/watch?v=abcdefghijk&list={id}&index=3")).as_deref(), Some(id));
        assert_eq!(parse_list_id(id).as_deref(), Some(id));
        assert_eq!(parse_list_id("https://evil.com/playlist?list=PLx0sYbCqOb8TBPRdmB"), None);
        assert_eq!(parse_list_id("hello"), None);
    }
}
