//! Playback state shared by every UI surface, plus dispatch to the active
//! source (embedded YouTube Music window, or the Windows media session).

#[cfg(windows)]
pub mod app_volume;
#[cfg(windows)]
pub mod gsmtc;
pub mod lyrics;
pub mod stats;
pub mod ytm_import;
pub mod ytm;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::db::{now_ms, Track};
use crate::error::{AppResult, LockExt};
use crate::settings::Source;
use crate::AppState;

pub const EVT_PLAYER: &str = "vybe://player";
pub const EVT_LIBRARY: &str = "vybe://library";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RepeatMode {
    Off,
    /// Repeat the whole queue / playlist.
    All,
    /// Loop the current track.
    One,
}

impl RepeatMode {
    /// Same order as YouTube Music's own button.
    pub fn next(self) -> Self {
        match self {
            RepeatMode::Off => RepeatMode::All,
            RepeatMode::All => RepeatMode::One,
            RepeatMode::One => RepeatMode::Off,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Connection {
    #[default]
    Disconnected,
    Loading,
    Ready,
    /// System mode: Windows reports no active media session.
    NoSession,
    Error,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueInfo {
    pub name: String,
    pub index: usize,
    pub length: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerState {
    pub source: Source,
    pub connection: Connection,
    pub detail: Option<String>,
    pub signed_in: Option<bool>,
    pub track: Option<Track>,
    pub playing: bool,
    /// Position (seconds) at `updated_at`; UIs extrapolate while playing.
    pub position: f64,
    pub duration: Option<f64>,
    pub updated_at: i64,
    pub favorite: bool,
    /// YouTube Music is showing its "Are you still listening?" prompt.
    pub still_there: bool,
    /// The YouTube Music window shows a sign-in / consent page that only the
    /// user can complete.
    pub needs_attention: bool,
    /// An advertisement is playing (YouTube Music without Premium).
    pub ad: bool,
    pub app_name: Option<String>,
    pub can_control: bool,
    /// Player volume 0–100 (embedded YouTube Music only).
    pub volume: Option<f64>,
    pub muted: bool,
    /// `None` when the source can't repeat.
    pub repeat: Option<RepeatMode>,
    pub queue: Option<QueueInfo>,
}

impl PlayerState {
    pub fn new(source: Source) -> Self {
        Self {
            source,
            connection: Connection::Disconnected,
            detail: None,
            signed_in: None,
            track: None,
            playing: false,
            position: 0.0,
            duration: None,
            updated_at: now_ms(),
            favorite: false,
            still_there: false,
            needs_attention: false,
            ad: false,
            app_name: None,
            can_control: false,
            volume: None,
            muted: false,
            repeat: None,
            queue: None,
        }
    }
}

/// A local play queue (VYBE playlist / favourites) driven through the
/// embedded YouTube Music window one track at a time.
#[derive(Debug, Clone)]
pub struct Queue {
    pub name: String,
    pub tracks: Vec<Track>,
    pub index: usize,
    /// When VYBE last navigated the player; mismatching reports are ignored
    /// for a short grace period while the page loads.
    pub nav_at: i64,
}

impl Queue {
    pub fn current(&self) -> Option<&Track> {
        self.tracks.get(self.index)
    }
    pub fn info(&self) -> QueueInfo {
        QueueInfo {
            name: self.name.clone(),
            index: self.index,
            length: self.tracks.len(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Toggle,
    Play,
    Pause,
    Next,
    Previous,
    Seek(f64),
    /// Absolute volume 0–100.
    SetVolume(f64),
    /// Relative change in volume points.
    VolumeStep(f64),
    ToggleMute,
    SetRepeat(RepeatMode),
    /// Off → All → One → Off.
    CycleRepeat,
}

impl Action {
    pub fn parse(name: &str, value: Option<f64>) -> AppResult<Self> {
        Ok(match name {
            "toggle" => Action::Toggle,
            "play" => Action::Play,
            "pause" => Action::Pause,
            "next" => Action::Next,
            "previous" => Action::Previous,
            "seek" => {
                let v = value.filter(|v| v.is_finite() && *v >= 0.0);
                Action::Seek(v.ok_or("Invalid seek position")?)
            }
            "volume" => {
                let v = value.filter(|v| v.is_finite()).ok_or("Invalid volume")?;
                Action::SetVolume(v.clamp(0.0, 100.0))
            }
            "volume-step" => {
                let v = value.filter(|v| v.is_finite()).ok_or("Invalid volume step")?;
                Action::VolumeStep(v.clamp(-100.0, 100.0))
            }
            "mute" => Action::ToggleMute,
            "repeat" => Action::CycleRepeat,
            "repeat-off" => Action::SetRepeat(RepeatMode::Off),
            "repeat-all" => Action::SetRepeat(RepeatMode::All),
            "repeat-one" => Action::SetRepeat(RepeatMode::One),
            other => return Err(format!("Unknown player action: {other}").into()),
        })
    }
}

/// Apply a mutation to the shared player state, then persist side effects
/// (history, favourite flag) and broadcast to the UI if anything changed.
pub fn update(app: &AppHandle, f: impl FnOnce(&mut PlayerState)) {
    let state = app.state::<AppState>();
    let (snapshot, new_track) = {
        let mut p = state.player.lock_safe();
        let before = p.clone();
        let old_id = p.track.as_ref().map(|t| t.id.clone());
        f(&mut p);
        // Lock order: player -> listen -> db.
        state.listen.lock_safe().tick(&state.db.lock_safe(), &before, &p);
        let new_id = p.track.as_ref().map(|t| t.id.clone());
        let changed_track = old_id != new_id;
        if changed_track {
            p.favorite = match &p.track {
                Some(t) => state.db.lock_safe().is_favorite(&t.id).unwrap_or(false),
                None => false,
            };
        }
        p.queue = state.queue.lock_safe().as_ref().map(Queue::info);
        if *p == before {
            return;
        }
        (p.clone(), changed_track.then(|| p.track.clone()).flatten())
    };
    let popup = new_track.is_some() && !snapshot.ad;
    if let Some(t) = new_track {
        if let Err(e) = state.db.lock_safe().add_history(&t) {
            eprintln!("[vybe] history: {e}");
        }
        crate::tray::set_tooltip(app, Some(&t));
        let _ = app.emit_to("main", EVT_LIBRARY, "history");
        lyrics::request(app, Some(&t));
    } else if snapshot.track.is_none() {
        crate::tray::set_tooltip(app, None);
        if lyrics::current(app).is_some() {
            lyrics::request(app, None);
        }
    }
    broadcast(app, &snapshot);
    // Keep the stream volume in OBS steady (cheap: the worker dedups).
    crate::obs::sync();
    if popup {
        crate::overlay::popup(app);
    }
}

pub fn broadcast(app: &AppHandle, s: &PlayerState) {
    let _ = app.emit_to("main", EVT_PLAYER, s);
    let _ = app.emit_to(crate::overlay::LABEL, EVT_PLAYER, s);
    crate::discord::sync(app, s);
}

pub fn snapshot(app: &AppHandle) -> PlayerState {
    app.state::<AppState>().player.lock_safe().clone()
}

fn source(app: &AppHandle) -> Source {
    app.state::<AppState>().settings.lock_safe().source
}

/// Send a transport command to the active source.
pub fn command(app: &AppHandle, action: Action) -> AppResult<()> {
    let action = match action {
        Action::CycleRepeat => {
            let cur = snapshot(app).repeat.ok_or("This player doesn't support repeat")?;
            Action::SetRepeat(cur.next())
        }
        a => a,
    };
    match source(app) {
        Source::Embedded => {
            if matches!(action, Action::Next | Action::Previous) && queue_step(app, action)? {
                return Ok(());
            }
            ytm::command(app, action)
        }
        Source::System | Source::Spotify => {
            if source(app) == Source::System
                && matches!(action, Action::SetVolume(_) | Action::VolumeStep(_) | Action::ToggleMute)
            {
                return Err("Volume control is available for YouTube Music in VYBE; use the app's own volume in this mode".into());
            }
            #[cfg(windows)]
            {
                gsmtc::command(app, action)
            }
            #[cfg(not(windows))]
            {
                Err("System media sessions are only available on Windows".into())
            }
        }
    }
}

/// Advance the local queue. Returns `Ok(true)` if the queue handled it.
pub(super) fn queue_step(app: &AppHandle, action: Action) -> AppResult<bool> {
    let state = app.state::<AppState>();
    // Lock order everywhere is player -> queue/db; never take player while holding queue.
    let pos = state.player.lock_safe().position;
    let target = {
        let mut q = state.queue.lock_safe();
        let Some(queue) = q.as_mut() else {
            return Ok(false);
        };
        match action {
            Action::Next => {
                if queue.index + 1 >= queue.tracks.len() {
                    // End of the local queue: hand control back to YouTube Music.
                    *q = None;
                    return Ok(false);
                }
                queue.index += 1;
            }
            Action::Previous => {
                if pos > 3.0 || queue.index == 0 {
                    drop(q);
                    ytm::command(app, Action::Seek(0.0))?;
                    return Ok(true);
                }
                queue.index -= 1;
            }
            _ => return Ok(false),
        }
        queue.nav_at = now_ms();
        queue.current().cloned()
    };
    if let Some(t) = target {
        ytm::play_track(app, &t)?;
        update(app, |_| {});
    }
    Ok(true)
}

/// Start playing a list of tracks as a local queue.
pub fn play_queue(app: &AppHandle, name: String, tracks: Vec<Track>, start: usize) -> AppResult<()> {
    #[cfg(debug_assertions)]
    eprintln!("[vybe] play_queue {name} start={start} n={}", tracks.len());
    let tracks: Vec<Track> = tracks.into_iter().filter(|t| t.video_id.is_some()).collect();
    if tracks.is_empty() {
        return Err("Nothing playable in this list (only YouTube Music tracks can be queued)".into());
    }
    let start = start.min(tracks.len() - 1);
    if source(app) != Source::Embedded {
        // In system mode we can only hand the first track to the browser.
        return play_track(app, &tracks[start]);
    }
    let first = tracks[start].clone();
    *app.state::<AppState>().queue.lock_safe() = Some(Queue {
        name,
        tracks,
        index: start,
        nav_at: now_ms(),
    });
    ytm::play_track(app, &first)?;
    update(app, |_| {});
    Ok(())
}

/// Play one library track.
pub fn play_track(app: &AppHandle, t: &Track) -> AppResult<()> {
    *app.state::<AppState>().queue.lock_safe() = None;
    match source(app) {
        Source::Embedded => {
            ytm::play_track(app, t)?;
            update(app, |_| {});
            Ok(())
        }
        Source::System => {
            use tauri_plugin_opener::OpenerExt;
            let url = ytm::track_url(t)?;
            app.opener()
                .open_url(url.as_str(), None::<&str>)
                .map_err(|e| format!("Could not open browser: {e}").into())
        }
        Source::Spotify => {
            // Library tracks are references (title/artist), so look them up
            // in the Spotify app — works for tracks saved from YouTube Music too.
            use tauri_plugin_opener::OpenerExt;
            app.opener()
                .open_url(spotify_search_uri(t), None::<&str>)
                .map_err(|e| format!("Could not open Spotify: {e}").into())
        }
    }
}

pub fn spotify_search_uri(t: &Track) -> String {
    let q = format!("{} {}", t.title, t.artist.clone().unwrap_or_default());
    let mut enc = String::new();
    for b in q.trim().bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            enc.push(b as char);
        } else {
            enc.push_str(&format!("%{b:02X}"));
        }
    }
    format!("spotify:search:{enc}")
}

pub fn clear_queue(app: &AppHandle) {
    *app.state::<AppState>().queue.lock_safe() = None;
    update(app, |_| {});
}

/// Switch between the embedded player and the Windows media session.
pub fn activate_source(app: &AppHandle, src: Source) {
    let state = app.state::<AppState>();
    *state.queue.lock_safe() = None;
    #[cfg(windows)]
    {
        let handle = state.gsmtc.lock_safe().take();
        if let Some(h) = handle {
            h.stop();
        }
    }
    match src {
        Source::Embedded => {
            update(app, |p| *p = PlayerState::new(Source::Embedded));
            if let Err(e) = ytm::ensure_window(app, false) {
                update(app, |p| {
                    p.connection = Connection::Error;
                    p.detail = Some(format!("Could not start YouTube Music: {e}"));
                });
            }
        }
        Source::System | Source::Spotify => {
            ytm::destroy_window(app);
            update(app, |p| *p = PlayerState::new(src));
            #[cfg(windows)]
            {
                let target = if src == Source::Spotify {
                    gsmtc::Target::spotify()
                } else {
                    gsmtc::Target::any()
                };
                *state.gsmtc.lock_safe() = Some(gsmtc::start(app.clone(), target));
            }
        }
    }
}

pub fn toggle_favorite(app: &AppHandle) -> AppResult<bool> {
    let state = app.state::<AppState>();
    let (track, fav) = {
        let p = state.player.lock_safe();
        let t = p.track.clone().ok_or("Nothing is playing")?;
        (t, !p.favorite)
    };
    state.db.lock_safe().set_favorite(&track, fav)?;
    refresh_favorite(app);
    Ok(fav)
}

/// Re-read the favourite flag of the current track (after library edits).
pub fn refresh_favorite(app: &AppHandle) {
    let state = app.state::<AppState>();
    let fav = {
        let p = state.player.lock_safe();
        p.track
            .as_ref()
            .map(|t| state.db.lock_safe().is_favorite(&t.id).unwrap_or(false))
            .unwrap_or(false)
    };
    update(app, |p| p.favorite = fav);
    let _ = app.emit_to("main", EVT_LIBRARY, "favorites");
}

/// Small, stable, non-cryptographic hash for synthetic track ids.
/// Id for a track that has no YouTube video id.
pub fn system_track_id(title: &str, artist: Option<&str>) -> String {
    format!(
        "sys:{:016x}",
        fnv1a(&format!("{}|{}", title.trim().to_lowercase(), artist.unwrap_or("").to_lowercase()))
    )
}

pub fn fnv1a(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_actions() {
        assert_eq!(Action::parse("toggle", None).unwrap(), Action::Toggle);
        assert_eq!(Action::parse("seek", Some(12.5)).unwrap(), Action::Seek(12.5));
        assert!(Action::parse("seek", None).is_err());
        assert!(Action::parse("seek", Some(f64::NAN)).is_err());
        assert!(Action::parse("explode", None).is_err());
        assert_eq!(Action::parse("volume", Some(150.0)).unwrap(), Action::SetVolume(100.0));
        assert_eq!(Action::parse("volume-step", Some(-5.0)).unwrap(), Action::VolumeStep(-5.0));
        assert_eq!(Action::parse("mute", None).unwrap(), Action::ToggleMute);
        assert_eq!(Action::parse("repeat-one", None).unwrap(), Action::SetRepeat(RepeatMode::One));
        assert_eq!(Action::parse("repeat", None).unwrap(), Action::CycleRepeat);
        assert_eq!(RepeatMode::Off.next().next().next(), RepeatMode::Off);
        assert_eq!(RepeatMode::All.next(), RepeatMode::One);
    }

    #[test]
    fn spotify_uri_is_encoded() {
        let t = Track {
            id: "x".into(),
            video_id: None,
            title: "Małomiasteczkowy".into(),
            artist: Some("Dawid Podsiadło".into()),
            album: None,
            artwork: None,
            duration: None,
        };
        let u = spotify_search_uri(&t);
        assert!(u.starts_with("spotify:search:Ma%C5%82omiasteczkowy%20Dawid%20Podsiad%C5%82o"), "{u}");
    }

    #[test]
    fn fnv_is_stable() {
        assert_eq!(fnv1a("a"), fnv1a("a"));
        assert_ne!(fnv1a("a"), fnv1a("b"));
    }
}
