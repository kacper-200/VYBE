//! Persistent user settings. Stored as one JSON document in the local SQLite
//! database so that every field can evolve with `#[serde(default)]`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// Official music.youtube.com running inside VYBE's own player window.
    Embedded,
    /// Whatever app Windows reports as the current media session (GSMTC).
    System,
    /// The Spotify desktop app, via its Windows media session.
    Spotify,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OverlayPosition {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OverlaySize {
    Compact,
    Normal,
    Large,
}

impl OverlaySize {
    /// Logical window size in CSS pixels.
    pub fn dimensions(self) -> (f64, f64) {
        match self {
            OverlaySize::Compact => (290.0, 68.0),
            OverlaySize::Normal => (350.0, 84.0),
            OverlaySize::Large => (430.0, 104.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OverlayMode {
    Interactive,
    Passive,
}

/// When the overlay is on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum OverlayDisplay {
    /// Shown until hidden (shortcut / tray / settings).
    #[default]
    Always,
    /// Hidden; pops up for a few seconds when the track changes. The
    /// shortcut still pins it on screen (`visible`).
    Popup,
}

pub const POPUP_SECONDS: (u32, u32) = (2, 15);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OverlaySettings {
    pub enabled: bool,
    pub visible: bool,
    pub opacity: f64,
    pub position: OverlayPosition,
    /// Physical screen coordinates used when `position == Custom`.
    pub x: Option<i32>,
    pub y: Option<i32>,
    pub size: OverlaySize,
    pub mode: OverlayMode,
    pub show_connection: bool,
    pub show_progress: bool,
    pub display: OverlayDisplay,
    pub popup_seconds: u32,
}

impl Default for OverlaySettings {
    fn default() -> Self {
        Self {
            enabled: false,
            visible: true,
            opacity: 0.92,
            position: OverlayPosition::TopRight,
            x: None,
            y: None,
            size: OverlaySize::Normal,
            mode: OverlayMode::Interactive,
            show_connection: true,
            show_progress: true,
            display: OverlayDisplay::Always,
            popup_seconds: 5,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Shortcuts {
    pub play_pause: String,
    pub next: String,
    pub previous: String,
    pub toggle_overlay: String,
    pub volume_up: String,
    pub volume_down: String,
}

impl Default for Shortcuts {
    fn default() -> Self {
        Self {
            play_pause: "Ctrl+Alt+Space".into(),
            next: "Ctrl+Alt+Right".into(),
            previous: "Ctrl+Alt+Left".into(),
            // Not Ctrl+Alt+O: that is AltGr+O ("ó") on Polish keyboards.
            toggle_overlay: "Ctrl+Alt+H".into(),
            volume_up: "Ctrl+Alt+Up".into(),
            volume_down: "Ctrl+Alt+Down".into(),
        }
    }
}

impl Shortcuts {
    pub fn entries(&self) -> [(&'static str, &str); 6] {
        [
            ("playPause", self.play_pause.as_str()),
            ("next", self.next.as_str()),
            ("previous", self.previous.as_str()),
            ("toggleOverlay", self.toggle_overlay.as_str()),
            ("volumeUp", self.volume_up.as_str()),
            ("volumeDown", self.volume_down.as_str()),
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DiscordSettings {
    /// Show "Listening to VYBE" with the current song on the Discord profile.
    pub enabled: bool,
    /// Add a "Listen on YouTube Music" button to the presence.
    pub show_button: bool,
}

impl Default for DiscordSettings {
    fn default() -> Self {
        Self { enabled: true, show_button: true }
    }
}

/// Separate music volume for the stream, applied to an OBS audio source
/// through OBS's built-in WebSocket server (OBS 28+).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ObsSettings {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    /// OBS WebSocket server password (stored locally like the other settings).
    pub password: String,
    /// Name of the OBS audio source that captures VYBE.
    pub source: String,
    /// How loud the music should be on stream, 0–100, independent of the
    /// volume you hear.
    pub stream_volume: f64,
}

impl Default for ObsSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            host: "127.0.0.1".into(),
            port: 4455,
            password: String::new(),
            source: "VYBE".into(),
            stream_volume: 50.0,
        }
    }
}

impl ObsSettings {
    /// Fields that need a new connection when they change.
    pub fn connection_key(&self) -> (bool, &str, u16, &str) {
        (self.enabled, self.host.as_str(), self.port, self.password.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub start_with_windows: bool,
    pub minimize_to_tray: bool,
    pub start_minimized: bool,
    pub always_on_top: bool,
    pub source: Source,
    pub theme: String,
    /// Window layout: "standard" (narrow), "wide" (sidebar + now-playing bar)
    /// or "split" (player left, library/settings right).
    pub layout: String,
    pub accent: String,
    pub overlay: OverlaySettings,
    pub shortcuts: Shortcuts,
    pub discord: DiscordSettings,
    pub obs: ObsSettings,
    /// GPU acceleration for VYBE's WebViews (applied on restart). Turning it
    /// off avoids GPU contention with games at the cost of some CPU.
    pub hardware_acceleration: bool,
    /// Check GitHub for new releases, download in the background and install
    /// when VYBE quits.
    pub auto_update: bool,
    /// Show lyrics (from YouTube Music's Lyrics tab) on the Player page.
    pub lyrics: bool,
    /// UI language: "auto" (follow Windows), "en" or "pl".
    pub language: String,
    /// Last player volume (0–100), re-applied on every player page load.
    pub volume: Option<f64>,
    /// Bumped when default shortcuts change, to migrate older installs once.
    /// Missing in old settings files => 0 (field-level default).
    #[serde(default)]
    pub shortcuts_version: u32,
    pub onboarded: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            start_with_windows: false,
            minimize_to_tray: true,
            start_minimized: false,
            always_on_top: false,
            source: Source::Embedded,
            theme: "graphite".into(),
            layout: "standard".into(),
            accent: "violet".into(),
            overlay: OverlaySettings::default(),
            shortcuts: Shortcuts::default(),
            discord: DiscordSettings::default(),
            obs: ObsSettings::default(),
            hardware_acceleration: true,
            auto_update: true,
            language: "auto".into(),
            lyrics: true,
            volume: None,
            shortcuts_version: 1,
            onboarded: false,
        }
    }
}

impl Settings {
    /// Clamp/repair values coming from the UI or an older settings file.
    pub fn sanitize(mut self) -> Self {
        if self.shortcuts_version < 1 {
            // 1.0.0 shipped Ctrl+Alt+O, which blocks typing "ó" (AltGr+O).
            if self.shortcuts.toggle_overlay == "Ctrl+Alt+O" {
                self.shortcuts.toggle_overlay = "Ctrl+Alt+H".into();
            }
            self.shortcuts_version = 1;
        }
        if !self.overlay.opacity.is_finite() {
            self.overlay.opacity = 0.92;
        }
        self.overlay.opacity = self.overlay.opacity.clamp(0.2, 1.0);
        self.overlay.popup_seconds = self.overlay.popup_seconds.clamp(POPUP_SECONDS.0, POPUP_SECONDS.1);
        self.volume = self.volume.filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 100.0));
        if !["auto", "en", "pl"].contains(&self.language.as_str()) {
            self.language = "auto".into();
        }
        if !self.obs.stream_volume.is_finite() {
            self.obs.stream_volume = 50.0;
        }
        self.obs.stream_volume = self.obs.stream_volume.clamp(0.0, 100.0).round();
        self.obs.host = self.obs.host.trim().chars().take(100).collect();
        if self.obs.host.is_empty() {
            self.obs.host = "127.0.0.1".into();
        }
        if self.obs.port == 0 {
            self.obs.port = 4455;
        }
        self.obs.source = self.obs.source.trim().chars().take(100).collect();
        if !["standard", "wide", "split"].contains(&self.layout.as_str()) {
            self.layout = "standard".into();
        }
        if !["graphite", "oled"].contains(&self.theme.as_str()) {
            self.theme = "graphite".into();
        }
        if !["violet", "blue", "rose", "emerald", "amber"].contains(&self.accent.as_str()) {
            self.accent = "violet".into();
        }
        if self.overlay.position == OverlayPosition::Custom
            && (self.overlay.x.is_none() || self.overlay.y.is_none())
        {
            self.overlay.position = OverlayPosition::TopRight;
        }
        self
    }
}
