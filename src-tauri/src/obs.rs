//! Stream volume through OBS: VYBE talks to OBS's built-in WebSocket server
//! (obs-websocket v5, OBS 28+) and sets the volume of the OBS audio source
//! that captures VYBE.
//!
//! OBS captures VYBE *after* VYBE's own volume, so to keep the stream at its
//! own level VYBE compensates: OBS gain = stream volume / your volume. Turn
//! your music down and VYBE turns the OBS source up by the same amount.

use std::net::{TcpStream, ToSocketAddrs};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use base64::Engine;
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, Manager};
use tungstenite::{Message, WebSocket};

use crate::error::{AppResult, LockExt};
use crate::settings::ObsSettings;
use crate::AppState;

pub const EVT_OBS: &str = "vybe://obs";
/// OBS accepts a volume multiplier up to 20 (+26 dB).
const MAX_MUL: f64 = 20.0;
const IO_TIMEOUT: Duration = Duration::from_secs(5);
const RETRY: Duration = Duration::from_secs(5);
const PING: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ObsState {
    Off,
    Connecting,
    Connected,
    /// Wrong or missing password.
    AuthFailed,
    /// Nothing answers on host:port (OBS closed or WebSocket server off).
    Unreachable,
    /// Connected, but there is no source with the configured name.
    SourceMissing,
    Error,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObsStatus {
    pub state: ObsState,
    pub detail: Option<String>,
    /// OBS version when connected.
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ObsInput {
    pub name: String,
    pub kind: String,
}

enum Msg {
    Reconfigure,
    Sync,
    ListInputs(Sender<AppResult<Vec<ObsInput>>>),
    CreateSource(Sender<AppResult<String>>),
    Stop,
}

static TX: OnceLock<Mutex<Sender<Msg>>> = OnceLock::new();
static STATUS: Mutex<ObsStatus> = Mutex::new(ObsStatus { state: ObsState::Off, detail: None, version: None });

pub fn status() -> ObsStatus {
    STATUS.lock_safe().clone()
}

fn set_status(app: &AppHandle, state: ObsState, detail: Option<String>, version: Option<String>) {
    let new = ObsStatus { state, detail, version };
    let mut cur = STATUS.lock_safe();
    if *cur != new {
        *cur = new.clone();
        drop(cur);
        #[cfg(debug_assertions)]
        eprintln!("[vybe] obs {:?} {:?}", new.state, new.detail);
        let _ = app.emit_to("main", EVT_OBS, new);
    }
}

fn send(msg: Msg) {
    if let Some(tx) = TX.get() {
        let _ = tx.lock_safe().send(msg);
    }
}

/// Settings changed: reconnect if the connection details changed.
pub fn reconfigure() {
    send(Msg::Reconfigure);
}

/// Volume, mute or stream volume changed: re-apply the OBS gain.
pub fn sync() {
    send(Msg::Sync);
}

pub fn stop() {
    send(Msg::Stop);
}

pub fn list_inputs() -> AppResult<Vec<ObsInput>> {
    let (tx, rx) = mpsc::channel();
    send(Msg::ListInputs(tx));
    rx.recv_timeout(Duration::from_secs(15))
        .map_err(|_| "OBS didn't answer")?
}

pub fn create_source() -> AppResult<String> {
    let (tx, rx) = mpsc::channel();
    send(Msg::CreateSource(tx));
    rx.recv_timeout(Duration::from_secs(15))
        .map_err(|_| "OBS didn't answer")?
}

pub fn start(app: AppHandle) {
    let (tx, rx) = mpsc::channel();
    if TX.set(Mutex::new(tx)).is_err() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("vybe-obs".into())
        .spawn(move || Worker::new(app).run(rx));
}

/// OBS gain that makes the stream hear `stream` (0–100) while you hear
/// `local` (0–100, `None` when VYBE can't read the player volume).
/// `None` = can't compensate right now (muted / volume 0): leave OBS as is.
pub fn stream_gain(stream: f64, local: Option<f64>, muted: bool) -> Option<f64> {
    let target = (stream / 100.0).clamp(0.0, 1.0);
    let gain = match local {
        None => target,
        Some(_) if muted => return None,
        Some(l) if l <= 0.0 => return None,
        Some(l) => target / (l / 100.0),
    };
    Some((gain.clamp(0.0, MAX_MUL) * 1000.0).round() / 1000.0)
}

// ---------------------------------------------------------------------------

struct Conn {
    ws: WebSocket<TcpStream>,
    next_id: u64,
    version: String,
}

enum ConnectError {
    Unreachable(String),
    Auth(String),
    Other(String),
}

fn sha256_b64(data: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(Sha256::digest(data.as_bytes()))
}

/// obs-websocket v5 authentication string.
pub fn auth_string(password: &str, salt: &str, challenge: &str) -> String {
    let secret = sha256_b64(&format!("{password}{salt}"));
    sha256_b64(&format!("{secret}{challenge}"))
}

impl Conn {
    fn open(cfg: &ObsSettings) -> Result<Conn, ConnectError> {
        let addr = (cfg.host.as_str(), cfg.port)
            .to_socket_addrs()
            .map_err(|e| ConnectError::Unreachable(e.to_string()))?
            .next()
            .ok_or_else(|| ConnectError::Unreachable("no address".into()))?;
        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
            .map_err(|e| ConnectError::Unreachable(e.to_string()))?;
        let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
        let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
        let _ = stream.set_nodelay(true);
        let url = format!("ws://{}:{}", cfg.host, cfg.port);
        let (ws, _) = tungstenite::client(url.as_str(), stream)
            .map_err(|e| ConnectError::Unreachable(format!("not an OBS WebSocket server ({e})")))?;
        let mut conn = Conn { ws, next_id: 1, version: String::new() };

        let hello = conn.read_op(0).map_err(ConnectError::Other)?;
        let d = &hello["d"];
        conn.version = d["obsStudioVersion"]
            .as_str()
            .or_else(|| d["obsWebSocketVersion"].as_str())
            .unwrap_or("")
            .to_string();
        let mut identify = json!({ "rpcVersion": 1, "eventSubscriptions": 0 });
        if let Some(auth) = d.get("authentication").filter(|a| a.is_object()) {
            if cfg.password.is_empty() {
                return Err(ConnectError::Auth("OBS asks for a password".into()));
            }
            let salt = auth["salt"].as_str().unwrap_or("");
            let challenge = auth["challenge"].as_str().unwrap_or("");
            identify["authentication"] = json!(auth_string(&cfg.password, salt, challenge));
        }
        conn.write(json!({ "op": 1, "d": identify })).map_err(ConnectError::Other)?;
        match conn.read_op(2) {
            Ok(_) => Ok(conn),
            // OBS closes the socket (code 4009) on a wrong password.
            Err(e) if e.contains("4009") || e.to_lowercase().contains("auth") => {
                Err(ConnectError::Auth("Wrong OBS WebSocket password".into()))
            }
            Err(e) => Err(ConnectError::Other(e)),
        }
    }

    fn write(&mut self, v: Value) -> Result<(), String> {
        self.ws
            .send(Message::Text(v.to_string().into()))
            .map_err(|e| e.to_string())
    }

    /// Read until a message with `op` arrives (others are ignored).
    fn read_op(&mut self, op: u64) -> Result<Value, String> {
        let deadline = Instant::now() + IO_TIMEOUT;
        loop {
            if Instant::now() > deadline {
                return Err("OBS didn't answer in time".into());
            }
            match self.ws.read().map_err(|e| e.to_string())? {
                Message::Text(t) => {
                    let v: Value = serde_json::from_str(t.as_str()).map_err(|e| e.to_string())?;
                    if v["op"].as_u64() == Some(op) {
                        return Ok(v);
                    }
                }
                Message::Close(frame) => {
                    let why = frame
                        .map(|f| format!("{} {}", u16::from(f.code), f.reason))
                        .unwrap_or_default();
                    return Err(format!("OBS closed the connection {why}"));
                }
                _ => {}
            }
        }
    }

    /// Send a request; `Ok(Err(code, comment))` is a failed OBS request.
    fn request(&mut self, kind: &str, data: Value) -> Result<Result<Value, (u64, String)>, String> {
        let id = self.next_id.to_string();
        self.next_id += 1;
        self.write(json!({
            "op": 6,
            "d": { "requestType": kind, "requestId": id, "requestData": data }
        }))?;
        loop {
            let v = self.read_op(7)?;
            let d = &v["d"];
            if d["requestId"].as_str() != Some(id.as_str()) {
                continue;
            }
            let st = &d["requestStatus"];
            return Ok(if st["result"].as_bool() == Some(true) {
                Ok(d["responseData"].clone())
            } else {
                Err((
                    st["code"].as_u64().unwrap_or(0),
                    st["comment"].as_str().unwrap_or("").to_string(),
                ))
            });
        }
    }
}

/// OBS request status codes we care about.
const RESOURCE_NOT_FOUND: u64 = 600;
const RESOURCE_ALREADY_EXISTS: u64 = 601;

struct Worker {
    app: AppHandle,
    conn: Option<Conn>,
    key: Option<(bool, String, u16, String)>,
    last_gain: Option<(String, f64)>,
    next_try: Instant,
    last_ping: Instant,
}

impl Worker {
    fn new(app: AppHandle) -> Self {
        Self {
            app,
            conn: None,
            key: None,
            last_gain: None,
            next_try: Instant::now(),
            last_ping: Instant::now(),
        }
    }

    fn settings(&self) -> ObsSettings {
        self.app.state::<AppState>().settings.lock_safe().obs.clone()
    }

    fn run(mut self, rx: Receiver<Msg>) {
        loop {
            let wait = if self.conn.is_some() { PING } else { RETRY };
            let msg = match rx.recv_timeout(wait) {
                Ok(m) => Some(m),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            };
            // Collapse bursts (a dragged volume slider) into one update.
            let mut msgs: Vec<Msg> = msg.into_iter().collect();
            while let Ok(m) = rx.try_recv() {
                msgs.push(m);
            }
            let mut reconfigure = false;
            let mut replies = Vec::new();
            for m in msgs {
                match m {
                    Msg::Stop => return,
                    Msg::Reconfigure => reconfigure = true,
                    Msg::Sync => {}
                    other => replies.push(other),
                }
            }
            let cfg = self.settings();
            let key = (cfg.enabled, cfg.host.clone(), cfg.port, cfg.password.clone());
            if reconfigure && self.key.as_ref() != Some(&key) {
                self.conn = None;
                self.last_gain = None;
                self.next_try = Instant::now();
            }
            self.key = Some(key);

            if !cfg.enabled {
                self.conn = None;
                self.last_gain = None;
                set_status(&self.app, ObsState::Off, None, None);
                for r in replies {
                    reply_err(r, "OBS connection is turned off");
                }
                continue;
            }
            if self.conn.is_none() && (Instant::now() >= self.next_try || !replies.is_empty()) {
                self.connect(&cfg);
            }
            for r in replies {
                self.answer(r, &cfg);
            }
            self.apply_gain(&cfg);
            if self.conn.is_some() && self.last_ping.elapsed() >= PING {
                self.last_ping = Instant::now();
                self.call("GetVersion", json!({}));
            }
        }
    }

    fn connect(&mut self, cfg: &ObsSettings) {
        // Show "connecting" only for a fresh attempt, not every retry.
        if matches!(status().state, ObsState::Off | ObsState::Connected | ObsState::SourceMissing) {
            set_status(&self.app, ObsState::Connecting, None, None);
        }
        match Conn::open(cfg) {
            Ok(c) => {
                let v = c.version.clone();
                self.conn = Some(c);
                self.last_gain = None;
                self.last_ping = Instant::now();
                set_status(&self.app, ObsState::Connected, None, Some(v));
            }
            Err(e) => {
                // A wrong password won't fix itself: wait for new settings.
                self.next_try = if matches!(e, ConnectError::Auth(_)) {
                    Instant::now() + Duration::from_secs(3600)
                } else {
                    Instant::now() + RETRY
                };
                let (state, detail) = match e {
                    ConnectError::Unreachable(d) => (ObsState::Unreachable, d),
                    ConnectError::Auth(d) => (ObsState::AuthFailed, d),
                    ConnectError::Other(d) => (ObsState::Error, d),
                };
                set_status(&self.app, state, Some(detail), None);
            }
        }
    }

    /// One request; drops the connection on I/O errors.
    fn call(&mut self, kind: &str, data: Value) -> Option<Result<Value, (u64, String)>> {
        let conn = self.conn.as_mut()?;
        match conn.request(kind, data) {
            Ok(r) => Some(r),
            Err(e) => {
                self.conn = None;
                self.last_gain = None;
                self.next_try = Instant::now() + RETRY;
                set_status(&self.app, ObsState::Unreachable, Some(e), None);
                None
            }
        }
    }

    fn apply_gain(&mut self, cfg: &ObsSettings) {
        if self.conn.is_none() || cfg.source.is_empty() {
            return;
        }
        let p = crate::player::snapshot(&self.app);
        let local = if p.source == crate::settings::Source::System {
            None
        } else if let Some(v) = p.volume {
            Some(v)
        } else {
            return; // player volume not known yet (page loading)
        };
        let Some(gain) = stream_gain(cfg.stream_volume, local, p.muted) else { return };
        if self.last_gain.as_ref() == Some(&(cfg.source.clone(), gain)) {
            return;
        }
        let res = self.call(
            "SetInputVolume",
            json!({ "inputName": cfg.source, "inputVolumeMul": gain }),
        );
        let version = self.conn.as_ref().map(|c| c.version.clone());
        match res {
            Some(Ok(_)) => {
                #[cfg(debug_assertions)]
                eprintln!("[vybe] obs gain {gain} (stream {} / local {:?})", cfg.stream_volume, local);
                self.last_gain = Some((cfg.source.clone(), gain));
                set_status(&self.app, ObsState::Connected, None, version);
            }
            Some(Err((code, comment))) => {
                self.last_gain = None;
                let state = if code == RESOURCE_NOT_FOUND { ObsState::SourceMissing } else { ObsState::Error };
                set_status(&self.app, state, Some(if comment.is_empty() { cfg.source.clone() } else { comment }), version);
            }
            None => {}
        }
    }

    fn answer(&mut self, msg: Msg, cfg: &ObsSettings) {
        if self.conn.is_none() {
            let why = STATUS.lock_safe().detail.clone().unwrap_or_else(|| "Not connected to OBS".into());
            reply_err(msg, &why);
            return;
        }
        match msg {
            Msg::ListInputs(tx) => {
                let r = match self.call("GetInputList", json!({})) {
                    Some(Ok(d)) => Ok(d["inputs"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|i| {
                                    Some(ObsInput {
                                        name: i["inputName"].as_str()?.to_string(),
                                        kind: i["inputKind"].as_str().unwrap_or("").to_string(),
                                    })
                                })
                                .collect()
                        })
                        .unwrap_or_default()),
                    Some(Err((_, c))) => Err(c.into()),
                    None => Err("Lost the connection to OBS".into()),
                };
                let _ = tx.send(r);
            }
            Msg::CreateSource(tx) => {
                let r = self.create_source(cfg);
                let _ = tx.send(r);
            }
            _ => {}
        }
    }

    /// Add an "Application Audio Capture" for VYBE to the current scene.
    fn create_source(&mut self, cfg: &ObsSettings) -> AppResult<String> {
        let name = if cfg.source.is_empty() { "VYBE".to_string() } else { cfg.source.clone() };
        let scene = match self.call("GetCurrentProgramScene", json!({})) {
            Some(Ok(d)) => d["currentProgramSceneName"]
                .as_str()
                .or_else(|| d["sceneName"].as_str())
                .unwrap_or("")
                .to_string(),
            Some(Err((_, c))) => return Err(c.into()),
            None => return Err("Lost the connection to OBS".into()),
        };
        if scene.is_empty() {
            return Err("OBS has no active scene".into());
        }
        let res = self.call(
            "CreateInput",
            json!({
                "sceneName": scene,
                "inputName": name,
                "inputKind": "wasapi_process_output_capture",
                "inputSettings": { "window": window_spec(&self.app), "priority": 2 },
                "sceneItemEnabled": true
            }),
        );
        match res {
            Some(Ok(_)) => {}
            Some(Err((RESOURCE_ALREADY_EXISTS, _))) => {} // reuse the existing source
            Some(Err((_, c))) => return Err(c.into()),
            None => return Err("Lost the connection to OBS".into()),
        }
        crate::mutate_settings(&self.app, |s| s.obs.source = name.clone())?;
        self.last_gain = None;
        Ok(name)
    }
}

fn reply_err(msg: Msg, why: &str) {
    match msg {
        Msg::ListInputs(tx) => {
            let _ = tx.send(Err(why.to_string().into()));
        }
        Msg::CreateSource(tx) => {
            let _ = tx.send(Err(why.to_string().into()));
        }
        _ => {}
    }
}

/// OBS identifies the window to capture as "title:class:exe" (":" and "#"
/// escaped); with priority 2 it matches by executable, so VYBE is found
/// even when its window is hidden in the tray.
fn window_spec(app: &AppHandle) -> String {
    let esc = |s: &str| s.replace('#', "#22").replace(':', "#3A");
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|f| f.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "VYBE.exe".into());
    let class = main_window_class(app).unwrap_or_default();
    format!("{}:{}:{}", esc("VYBE"), esc(&class), exe)
}

#[cfg(windows)]
fn main_window_class(app: &AppHandle) -> Option<String> {
    use windows::Win32::UI::WindowsAndMessaging::GetClassNameW;
    let hwnd = app.get_webview_window("main")?.hwnd().ok()?;
    let mut buf = [0u16; 256];
    // SAFETY: hwnd is a live window of this process; buf is a valid buffer.
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    (n > 0).then(|| String::from_utf16_lossy(&buf[..n as usize]))
}

#[cfg(not(windows))]
fn main_window_class(_app: &AppHandle) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compensates_local_volume() {
        // You at 50 %, stream at 50 %: OBS leaves it as captured.
        assert_eq!(stream_gain(50.0, Some(50.0), false), Some(1.0));
        // You turn down to 25 %: OBS doubles it so the stream stays at 50 %.
        assert_eq!(stream_gain(50.0, Some(25.0), false), Some(2.0));
        // Stream quieter than you.
        assert_eq!(stream_gain(20.0, Some(80.0), false), Some(0.25));
        // Can't bring back silence.
        assert_eq!(stream_gain(50.0, Some(0.0), false), None);
        assert_eq!(stream_gain(50.0, Some(40.0), true), None);
        // Capped at OBS's maximum.
        assert_eq!(stream_gain(100.0, Some(1.0), false), Some(20.0));
        // Unknown local volume (any-app mode): plain stream volume.
        assert_eq!(stream_gain(30.0, None, false), Some(0.3));
    }

    #[test]
    fn auth_matches_obs_websocket_spec() {
        // Known-good values computed with the algorithm from the
        // obs-websocket v5 protocol docs.
        let a = auth_string("supersecretpassword", "lM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI=", "+IxH4CnCiqpX1rM9scsNynZzbOe4KhDeYcTNS3PDaeY=");
        assert_eq!(a, "1Ct943GAT+6YQUUX47Ia/ncufilbe6+oD6lY+5kaCu4=");
    }
}
