//! Language for the few texts Rust draws itself (tray menu). Everything shown
//! inside VYBE's windows is translated in the frontend (src/lib/i18n*.ts).

use tauri::{AppHandle, Manager};

use crate::error::LockExt;
use crate::AppState;

/// Windows display language is Polish (primary language id 0x15).
fn system_is_polish() -> bool {
    #[cfg(windows)]
    {
        // SAFETY: simple query without arguments.
        let lang = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
        (lang & 0x3ff) == 0x15
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub fn is_polish(app: &AppHandle) -> bool {
    match app.state::<AppState>().settings.lock_safe().language.as_str() {
        "pl" => true,
        "en" => false,
        _ => system_is_polish(),
    }
}

/// Pick the English or Polish text for the current language.
pub fn tr(app: &AppHandle, en: &'static str, pl: &'static str) -> &'static str {
    if is_polish(app) { pl } else { en }
}
