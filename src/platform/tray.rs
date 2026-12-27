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

/// Generates a crisp 32x32 ARGB in-memory Catget icon: minimalist organic obsidian-plum
/// black cat silhouette on a rose-blush Liquid Glass squircle (2x2 supersampled).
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

    let smin = |a: f32, b: f32, k: f32| -> f32 {
        let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
        b * (1.0 - h) + a * h - k * h * (1.0 - h)
    };
    let sd_ellipse = |px: f32, py: f32, cx: f32, cy: f32, rx: f32, ry: f32| -> f32 {
        let nx = (px - cx) / rx;
        let ny = (py - cy) / ry;
        (nx.hypot(ny) - 1.0) * rx.min(ry)
    };
    let sd_rot_capsule = |px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32, ra: f32, rb: f32| -> f32 {
        let pax = px - ax;
        let pay = py - ay;
        let bax = bx - ax;
        let bay = by - ay;
        let h = ((pax * bax + pay * bay) / (bax * bax + bay * bay)).clamp(0.0, 1.0);
        let r = ra + (rb - ra) * h;
        (pax - bax * h).hypot(pay - bay * h) - r
    };

    for y in 0..SIZE {
        for x in 0..SIZE {
            let mut ar = 0.0f32;
            let mut ag = 0.0f32;
            let mut ab = 0.0f32;
            let mut aa_sum = 0.0f32;
            for sy in 0..2 {
                for sx in 0..2 {
                    let fx = x as f32 + (sx as f32 + 0.5) * 0.5;
                    let fy = y as f32 + (sy as f32 + 0.5) * 0.5;
                    let qx = (fx - 16.0).abs() - 7.2;
                    let qy = (fy - 16.0).abs() - 7.2;
                    let bg_d = (qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0)) - 7.0;
                    if bg_d > 0.65 {
                        continue;
                    }
                    let edge_a = ((0.65 - bg_d) / 0.95).clamp(0.0, 1.0);

                    let gt = ((fx * 0.42 + fy * 0.78) / 36.0).clamp(0.0, 1.0);
                    let (mut r, mut g, mut b) = if gt < 0.5 {
                        let u = gt * 2.0;
                        (
                            0.980 + (0.949 - 0.980) * u,
                            0.831 + (0.655 - 0.831) * u,
                            0.875 + (0.753 - 0.875) * u,
                        )
                    } else {
                        let u = (gt - 0.5) * 2.0;
                        (
                            0.949 + (0.847 - 0.949) * u,
                            0.655 + (0.478 - 0.655) * u,
                            0.753 + (0.620 - 0.753) * u,
                        )
                    };

                    let bloom_d = ((fx - 15.2) / 13.5).hypot((fy - 11.8) / 12.0);
                    let bloom_a = ((1.0 - bloom_d).clamp(0.0, 1.0)).powi(2) * 0.34;
                    r = r * (1.0 - bloom_a) + 1.0 * bloom_a;
                    g = g * (1.0 - bloom_a) + 0.941 * bloom_a;
                    b = b * (1.0 - bloom_a) + 0.961 * bloom_a;

                    let mx = (fx - 16.0).abs();
                    let head_d = sd_ellipse(mx, fy, 0.0, 17.5, 8.6, 7.1);
                    let cheek_d = sd_ellipse(mx, fy, 3.6, 18.8, 5.6, 4.9);
                    let ear_d = sd_rot_capsule(mx, fy, 5.3, 13.8, 8.0, 6.8, 3.3, 1.15);
                    let neck_d = sd_ellipse(mx, fy, 0.0, 27.6, 10.6, 6.6);
                    let mut cat_d = smin(head_d, cheek_d, 2.2);
                    cat_d = smin(cat_d, ear_d, 2.1);
                    cat_d = smin(cat_d, neck_d, 2.6);

                    if cat_d < 0.65 {
                        let ca = ((0.65 - cat_d) / 0.95).clamp(0.0, 1.0);
                        let rim = (1.0 - (fy / 26.0).clamp(0.0, 1.0)) * 0.04;
                        r = r * (1.0 - ca) + (0.078 + rim * 1.2) * ca;
                        g = g * (1.0 - ca) + (0.071 + rim * 0.6) * ca;
                        b = b * (1.0 - ca) + (0.106 + rim * 0.9) * ca;
                    }

                    // Warm pearl almond eyes
                    let ex = mx - 3.3;
                    let ey = fy - 17.6;
                    let rx = ex * 0.978 - ey * 0.208;
                    let ry = ex * 0.208 + ey * 0.978;
                    let eye_d = sd_ellipse(rx, ry, 0.0, 0.0, 1.55, 1.02);
                    if eye_d < 0.6 {
                        let ea = ((0.6 - eye_d) / 0.85).clamp(0.0, 1.0);
                        r = r * (1.0 - ea) + 1.0 * ea;
                        g = g * (1.0 - ea) + 0.957 * ea;
                        b = b * (1.0 - ea) + 0.969 * ea;
                    }

                    // Specular rim
                    if bg_d > -1.05 {
                        let top_bias = (1.0 - (fy / 32.0).clamp(0.0, 1.0)) * 0.45 + 0.55;
                        let ba = ((bg_d + 1.05) / 1.05).clamp(0.0, 1.0) * 0.42 * top_bias;
                        r = r * (1.0 - ba) + 1.0 * ba;
                        g = g * (1.0 - ba) + 0.961 * ba;
                        b = b * (1.0 - ba) + 0.973 * ba;
                    }

                    ar += r * edge_a;
                    ag += g * edge_a;
                    ab += b * edge_a;
                    aa_sum += edge_a;
                }
            }
            let a = (aa_sum * 0.25).clamp(0.0, 1.0);
            let a8 = (a * 255.0).round() as u32;
            let r8 = ((ar * 0.25).clamp(0.0, 1.0) * 255.0).round() as u32;
            let g8 = ((ag * 0.25).clamp(0.0, 1.0) * 255.0).round() as u32;
            let b8 = ((ab * 0.25).clamp(0.0, 1.0) * 255.0).round() as u32;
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
