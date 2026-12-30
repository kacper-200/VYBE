//! Embedded YouTube Music: the official web player in a dedicated VYBE window.
//! Playback, sign-in and Premium are handled entirely by YouTube itself.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::Deserialize;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use super::{update, Action, Connection};
use crate::db::{now_ms, Track};
use crate::error::{AppResult, LockExt};
use crate::AppState;

pub const LABEL: &str = "ytm";
pub const HOME: &str = "https://music.youtube.com/";
const INJECT: &str = include_str!("ytm_inject.js");

static LOAD_GEN: AtomicU64 = AtomicU64::new(0);

/// Hosts the YouTube Music window may navigate to (sign-in & consent flows).
fn allowed_host(host: &str) -> bool {
    let h = host.to_ascii_lowercase();
    h == "music.youtube.com"
        || h == "youtube.com"
        || h.ends_with(".youtube.com")
        || h == "google.com"
        || h.ends_with(".google.com")
        || h.starts_with("accounts.google.")
        || h.ends_with(".gstatic.com")
}

/// The bridge, told the saved volume up front so the very first track can't
/// start at YouTube Music's default (100). Later changes live in the page.
fn bridge_script(volume: Option<f64>) -> String {
    match volume.filter(|v| v.is_finite()) {
        Some(v) => format!("window.__vybeInitialVolume={};\n{INJECT}", v.clamp(0.0, 100.0).round()),
        None => INJECT.to_string(),
    }
}

pub fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

pub fn ensure_window(app: &AppHandle, show: bool) -> AppResult<WebviewWindow> {
    if let Some(w) = window(app) {
        if show {
            let _ = w.unminimize();
            w.show()?;
            w.set_focus()?;
        }
        return Ok(w);
    }
    update(app, |p| {
        p.connection = Connection::Loading;
        p.detail = Some("Starting YouTube Music…".into());
    });
    let app_nav = app.clone();
    let app_load = app.clone();
    let url: Url = HOME.parse().map_err(|_| "bad url")?;
    let volume = app.state::<AppState>().settings.lock_safe().volume;
    let w = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::External(url))
        .title("VYBE · YouTube Music")
        .inner_size(1180.0, 780.0)
        .min_inner_size(720.0, 520.0)
        .visible(show)
        .focused(show)
        .initialization_script(bridge_script(volume))
        .additional_browser_args(crate::browser_args())
        .on_navigation(move |url| {
            let ok = url.scheme() == "about"
                || (url.scheme() == "https" && url.host_str().is_some_and(allowed_host));
            if !ok && (url.scheme() == "https" || url.scheme() == "http") {
                // Links leaving YouTube/Google open in the user's browser.
                use tauri_plugin_opener::OpenerExt;
                let _ = app_nav.opener().open_url(url.as_str(), None::<&str>);
            }
            ok
        })
        .on_page_load(move |_w, payload| on_page_load(&app_load, payload.event(), payload.url()))
        .build()?;
    Ok(w)
}

fn on_page_load(app: &AppHandle, ev: PageLoadEvent, url: &Url) {
    #[cfg(debug_assertions)]
    eprintln!("[vybe] ytm page {ev:?}: {}://{}{}", url.scheme(), url.host_str().unwrap_or(""), url.path());
    let on_ytm = url.host_str() == Some("music.youtube.com");
    match ev {
        PageLoadEvent::Started => {
            if on_ytm {
                update(app, |p| {
                    if p.connection != Connection::Ready {
                        p.connection = Connection::Loading;
                        p.detail = Some("Loading YouTube Music…".into());
                    }
                });
            }
        }
        PageLoadEvent::Finished => {
            if !on_ytm {
                update(app, |p| {
                    p.connection = Connection::Loading;
                    p.detail = Some("YouTube Music needs you to finish sign-in or cookie consent".into());
                    p.needs_attention = true;
                    p.playing = false;
                    p.can_control = false;
                });
                return;
            }
            // New renderer processes may exist now: keep them un-throttled.
            #[cfg(windows)]
            std::thread::spawn(|| {
                crate::win_perf::keep_webview_responsive(true);
                std::thread::sleep(Duration::from_secs(5));
                crate::win_perf::keep_webview_responsive(true);
            });
            // Watchdog: if the page never reports a player, surface an error.
            let ticket = LOAD_GEN.fetch_add(1, Ordering::SeqCst) + 1;
            let app = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(25));
                if LOAD_GEN.load(Ordering::SeqCst) != ticket {
                    return;
                }
                update(&app, |p| {
                    if p.connection == Connection::Loading {
                        p.connection = Connection::Error;
                        p.detail = Some(
                            "YouTube Music did not respond. Check your connection or open the player window."
                                .into(),
                        );
                    }
                });
            });
        }
    }
}

pub fn destroy_window(app: &AppHandle) {
    if let Some(w) = window(app) {
        let _ = w.destroy();
    }
}

fn eval(app: &AppHandle, js: &str) -> AppResult<()> {
    let w = match window(app) {
        Some(w) => w,
        None => {
            ensure_window(app, false)?;
            return Err("YouTube Music is starting — try again in a moment".into());
        }
    };
    w.eval(js)?;
    Ok(())
}

pub fn command(app: &AppHandle, action: Action) -> AppResult<()> {
    let js = match action {
        Action::Toggle => "window.__vybe&&window.__vybe.cmd('toggle')".to_string(),
        Action::Play => "window.__vybe&&window.__vybe.cmd('play')".to_string(),
        Action::Pause => "window.__vybe&&window.__vybe.cmd('pause')".to_string(),
        Action::Next => "window.__vybe&&window.__vybe.cmd('next')".to_string(),
        Action::Previous => "window.__vybe&&window.__vybe.cmd('previous')".to_string(),
        Action::Seek(s) => format!("window.__vybe&&window.__vybe.cmd('seek',{})", s.max(0.0)),
        Action::SetVolume(v) => format!("window.__vybe&&window.__vybe.cmd('volume',{})", v.clamp(0.0, 100.0)),
        Action::VolumeStep(d) => format!("window.__vybe&&window.__vybe.cmd('volume-step',{})", d.clamp(-100.0, 100.0)),
        Action::ToggleMute => "window.__vybe&&window.__vybe.cmd('mute')".to_string(),
        Action::SetRepeat(m) => format!(
            "window.__vybe&&window.__vybe.cmd('repeat-set','{}')",
            match m {
                super::RepeatMode::Off => "NONE",
                super::RepeatMode::All => "ALL",
                super::RepeatMode::One => "ONE",
            }
        ),
        Action::CycleRepeat => return Ok(()), // resolved in player::command
    };
    eval(app, &js)
}

pub fn confirm_still_there(app: &AppHandle) -> AppResult<()> {
    eval(app, "window.__vybe&&window.__vybe.cmd('still-there')")
}

pub fn track_url(t: &Track) -> AppResult<Url> {
    if let Some(id) = t.video_id.as_deref().filter(|id| valid_video_id(id)) {
        return Url::parse_with_params("https://music.youtube.com/watch", &[("v", id)])
            .map_err(|e| e.to_string().into());
    }
    // Tracks seen via the Windows media session have no id: search for them.
    let q = format!("{} {}", t.title, t.artist.clone().unwrap_or_default());
    Url::parse_with_params("https://music.youtube.com/search", &[("q", q.trim())])
        .map_err(|e| e.to_string().into())
}

pub fn play_track(app: &AppHandle, t: &Track) -> AppResult<()> {
    let url = track_url(t)?;
    #[cfg(debug_assertions)]
    eprintln!("[vybe] play_track -> {url}");
    let w = ensure_window(app, false)?;
    w.navigate(url)?;
    Ok(())
}

pub fn navigate(app: &AppHandle, path: &str) -> AppResult<()> {
    if !path.starts_with('/') || path.starts_with("//") {
        return Err("Invalid path".into());
    }
    let url = Url::parse(HOME)
        .and_then(|b| b.join(path))
        .map_err(|e| e.to_string())?;
    let w = ensure_window(app, true)?;
    w.navigate(url)?;
    Ok(())
}

pub fn search(app: &AppHandle, query: &str) -> AppResult<()> {
    let q: String = query.trim().chars().take(200).collect();
    if q.is_empty() {
        return Err("Empty search".into());
    }
    let url = Url::parse_with_params("https://music.youtube.com/search", &[("q", q)])
        .map_err(|e| e.to_string())?;
    let w = ensure_window(app, true)?;
    w.navigate(url)?;
    Ok(())
}

pub fn reload(app: &AppHandle) -> AppResult<()> {
    match window(app) {
        Some(w) => {
            w.navigate(HOME.parse().map_err(|_| "bad url")?)?;
            Ok(())
        }
        None => ensure_window(app, false).map(|_| ()),
    }
}

pub fn valid_video_id(id: &str) -> bool {
    (6..=20).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// State reported by the injected bridge script.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YtmReport {
    pub reason: String,
    pub has_player: bool,
    pub video_id: Option<String>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub artwork: Option<String>,
    pub duration: Option<f64>,
    pub position: Option<f64>,
    pub playing: bool,
    pub logged_in: Option<bool>,
    pub still_there: bool,
    #[serde(default)]
    pub ad: bool,
    #[serde(default)]
    pub volume: Option<f64>,
    /// Volume picked by the user (0-100); `None` until they pick one.
    #[serde(default)]
    pub chosen_volume: Option<f64>,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub repeat: Option<String>,
}

fn clip(s: Option<String>) -> Option<String> {
    s.map(|s| s.chars().take(300).collect::<String>())
        .filter(|s| !s.trim().is_empty())
}

pub fn handle_report(app: &AppHandle, r: YtmReport) {
    #[cfg(debug_assertions)]
    eprintln!(
        "[vybe] ytm report {}: repeat={:?} ad={} app={} id={:?} title={:?} playing={} pos={:?} dur={:?} login={:?} vol={:?}/{:?}",
        r.reason, r.repeat, r.ad, r.has_player, r.video_id, r.title, r.playing, r.position, r.duration, r.logged_in, r.volume, r.chosen_volume
    );
    LOAD_GEN.fetch_add(1, Ordering::SeqCst); // the page is alive: cancel the watchdog
    #[cfg(windows)]
    if r.playing && matches!(r.reason.as_str(), "playing" | "play" | "loadedmetadata") {
        std::thread::spawn(|| crate::win_perf::keep_webview_responsive(false));
    }
    let state = app.state::<AppState>();

    // Remember the volume the user chose, in VYBE or with YouTube Music's own
    // slider. The bridge never reports the page's default here.
    if let Some(v) = r.chosen_volume.filter(|v| v.is_finite()) {
        let v = v.clamp(0.0, 100.0).round();
        let changed = {
            let mut s = state.settings.lock_safe();
            let changed = s.volume != Some(v);
            s.volume = Some(v);
            changed
        };
        if changed {
            crate::schedule_save(app);
        }
    }

    let video_id = r.video_id.filter(|v| valid_video_id(v));
    let artwork = r
        .artwork
        .filter(|a| a.starts_with("https://") && a.len() <= 2000);
    let duration = r.duration.filter(|d| d.is_finite() && *d > 0.0);
    let position = r.position.filter(|p| p.is_finite() && *p >= 0.0);
    let artist = clip(r.artist);
    let track = clip(r.title).map(|title| {
        // Without a video id (rare), fall back to a stable synthetic id.
        let id = video_id.clone().unwrap_or_else(|| {
            format!(
                "ytm:{:016x}",
                super::fnv1a(&format!("{}|{}", title.to_lowercase(), artist.clone().unwrap_or_default().to_lowercase()))
            )
        });
        Track {
            id,
            video_id: video_id.clone(),
            title,
            artist: artist.clone(),
            album: clip(r.album),
            artwork,
            duration,
        }
    });

    // Local queue bookkeeping.
    if r.reason == "ended" {
        let has_queue = state.queue.lock_safe().is_some();
        if has_queue && matches!(super::queue_step(app, Action::Next), Ok(true)) {
            return;
        }
    } else if let Some(vid) = &video_id {
        // What VYBE showed until now (lock order: player before queue).
        let (prev_id, prev_remaining) = {
            let p = state.player.lock_safe();
            let pos = p.position
                + if p.playing { (now_ms() - p.updated_at).max(0) as f64 / 1000.0 } else { 0.0 };
            (p.track.as_ref().map(|t| t.id.clone()), p.duration.map(|d| d - pos))
        };
        let decision = {
            let q = state.queue.lock_safe();
            q.as_ref().map_or(QueueDecision::Keep, |q| {
                queue_decision(
                    q.current().and_then(|t| t.video_id.as_deref()),
                    vid,
                    now_ms() - q.nav_at,
                    prev_id.as_deref(),
                    prev_remaining,
                )
            })
        };
        match decision {
            QueueDecision::Keep => {}
            // Gapless playback: YouTube Music rolled into its own next track
            // at the end of ours, without an `ended` event. Continue VYBE's queue.
            QueueDecision::Advance => {
                if matches!(super::queue_step(app, Action::Next), Ok(true)) {
                    return;
                }
            }
            // The user picked something else inside YouTube Music.
            QueueDecision::Clear => *state.queue.lock_safe() = None,
        }
    }

    update(app, |p| {
        p.connection = if r.has_player {
            Connection::Ready
        } else {
            Connection::Loading
        };
        p.detail = match (r.has_player, r.logged_in) {
            (false, _) => Some("Loading YouTube Music…".into()),
            (true, Some(false)) => Some("Not signed in — sign in to use your account & Premium".into()),
            _ => None,
        };
        p.signed_in = r.logged_in;
        p.needs_attention = false;
        p.can_control = r.has_player;
        p.still_there = r.still_there;
        p.app_name = Some("YouTube Music".into());
        p.ad = r.ad;
        p.repeat = match r.repeat.as_deref() {
            Some("NONE") => Some(super::RepeatMode::Off),
            Some("ALL") => Some(super::RepeatMode::All),
            Some("ONE") => Some(super::RepeatMode::One),
            _ => None,
        };
        p.volume = r.volume.filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 100.0).round());
        p.muted = r.muted;
        if r.ad {
            // Keep ads out of the track/history/favorites flow.
            p.track = None;
            p.duration = duration;
        } else if let Some(t) = track.filter(|t| {
            accept_track(p.track.as_ref(), t, r.playing, duration.is_some(), &r.reason)
        }) {
            p.track = Some(t);
            p.duration = duration;
        } else if video_id.is_none() && !r.playing && r.reason == "ready" {
            // Fresh page with nothing loaded.
            p.track = None;
            p.duration = None;
        }
        p.playing = r.playing;
        p.position = position.unwrap_or(0.0);
        p.updated_at = now_ms();
    });
}

#[derive(Debug, PartialEq)]
enum QueueDecision {
    Keep,
    Advance,
    Clear,
}

/// What to do with VYBE's local queue when the page reports `reported`.
fn queue_decision(
    queued: Option<&str>,
    reported: &str,
    since_nav_ms: i64,
    prev_track: Option<&str>,
    prev_remaining: Option<f64>,
) -> QueueDecision {
    if queued == Some(reported) || since_nav_ms <= 8000 {
        return QueueDecision::Keep; // on track, or still loading our navigation
    }
    let finished_ours = prev_track.is_some() && prev_track == queued && prev_remaining.is_some_and(|r| r <= 6.0);
    if finished_ours { QueueDecision::Advance } else { QueueDecision::Clear }
}

/// YouTube Music updates the URL/video id and the Media Session metadata at
/// slightly different moments, so a report taken mid-transition can pair the
/// new id with the previous title. Only commit a track once its media is
/// actually loaded (known duration) and it is playing, or it is a metadata
/// refresh of the track we already show.
fn accept_track(current: Option<&Track>, candidate: &Track, playing: bool, has_duration: bool, reason: &str) -> bool {
    if !has_duration {
        return false;
    }
    let same = current.is_some_and(|c| c.id == candidate.id);
    playing || same || matches!(reason, "loadedmetadata" | "durationchange")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: &str, title: &str) -> Track {
        Track { id: id.into(), video_id: Some(id.into()), title: title.into(), artist: None, album: None, artwork: None, duration: Some(100.0) }
    }

    #[test]
    fn bridge_knows_the_saved_volume_before_the_page_starts() {
        assert!(super::bridge_script(Some(6.0)).starts_with("window.__vybeInitialVolume=6;\n"));
        assert!(super::bridge_script(Some(400.0)).starts_with("window.__vybeInitialVolume=100;\n"));
        assert_eq!(super::bridge_script(None), super::INJECT);
        assert_eq!(super::bridge_script(Some(f64::NAN)), super::INJECT);
    }

    #[test]
    fn gapless_end_advances_queue_but_user_choice_clears_it() {
        use QueueDecision::*;
        // Still on the queued track.
        assert_eq!(queue_decision(Some("a"), "a", 60_000, Some("a"), Some(100.0)), Keep);
        // Just navigated: page still loading.
        assert_eq!(queue_decision(Some("a"), "x", 2_000, Some("a"), Some(100.0)), Keep);
        // Our track ended and YouTube Music rolled on gaplessly.
        assert_eq!(queue_decision(Some("a"), "x", 200_000, Some("a"), Some(1.5)), Advance);
        // User picked another song mid-track.
        assert_eq!(queue_decision(Some("a"), "x", 60_000, Some("a"), Some(120.0)), Clear);
    }

    #[test]
    fn transitional_reports_are_ignored() {
        let cur = t("hLQl3WQQoQ0", "Someone Like You");
        // new id + stale title, not yet loaded -> ignored
        assert!(!accept_track(Some(&cur), &t("zABLecsR5UE", "Someone Like You"), false, false, "cmd"));
        // loaded and playing -> accepted
        assert!(accept_track(Some(&cur), &t("zABLecsR5UE", "Next Song"), true, true, "playing"));
        // paused refresh of the same track -> accepted
        assert!(accept_track(Some(&cur), &cur, false, true, "pause"));
        // nothing shown yet, page restored a paused track -> accepted on metadata
        assert!(accept_track(None, &cur, false, true, "loadedmetadata"));
        assert!(!accept_track(None, &cur, false, true, "cmd"));
    }

    #[test]
    fn hosts() {
        assert!(allowed_host("music.youtube.com"));
        assert!(allowed_host("accounts.google.com"));
        assert!(allowed_host("accounts.google.pl"));
        assert!(allowed_host("consent.youtube.com"));
        assert!(!allowed_host("evil.com"));
        assert!(!allowed_host("youtube.com.evil.com"));
        assert!(!allowed_host("notgoogle.com"));
    }

    #[test]
    fn video_ids() {
        assert!(valid_video_id("dQw4w9WgXcQ"));
        assert!(!valid_video_id("bad id"));
        assert!(!valid_video_id("x"));
    }

    #[test]
    fn urls() {
        let t = Track {
            id: "dQw4w9WgXcQ".into(),
            video_id: Some("dQw4w9WgXcQ".into()),
            title: "T".into(),
            artist: None,
            album: None,
            artwork: None,
            duration: None,
        };
        assert_eq!(
            track_url(&t).unwrap().as_str(),
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ"
        );
        let s = Track { video_id: None, artist: Some("A & B".into()), ..t };
        assert!(track_url(&s).unwrap().as_str().starts_with("https://music.youtube.com/search?q="));
    }
}
