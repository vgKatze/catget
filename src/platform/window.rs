use crate::platform::taskbar::WidgetPlacement;
use anyhow::{anyhow, Result};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{ScreenToClient, HBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, FindWindowExW,
    GetCursorPos, GetForegroundWindow, GetParent, GetWindow, GetWindowLongPtrW, GetWindowRect,
    IsWindow, IsWindowVisible, LoadCursorW, RegisterClassW, SetForegroundWindow, SetParent,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, TrackPopupMenu, CS_HREDRAW, CS_VREDRAW,
    GWL_EXSTYLE, GWL_STYLE, GW_HWNDPREV, HMENU, HWND_TOP, IDC_ARROW, MF_CHECKED, MF_SEPARATOR,
    MF_STRING, MF_UNCHECKED, SW_HIDE, SW_SHOWNORMAL, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSENDCHANGING, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, WINDOWPOS, WNDCLASSW, WNDPROC, WS_CHILD, WS_CLIPSIBLINGS,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

pub const HOST_CLASS_NAME: PCWSTR = w!("TaskbarWidgets.HostWindow");
pub const WIDGET_CLASS_NAME: PCWSTR = w!("TaskbarWidgets.WidgetWindow");

pub const CMD_OPEN_CONFIG: usize = 1001;
pub const CMD_RELOAD_CONFIG: usize = 1002;
pub const CMD_REFRESH_LAYOUT: usize = 1003;
pub const CMD_QUIT: usize = 1004;
pub const CMD_TOGGLE_STARTUP: usize = 1005;
pub const CMD_OPEN_SETTINGS: usize = 1006;
pub const CMD_TOGGLE_MOVE_MODE: usize = 1007;

pub fn register_host_class(wnd_proc: WNDPROC) -> Result<()> {
    let hinstance = unsafe { GetModuleHandleW(None)? };
    let wc = WNDCLASSW {
        lpfnWndProc: wnd_proc,
        hInstance: hinstance.into(),
        hbrBackground: HBRUSH::default(),
        lpszClassName: HOST_CLASS_NAME,
        ..Default::default()
    };
    let atom = unsafe { RegisterClassW(&wc) };
    if atom == 0 {
        return Err(anyhow!("RegisterClassW failed for TaskbarWidgets.HostWindow"));
    }
    Ok(())
}

/// Creates a hidden top-level host window that owns the tray icon, WinEvent hooks,
/// `TaskbarCreated` message, timers, and mailboxes so Explorer restarts never terminate the app.
pub fn create_host_window() -> Result<HWND> {
    let hinstance = unsafe { GetModuleHandleW(None)? };
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            HOST_CLASS_NAME,
            w!("TaskbarWidgets Host"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            hinstance,
            None,
        )?
    };
    Ok(hwnd)
}

pub fn register_widget_class(wnd_proc: WNDPROC) -> Result<()> {
    let hinstance = unsafe { GetModuleHandleW(None)? };
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW)? };
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: wnd_proc,
        hInstance: hinstance.into(),
        hCursor: cursor,
        hbrBackground: HBRUSH::default(),
        lpszClassName: WIDGET_CLASS_NAME,
        ..Default::default()
    };
    let atom = unsafe { RegisterClassW(&wc) };
    if atom == 0 {
        return Err(anyhow!("RegisterClassW failed for TaskbarWidgets.WidgetWindow"));
    }
    Ok(())
}

/// Creates a taskbar widget window. When `parent_tb` is a valid `Shell_TrayWnd`, embeds it
/// directly as a native `WS_CHILD | WS_CLIPSIBLINGS` window inside the taskbar.
pub fn create_widget_window(title: PCWSTR, is_music: bool, parent_tb: Option<HWND>) -> Result<HWND> {
    let hinstance = unsafe { GetModuleHandleW(None)? };
    let (style, ex_style, parent) = match parent_tb.filter(|&tb| is_valid_window(tb)) {
        Some(tb) => (
            WS_CHILD | WS_CLIPSIBLINGS,
            WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
            tb,
        ),
        None => (
            WS_POPUP,
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
            HWND::default(),
        ),
    };

    let hwnd = match unsafe {
        CreateWindowExW(
            ex_style,
            WIDGET_CLASS_NAME,
            title,
            style,
            0,
            0,
            1,
            1,
            parent,
            None,
            hinstance,
            Some(if is_music { 1usize } else { 0usize } as *const _),
        )
    } {
        Ok(h) => h,
        Err(child_err) if !parent.0.is_null() => {
            crate::platform::diag::log_startup(&format!(
                "create_widget_window child inside Shell_TrayWnd failed ({child_err}); falling back to WS_POPUP"
            ));
            unsafe {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                    WIDGET_CLASS_NAME,
                    title,
                    WS_POPUP,
                    0,
                    0,
                    1,
                    1,
                    HWND::default(),
                    None,
                    hinstance,
                    Some(if is_music { 1usize } else { 0usize } as *const _),
                )?
            }
        }
        Err(e) => return Err(e.into()),
    };
    Ok(hwnd)
}

pub fn is_valid_window(hwnd: HWND) -> bool {
    !hwnd.0.is_null() && unsafe { IsWindow(hwnd).as_bool() }
}

pub fn get_window_parent(hwnd: HWND) -> HWND {
    unsafe { GetParent(hwnd).unwrap_or_default() }
}

/// Embeds `widget_hwnd` as a true child window of `tb_hwnd` (`Shell_TrayWnd`).
/// Returns `true` if the parent changed (caller should rebind its DirectComposition target).
pub fn embed_widget_in_taskbar(widget_hwnd: HWND, tb_hwnd: HWND) -> bool {
    if !is_valid_window(widget_hwnd) || !is_valid_window(tb_hwnd) {
        return false;
    }
    if get_window_parent(widget_hwnd) == tb_hwnd {
        return false;
    }
    unsafe {
        let style = GetWindowLongPtrW(widget_hwnd, GWL_STYLE);
        let new_style = (style & !(WS_POPUP.0 as isize)) | (WS_CHILD.0 | WS_CLIPSIBLINGS.0) as isize;
        SetWindowLongPtrW(widget_hwnd, GWL_STYLE, new_style);

        let ex_style = GetWindowLongPtrW(widget_hwnd, GWL_EXSTYLE);
        let new_ex = ex_style & !(WS_EX_TOPMOST.0 as isize);
        SetWindowLongPtrW(widget_hwnd, GWL_EXSTYLE, new_ex);

        let _ = SetParent(widget_hwnd, tb_hwnd);
        let _ = SetWindowPos(
            widget_hwnd,
            HWND_TOP,
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED | SWP_NOZORDER,
        );
    }
    true
}

/// Ensures an embedded child widget stays above the taskbar's XAML bridge (Windows 11)
/// and `ReBarWindow32` (Windows 10) inside `Shell_TrayWnd`.
pub fn ensure_child_above_xaml_bridge(widget_hwnd: HWND, tb_hwnd: HWND) -> bool {
    if !is_valid_window(widget_hwnd) || !is_valid_window(tb_hwnd) {
        return false;
    }
    if get_window_parent(widget_hwnd) != tb_hwnd {
        return false;
    }

    let xaml_bridge = unsafe {
        FindWindowExW(
            tb_hwnd,
            HWND::default(),
            w!("Windows.UI.Composition.DesktopWindowContentBridge"),
            PCWSTR::null(),
        )
        .ok()
    };
    let rebar = unsafe {
        FindWindowExW(
            tb_hwnd,
            HWND::default(),
            w!("ReBarWindow32"),
            PCWSTR::null(),
        )
        .ok()
    };

    let needs_raise = xaml_bridge
        .filter(|h| !h.0.is_null() && *h != widget_hwnd)
        .map(|h| is_window_above(h, widget_hwnd))
        .unwrap_or(false)
        || rebar
            .filter(|h| !h.0.is_null() && *h != widget_hwnd)
            .map(|h| is_window_above(h, widget_hwnd))
            .unwrap_or(false);

    if needs_raise {
        unsafe {
            let _ = SetWindowPos(
                widget_hwnd,
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOSENDCHANGING,
            );
        }
    }

    let still_below = xaml_bridge
        .filter(|h| !h.0.is_null() && *h != widget_hwnd)
        .map(|h| is_window_above(h, widget_hwnd))
        .unwrap_or(false);
    !still_below
}

/// Positions an embedded child widget in `Shell_TrayWnd`'s client coordinates and keeps it
/// stacked above the Windows 11 XAML composition bridge.
pub fn apply_embedded_widget_placement(
    hwnd: HWND,
    tb_hwnd: HWND,
    placement: WidgetPlacement,
) {
    if !is_valid_window(hwnd) || !is_valid_window(tb_hwnd) {
        return;
    }
    let currently_visible = unsafe { IsWindowVisible(hwnd) }.as_bool();

    if !placement.visible || placement.rect.width() <= 0 || placement.rect.height() <= 0 {
        if currently_visible {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
        return;
    }

    let mut cur = RECT::default();
    let unchanged = currently_visible
        && unsafe { GetWindowRect(hwnd, &mut cur) }.is_ok()
        && cur.left == placement.rect.left
        && cur.top == placement.rect.top
        && cur.right == placement.rect.right
        && cur.bottom == placement.rect.bottom;

    if unchanged {
        let _ = ensure_child_above_xaml_bridge(hwnd, tb_hwnd);
        return;
    }

    let mut pt = POINT {
        x: placement.rect.left,
        y: placement.rect.top,
    };
    unsafe {
        let _ = ScreenToClient(tb_hwnd, &mut pt);
        let _ = SetWindowPos(
            hwnd,
            HWND_TOP,
            pt.x,
            pt.y,
            placement.rect.width(),
            placement.rect.height(),
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }
}

/// Ensures `WM_WINDOWPOSCHANGING` on taskbar widget windows never activates or steals focus.
pub fn handle_widget_windowposchanging(lparam: LPARAM) {
    if lparam.0 == 0 {
        return;
    }
    unsafe {
        let wp = lparam.0 as *mut WINDOWPOS;
        (*wp).flags |= SWP_NOACTIVATE;
    }
}

pub fn is_own_foreground(own_hwnds: &[isize]) -> bool {
    let fg = unsafe { GetForegroundWindow() };
    !fg.0.is_null() && own_hwnds.contains(&(fg.0 as isize))
}

/// Walks upward from `target` to check whether `candidate_above` is currently stacked above it.
pub fn is_window_above(candidate_above: HWND, target: HWND) -> bool {
    let mut cur = target;
    for _ in 0..64 {
        let Ok(prev) = (unsafe { GetWindow(cur, GW_HWNDPREV) }) else {
            return false;
        };
        if prev.0.is_null() {
            return false;
        }
        if prev == candidate_above {
            return true;
        }
        cur = prev;
    }
    false
}

pub fn track_mouse_leave(hwnd: HWND) {
    let mut tme = TRACKMOUSEEVENT {
        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    unsafe {
        let _ = TrackMouseEvent(&mut tme);
    }
}

pub fn show_context_menu(
    hwnd: HWND,
    move_mode: bool,
    startup_enabled: bool,
    lang: crate::config::Language,
) -> usize {
    let Ok(menu): Result<HMENU, _> = (unsafe { CreatePopupMenu() }) else {
        return 0;
    };

    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    unsafe {
        let s_settings = wide(crate::i18n::menu_open_settings(lang));
        let s_move = wide(crate::i18n::menu_move_mode(lang));
        let s_open_cfg = wide(crate::i18n::menu_open_config(lang));
        let s_reload_cfg = wide(crate::i18n::menu_reload_config(lang));
        let s_refresh = wide(crate::i18n::menu_refresh_now(lang));
        let s_startup = wide(crate::i18n::menu_startup(lang));
        let s_quit = wide(crate::i18n::menu_quit(lang));

        let _ = AppendMenuW(menu, MF_STRING, CMD_OPEN_SETTINGS, PCWSTR(s_settings.as_ptr()));
        let move_flags = MF_STRING | if move_mode { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, move_flags, CMD_TOGGLE_MOVE_MODE, PCWSTR(s_move.as_ptr()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, CMD_OPEN_CONFIG, PCWSTR(s_open_cfg.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, CMD_RELOAD_CONFIG, PCWSTR(s_reload_cfg.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, CMD_REFRESH_LAYOUT, PCWSTR(s_refresh.as_ptr()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let startup_flags = MF_STRING
            | if startup_enabled {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            };
        let _ = AppendMenuW(menu, startup_flags, CMD_TOGGLE_STARTUP, PCWSTR(s_startup.as_ptr()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, CMD_QUIT, PCWSTR(s_quit.as_ptr()));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_LEFTALIGN | TPM_BOTTOMALIGN,
            pt.x,
            pt.y,
            0,
            hwnd,
            None,
        );
        let _ = DestroyMenu(menu);
        cmd.0 as usize
    }
}

pub fn open_path_with_shell(path: &std::path::Path) {
    let wide: Vec<u16> = path
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let _ = ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

#[allow(dead_code)]
pub fn default_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
