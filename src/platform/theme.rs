use crate::config::ThemeMode;
use windows::core::w;
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

pub const FLUENT_CONTROL_RADIUS: f32 = 4.0;
pub const FLUENT_CARD_RADIUS: f32 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedTheme {
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub text_primary: D2D1_COLOR_F,
    pub text_secondary: D2D1_COLOR_F,
    pub text_muted: D2D1_COLOR_F,
    pub icon_sun: D2D1_COLOR_F,
    pub icon_cloud: D2D1_COLOR_F,
    pub art_bg: D2D1_COLOR_F,
    pub art_accent: D2D1_COLOR_F,
    pub art_border: D2D1_COLOR_F,
    // Flyout surfaces
    pub flyout_bg_acrylic: D2D1_COLOR_F,
    pub flyout_bg_solid: D2D1_COLOR_F,
    pub flyout_border: D2D1_COLOR_F,
    pub card_border: D2D1_COLOR_F,
    pub button_bg: D2D1_COLOR_F,
    pub button_hover_bg: D2D1_COLOR_F,
    pub accent_bg: D2D1_COLOR_F,
    pub accent_fg: D2D1_COLOR_F,
    pub rain_accent: D2D1_COLOR_F,
    pub bar_track: D2D1_COLOR_F,
}

#[inline]
fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn accent_fg_for(r: f32, g: f32, b: f32) -> D2D1_COLOR_F {
    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    if lum > 0.55 {
        rgba(0.0, 0.0, 0.0, 0.96)
    } else {
        rgba(1.0, 1.0, 1.0, 0.98)
    }
}

impl ThemePalette {
    pub fn for_theme(theme: ResolvedTheme) -> Self {
        Self::for_theme_with_accent(theme, detect_windows_accent_color())
    }

    pub fn for_theme_with_accent(theme: ResolvedTheme, accent_rgb: (f32, f32, f32)) -> Self {
        let (ar, ag, ab) = (
            accent_rgb.0.clamp(0.0, 1.0),
            accent_rgb.1.clamp(0.0, 1.0),
            accent_rgb.2.clamp(0.0, 1.0),
        );
        match theme {
            ResolvedTheme::Dark => {
                let acc_r = lerp_f32(ar, 1.0, 0.28);
                let acc_g = lerp_f32(ag, 1.0, 0.28);
                let acc_b = lerp_f32(ab, 1.0, 0.28);
                let accent_bg = rgba(acc_r, acc_g, acc_b, 0.96);
                Self {
                    text_primary: rgba(1.0, 1.0, 1.0, 1.0),
                    text_secondary: rgba(1.0, 1.0, 1.0, 0.786),
                    text_muted: rgba(1.0, 1.0, 1.0, 0.544),
                    icon_sun: rgba(1.0, 0.80, 0.22, 1.0),
                    icon_cloud: rgba(0.94, 0.96, 0.99, 0.96),
                    art_bg: rgba(acc_r, acc_g, acc_b, 0.18),
                    art_accent: accent_bg,
                    art_border: rgba(1.0, 1.0, 1.0, 0.09),
                    flyout_bg_acrylic: rgba(0.03, 0.035, 0.05, 0.38),
                    flyout_bg_solid: rgba(0.125, 0.125, 0.125, 0.97),
                    flyout_border: rgba(1.0, 1.0, 1.0, 0.09),
                    card_border: rgba(1.0, 1.0, 1.0, 0.09),
                    button_bg: rgba(1.0, 1.0, 1.0, 0.061),
                    button_hover_bg: rgba(1.0, 1.0, 1.0, 0.084),
                    accent_bg,
                    accent_fg: accent_fg_for(acc_r, acc_g, acc_b),
                    rain_accent: rgba(0.38, 0.80, 1.0, 0.96),
                    bar_track: rgba(1.0, 1.0, 1.0, 0.14),
                }
            }
            ResolvedTheme::Light => {
                let acc_r = lerp_f32(ar, 0.0, 0.08);
                let acc_g = lerp_f32(ag, 0.0, 0.08);
                let acc_b = lerp_f32(ab, 0.0, 0.08);
                let accent_bg = rgba(acc_r, acc_g, acc_b, 0.98);
                Self {
                    text_primary: rgba(0.0, 0.0, 0.0, 0.896),
                    text_secondary: rgba(0.0, 0.0, 0.0, 0.606),
                    text_muted: rgba(0.0, 0.0, 0.0, 0.446),
                    icon_sun: rgba(0.92, 0.52, 0.0, 1.0),
                    icon_cloud: rgba(0.32, 0.40, 0.52, 0.94),
                    art_bg: rgba(acc_r, acc_g, acc_b, 0.14),
                    art_accent: accent_bg,
                    art_border: rgba(0.0, 0.0, 0.0, 0.08),
                    flyout_bg_acrylic: rgba(0.94, 0.95, 0.97, 0.24),
                    flyout_bg_solid: rgba(0.953, 0.953, 0.953, 0.97),
                    flyout_border: rgba(0.0, 0.0, 0.0, 0.065),
                    card_border: rgba(0.0, 0.0, 0.0, 0.058),
                    button_bg: rgba(1.0, 1.0, 1.0, 0.70),
                    button_hover_bg: rgba(0.976, 0.976, 0.976, 0.55),
                    accent_bg,
                    accent_fg: accent_fg_for(acc_r, acc_g, acc_b),
                    rain_accent: rgba(0.0, 0.42, 0.86, 0.96),
                    bar_track: rgba(0.0, 0.0, 0.0, 0.12),
                }
            }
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
