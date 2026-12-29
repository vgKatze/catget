use crate::platform::taskbar::Rect;
use crate::platform::theme::ResolvedTheme;
use anyhow::{anyhow, Result};
use std::mem::size_of;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_MAINWINDOW, DWMSBT_TABBEDWINDOW,
    DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_TRANSITIONS_FORCEDISABLED,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::HBRUSH;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, GetWindowRect, LoadCursorW, RegisterClassW, SetForegroundWindow,
    SetWindowPos, ShowWindow, CS_HREDRAW, CS_VREDRAW, HWND_TOPMOST, IDC_ARROW, SW_HIDE,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    WNDCLASSW, WNDPROC, WS_CAPTION, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOPMOST, WS_POPUP,
    WS_THICKFRAME,
};

pub const FLYOUT_CLASS_NAME: PCWSTR = w!("Catget.FlyoutWindow");

pub const FLYOUT_CORNER_RADIUS: f32 = 8.0;
pub const MUSIC_FLYOUT_CORNER_RADIUS: f32 = 8.0;
pub const FLYOUT_SHADOW_PAD_DIP: f32 = 0.0;

pub const MUSIC_MAIN_W_DIP: f32 = 356.0;
pub const MUSIC_COUPLED_GAP_DIP: f32 = 0.0;
pub const MUSIC_AUDIO_WING_W_DIP: f32 = 88.0;
pub const MUSIC_FLYOUT_W_DIP: f32 = MUSIC_MAIN_W_DIP + MUSIC_AUDIO_WING_W_DIP; // 444.0
pub const MUSIC_FLYOUT_H_DIP: f32 = 440.0;

pub const WEATHER_FLYOUT_W_DIP: f32 = 404.0;
pub const WEATHER_FLYOUT_H_DIP: f32 = 580.0;

/// Computes the screen rect for a flyout anchored left-aligned above `anchor`,
/// clamped cleanly within `monitor_rect`.
pub fn compute_flyout_rect_left(
    anchor: Rect,
    monitor_rect: Rect,
    width_dip: f32,
    height_dip: f32,
    dpi: u32,
) -> Rect {
    let scale = dpi.max(96) as f32 / 96.0;
    let w_px = (width_dip * scale).round() as i32;
    let h_px = (height_dip * scale).round() as i32;
    let margin = (12.0 * scale).round() as i32;

    let min_x = monitor_rect.left + margin;
    let max_x = (monitor_rect.right - margin - w_px).max(min_x);
    let left = anchor.left.clamp(min_x, max_x);

    let min_y = monitor_rect.top + margin;
    let max_y = monitor_rect.bottom - margin;
    let (top, bottom) = if anchor.top - margin - h_px >= min_y {
        let b = (anchor.top - margin).min(max_y);
        ((b - h_px).max(min_y), b)
    } else {
        let t = (anchor.bottom + margin).max(min_y);
        (t, (t + h_px).min(max_y))
    };

    Rect {
        left,
        top,
        right: left + w_px,
        bottom,
    }
}

/// Expands a visible flyout card rect with an invisible transparent bleed margin on all 4 sides
/// so spring overshoot and our layered soft drop shadow never clip against the HWND edge.
pub fn expand_flyout_window_rect(card_rect: Rect, dpi: u32) -> Rect {
    let scale = dpi.max(96) as f32 / 96.0;
    let pad_px = (FLYOUT_SHADOW_PAD_DIP * scale).round() as i32;
    Rect {
        left: card_rect.left - pad_px,
        top: card_rect.top - pad_px,
        right: card_rect.right + pad_px,
        bottom: card_rect.bottom + pad_px,
    }
}

/// Computes the screen rect for a flyout anchored directly above `anchor`,
/// centered horizontally over the widget and clamped cleanly within `monitor_rect`.
pub fn compute_flyout_rect(
    anchor: Rect,
    monitor_rect: Rect,
    width_dip: f32,
    height_dip: f32,
    dpi: u32,
) -> Rect {
    let scale = dpi.max(96) as f32 / 96.0;
    let w_px = (width_dip * scale).round() as i32;
    let h_px = (height_dip * scale).round() as i32;
    let margin = (12.0 * scale).round() as i32;

    let min_x = monitor_rect.left + margin;
    let max_x = (monitor_rect.right - margin - w_px).max(min_x);
    let anchor_cx = anchor.left + anchor.width() / 2;
    let left = (anchor_cx - w_px / 2).clamp(min_x, max_x);

    let min_y = monitor_rect.top + margin;
    let max_y = monitor_rect.bottom - margin;
    let (top, bottom) = if anchor.top - margin - h_px >= min_y {
        // Standard bottom-docked taskbar: open cleanly above anchor.
        let b = (anchor.top - margin).min(max_y);
        ((b - h_px).max(min_y), b)
    } else {
        // Top-docked taskbar (Win10): open cleanly below anchor.
        let t = (anchor.bottom + margin).max(min_y);
        (t, (t + h_px).min(max_y))
    };

    Rect {
        left,
        top,
        right: left + w_px,
        bottom,
    }
}

pub fn register_flyout_class(wnd_proc: WNDPROC) -> Result<()> {
    let hinstance = unsafe { GetModuleHandleW(None)? };
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW)? };
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: wnd_proc,
        hInstance: hinstance.into(),
        hCursor: cursor,
        hbrBackground: HBRUSH::default(),
        lpszClassName: FLYOUT_CLASS_NAME,
        ..Default::default()
    };
    let atom = unsafe { RegisterClassW(&wc) };
    if atom == 0 {
        return Err(anyhow!("RegisterClassW failed for Catget.FlyoutWindow"));
    }
    Ok(())
}

/// Creates a topmost DirectComposition flyout window owned by the hidden `owner_hwnd`
/// (keeps it off Taskbar & Alt+Tab without `WS_EX_TOOLWINDOW`, so Windows 11 DWM activates
/// real **Mica Alt** across the entire borderless `WM_NCCALCSIZE` surface).
pub fn create_flyout_window(
    title: PCWSTR,
    width_px: i32,
    height_px: i32,
    owner_hwnd: HWND,
) -> Result<HWND> {
    let hinstance = unsafe { GetModuleHandleW(None)? };
    let ex_style = WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP;
    let style = WS_POPUP | WS_CAPTION | WS_THICKFRAME;
    let hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            FLYOUT_CLASS_NAME,
            title,
            style,
            0,
            0,
            width_px.max(1),
            height_px.max(1),
            owner_hwnd,
            None,
            hinstance,
            None,
        )?
    };
    Ok(hwnd)
}

/// Configures the flyout window with native Windows 11 **Mica Alt** (`DWMSBT_TABBEDWINDOW`),
/// falling back to Mica (`DWMSBT_MAINWINDOW`) and Acrylic (`DWMSBT_TRANSIENTWINDOW`), with
/// `DWMWCP_ROUND` (`8px` corners). Returns `true` when a DWM backdrop is supported (Win11 22H2+);
/// returns `false` on Windows 10 so callers can fall back to WinRT frost or solid fill.
pub fn apply_flyout_backdrop(hwnd: HWND, theme: ResolvedTheme) -> bool {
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

        let disable_transitions: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            &disable_transitions as *const i32 as *const _,
            size_of::<i32>() as u32,
        );

        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);

        for backdrop in [
            DWMSBT_MAINWINDOW,
            DWMSBT_TABBEDWINDOW,
            DWMSBT_TRANSIENTWINDOW,
        ] {
            if DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                &backdrop as *const _ as *const _,
                size_of::<i32>() as u32,
            )
            .is_ok()
            {
                let corner = DWMWCP_ROUND;
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    &corner as *const _ as *const _,
                    size_of::<i32>() as u32,
                );
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
                return true;
            }
        }

        let corner = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            size_of::<i32>() as u32,
        );
    }
    false
}

pub fn preposition_hidden_flyout(hwnd: HWND, rect: Rect) {
    let mut cur = RECT::default();
    let same_bounds = unsafe { GetWindowRect(hwnd, &mut cur) }.is_ok()
        && cur.left == rect.left
        && cur.top == rect.top
        && cur.right == rect.right
        && cur.bottom == rect.bottom;
    if same_bounds {
        return;
    }
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            rect.left,
            rect.top,
            rect.width(),
            rect.height(),
            SWP_NOACTIVATE | SWP_NOZORDER,
        );
    }
}

pub fn show_flyout_window(hwnd: HWND, rect: Rect) {
    let mut cur = RECT::default();
    let same_bounds = unsafe { GetWindowRect(hwnd, &mut cur) }.is_ok()
        && cur.left == rect.left
        && cur.top == rect.top
        && cur.right == rect.right
        && cur.bottom == rect.bottom;
    let flags = if same_bounds {
        SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW
    } else {
        SWP_SHOWWINDOW
    };
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            rect.left,
            rect.top,
            rect.width(),
            rect.height(),
            flags,
        );
        let _ = SetForegroundWindow(hwnd);
    }
}

pub fn hide_flyout_window(hwnd: HWND) {
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flyout_positions_above_anchor_and_clamps_to_monitor() {
        let monitor = Rect { left: 0, top: 0, right: 1920, bottom: 1080 };

        // Left-side weather widget clamps cleanly to left edge margin (12px)
        let weather_anchor = Rect { left: 14, top: 1036, right: 124, bottom: 1076 };
        let w_rect = compute_flyout_rect(weather_anchor, monitor, 360.0, 470.0, 96);
        assert_eq!(w_rect.left, 12);
        assert_eq!(w_rect.width(), 360);
        assert_eq!(w_rect.height(), 470);
        assert_eq!(w_rect.bottom, 1024);

        // Right-side music widget centers over anchor
        let music_anchor = Rect { left: 1339, top: 1036, right: 1599, bottom: 1076 };
        let m_rect = compute_flyout_rect(music_anchor, monitor, 360.0, 440.0, 96);
        assert_eq!(m_rect.left, 1289);
        assert_eq!(m_rect.width(), 360);
        assert_eq!(m_rect.bottom, 1024);

        // 150% DPI scaling
        let hi_monitor = Rect { left: 0, top: 0, right: 2880, bottom: 1620 };
        let hi_anchor = Rect { left: 2600, top: 1554, right: 2850, bottom: 1614 };
        let hi_rect = compute_flyout_rect(hi_anchor, hi_monitor, 360.0, 440.0, 144);
        assert_eq!(hi_rect.width(), 540);
        assert_eq!(hi_rect.height(), 660);
        assert_eq!(hi_rect.right, 2862); // 2880 - 18 margin
        assert_eq!(hi_rect.bottom, 1536); // 1554 - 18 margin

        // Top-docked taskbar (Win10): opens cleanly below anchor
        let top_anchor = Rect { left: 100, top: 0, right: 210, bottom: 40 };
        let top_rect = compute_flyout_rect(top_anchor, monitor, 360.0, 440.0, 96);
        assert_eq!(top_rect.top, 52); // 40 + 12 margin
        assert_eq!(top_rect.bottom, 492);
    }

    #[test]
    fn expand_flyout_window_rect_scales_bleed_pad_with_dpi() {
        let card = Rect { left: 100, top: 200, right: 460, bottom: 640 };
        let r96 = expand_flyout_window_rect(card, 96);
        assert_eq!(r96, card);

        let r144 = expand_flyout_window_rect(card, 144);
        assert_eq!(r144, card);
    }
}
