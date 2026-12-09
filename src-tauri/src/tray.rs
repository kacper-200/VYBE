//! Windows notification-area (system tray) icon and menu.

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};

use crate::db::Track;
use crate::error::AppResult;
use crate::player::{self, Action};

pub const TRAY_ID: &str = "vybe-tray";

pub struct TrayItems {
    pub overlay: MenuItem<Wry>,
}

pub fn build(app: &AppHandle) -> AppResult<()> {
    let open = MenuItem::with_id(app, "open", "Open VYBE", true, None::<&str>)?;
    let overlay = MenuItem::with_id(app, "overlay", "Show overlay", true, None::<&str>)?;
    let play = MenuItem::with_id(app, "play", "Play / Pause", true, None::<&str>)?;
    let next = MenuItem::with_id(app, "next", "Next track", true, None::<&str>)?;
    let prev = MenuItem::with_id(app, "prev", "Previous track", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Exit VYBE", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &open,
            &overlay,
            &PredefinedMenuItem::separator(app)?,
            &play,
            &next,
            &prev,
            &PredefinedMenuItem::separator(app)?,
            &settings,
            &quit,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("VYBE")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let app = app.clone();
            let id = event.id().as_ref().to_string();
            // Run off the event loop thread: some actions create windows.
            std::thread::spawn(move || {
                let res = match id.as_str() {
                    "open" => crate::show_main(&app, None),
                    "overlay" => crate::overlay::toggle(&app),
                    "play" => player::command(&app, Action::Toggle),
                    "next" => player::command(&app, Action::Next),
                    "prev" => player::command(&app, Action::Previous),
                    "settings" => crate::show_main(&app, Some("settings")),
                    "quit" => {
                        crate::quit(&app);
                        Ok(())
                    }
                    _ => Ok(()),
                };
                if let Err(e) = res {
                    eprintln!("[vybe] tray {id}: {e}");
                }
            });
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle().clone();
                let _ = crate::show_main(&app, None);
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    app.manage(TrayItems { overlay });
    refresh_overlay_label(app);
    Ok(())
}

pub fn refresh_overlay_label(app: &AppHandle) {
    let shown = crate::overlay::is_shown(app);
    if let Some(items) = app.try_state::<TrayItems>() {
        let _ = items
            .overlay
            .set_text(if shown { "Hide overlay" } else { "Show overlay" });
    }
    let _ = app.emit_to("main", "vybe://overlay-visible", shown);
}

pub fn set_tooltip(app: &AppHandle, t: Option<&Track>) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let text = match t {
            Some(t) => {
                let s = match &t.artist {
                    Some(a) => format!("VYBE — {} · {}", t.title, a),
                    None => format!("VYBE — {}", t.title),
                };
                // Windows limits tray tooltips to 127 characters.
                s.chars().take(120).collect()
            }
            None => "VYBE".to_string(),
        };
        let _ = tray.set_tooltip(Some(text));
    }
}
