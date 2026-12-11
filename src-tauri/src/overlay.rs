//! In-game overlay: a separate borderless, transparent, always-on-top window.
//! No injection, no graphics-API hooks — it is a normal desktop window that
//! Windows composites above borderless/windowed games.

use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use crate::error::{AppResult, LockExt};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::settings::{OverlayDisplay, OverlayMode, OverlayPosition, OverlaySettings};
use crate::AppState;

pub const LABEL: &str = "overlay";
const MARGIN: f64 = 18.0;
/// Tells the overlay page a pop-up started (payload: duration in ms).
pub const EVT_POPUP: &str = "vybe://overlay-popup";
/// Bumped by every pop-up, so only the latest one hides the window.
static POPUP_GEN: AtomicU64 = AtomicU64::new(0);

pub fn window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(LABEL)
}

fn create(app: &AppHandle, o: &OverlaySettings) -> AppResult<WebviewWindow> {
    let (w, h) = o.size.dimensions();
    let win = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("overlay.html".into()))
        .title("VYBE Overlay")
        .inner_size(w, h)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .focused(false)
        .focusable(false)
        .browser_accelerator_keys(false)
        .additional_browser_args(crate::browser_args())
        .build()?;
    #[cfg(windows)]
    {
        win32::make_tool_window(&win);
        win32::install_no_activate(&win);
    }
    Ok(win)
}

/// Bring the overlay window in line with the settings.
pub fn apply(app: &AppHandle) -> AppResult<()> {
    let o = app.state::<AppState>().settings.lock_safe().overlay.clone();
    if !o.enabled {
        // Free the WebView entirely when the overlay is off.
        if let Some(w) = window(app) {
            w.destroy()?;
        }
        crate::tray::refresh_overlay_label(app);
        return Ok(());
    }
    let win = match window(app) {
        Some(w) => w,
        None => create(app, &o)?,
    };
    let (w, h) = o.size.dimensions();
    win.set_size(LogicalSize::new(w, h))?;
    let pos = target_position(app, &win, &o);
    *app.state::<AppState>().overlay_expected.lock_safe() = Some((pos.x, pos.y));
    win.set_position(pos)?;
    win.set_ignore_cursor_events(o.mode == OverlayMode::Passive)?;
    // The call above rewrites the extended style; restore tool-window/no-activate.
    #[cfg(windows)]
    win32::make_tool_window(&win);
    if o.visible {
        show_without_focus(&win)?;
    } else {
        hide(&win)?;
    }
    let _ = app.emit_to(LABEL, crate::EVT_SETTINGS, crate::settings_payload(app));
    crate::tray::refresh_overlay_label(app);
    Ok(())
}

fn target_position(app: &AppHandle, win: &WebviewWindow, o: &OverlaySettings) -> PhysicalPosition<i32> {
    let monitors = app.available_monitors().unwrap_or_default();
    if o.position == OverlayPosition::Custom
        && let (Some(x), Some(y)) = (o.x, o.y) {
            // Only honour the saved spot if it is still on a connected monitor.
            let on_screen = monitors.iter().any(|m| {
                let p = m.position();
                let s = m.size();
                x >= p.x - 40 && y >= p.y - 40 && x < p.x + s.width as i32 && y < p.y + s.height as i32
            });
            if on_screen {
                return PhysicalPosition::new(x, y);
            }
        }
    let monitor = app
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| monitors.into_iter().next());
    let Some(m) = monitor else {
        return PhysicalPosition::new(40, 40);
    };
    let scale = m.scale_factor();
    let area = m.work_area();
    let (lw, lh) = o.size.dimensions();
    let (w, h) = ((lw * scale) as i32, (lh * scale) as i32);
    let margin = (MARGIN * scale) as i32;
    let (ax, ay) = (area.position.x, area.position.y);
    let (aw, ah) = (area.size.width as i32, area.size.height as i32);
    let _ = win;
    let (x, y) = match o.position {
        OverlayPosition::TopLeft => (ax + margin, ay + margin),
        OverlayPosition::BottomLeft => (ax + margin, ay + ah - h - margin),
        OverlayPosition::BottomRight => (ax + aw - w - margin, ay + ah - h - margin),
        OverlayPosition::TopRight | OverlayPosition::Custom => (ax + aw - w - margin, ay + margin),
    };
    PhysicalPosition::new(x, y)
}

/// Shown with raw Win32 (to avoid activation), so hide the same way: Tauri's
/// own `hide()` would be a no-op because it never saw the window shown.
fn hide(win: &WebviewWindow) -> AppResult<()> {
    #[cfg(windows)]
    {
        win32::hide(win);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        win.hide()?;
        Ok(())
    }
}

fn show_without_focus(win: &WebviewWindow) -> AppResult<()> {
    #[cfg(windows)]
    {
        win32::show_no_activate(win);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        win.show()?;
        Ok(())
    }
}

/// Whether the overlay is currently meant to be on screen.
pub fn is_shown(app: &AppHandle) -> bool {
    let (enabled, visible) = {
        let state = app.state::<AppState>();
        let s = state.settings.lock_safe();
        (s.overlay.enabled, s.overlay.visible)
    };
    enabled && visible && window(app).is_some()
}

/// "On track change" mode: show the overlay for a few seconds without
/// taking focus, unless it is pinned on screen anyway.
pub fn popup(app: &AppHandle) {
    let o = app.state::<AppState>().settings.lock_safe().overlay.clone();
    if !o.enabled || o.visible || o.display != OverlayDisplay::Popup {
        return;
    }
    let Some(win) = window(app) else { return };
    let ms = u64::from(o.popup_seconds) * 1000;
    let generation = POPUP_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    #[cfg(debug_assertions)]
    eprintln!("[vybe] overlay popup {ms} ms");
    let _ = app.emit_to(LABEL, EVT_POPUP, ms);
    if let Err(e) = show_without_focus(&win) {
        eprintln!("[vybe] overlay popup: {e}");
        return;
    }
    let app = app.clone();
    let _ = std::thread::Builder::new()
        .name("vybe-overlay-popup".into())
        .spawn(move || {
            std::thread::sleep(Duration::from_millis(ms));
            if POPUP_GEN.load(Ordering::SeqCst) != generation {
                return; // a newer pop-up owns the window now
            }
            let o = app.state::<AppState>().settings.lock_safe().overlay.clone();
            // Pinned meanwhile (shortcut) or mode changed: leave it to `apply`.
            if o.visible || o.display != OverlayDisplay::Popup {
                return;
            }
            if let Some(w) = window(&app) {
                #[cfg(debug_assertions)]
                eprintln!("[vybe] overlay popup hidden");
                let _ = hide(&w);
            }
        });
}

/// Toggle visibility (global shortcut / tray). Enables the overlay if needed.
pub fn toggle(app: &AppHandle) -> AppResult<()> {
    let visible_now = is_shown(app);
    crate::mutate_settings(app, |s| {
        if !s.overlay.enabled {
            s.overlay.enabled = true;
            s.overlay.visible = true;
        } else {
            s.overlay.visible = !visible_now;
        }
    })?;
    apply(app)
}

pub fn set_visible(app: &AppHandle, visible: bool) -> AppResult<()> {
    crate::mutate_settings(app, |s| {
        if visible {
            s.overlay.enabled = true;
        }
        s.overlay.visible = visible;
    })?;
    apply(app)
}

/// Called for every `Moved` event of the overlay window. Programmatic moves
/// are ignored; user drags switch the position to "custom" and are saved.
pub fn on_moved(app: &AppHandle, pos: PhysicalPosition<i32>) {
    let state = app.state::<AppState>();
    if let Some((ex, ey)) = *state.overlay_expected.lock_safe()
        && (ex - pos.x).abs() <= 2 && (ey - pos.y).abs() <= 2 {
            return;
        }
    // Minimised/hidden windows report -32000 on Windows; ignore those.
    if pos.x <= -30000 || pos.y <= -30000 {
        return;
    }
    *state.overlay_expected.lock_safe() = Some((pos.x, pos.y));
    {
        let mut s = state.settings.lock_safe();
        s.overlay.position = OverlayPosition::Custom;
        s.overlay.x = Some(pos.x);
        s.overlay.y = Some(pos.y);
    }
    crate::schedule_save(app);
}

#[cfg(windows)]
mod win32 {
    use tauri::WebviewWindow;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows::Win32::UI::WindowsAndMessaging::{
        MA_NOACTIVATE, WM_MOUSEACTIVATE,
        GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_TOPMOST,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };

    /// Tool window + no-activate: never appears in Alt-Tab and clicking it
    /// never takes keyboard focus away from the game.
    const SUBCLASS_ID: usize = 0x5659_4245; // "VYBE"

    /// Clicking a WebView2 child normally activates the top-level window and
    /// pulls focus out of the game. Answer WM_MOUSEACTIVATE with
    /// MA_NOACTIVATE so clicks are delivered without activation.
    unsafe extern "system" fn no_activate_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        _data: usize,
    ) -> LRESULT {
        if msg == WM_MOUSEACTIVATE {
            return LRESULT(MA_NOACTIVATE as isize);
        }
        // SAFETY: forwarding to the next handler in the subclass chain.
        unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
    }

    pub fn install_no_activate(win: &WebviewWindow) {
        if let Ok(hwnd) = win.hwnd() {
            // SAFETY: hwnd is a live window of this process; the proc is 'static.
            unsafe {
                let _ = SetWindowSubclass(hwnd, Some(no_activate_proc), SUBCLASS_ID, 0);
            }
        }
    }

    pub fn make_tool_window(win: &WebviewWindow) {
        if let Ok(hwnd) = win.hwnd() {
            // SAFETY: hwnd belongs to a live window owned by this process.
            unsafe {
                let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                SetWindowLongPtrW(
                    hwnd,
                    GWL_EXSTYLE,
                    ex | (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as isize,
                );
            }
        }
    }

    pub fn hide(win: &WebviewWindow) {
        if let Ok(hwnd) = win.hwnd() {
            // SAFETY: hwnd is a live window of this process.
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }

    /// Show above other windows *without* activating it (no focus steal).
    pub fn show_no_activate(win: &WebviewWindow) {
        if let Ok(hwnd) = win.hwnd() {
            // SAFETY: as above.
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
    }
}
