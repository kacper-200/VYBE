//! Discord Rich Presence over Discord's local IPC (named pipe
//! `\\.\pipe\discord-ipc-N`). Runs on its own thread, rate-limited, and only
//! touches the pipe when the shown activity actually changes.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tauri::{AppHandle, Manager};

use crate::db::now_ms;
use crate::error::LockExt;
use crate::player::PlayerState;
use crate::AppState;

/// Application ID from https://discord.com/developers/applications
/// (the application's name is what Discord shows: "Listening to VYBE").
pub const CLIENT_ID: &str = "1580020914249273417";

/// Discord allows ~5 presence updates per 20 s; stay well below.
const MIN_GAP: Duration = Duration::from_secs(4);
const RECONNECT_EVERY: Duration = Duration::from_secs(20);

enum Msg {
    Set(Option<Value>),
    Stop,
}

pub struct DiscordHandle {
    tx: Sender<Msg>,
}

impl DiscordHandle {
    pub fn stop(&self) {
        let _ = self.tx.send(Msg::Stop);
    }
}

pub fn start() -> DiscordHandle {
    let (tx, rx) = channel::<Msg>();
    let _ = std::thread::Builder::new()
        .name("vybe-discord".into())
        .spawn(move || {
            let mut pipe: Option<File> = None;
            let mut desired: Option<Value> = None;
            // `None` = nothing sent yet; `Some(None)` = cleared.
            let mut sent: Option<Option<Value>> = None;
            let mut last_send = Instant::now() - MIN_GAP;
            let mut last_connect: Option<Instant> = None;
            let mut nonce: u64 = 0;

            loop {
                let pending = sent.as_ref().is_none_or(|s| !same(s, &desired));
                let wait = if pending { Duration::from_secs(1) } else { Duration::from_secs(60) };
                match rx.recv_timeout(wait) {
                    Ok(Msg::Set(a)) => {
                        desired = a;
                        // Coalesce bursts (track change fires several updates).
                        while let Ok(m) = rx.recv_timeout(Duration::from_millis(800)) {
                            match m {
                                Msg::Set(a) => desired = a,
                                Msg::Stop => return shutdown(pipe, &mut nonce),
                            }
                        }
                    }
                    Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => {
                        return shutdown(pipe, &mut nonce);
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                }

                if sent.as_ref().is_some_and(|s| same(s, &desired)) {
                    continue;
                }
                if pipe.is_none() {
                    if desired.is_none() {
                        sent = Some(None); // nothing to clear on a closed pipe
                        continue;
                    }
                    if last_connect.is_some_and(|t| t.elapsed() < RECONNECT_EVERY) {
                        continue;
                    }
                    last_connect = Some(Instant::now());
                    pipe = connect();
                    if pipe.is_none() {
                        continue;
                    }
                }
                let gap = last_send.elapsed();
                if gap < MIN_GAP {
                    std::thread::sleep(MIN_GAP - gap);
                }
                #[cfg(debug_assertions)]
                eprintln!("[vybe] discord presence -> {}", desired.as_ref().map(|a| a["details"].to_string()).unwrap_or_else(|| "cleared".into()));
                let ok = pipe
                    .as_mut()
                    .is_some_and(|p| set_activity(p, desired.clone(), &mut nonce).is_ok());
                last_send = Instant::now();
                if ok {
                    sent = Some(desired.clone());
                } else {
                    pipe = None; // Discord closed; reconnect later
                    sent = None;
                }
            }
        });
    DiscordHandle { tx }
}

fn shutdown(pipe: Option<File>, nonce: &mut u64) {
    if let Some(mut p) = pipe {
        let _ = set_activity(&mut p, None, nonce);
    }
}

/// Equal enough to skip an update: timestamps may drift by a few seconds.
fn same(a: &Option<Value>, b: &Option<Value>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            let strip = |v: &Value| {
                let mut v = v.clone();
                if let Some(o) = v.as_object_mut() {
                    o.remove("timestamps");
                }
                v
            };
            let start = |v: &Value| v["timestamps"]["start"].as_i64();
            strip(a) == strip(b)
                && match (start(a), start(b)) {
                    (Some(x), Some(y)) => (x - y).abs() < 3000,
                    (None, None) => true,
                    _ => false,
                }
        }
        _ => false,
    }
}

// ---------- IPC framing ----------

fn write_frame(p: &mut File, op: u32, payload: &Value) -> std::io::Result<()> {
    let body = serde_json::to_vec(payload)?;
    let mut buf = Vec::with_capacity(8 + body.len());
    buf.extend_from_slice(&op.to_le_bytes());
    buf.extend_from_slice(&(body.len() as u32).to_le_bytes());
    buf.extend_from_slice(&body);
    p.write_all(&buf)?;
    p.flush()
}

fn read_frame(p: &mut File) -> std::io::Result<(u32, Value)> {
    let mut head = [0u8; 8];
    p.read_exact(&mut head)?;
    let op = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
    let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
    if len > 1 << 20 {
        return Err(std::io::Error::other("frame too large"));
    }
    let mut body = vec![0u8; len];
    p.read_exact(&mut body)?;
    Ok((op, serde_json::from_slice(&body).unwrap_or(Value::Null)))
}

fn connect() -> Option<File> {
    if CLIENT_ID.is_empty() {
        return None;
    }
    for i in 0..10 {
        let path = format!(r"\\.\pipe\discord-ipc-{i}");
        let Ok(mut p) = OpenOptions::new().read(true).write(true).open(&path) else {
            continue;
        };
        if write_frame(&mut p, 0, &json!({ "v": 1, "client_id": CLIENT_ID })).is_err() {
            continue;
        }
        match read_frame(&mut p) {
            Ok((1, v)) if v["evt"] == "READY" => {
                #[cfg(debug_assertions)]
                eprintln!("[vybe] discord connected as {}", v["data"]["user"]["username"]);
                return Some(p);
            }
            Ok((op, v)) => eprintln!("[vybe] discord handshake rejected (op {op}): {v}"),
            Err(e) => eprintln!("[vybe] discord handshake: {e}"),
        }
    }
    None
}

fn set_activity(p: &mut File, activity: Option<Value>, nonce: &mut u64) -> std::io::Result<()> {
    *nonce += 1;
    write_frame(
        p,
        1,
        &json!({
            "cmd": "SET_ACTIVITY",
            "args": { "pid": std::process::id(), "activity": activity },
            "nonce": nonce.to_string(),
        }),
    )?;
    let (op, v) = read_frame(p)?;
    if op == 2 {
        return Err(std::io::Error::other("discord closed the connection"));
    }
    if v["evt"] == "ERROR" {
        eprintln!("[vybe] discord SET_ACTIVITY error: {}", v["data"]);
    }
    Ok(())
}

// ---------- presence from player state ----------

fn clip(s: &str, max: usize) -> String {
    let s: String = s.chars().take(max).collect();
    // Discord requires at least 2 characters.
    if s.chars().count() < 2 { format!("{s}  ") } else { s }
}

pub fn activity_for(p: &PlayerState, show_button: bool) -> Option<Value> {
    let t = p.track.as_ref()?;
    if !p.playing || p.ad {
        return None;
    }
    let mut a = json!({
        "type": 2, // "Listening to"
        "status_display_type": 2, // member list shows the song title
        "details": clip(&t.title, 128),
        "state": clip(t.artist.as_deref().unwrap_or("Unknown artist"), 128),
    });
    let image = t
        .artwork
        .as_deref()
        .filter(|u| u.starts_with("https://") && u.len() <= 300)
        .unwrap_or("vybe");
    a["assets"] = json!({
        "large_image": image,
        "large_text": clip(t.album.as_deref().unwrap_or(&t.title), 128),
    });
    if let Some(d) = p.duration.filter(|d| *d > 0.0) {
        let pos = p.position + (now_ms() - p.updated_at).max(0) as f64 / 1000.0;
        let start = now_ms() - (pos * 1000.0) as i64;
        a["timestamps"] = json!({ "start": start, "end": start + (d * 1000.0) as i64 });
    }
    if show_button
        && let Some(id) = &t.video_id {
            a["buttons"] = json!([{
                "label": "Listen on YouTube Music",
                "url": format!("https://music.youtube.com/watch?v={id}"),
            }]);
        }
    Some(a)
}

/// Push the current player state to Discord (no-op when disabled).
pub fn sync(app: &AppHandle, p: &PlayerState) {
    let state = app.state::<AppState>();
    let (enabled, button) = {
        let s = state.settings.lock_safe();
        (s.discord.enabled, s.discord.show_button)
    };
    // In Spotify mode Discord's own Spotify integration already shows the song.
    let spotify = p.source == crate::settings::Source::Spotify;
    let desired = if enabled && !spotify { activity_for(p, button) } else { None };
    if let Some(h) = state.discord.lock_safe().as_ref() {
        let _ = h.tx.send(Msg::Set(desired));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Track;
    use crate::settings::Source;

    fn playing() -> PlayerState {
        let mut p = PlayerState::new(Source::Embedded);
        p.track = Some(Track {
            id: "dQw4w9WgXcQ".into(),
            video_id: Some("dQw4w9WgXcQ".into()),
            title: "Song".into(),
            artist: Some("Artist".into()),
            album: None,
            artwork: Some("https://lh3.googleusercontent.com/x".into()),
            duration: Some(200.0),
        });
        p.playing = true;
        p.position = 50.0;
        p.duration = Some(200.0);
        p.updated_at = now_ms();
        p
    }

    #[test]
    fn builds_listening_activity() {
        let a = activity_for(&playing(), true).unwrap();
        assert_eq!(a["type"], 2);
        assert_eq!(a["details"], "Song");
        assert_eq!(a["state"], "Artist");
        assert!(a["buttons"][0]["url"].as_str().unwrap().ends_with("dQw4w9WgXcQ"));
        let start = a["timestamps"]["start"].as_i64().unwrap();
        assert!((now_ms() - start - 50_000).abs() < 1000);
    }

    #[test]
    fn hidden_when_paused_or_ad() {
        let mut p = playing();
        p.playing = false;
        assert!(activity_for(&p, true).is_none());
        let mut p = playing();
        p.ad = true;
        assert!(activity_for(&p, true).is_none());
    }

    #[test]
    fn short_titles_are_padded_and_jitter_ignored() {
        let mut p = playing();
        p.track.as_mut().unwrap().title = "X".into();
        let a = activity_for(&p, false).unwrap();
        assert!(a["details"].as_str().unwrap().chars().count() >= 2);
        assert!(a.get("buttons").is_none());
        let mut b = a.clone();
        b["timestamps"]["start"] = json!(a["timestamps"]["start"].as_i64().unwrap() + 1500);
        assert!(same(&Some(a.clone()), &Some(b.clone())));
        b["timestamps"]["start"] = json!(a["timestamps"]["start"].as_i64().unwrap() + 9000);
        assert!(!same(&Some(a), &Some(b)));
    }
}
