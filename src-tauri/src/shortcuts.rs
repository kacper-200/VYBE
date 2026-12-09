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
    Ok(s)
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

    #[test]
    fn rejects_bad() {
        assert!(parse("Space").is_err());
        assert!(parse("Ctrl+Nope").is_err());
        assert!(parse("").is_err());
    }
}
