use crate::config::Language;
use crate::i18n;
use anyhow::{anyhow, Result};
use std::mem::size_of;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos, GetSystemMetrics,
    LoadImageW, SetForegroundWindow, TrackPopupMenu, HICON, HMENU, IMAGE_ICON, LR_DEFAULTCOLOR,
    MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, SM_CXSMICON, SM_CYSMICON,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON,
};

pub const WM_APP_TRAY_CALLBACK: u32 = 0x8000 + 28;
const TRAY_ICON_ID: u32 = 1;

pub const CMD_TRAY_SETTINGS: usize = 2001;
pub const CMD_TRAY_MOVE_MODE: usize = 2002;
pub const CMD_TRAY_TOGGLE_MUSIC: usize = 2003;
pub const CMD_TRAY_TOGGLE_WEATHER: usize = 2004;
pub const CMD_TRAY_REFRESH_WEATHER: usize = 2005;
pub const CMD_TRAY_RESYNC_SPOTIFY: usize = 2006;
pub const CMD_TRAY_STARTUP: usize = 2007;
pub const CMD_TRAY_EXIT: usize = 2008;

pub struct TrayIcon {
    hwnd: HWND,
    icon: HICON,
    added: bool,
}

impl TrayIcon {
    pub fn new(callback_hwnd: HWND) -> Result<Self> {
        let icon = load_embedded_app_icon()?;
        let mut tray = Self {
            hwnd: callback_hwnd,
            icon,
            added: false,
        };
        tray.add_internal()?;
        Ok(tray)
    }

    fn build_nid(&self) -> NOTIFYICONDATAW {
        let mut tip = [0u16; 128];
        let label: Vec<u16> = "Catget".encode_utf16().collect();
        let copy_len = label.len().min(tip.len() - 1);
        tip[..copy_len].copy_from_slice(&label[..copy_len]);

        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: TRAY_ICON_ID,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_APP_TRAY_CALLBACK,
            hIcon: self.icon,
            szTip: tip,
            ..Default::default()
        }
    }

    fn add_internal(&mut self) -> Result<()> {
        let nid = self.build_nid();
        let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) }.as_bool();
        if !ok {
            return Err(anyhow!("Shell_NotifyIconW(NIM_ADD) failed"));
        }
        self.added = true;
        Ok(())
    }

    /// Re-registers the tray icon after Explorer restarts (`TaskbarCreated`).
    pub fn reinstall(&mut self) {
        self.added = false;
        let _ = self.add_internal();
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        if self.added {
            let nid = self.build_nid();
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            self.added = false;
        }
        if !self.icon.0.is_null() {
            unsafe {
                let _ = DestroyIcon(self.icon);
            }
        }
    }
}

/// Loads the embedded branded Catget icon (resource ID 1) at the system tray icon size.
fn load_embedded_app_icon() -> Result<HICON> {
    unsafe {
        let hinstance = GetModuleHandleW(None).map_err(|e| anyhow!("GetModuleHandleW failed: {e}"))?;
        let cx = GetSystemMetrics(SM_CXSMICON).max(16);
        let cy = GetSystemMetrics(SM_CYSMICON).max(16);
        let handle = LoadImageW(
            hinstance,
            PCWSTR(1 as *const u16),
            IMAGE_ICON,
            cx,
            cy,
            LR_DEFAULTCOLOR,
        )
        .map_err(|e| anyhow!("LoadImageW(tray icon) failed: {e}"))?;
        if handle.0.is_null() {
            return Err(anyhow!("Embedded app icon resource 1 not found"));
        }
        Ok(HICON(handle.0))
    }
}

pub fn show_tray_context_menu(
    hwnd: HWND,
    move_mode: bool,
    music_enabled: bool,
    weather_enabled: bool,
    startup_enabled: bool,
    lang: Language,
) -> usize {
    let Ok(menu): Result<HMENU, _> = (unsafe { CreatePopupMenu() }) else {
        return 0;
    };

    unsafe {
        let append = |id: usize, text: &str, checked: bool| {
            let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
            let flags = MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED };
            let _ = AppendMenuW(menu, flags, id, PCWSTR(wide.as_ptr()));
        };

        append(CMD_TRAY_SETTINGS, i18n::menu_open_settings(lang), false);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        append(CMD_TRAY_MOVE_MODE, i18n::menu_move_mode(lang), move_mode);
        append(CMD_TRAY_TOGGLE_MUSIC, i18n::menu_show_music(lang), music_enabled);
        append(
            CMD_TRAY_TOGGLE_WEATHER,
            i18n::menu_show_weather(lang),
            weather_enabled,
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        append(
            CMD_TRAY_REFRESH_WEATHER,
            i18n::menu_refresh_weather(lang),
            false,
        );
        append(
            CMD_TRAY_RESYNC_SPOTIFY,
            i18n::menu_resync_spotify(lang),
            false,
        );
        append(
            CMD_TRAY_STARTUP,
            i18n::menu_startup(lang),
            startup_enabled,
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        append(CMD_TRAY_EXIT, i18n::menu_exit(lang), false);

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD | TPM_RIGHTBUTTON,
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
