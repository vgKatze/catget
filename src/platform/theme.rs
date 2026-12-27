use crate::config::ThemeMode;
use windows::core::w;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedTheme {
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub struct ThemePalette {
    pub text_primary: D2D1_COLOR_F,
    pub text_secondary: D2D1_COLOR_F,
    pub text_muted: D2D1_COLOR_F,
    pub hover_bg: D2D1_COLOR_F,
    pub hover_border: D2D1_COLOR_F,
    pub icon_primary: D2D1_COLOR_F,
    pub icon_sun: D2D1_COLOR_F,
    pub icon_cloud: D2D1_COLOR_F,
    pub art_bg: D2D1_COLOR_F,
    pub art_accent: D2D1_COLOR_F,
    pub art_border: D2D1_COLOR_F,
    // Flyout surfaces
    pub flyout_bg_acrylic: D2D1_COLOR_F,
    pub flyout_bg_solid: D2D1_COLOR_F,
    pub flyout_border: D2D1_COLOR_F,
    pub card_bg: D2D1_COLOR_F,
    pub card_border: D2D1_COLOR_F,
    pub button_bg: D2D1_COLOR_F,
    pub button_hover_bg: D2D1_COLOR_F,
    pub accent_bg: D2D1_COLOR_F,
    pub accent_hover_bg: D2D1_COLOR_F,
    pub accent_fg: D2D1_COLOR_F,
    pub input_bg: D2D1_COLOR_F,
    pub input_border_active: D2D1_COLOR_F,
    pub lyric_active_bg: D2D1_COLOR_F,
    pub rain_accent: D2D1_COLOR_F,
    pub bar_track: D2D1_COLOR_F,
}

impl ThemePalette {
    pub fn for_theme(theme: ResolvedTheme) -> Self {
        match theme {
            ResolvedTheme::Dark => Self {
                text_primary: rgba(0.96, 0.96, 0.97, 0.98),
                text_secondary: rgba(0.92, 0.92, 0.96, 0.66),
                text_muted: rgba(0.92, 0.92, 0.96, 0.44),
                hover_bg: rgba(1.0, 1.0, 1.0, 0.11),
                hover_border: rgba(1.0, 1.0, 1.0, 0.22),
                icon_primary: rgba(0.96, 0.96, 0.97, 0.94),
                icon_sun: rgba(1.0, 0.80, 0.22, 1.0),
                icon_cloud: rgba(0.94, 0.96, 0.99, 0.96),
                art_bg: rgba(0.18, 0.82, 0.35, 0.22),
                art_accent: rgba(0.19, 0.82, 0.35, 0.96),
                art_border: rgba(1.0, 1.0, 1.0, 0.22),
                flyout_bg_acrylic: rgba(0.09, 0.09, 0.11, 0.78),
                flyout_bg_solid: rgba(0.10, 0.10, 0.12, 0.93),
                flyout_border: rgba(1.0, 1.0, 1.0, 0.20),
                card_bg: rgba(1.0, 1.0, 1.0, 0.08),
                card_border: rgba(1.0, 1.0, 1.0, 0.14),
                button_bg: rgba(1.0, 1.0, 1.0, 0.11),
                button_hover_bg: rgba(1.0, 1.0, 1.0, 0.19),
                accent_bg: rgba(0.04, 0.52, 1.0, 0.95),
                accent_hover_bg: rgba(0.16, 0.58, 1.0, 1.0),
                accent_fg: rgba(1.0, 1.0, 1.0, 0.98),
                input_bg: rgba(0.46, 0.46, 0.50, 0.28),
                input_border_active: rgba(0.04, 0.52, 1.0, 0.95),
                lyric_active_bg: rgba(1.0, 1.0, 1.0, 0.12),
                rain_accent: rgba(0.39, 0.82, 1.0, 0.96),
                bar_track: rgba(1.0, 1.0, 1.0, 0.20),
            },
            ResolvedTheme::Light => Self {
                text_primary: rgba(0.11, 0.11, 0.12, 0.95),
                text_secondary: rgba(0.24, 0.24, 0.26, 0.66),
                text_muted: rgba(0.24, 0.24, 0.26, 0.44),
                hover_bg: rgba(1.0, 1.0, 1.0, 0.56),
                hover_border: rgba(1.0, 1.0, 1.0, 0.78),
                icon_primary: rgba(0.11, 0.11, 0.12, 0.88),
                icon_sun: rgba(1.0, 0.58, 0.0, 1.0),
                icon_cloud: rgba(0.36, 0.44, 0.56, 0.94),
                art_bg: rgba(0.20, 0.78, 0.35, 0.18),
                art_accent: rgba(0.14, 0.66, 0.28, 0.96),
                art_border: rgba(255.0 / 255.0, 255.0 / 255.0, 255.0 / 255.0, 0.65),
                flyout_bg_acrylic: rgba(0.95, 0.95, 0.97, 0.78),
                flyout_bg_solid: rgba(0.95, 0.95, 0.97, 0.94),
                flyout_border: rgba(1.0, 1.0, 1.0, 0.72),
                card_bg: rgba(1.0, 1.0, 1.0, 0.62),
                card_border: rgba(0.0, 0.0, 0.0, 0.08),
                button_bg: rgba(0.46, 0.46, 0.50, 0.12),
                button_hover_bg: rgba(0.46, 0.46, 0.50, 0.20),
                accent_bg: rgba(0.0, 0.48, 1.0, 0.96),
                accent_hover_bg: rgba(0.0, 0.42, 0.90, 1.0),
                accent_fg: rgba(1.0, 1.0, 1.0, 0.98),
                input_bg: rgba(0.46, 0.46, 0.50, 0.12),
                input_border_active: rgba(0.0, 0.48, 1.0, 0.96),
                lyric_active_bg: rgba(0.0, 0.0, 0.0, 0.08),
                rain_accent: rgba(0.0, 0.48, 1.0, 0.95),
                bar_track: rgba(0.0, 0.0, 0.0, 0.14),
            },
        }
    }
}

const fn rgba(r: f32, g: f32, b: f32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r, g, b, a }
}

pub fn detect_taskbar_theme(mode: ThemeMode) -> ResolvedTheme {
    match mode {
        ThemeMode::Dark => return ResolvedTheme::Dark,
        ThemeMode::Light => return ResolvedTheme::Light,
        ThemeMode::Auto => {}
    }

    let mut value: u32 = 0;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut _),
            Some(&mut size),
        )
    };

    if status.is_ok() && value == 1 {
        ResolvedTheme::Light
    } else {
        ResolvedTheme::Dark
    }
}

/// Reads the user's active Windows accent color from the DWM registry key as normalized `(r, g, b)`.
pub fn detect_windows_accent_color() -> (f32, f32, f32) {
    let mut value: u32 = 0;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\DWM"),
            w!("AccentColor"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut _),
            Some(&mut size),
        )
    };
    if status.is_ok() && value != 0 {
        // AccentColor is stored as 0xAABBGGRR
        let r = (value & 0xFF) as f32 / 255.0;
        let g = ((value >> 8) & 0xFF) as f32 / 255.0;
        let b = ((value >> 16) & 0xFF) as f32 / 255.0;
        return (r, g, b);
    }

    let mut cval: u32 = 0;
    let mut csize: u32 = std::mem::size_of::<u32>() as u32;
    let cstatus = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\DWM"),
            w!("ColorizationColor"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut cval as *mut u32 as *mut _),
            Some(&mut csize),
        )
    };
    if cstatus.is_ok() && cval != 0 {
        // ColorizationColor is stored as 0xAARRGGBB
        let r = ((cval >> 16) & 0xFF) as f32 / 255.0;
        let g = ((cval >> 8) & 0xFF) as f32 / 255.0;
        let b = (cval & 0xFF) as f32 / 255.0;
        return (r, g, b);
    }

    (0.22, 0.56, 0.96)
}
