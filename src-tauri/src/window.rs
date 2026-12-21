//! Window management: the floating player is shown without taking focus, on
//! the monitor the mouse is on, sized for that monitor's DPI.

use tauri::{AppHandle, Manager, WebviewWindow};

pub const PLAYER: &str = "player";
pub const SETTINGS: &str = "settings";

/// Logical (96-DPI) size of the player window.
pub const PLAYER_W: f64 = 500.0;
pub const PLAYER_H: f64 = 116.0;
const MARGIN: f64 = 28.0;

pub fn player(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(PLAYER)
}

/// One-time native setup: make the player a non-activating tool window so
/// clicking it never steals focus from the app the user is reading in.
pub fn init_player(app: &AppHandle) {
    #[cfg(windows)]
    if let Some(w) = player(app) {
        if let Ok(hwnd) = w.hwnd() {
            win::make_non_activating(hwnd.0 as isize);
        }
    }
    #[cfg(not(windows))]
    let _ = app;
}

pub fn show_player(app: &AppHandle) {
    let Some(w) = player(app) else { return };
    #[cfg(windows)]
    {
        if let Ok(hwnd) = w.hwnd() {
            win::place_and_show(hwnd.0 as isize, PLAYER_W, PLAYER_H, MARGIN);
            return;
        }
    }
    let _ = w.show();
}

pub fn hide_player(app: &AppHandle) {
    if let Some(w) = player(app) {
        // Shown with a raw ShowWindow (to avoid activation), so hide the same
        // way: Tauri's own visibility flag never saw the window appear.
        #[cfg(windows)]
        if let Ok(hwnd) = w.hwnd() {
            win::hide(hwnd.0 as isize);
            return;
        }
        let _ = w.hide();
    }
}

pub fn player_visible(app: &AppHandle) -> bool {
    let Some(w) = player(app) else { return false };
    #[cfg(windows)]
    if let Ok(hwnd) = w.hwnd() {
        return win::is_visible(hwnd.0 as isize);
    }
    w.is_visible().unwrap_or(false)
}

/// The settings window draws its own toolbar. Windows still paints a thin
/// frame around it in the system accent colour, so use a neutral one instead.
pub fn style_settings_frame(app: &AppHandle) {
    #[cfg(windows)]
    if let Some(w) = app.get_webview_window(SETTINGS) {
        let dark = matches!(w.theme(), Ok(tauri::Theme::Dark));
        if let Ok(hwnd) = w.hwnd() {
            win::set_border_color(hwnd.0 as isize, if dark { 0x3d3d3c } else { 0xd8d3ca });
        }
    }
    #[cfg(not(windows))]
    let _ = app;
}

pub fn show_settings(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(SETTINGS) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

#[cfg(windows)]
mod win {
    use windows::Win32::Foundation::{HWND, POINT, RECT};
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, GetWindowLongPtrW, IsWindowVisible, SetWindowLongPtrW, SetWindowPos,
        ShowWindow, GWL_EXSTYLE, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SW_HIDE,
        SW_SHOWNOACTIVATE, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    };

    fn hwnd(raw: isize) -> HWND {
        HWND(raw as *mut core::ffi::c_void)
    }

    /// `rgb` is 0xRRGGBB. Unsupported before Windows 11, where it is ignored.
    pub fn set_border_color(raw: isize, rgb: u32) {
        let bgr = (rgb & 0xff) << 16 | (rgb & 0xff00) | (rgb >> 16) & 0xff;
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd(raw),
                DWMWA_BORDER_COLOR,
                &bgr as *const u32 as *const core::ffi::c_void,
                std::mem::size_of::<u32>() as u32,
            );
        }
    }

    pub fn hide(raw: isize) {
        unsafe {
            let _ = ShowWindow(hwnd(raw), SW_HIDE);
        }
    }

    pub fn is_visible(raw: isize) -> bool {
        unsafe { IsWindowVisible(hwnd(raw)).as_bool() }
    }

    pub fn make_non_activating(raw: isize) {
        unsafe {
            let h = hwnd(raw);
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
            let ex = (ex | (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0) as isize)
                & !(WS_EX_APPWINDOW.0 as isize);
            SetWindowLongPtrW(h, GWL_EXSTYLE, ex);
        }
    }

    /// Work area (physical px) and DPI scale of the monitor under the cursor.
    pub fn cursor_monitor() -> (RECT, f64) {
        unsafe {
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let _ = GetMonitorInfoW(mon, &mut info);
            let (mut dx, mut dy) = (96u32, 96u32);
            let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            (info.rcWork, dx as f64 / 96.0)
        }
    }

    /// Bottom-centre of the cursor's monitor work area, above the taskbar.
    pub fn place_and_show(raw: isize, w: f64, h: f64, margin: f64) {
        let (work, scale) = cursor_monitor();
        let pw = (w * scale).round() as i32;
        let ph = (h * scale).round() as i32;
        let x = work.left + ((work.right - work.left) - pw) / 2;
        let y = work.bottom - ph - (margin * scale).round() as i32;
        unsafe {
            let h = hwnd(raw);
            // Position twice: the first move may cross into a monitor with a
            // different DPI, after which the window gets rescaled by the system.
            for _ in 0..2 {
                let _ = SetWindowPos(
                    h,
                    Some(HWND_TOPMOST),
                    x,
                    y,
                    pw,
                    ph,
                    SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                );
            }
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                h,
                Some(HWND_TOPMOST),
                x,
                y,
                pw,
                ph,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
        }
    }
}
