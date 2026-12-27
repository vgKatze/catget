use std::sync::atomic::{AtomicIsize, Ordering};
use windows::core::w;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetClassNameW, GetWindowThreadProcessId, RegisterWindowMessageW,
    EVENT_OBJECT_CREATE, EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, EVENT_OBJECT_LOCATIONCHANGE,
    EVENT_OBJECT_REORDER, EVENT_OBJECT_SHOW, EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS,
};

pub const WM_APP_DEBOUNCE_REFRESH: u32 = 0x8000 + 20;
pub const WM_APP_FOREGROUND_CHANGED: u32 = 0x8000 + 25;
pub const WM_APP_ZORDER_CHECK: u32 = 0x8000 + 26;

static NOTIFY_HWND: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_PID: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_HWND: AtomicIsize = AtomicIsize::new(0);

pub struct WinEventGuard {
    fg_hook: HWINEVENTHOOK,
    obj_hook: HWINEVENTHOOK,
    pub taskbar_created_msg: u32,
}

impl WinEventGuard {
    pub fn install(notify_hwnd: HWND) -> Self {
        NOTIFY_HWND.store(notify_hwnd.0 as isize, Ordering::SeqCst);
        refresh_taskbar_pid();

        let fg_hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        };

        let obj_hook = unsafe {
            SetWinEventHook(
                EVENT_OBJECT_CREATE,
                EVENT_OBJECT_LOCATIONCHANGE,
                None,
                Some(win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        };

        let taskbar_created_msg = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };

        Self {
            fg_hook,
            obj_hook,
            taskbar_created_msg,
        }
    }
}

pub fn refresh_taskbar_pid() {
    if let Ok(tb) = unsafe { FindWindowW(w!("Shell_TrayWnd"), windows::core::PCWSTR::null()) } {
        if !tb.0.is_null() {
            TASKBAR_HWND.store(tb.0 as isize, Ordering::SeqCst);
            let mut pid: u32 = 0;
            unsafe { GetWindowThreadProcessId(tb, Some(&mut pid)) };
            if pid != 0 {
                TASKBAR_PID.store(pid as isize, Ordering::SeqCst);
            }
        }
    }
}

impl Drop for WinEventGuard {
    fn drop(&mut self) {
        unsafe {
            if !self.fg_hook.0.is_null() {
                let _ = UnhookWinEvent(self.fg_hook);
            }
            if !self.obj_hook.0.is_null() {
                let _ = UnhookWinEvent(self.obj_hook);
            }
        }
    }
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    _id_child: i32,
    _id_event_thread: u32,
    _dwms_event_time: u32,
) {
    let target_raw = NOTIFY_HWND.load(Ordering::Relaxed);
    if target_raw == 0 {
        return;
    }

    if event == EVENT_SYSTEM_FOREGROUND {
        let target = HWND(target_raw as *mut _);
        let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
            target,
            WM_APP_FOREGROUND_CHANGED,
            windows::Win32::Foundation::WPARAM(0),
            windows::Win32::Foundation::LPARAM(0),
        );
        return;
    }

    if matches!(
        event,
        EVENT_OBJECT_CREATE
            | EVENT_OBJECT_DESTROY
            | EVENT_OBJECT_SHOW
            | EVENT_OBJECT_HIDE
            | EVENT_OBJECT_REORDER
            | EVENT_OBJECT_LOCATIONCHANGE
    ) {
        if id_object != 0 || hwnd.0.is_null() {
            return;
        }
        let tb_pid = TASKBAR_PID.load(Ordering::Relaxed) as u32;
        if tb_pid == 0 {
            return;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != tb_pid {
            return;
        }
        let target = HWND(target_raw as *mut _);
        let tb_hwnd_raw = TASKBAR_HWND.load(Ordering::Relaxed);
        if event == EVENT_OBJECT_REORDER {
            // React to primary Shell_TrayWnd and secondary Shell_SecondaryTrayWnd reorders.
            let is_primary = tb_hwnd_raw != 0 && (hwnd.0 as isize) == tb_hwnd_raw;
            let is_tray = if is_primary {
                true
            } else {
                let mut cls_buf = [0u16; 64];
                let len = GetClassNameW(hwnd, &mut cls_buf);
                if len > 0 {
                    let cls = String::from_utf16_lossy(&cls_buf[..len as usize]);
                    cls == "Shell_TrayWnd" || cls == "Shell_SecondaryTrayWnd"
                } else {
                    false
                }
            };
            if is_tray {
                let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                    target,
                    WM_APP_ZORDER_CHECK,
                    windows::Win32::Foundation::WPARAM(0),
                    windows::Win32::Foundation::LPARAM(0),
                );
            }
        }
        if matches!(
            event,
            EVENT_OBJECT_CREATE | EVENT_OBJECT_DESTROY | EVENT_OBJECT_LOCATIONCHANGE
        ) {
            let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                target,
                WM_APP_DEBOUNCE_REFRESH,
                windows::Win32::Foundation::WPARAM(0),
                windows::Win32::Foundation::LPARAM(0),
            );
        }
    }
}
