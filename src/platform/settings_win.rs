use crate::platform::taskbar::Rect;
use crate::platform::theme::ResolvedTheme;
use anyhow::{anyhow, Result};
use std::mem::size_of;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_MAINWINDOW,
    DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, FillRect, HBRUSH, HDC,
};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, CreateWindowExW, DestroyWindow, GetClientRect, GetForegroundWindow,
    GetWindowThreadProcessId, IsIconic, LoadCursorW, LoadIconW, RegisterClassW,
    SetForegroundWindow, SetWindowPos, SetWindowTextW, ShowWindow, CS_HREDRAW, CS_VREDRAW,
    HWND_NOTOPMOST, HWND_TOPMOST, IDC_ARROW, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_RESTORE,
    SW_SHOW, WINDOW_EX_STYLE, WNDCLASSW, WNDPROC, WS_CAPTION, WS_CLIPCHILDREN, WS_MINIMIZEBOX,
    WS_OVERLAPPED, WS_SYSMENU, WS_THICKFRAME,
};

pub const SETTINGS_CLASS_NAME: PCWSTR = w!("Catget.SettingsWindow");
pub const SETTINGS_W_DIP: f32 = 880.0;
pub const SETTINGS_H_DIP: f32 = 660.0;
pub const SETTINGS_MIN_W_DIP: f32 = 740.0;
pub const SETTINGS_MIN_H_DIP: f32 = 540.0;

pub const SETTINGS_WINDOW_STYLE: windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE =
    windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
        WS_OVERLAPPED.0
            | WS_CAPTION.0
            | WS_SYSMENU.0
            | WS_MINIMIZEBOX.0
            | WS_THICKFRAME.0
            | WS_CLIPCHILDREN.0,
    );

pub fn set_settings_window_title(hwnd: HWND, title: &str) {
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let _ = SetWindowTextW(hwnd, PCWSTR(wide.as_ptr()));
    }
}

pub fn register_settings_class(wnd_proc: WNDPROC) -> Result<()> {
    let hinstance = unsafe { GetModuleHandleW(None)? };
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW)? };
    let icon = unsafe { LoadIconW(hinstance, PCWSTR(1 as *const u16)).unwrap_or_default() };
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: wnd_proc,
        hInstance: hinstance.into(),
        hIcon: icon,
        hCursor: cursor,
        hbrBackground: HBRUSH::default(),
        lpszClassName: SETTINGS_CLASS_NAME,
        ..Default::default()
    };
    let atom = unsafe { RegisterClassW(&wc) };
    if atom == 0 {
        return Err(anyhow!(
            "RegisterClassW failed for Catget.SettingsWindow"
        ));
    }
    Ok(())
}

/// Creates a standard WebView2-compatible resizable window centered on `monitor_rect`
/// (strictly WITHOUT `WS_EX_NOREDIRECTIONBITMAP`, which breaks WebView2 rendering).
pub fn create_settings_window(monitor_rect: Rect, dpi: u32, title: &str) -> Result<HWND> {
    let hinstance = unsafe { GetModuleHandleW(None)? };
    let (outer_rect, _, _) = prepare_settings_rect(monitor_rect, dpi);
    let wide_title: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();

    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            SETTINGS_CLASS_NAME,
            PCWSTR(wide_title.as_ptr()),
            SETTINGS_WINDOW_STYLE,
            outer_rect.left,
            outer_rect.top,
            outer_rect.width().max(320),
            outer_rect.height().max(240),
            None,
            None,
            hinstance,
            None,
        )?
    };
    Ok(hwnd)
}

pub fn destroy_settings_window(hwnd: HWND) {
    if !hwnd.0.is_null() {
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}

pub fn get_client_size(hwnd: HWND) -> (u32, u32) {
    let mut rc = RECT::default();
    if unsafe { GetClientRect(hwnd, &mut rc) }.is_ok() {
        (
            (rc.right - rc.left).max(1) as u32,
            (rc.bottom - rc.top).max(1) as u32,
        )
    } else {
        (SETTINGS_W_DIP as u32, SETTINGS_H_DIP as u32)
    }
}

/// Applies Win11 rounded corners, dark/light titlebar, and Desktop Acrylic/Mica backdrop.
/// Returns `true` when live translucent backdrop is supported (Win11 22H2+).
pub fn apply_settings_titlebar_theme(hwnd: HWND, theme: ResolvedTheme) -> bool {
    unsafe {
        let dark: i32 = match theme {
            ResolvedTheme::Dark => 1,
            ResolvedTheme::Light => 0,
        };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const _,
            size_of::<i32>() as u32,
        );

        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            size_of::<i32>() as u32,
        );

        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);

        // Prefer Desktop Acrylic (matches widget flyouts' live frosted blur), fall back to Mica.
        let acrylic = DWMSBT_TRANSIENTWINDOW;
        if DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &acrylic as *const _ as *const _,
            size_of::<i32>() as u32,
        )
        .is_ok()
        {
            return true;
        }
        let mica = DWMSBT_MAINWINDOW;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &mica as *const _ as *const _,
            size_of::<i32>() as u32,
        )
        .is_ok()
    }
}

/// Paints a matching frame during `WM_ERASEBKGND` so WebView2 never flashes white.
/// When live Acrylic/Mica is active, pure black clears to alpha 0 glass sheet.
pub fn paint_settings_bg(hwnd: HWND, hdc: HDC, theme: ResolvedTheme, backdrop_supported: bool) {
    let mut rc = RECT::default();
    if unsafe { GetClientRect(hwnd, &mut rc) }.is_err() {
        return;
    }
    let colorref: u32 = if backdrop_supported {
        0x0000_0000
    } else {
        // BGR COLORREF fallback: Dark #0E1118, Light #ECF0F8
        match theme {
            ResolvedTheme::Dark => 0x0018_110E,
            ResolvedTheme::Light => 0x00F8_F0EC,
        }
    };
    unsafe {
        let brush = CreateSolidBrush(windows::Win32::Foundation::COLORREF(colorref));
        if !brush.0.is_null() {
            let _ = FillRect(hdc, &rc, brush);
            let _ = DeleteObject(brush);
        }
    }
}

pub fn prepare_settings_rect(monitor_rect: Rect, dpi: u32) -> (Rect, u32, u32) {
    let scale = dpi.max(96) as f32 / 96.0;
    let client_w = (SETTINGS_W_DIP * scale).round() as i32;
    let client_h = (SETTINGS_H_DIP * scale).round() as i32;

    let mut rc = RECT {
        left: 0,
        top: 0,
        right: client_w,
        bottom: client_h,
    };
    unsafe {
        let _ = AdjustWindowRectExForDpi(&mut rc, SETTINGS_WINDOW_STYLE, false, WINDOW_EX_STYLE(0), dpi.max(96));
    }
    let outer_w = rc.right - rc.left;
    let outer_h = rc.bottom - rc.top;
    let x = monitor_rect.left + ((monitor_rect.width() - outer_w) / 2).max(0);
    let y = monitor_rect.top + ((monitor_rect.height() - outer_h) / 2).max(0);

    (
        Rect {
            left: x,
            top: y,
            right: x + outer_w,
            bottom: y + outer_h,
        },
        client_w.max(1) as u32,
        client_h.max(1) as u32,
    )
}

/// Reliably restores, raises, and focuses the Settings window even under Windows
/// foreground lock policies (uses TOPMOST pulse + `AttachThreadInput` fallback).
/// Returns `true` when the Settings window is actually the foreground window.
pub fn focus_settings_window(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }

        // Brief TOPMOST pulse breaks through stale z-order without keeping the window pinned.
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        let _ = SetWindowPos(
            hwnd,
            HWND_NOTOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );

        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);

        if GetForegroundWindow() != hwnd {
            let fg = GetForegroundWindow();
            let fg_tid = if !fg.0.is_null() {
                GetWindowThreadProcessId(fg, None)
            } else {
                0
            };
            let my_tid = GetCurrentThreadId();
            let attached = if fg_tid != 0 && fg_tid != my_tid {
                AttachThreadInput(my_tid, fg_tid, true).as_bool()
            } else {
                false
            };
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(hwnd);
            if attached {
                let _ = AttachThreadInput(my_tid, fg_tid, false);
            }
        }

        GetForegroundWindow() == hwnd
    }
}
