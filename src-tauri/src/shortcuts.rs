//! System-wide hotkeys (RegisterHotKey under the hood) — they fire even while
//! a game has keyboard focus, without hooking the game's input.

use std::collections::{BTreeMap, HashMap};

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutEvent, ShortcutState};

use crate::error::LockExt;
use crate::player::{self, Action};
use crate::settings::Shortcuts;
use crate::AppState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotAction {
    PlayPause,
    Next,
    Previous,
    ToggleOverlay,
    VolumeUp,
    VolumeDown,
}

impl HotAction {
    fn from_key(k: &str) -> Option<Self> {
        Some(match k {
            "playPause" => Self::PlayPause,
            "next" => Self::Next,
            "previous" => Self::Previous,
            "toggleOverlay" => Self::ToggleOverlay,
            "volumeUp" => Self::VolumeUp,
            "volumeDown" => Self::VolumeDown,
            _ => return None,
        })
    }
}

fn label(k: &str) -> &'static str {
    match k {
        "playPause" => "Play/Pause",
        "next" => "Next track",
        "previous" => "Previous track",
        "volumeUp" => "Volume up",
        "volumeDown" => "Volume down",
        _ => "Toggle overlay",
    }
}

/// Validate a shortcut string without registering it.
pub fn parse(accel: &str) -> Result<Shortcut, String> {
    let s: Shortcut = accel
        .parse()
        .map_err(|e| format!("Invalid shortcut \"{accel}\": {e}"))?;
    if s.mods.is_empty() {
        return Err("Add at least one modifier (Ctrl, Alt, Shift or Win) so games keep their keys".into());
    }
    #[cfg(windows)]
    if let Some(text) = altgr::typed_text(&s) {
        let what = if text.is_empty() {
            "an accent (dead key)".to_string()
        } else {
            format!("“{text}”")
        };
        return Err(format!(
            "{accel} types {what} on your keyboard (AltGr = Ctrl+Alt), so it would block typing. Pick another shortcut."
        ));
    }
    Ok(s)
}

/// On layouts with AltGr (Polish, German, Czech, …) Windows treats
/// Ctrl+Alt+key exactly like AltGr+key, so a global hotkey there would
/// swallow characters such as "ó" (AltGr+O). Ask the active keyboard layout
/// what Ctrl+Alt(+Shift)+key would type.
#[cfg(windows)]
mod altgr {
    use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyboardLayout, MapVirtualKeyExW, ToUnicodeEx, MAPVK_VK_TO_VSC,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

    fn vk(code: Code) -> Option<u32> {
        use Code::*;
        let letters = [
            KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO,
            KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
        ];
        if let Some(i) = letters.iter().position(|c| *c == code) {
            return Some(0x41 + i as u32);
        }
        let digits = [Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9];
        if let Some(i) = digits.iter().position(|c| *c == code) {
            return Some(0x30 + i as u32);
        }
        Some(match code {
            Semicolon => 0xBA,
            Equal => 0xBB,
            Comma => 0xBC,
            Minus => 0xBD,
            Period => 0xBE,
            Slash => 0xBF,
            Backquote => 0xC0,
            BracketLeft => 0xDB,
            Backslash => 0xDC,
            BracketRight => 0xDD,
            Quote => 0xDE,
            IntlBackslash => 0xE2,
            // Arrows, F-keys, Space, … never produce text with AltGr.
            _ => return None,
        })
    }

    /// `Some(text)` if the combination types text (empty string = dead key).
    pub fn typed_text(s: &Shortcut) -> Option<String> {
        if !(s.mods.contains(Modifiers::CONTROL) && s.mods.contains(Modifiers::ALT))
            || s.mods.contains(Modifiers::SUPER)
        {
            return None;
        }
        let vk = vk(s.key)?;
        let mut state = [0u8; 256];
        state[0x11] = 0x80; // VK_CONTROL
        state[0x12] = 0x80; // VK_MENU
        state[0xA2] = 0x80; // VK_LCONTROL
        state[0xA5] = 0x80; // VK_RMENU (AltGr)
        if s.mods.contains(Modifiers::SHIFT) {
            state[0x10] = 0x80; // VK_SHIFT
            state[0xA0] = 0x80; // VK_LSHIFT
        }
        // SAFETY: read-only queries of the active keyboard layout.
        unsafe {
            let tid = GetWindowThreadProcessId(GetForegroundWindow(), None);
            let hkl = GetKeyboardLayout(tid);
            let scan = MapVirtualKeyExW(vk, MAPVK_VK_TO_VSC, Some(hkl));
            let mut buf = [0u16; 8];
            // Flag 0x4: don't modify the keyboard state (no dead-key side effects).
            let n = ToUnicodeEx(vk, scan, &state, &mut buf, 0x4, Some(hkl));
            if n > 0 {
                let t = String::from_utf16_lossy(&buf[..n as usize]);
                (!t.chars().all(char::is_control)).then_some(t)
            } else if n < 0 {
                Some(String::new())
            } else {
                None
            }
        }
    }
}

/// (Re-)register all shortcuts. Returns per-action error messages.
pub fn apply(app: &AppHandle, cfg: &Shortcuts) -> BTreeMap<String, String> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let mut errors = BTreeMap::new();
    let mut map: HashMap<u32, HotAction> = HashMap::new();
    let mut seen: HashMap<u32, &str> = HashMap::new();

    for (key, accel) in cfg.entries() {
        let accel = accel.trim();
        if accel.is_empty() {
            continue; // disabled by the user
        }
        let Some(action) = HotAction::from_key(key) else { continue };
        let sc = match parse(accel) {
            Ok(sc) => sc,
            Err(e) => {
                errors.insert(key.to_string(), e);
                continue;
            }
        };
        if let Some(other) = seen.get(&sc.id()) {
            errors.insert(
                key.to_string(),
                format!("Same shortcut as \"{}\"", label(other)),
            );
            continue;
        }
        match gs.register(sc) {
            Ok(()) => {
                seen.insert(sc.id(), key);
                map.insert(sc.id(), action);
            }
            Err(e) => {
                eprintln!("[vybe] register {accel}: {e}");
                errors.insert(
                    key.to_string(),
                    format!("{accel} is already used by another app — pick another shortcut"),
                );
            }
        }
    }
    let state = app.state::<AppState>();
    *state.shortcut_map.lock_safe() = map;
    *state.shortcut_errors.lock_safe() = errors.clone();
    errors
}

pub fn handle(app: &AppHandle, shortcut: &Shortcut, event: ShortcutEvent) {
    if event.state() != ShortcutState::Pressed {
        return;
    }
    let action = app
        .state::<AppState>()
        .shortcut_map
        .lock_safe()
        .get(&shortcut.id())
        .copied();
    let Some(action) = action else { return };
    let app = app.clone();
    // Never block the hotkey thread on webview / WinRT calls.
    std::thread::spawn(move || {
        let res = match action {
            HotAction::PlayPause => player::command(&app, Action::Toggle),
            HotAction::Next => player::command(&app, Action::Next),
            HotAction::Previous => player::command(&app, Action::Previous),
            HotAction::ToggleOverlay => crate::overlay::toggle(&app),
            HotAction::VolumeUp => player::command(&app, Action::VolumeStep(5.0)),
            HotAction::VolumeDown => player::command(&app, Action::VolumeStep(-5.0)),
        };
        if let Err(e) = res {
            eprintln!("[vybe] shortcut {action:?}: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_parse() {
        let d = Shortcuts::default();
        for (_, a) in d.entries() {
            assert!(parse(a).is_ok(), "{a}");
        }
        assert_ne!(parse("Ctrl+Alt+Right").unwrap().id(), parse("Ctrl+Alt+Left").unwrap().id());
    }

    /// Uses the keyboard layout of this machine: on Polish (programmer)
    /// Ctrl+Alt+O = AltGr+O = "ó" must be rejected; arrows never type text.
    #[test]
    #[cfg(windows)]
    fn altgr_conflicts_detected_on_this_layout() {
        let o = super::altgr::typed_text(&"Ctrl+Alt+O".parse().unwrap());
        println!("Ctrl+Alt+O types: {o:?}");
        assert_eq!(super::altgr::typed_text(&"Ctrl+Alt+Right".parse().unwrap()), None);
        assert_eq!(super::altgr::typed_text(&"Ctrl+Shift+O".parse().unwrap()), None);
    }

    #[test]
    fn rejects_bad() {
        assert!(parse("Space").is_err());
        assert!(parse("Ctrl+Nope").is_err());
        assert!(parse("").is_err());
    }
}
