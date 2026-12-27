use crate::config::Language;
use crate::i18n;
use anyhow::{anyhow, Result};
use std::mem::size_of;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBITMAP, HDC,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos,
    SetForegroundWindow, TrackPopupMenu, HICON, HMENU, ICONINFO, MF_CHECKED, MF_SEPARATOR,
    MF_STRING, MF_UNCHECKED, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON,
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
        let icon = create_procedural_tray_icon()?;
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
        let label: Vec<u16> = "Taskbar Widgets".encode_utf16().collect();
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

/// Generates a crisp 32x32 ARGB in-memory icon: rounded Fluent slate-blue badge
/// with a warm amber weather sun dot and 3 cyan audio equalizer bars.
fn create_procedural_tray_icon() -> Result<HICON> {
    const SIZE: i32 = 32;
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIZE,
            biHeight: -SIZE, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bits_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
    let hbm_color: HBITMAP = unsafe {
        CreateDIBSection(HDC::default(), &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)?
    };
    if bits_ptr.is_null() {
        unsafe { let _ = DeleteObject(hbm_color); }
        return Err(anyhow!("CreateDIBSection returned null pixel buffer"));
    }

    let pixels =
        unsafe { std::slice::from_raw_parts_mut(bits_ptr as *mut u32, (SIZE * SIZE) as usize) };

    for y in 0..SIZE {
        for x in 0..SIZE {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            // Rounded square SDF centered at (16, 16), half-size 14, corner radius 6.5.
            let qx = (fx - 16.0).abs() - 7.5;
            let qy = (fy - 16.0).abs() - 7.5;
            let dist = (qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0)) - 6.5;

            if dist > 0.8 {
                pixels[(y * SIZE + x) as usize] = 0;
                continue;
            }
            let edge_a = (0.8 - dist).clamp(0.0, 1.0);

            // Subtle vertical Fluent blue-slate gradient background.
            let t = fy / SIZE as f32;
            let mut r = 0.12 + 0.04 * (1.0 - t);
            let mut g = 0.25 + 0.22 * (1.0 - t);
            let mut b = 0.50 + 0.30 * (1.0 - t);

            // Warm sun dot (top-left).
            let sun_d = (fx - 11.2).hypot(fy - 11.5);
            if sun_d < 5.0 {
                let s_a = (5.0 - sun_d).clamp(0.0, 1.0);
                r = r * (1.0 - s_a) + 1.0 * s_a;
                g = g * (1.0 - s_a) + 0.80 * s_a;
                b = b * (1.0 - s_a) + 0.24 * s_a;
            }

            // Three crisp pill-rounded white music bars (bottom-right) using capsule SDF.
            let capsule_d = |px: f32, py: f32, cx: f32, y0: f32, y1: f32, rad: f32| -> f32 {
                let cy = py.clamp(y0, y1);
                (px - cx).hypot(py - cy) - rad
            };
            let b1 = capsule_d(fx, fy, 17.2, 17.4, 22.8, 1.35);
            let b2 = capsule_d(fx, fy, 21.1, 13.6, 22.8, 1.35);
            let b3 = capsule_d(fx, fy, 25.0, 18.8, 22.8, 1.35);
            let bar_d = b1.min(b2).min(b3);
            if bar_d < 0.75 {
                let ba = (0.75 - bar_d).clamp(0.0, 1.0);
                r = r * (1.0 - ba) + 0.96 * ba;
                g = g * (1.0 - ba) + 0.98 * ba;
                b = b * (1.0 - ba) + 1.0 * ba;
            }

            // Subtle crisp border highlight.
            if dist > -0.9 {
                let border_a = (dist + 0.9).clamp(0.0, 1.0) * 0.32;
                r = r * (1.0 - border_a) + 1.0 * border_a;
                g = g * (1.0 - border_a) + 1.0 * border_a;
                b = b * (1.0 - border_a) + 1.0 * border_a;
            }

            let a8 = (edge_a * 255.0).round() as u32;
            let r8 = (r * edge_a * 255.0).round() as u32;
            let g8 = (g * edge_a * 255.0).round() as u32;
            let b8 = (b * edge_a * 255.0).round() as u32;
            pixels[(y * SIZE + x) as usize] = (a8 << 24) | (r8 << 16) | (g8 << 8) | b8;
        }
    }

    let mask_bytes = [0u8; (SIZE * SIZE / 8) as usize];
    let hbm_mask: HBITMAP = unsafe {
        CreateBitmap(SIZE, SIZE, 1, 1, Some(mask_bytes.as_ptr() as *const _))
    };

    let ii = ICONINFO {
        fIcon: true.into(),
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: hbm_mask,
        hbmColor: hbm_color,
    };
    let hicon = unsafe { CreateIconIndirect(&ii) };
    unsafe {
        let _ = DeleteObject(hbm_color);
        let _ = DeleteObject(hbm_mask);
    }
    hicon.map_err(|e| anyhow!("CreateIconIndirect failed: {e}"))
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

    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let check = |on: bool| MF_STRING | if on { MF_CHECKED } else { MF_UNCHECKED };
    unsafe {
        let s_settings = wide(i18n::menu_open_settings(lang));
        let s_move = wide(i18n::menu_move_mode(lang));
        let s_music = wide(i18n::menu_show_music(lang));
        let s_weather = wide(i18n::menu_show_weather(lang));
        let s_ref_w = wide(i18n::menu_refresh_weather(lang));
        let s_resync = wide(i18n::menu_resync_spotify(lang));
        let s_startup = wide(i18n::menu_startup(lang));
        let s_exit = wide(i18n::menu_exit(lang));

        let _ = AppendMenuW(menu, MF_STRING, CMD_TRAY_SETTINGS, PCWSTR(s_settings.as_ptr()));
        let _ = AppendMenuW(menu, check(move_mode), CMD_TRAY_MOVE_MODE, PCWSTR(s_move.as_ptr()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(
            menu,
            check(music_enabled),
            CMD_TRAY_TOGGLE_MUSIC,
            PCWSTR(s_music.as_ptr()),
        );
        let _ = AppendMenuW(
            menu,
            check(weather_enabled),
            CMD_TRAY_TOGGLE_WEATHER,
            PCWSTR(s_weather.as_ptr()),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_TRAY_REFRESH_WEATHER,
            PCWSTR(s_ref_w.as_ptr()),
        );
        let _ = AppendMenuW(
            menu,
            MF_STRING,
            CMD_TRAY_RESYNC_SPOTIFY,
            PCWSTR(s_resync.as_ptr()),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(
            menu,
            check(startup_enabled),
            CMD_TRAY_STARTUP,
            PCWSTR(s_startup.as_ptr()),
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, CMD_TRAY_EXIT, PCWSTR(s_exit.as_ptr()));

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
