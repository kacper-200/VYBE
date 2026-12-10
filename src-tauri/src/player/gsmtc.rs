//! Windows Global System Media Transport Controls (GSMTC).
//! Event-driven reader/controller for whatever media session Windows
//! considers current (e.g. YouTube Music in Edge/Chrome or its PWA).

use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use base64::Engine;
use tauri::{AppHandle, Manager};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager_,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Media::MediaPlaybackAutoRepeatMode;
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

use super::{update, Action, Connection};
use crate::db::{now_ms, Track};
use crate::error::{AppResult, LockExt};
use crate::AppState;

enum Msg {
    Refresh,
    Cmd(Action),
    Stop,
}

pub struct GsmtcHandle {
    tx: Sender<Msg>,
    thread: Option<JoinHandle<()>>,
}

impl GsmtcHandle {
    pub fn stop(mut self) {
        let _ = self.tx.send(Msg::Stop);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// What to follow: Windows' current session, or one specific app.
#[derive(Clone)]
pub struct Target {
    /// Case-insensitive substring of the app's AppUserModelID ("spotify").
    pub app_match: Option<String>,
    /// Process to control through the volume mixer ("spotify.exe").
    pub volume_exe: Option<String>,
    pub display_name: Option<String>,
    pub not_running: String,
}

impl Target {
    pub fn any() -> Self {
        Self {
            app_match: None,
            volume_exe: None,
            display_name: None,
            not_running: "Nothing is playing. Start YouTube Music in your browser or its app.".into(),
        }
    }
    pub fn spotify() -> Self {
        #[allow(unused_mut)]
        let mut m = "spotify".to_string();
        // Debug-only: point the Spotify source at another app for testing.
        #[cfg(debug_assertions)]
        if let Ok(o) = std::env::var("VYBE_SPOTIFY_MATCH") {
            m = o;
        }
        Self {
            volume_exe: Some(format!("{m}.exe")),
            app_match: Some(m),
            display_name: Some("Spotify".into()),
            not_running: "Spotify isn't running or has nothing loaded. Open the Spotify app and play something.".into(),
        }
    }
}

pub fn start(app: AppHandle, target: Target) -> GsmtcHandle {
    let (tx, rx) = channel::<Msg>();
    let tx_thread = tx.clone();
    let thread = std::thread::Builder::new()
        .name("vybe-gsmtc".into())
        .spawn(move || {
            // SAFETY: plain COM initialisation for this worker thread.
            let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let mut worker = Worker::new(app.clone(), tx_thread, target);
            match worker.init() {
                Ok(()) => {
                    worker.refresh();
                    loop {
                        // Event-driven; the slow timeout is only a safety net
                        // for players that publish incomplete change events.
                        match rx.recv_timeout(Duration::from_secs(15)) {
                            Ok(Msg::Refresh) | Err(RecvTimeoutError::Timeout) => {
                                // Collapse bursts of change notifications.
                                while let Ok(m) = rx.try_recv() {
                                    match m {
                                        Msg::Stop => {
                                            worker.shutdown();
                                            return finish(com);
                                        }
                                        Msg::Cmd(a) => worker.command(a),
                                        Msg::Refresh => {}
                                    }
                                }
                                worker.refresh();
                            }
                            Ok(Msg::Cmd(a)) => worker.command(a),
                            Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                        }
                    }
                    worker.shutdown();
                }
                Err(e) => {
                    update(&app, |p| {
                        p.connection = Connection::Error;
                        p.detail = Some(format!("Windows media session unavailable: {e}"));
                    });
                    // Wait for stop so the handle stays valid.
                    while let Ok(m) = rx.recv() {
                        if matches!(m, Msg::Stop) {
                            break;
                        }
                    }
                }
            }
            finish(com);
        })
        .ok();
    GsmtcHandle { tx, thread }
}

fn finish(com: windows::core::HRESULT) {
    if com.is_ok() {
        // SAFETY: balanced with the successful CoInitializeEx above.
        unsafe { CoUninitialize() };
    }
}

pub fn command(app: &AppHandle, action: Action) -> AppResult<()> {
    let state = app.state::<AppState>();
    let g = state.gsmtc.lock_safe();
    let h = g.as_ref().ok_or("System media control is not running")?;
    h.tx.send(Msg::Cmd(action))
        .map_err(|_| "System media control stopped".into())
}

struct Worker {
    app: AppHandle,
    tx: Sender<Msg>,
    mgr: Option<Manager_>,
    mgr_tokens: Vec<i64>,
    session: Option<(Session, String, [i64; 3])>,
    thumb_key: String,
    thumb: Option<String>,
    target: Target,
}

impl Worker {
    fn new(app: AppHandle, tx: Sender<Msg>, target: Target) -> Self {
        Self {
            app,
            tx,
            mgr: None,
            mgr_tokens: vec![],
            session: None,
            thumb_key: String::new(),
            thumb: None,
            target,
        }
    }

    fn handler<A: windows::core::RuntimeType + 'static, B: windows::core::RuntimeType + 'static>(
        &self,
    ) -> TypedEventHandler<A, B> {
        let tx = self.tx.clone();
        TypedEventHandler::new(move |_, _| {
            let _ = tx.send(Msg::Refresh);
            Ok(())
        })
    }

    fn init(&mut self) -> windows::core::Result<()> {
        let mgr = Manager_::RequestAsync()?.join()?;
        self.mgr_tokens.push(mgr.CurrentSessionChanged(&self.handler())?);
        self.mgr_tokens.push(mgr.SessionsChanged(&self.handler())?);
        self.mgr = Some(mgr);
        Ok(())
    }

    fn shutdown(&mut self) {
        self.unsubscribe_session();
        if let Some(mgr) = self.mgr.take()
            && let [a, b] = self.mgr_tokens[..] {
                let _ = mgr.RemoveCurrentSessionChanged(a);
                let _ = mgr.RemoveSessionsChanged(b);
            }
    }

    fn unsubscribe_session(&mut self) {
        if let Some((s, _, [a, b, c])) = self.session.take() {
            let _ = s.RemoveMediaPropertiesChanged(a);
            let _ = s.RemovePlaybackInfoChanged(b);
            let _ = s.RemoveTimelinePropertiesChanged(c);
        }
    }

    fn current(&mut self) -> Option<Session> {
        let mgr = self.mgr.as_ref()?;
        let s = match &self.target.app_match {
            None => mgr.GetCurrentSession().ok(),
            // Follow one app even when another one is Windows' "current" session.
            Some(m) => mgr.GetSessions().ok().and_then(|list| {
                list.into_iter().find(|s| {
                    s.SourceAppUserModelId()
                        .map(|h| h.to_string_lossy().to_ascii_lowercase().contains(m.as_str()))
                        .unwrap_or(false)
                })
            }),
        };
        let id = s
            .as_ref()
            .and_then(|s| s.SourceAppUserModelId().ok())
            .map(|h| h.to_string_lossy())
            .unwrap_or_default();
        let same = self.session.as_ref().map(|(_, i, _)| i.as_str()) == Some(id.as_str());
        if !same {
            self.unsubscribe_session();
            if let Some(s) = &s {
                let tokens = (|| -> windows::core::Result<[i64; 3]> {
                    Ok([
                        s.MediaPropertiesChanged(&self.handler())?,
                        s.PlaybackInfoChanged(&self.handler())?,
                        s.TimelinePropertiesChanged(&self.handler())?,
                    ])
                })();
                if let Ok(t) = tokens {
                    self.session = Some((s.clone(), id, t));
                }
            }
        }
        s
    }

    fn refresh(&mut self) {
        let Some(session) = self.current() else {
            update(&self.app, |p| {
                p.connection = Connection::NoSession;
                p.detail = Some(self.target.not_running.clone());
                p.track = None;
                p.playing = false;
                p.can_control = false;
                p.app_name = self.target.display_name.clone();
                p.volume = None;
                p.repeat = None;
                p.position = 0.0;
                p.duration = None;
            });
            return;
        };
        let app_id = self
            .session
            .as_ref()
            .map(|(_, id, _)| id.clone())
            .unwrap_or_default();

        let props = session.TryGetMediaPropertiesAsync().and_then(|op| op.join()).ok();
        let (title, artist, album, thumb_ref) = match &props {
            Some(p) => (
                p.Title().map(|h| h.to_string_lossy()).unwrap_or_default(),
                p.Artist().map(|h| h.to_string_lossy()).unwrap_or_default(),
                p.AlbumTitle().map(|h| h.to_string_lossy()).unwrap_or_default(),
                p.Thumbnail().ok(),
            ),
            None => Default::default(),
        };

        let key = format!("{app_id}|{title}|{artist}");
        if key != self.thumb_key {
            self.thumb_key = key;
            self.thumb = thumb_ref.as_ref().and_then(read_thumbnail);
        }

        let info = session.GetPlaybackInfo().ok();
        let playing = info
            .as_ref()
            .and_then(|i| i.PlaybackStatus().ok())
            .is_some_and(|s| s == Status::Playing);
        // Only offer repeat if the app says it supports changing it.
        let repeat = info.as_ref().and_then(|i| {
            let enabled = i.Controls().and_then(|c| c.IsRepeatEnabled()).unwrap_or(false);
            if !enabled {
                return None;
            }
            let mode = i.AutoRepeatMode().and_then(|r| r.Value()).ok();
            Some(match mode {
                Some(MediaPlaybackAutoRepeatMode::Track) => super::RepeatMode::One,
                Some(MediaPlaybackAutoRepeatMode::List) => super::RepeatMode::All,
                _ => super::RepeatMode::Off,
            })
        });

        let (position, duration) = match session.GetTimelineProperties() {
            Ok(t) => {
                let start = t.StartTime().map(|d| d.Duration).unwrap_or(0);
                let end = t.EndTime().map(|d| d.Duration).unwrap_or(0);
                let pos = t.Position().map(|d| d.Duration).unwrap_or(0);
                let last = t.LastUpdatedTime().map(|d| d.UniversalTime).unwrap_or(0);
                let mut position = (pos - start).max(0) as f64 / 1e7;
                if playing && last > 0 {
                    // Windows only updates the timeline occasionally: extrapolate.
                    let now_filetime = now_ms() * 10_000 + 116_444_736_000_000_000;
                    let elapsed = (now_filetime - last) as f64 / 1e7;
                    if (0.0..86_400.0).contains(&elapsed) {
                        position += elapsed;
                    }
                }
                let duration = (end > start).then(|| (end - start) as f64 / 1e7);
                if let Some(d) = duration {
                    position = position.min(d);
                }
                (position, duration)
            }
            Err(_) => (0.0, None),
        };

        let track = (!title.trim().is_empty()).then(|| {
            let artist = (!artist.trim().is_empty()).then(|| artist.trim().to_string());
            Track {
                id: format!(
                    "sys:{:016x}",
                    super::fnv1a(&format!(
                        "{}|{}",
                        title.trim().to_lowercase(),
                        artist.clone().unwrap_or_default().to_lowercase()
                    ))
                ),
                video_id: None,
                title: title.trim().to_string(),
                artist,
                album: (!album.trim().is_empty()).then(|| album.trim().to_string()),
                artwork: self.thumb.clone(),
                duration,
            }
        });

        let name = self.target.display_name.clone().unwrap_or_else(|| friendly_app_name(&app_id));
        let vol = self.target.volume_exe.as_deref().and_then(super::app_volume::get);
        #[cfg(debug_assertions)]
        eprintln!(
            "[vybe] media session {app_id}: {:?} - {:?} playing={playing} pos={position:.1}/{duration:?} volume={vol:?} art={}",
            title, artist, self.thumb.is_some()
        );
        update(&self.app, |p| {
            p.connection = Connection::Ready;
            p.detail = None;
            p.signed_in = None;
            p.still_there = false;
            p.can_control = true;
            p.app_name = Some(name);
            p.volume = vol.map(|v| v.0);
            p.repeat = repeat;
            p.muted = vol.is_some_and(|v| v.1);
            p.track = track;
            p.playing = playing;
            p.position = position;
            p.duration = duration;
            p.updated_at = now_ms();
        });
    }

    fn command(&mut self, action: Action) {
        let Some(s) = self.current() else { return };
        let res = match action {
            Action::Toggle => s.TryTogglePlayPauseAsync().and_then(|o| o.join()),
            Action::Play => s.TryPlayAsync().and_then(|o| o.join()),
            Action::Pause => s.TryPauseAsync().and_then(|o| o.join()),
            Action::Next => s.TrySkipNextAsync().and_then(|o| o.join()),
            Action::Previous => s.TrySkipPreviousAsync().and_then(|o| o.join()),
            Action::Seek(sec) => {
                let start = s
                    .GetTimelineProperties()
                    .and_then(|t| t.StartTime())
                    .map(|d| d.Duration)
                    .unwrap_or(0);
                s.TryChangePlaybackPositionAsync(start + (sec * 1e7) as i64)
                    .and_then(|o| o.join())
            }
            Action::SetRepeat(m) => s.TryChangeAutoRepeatModeAsync(match m {
                super::RepeatMode::Off => MediaPlaybackAutoRepeatMode::None,
                super::RepeatMode::All => MediaPlaybackAutoRepeatMode::List,
                super::RepeatMode::One => MediaPlaybackAutoRepeatMode::Track,
            })
            .and_then(|o| o.join()),
            Action::CycleRepeat => return, // resolved in player::command
            // GSMTC has no volume API: use the Windows volume mixer for the app.
            Action::SetVolume(_) | Action::VolumeStep(_) | Action::ToggleMute => {
                if let Some(exe) = self.target.volume_exe.clone() {
                    let cur = super::app_volume::get(&exe).map(|v| v.0).unwrap_or(50.0);
                    match action {
                        Action::SetVolume(v) => super::app_volume::set(&exe, v),
                        Action::VolumeStep(d) => super::app_volume::set(&exe, cur + d),
                        _ => super::app_volume::toggle_mute(&exe),
                    };
                }
                let _ = self.tx.send(Msg::Refresh);
                return;
            }
        };
        if !matches!(res, Ok(true)) {
            eprintln!("[vybe] gsmtc command {action:?} not accepted: {res:?}");
        }
        let _ = self.tx.send(Msg::Refresh);
    }
}

fn read_thumbnail(r: &IRandomAccessStreamReference) -> Option<String> {
    let stream = r.OpenReadAsync().ok()?.join().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > 4_000_000 {
        return None;
    }
    let size = size as u32;
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    reader.LoadAsync(size).ok()?.join().ok()?;
    let mut buf = vec![0u8; size as usize];
    reader.ReadBytes(&mut buf).ok()?;
    let mime = if buf.starts_with(&[0xFF, 0xD8]) {
        "image/jpeg"
    } else if buf.starts_with(b"RIFF") {
        "image/webp"
    } else {
        "image/png"
    };
    Some(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&buf)
    ))
}

fn friendly_app_name(aumid: &str) -> String {
    let l = aumid.to_ascii_lowercase();
    if l.contains("cinhimbnkkaeohfgghhklpknlkffjgod") {
        "YouTube Music (app)".into()
    } else if l.contains("msedge") {
        "Microsoft Edge".into()
    } else if l.contains("chrome") {
        "Google Chrome".into()
    } else if l.contains("firefox") || l.contains("308046b0af4a39cb") {
        "Firefox".into()
    } else if l.contains("opera") {
        "Opera".into()
    } else if l.contains("brave") {
        "Brave".into()
    } else if l.contains("spotify") {
        "Spotify".into()
    } else if l.contains("msedgewebview2") || l.contains("vybe") {
        "VYBE".into()
    } else if aumid.is_empty() {
        "Unknown app".into()
    } else {
        aumid
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or(aumid)
            .trim_end_matches(".exe")
            .split('!')
            .next()
            .unwrap_or(aumid)
            .chars()
            .take(40)
            .collect()
    }
}
