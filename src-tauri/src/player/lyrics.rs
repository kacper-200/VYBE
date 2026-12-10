//! Lyrics for the current YouTube Music track, read from YouTube Music's own
//! "Lyrics" tab (with its source credit). Only requested when the user has
//! lyrics enabled; never fetched from third-party sites.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use super::ytm;
use crate::db::Track;
use crate::error::LockExt;
use crate::settings::Source;
use crate::AppState;

pub const EVT_LYRICS: &str = "vybe://lyrics";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LyricsStatus {
    Loading,
    Ok,
    /// YouTube Music has no lyrics for this track.
    None,
    /// Couldn't read them (page not ready, layout changed, other source).
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Lyrics {
    pub track_id: String,
    pub status: LyricsStatus,
    pub text: Option<String>,
    pub source: Option<String>,
}

/// Reported by the bridge script.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsReport {
    pub video_id: String,
    pub status: LyricsStatus,
    pub text: Option<String>,
    pub source: Option<String>,
}

fn set(app: &AppHandle, l: Option<Lyrics>) {
    *app.state::<AppState>().lyrics.lock_safe() = l.clone();
    let _ = app.emit_to("main", EVT_LYRICS, l);
}

pub fn current(app: &AppHandle) -> Option<Lyrics> {
    app.state::<AppState>().lyrics.lock_safe().clone()
}

/// Called when the playing track changes (or lyrics get switched on).
pub fn request(app: &AppHandle, track: Option<&Track>) {
    let (enabled, source) = {
        let state = app.state::<AppState>();
        let s = state.settings.lock_safe();
        (s.lyrics, s.source)
    };
    let Some(t) = track else {
        set(app, None);
        return;
    };
    if !enabled {
        return;
    }
    let Some(video_id) = t.video_id.clone().filter(|_| source == Source::Embedded) else {
        set(app, Some(Lyrics { track_id: t.id.clone(), status: LyricsStatus::Unavailable, text: None, source: None }));
        return;
    };
    if current(app).is_some_and(|l| l.track_id == t.id && l.status != LyricsStatus::Unavailable) {
        return; // already have (or are fetching) them
    }
    set(app, Some(Lyrics { track_id: t.id.clone(), status: LyricsStatus::Loading, text: None, source: None }));
    if let Some(w) = ytm::window(app) {
        // video ids are validated ([A-Za-z0-9_-]); JSON-encode anyway.
        let arg = serde_json::to_string(&video_id).unwrap_or_default();
        let _ = w.eval(format!("window.__vybe&&window.__vybe.cmd('lyrics',{arg})"));
    }
}

/// Result from the page. Ignored if the user has moved on to another track.
pub fn handle_report(app: &AppHandle, r: LyricsReport) {
    #[cfg(debug_assertions)]
    eprintln!(
        "[vybe] lyrics {} {:?} chars={} source={:?}",
        r.video_id,
        r.status,
        r.text.as_deref().map_or(0, |t| t.chars().count()),
        r.source
    );
    let Some(cur) = current(app) else { return };
    if cur.track_id != r.video_id {
        return;
    }
    let clip = |s: Option<String>, n: usize| s.map(|s| s.chars().take(n).collect::<String>()).filter(|s| !s.trim().is_empty());
    let text = clip(r.text, 20_000);
    let status = match (r.status, &text) {
        (LyricsStatus::Ok, None) => LyricsStatus::Unavailable,
        (s, _) => s,
    };
    set(app, Some(Lyrics { track_id: cur.track_id, status, text, source: clip(r.source, 200) }));
}
