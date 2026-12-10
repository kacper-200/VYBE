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
    open: MenuItem<Wry>,
    play: MenuItem<Wry>,
    next: MenuItem<Wry>,
    prev: MenuItem<Wry>,
    settings: MenuItem<Wry>,
    quit: MenuItem<Wry>,
}

pub fn build(app: &AppHandle) -> AppResult<()> {
    let item = |id: &str| MenuItem::with_id(app, id, id, true, None::<&str>);
    let open = item("open")?;
    let overlay = item("overlay")?;
    let play = item("play")?;
    let next = item("next")?;
    let prev = item("prev")?;
    let settings = item("settings")?;
    let quit = item("quit")?;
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
    app.manage(TrayItems { overlay, open, play, next, prev, settings, quit });
    refresh_labels(app);
    Ok(())
}

/// (Re)apply menu texts in the current language.
pub fn refresh_labels(app: &AppHandle) {
    use crate::i18n::tr;
    if let Some(i) = app.try_state::<TrayItems>() {
        let _ = i.open.set_text(tr(app, "Open VYBE", "Otwórz VYBE"));
        let _ = i.play.set_text(tr(app, "Play / Pause", "Odtwórz / pauza"));
        let _ = i.next.set_text(tr(app, "Next track", "Następny utwór"));
        let _ = i.prev.set_text(tr(app, "Previous track", "Poprzedni utwór"));
        let _ = i.settings.set_text(tr(app, "Settings", "Ustawienia"));
        let _ = i.quit.set_text(tr(app, "Exit VYBE", "Zamknij VYBE"));
    }
    refresh_overlay_label(app);
}

pub fn refresh_overlay_label(app: &AppHandle) {
    let shown = crate::overlay::is_shown(app);
    if let Some(items) = app.try_state::<TrayItems>() {
        let _ = items
            .overlay
            .set_text(if shown {
                crate::i18n::tr(app, "Hide overlay", "Ukryj nakładkę")
            } else {
                crate::i18n::tr(app, "Show overlay", "Pokaż nakładkę")
            });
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
