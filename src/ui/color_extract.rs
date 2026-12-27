use crate::platform::theme::ResolvedTheme;
use crate::weather::types::WeatherCondition;
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

const FADE_DURATION_MS: u64 = 400;
const WEATHER_FADE_DURATION_MS: u64 = 460;

/// Converts a normalized Direct2D color into a CSS `rgba(r, g, b, a)` string.
pub fn color_to_css_rgba(c: D2D1_COLOR_F) -> String {
    let r = (c.r.clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (c.g.clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (c.b.clamp(0.0, 1.0) * 255.0).round() as u8;
    let a = c.a.clamp(0.0, 1.0);
    format!("rgba({r}, {g}, {b}, {a:.3})")
}

/// Condition-adaptive Liquid Glass palette for the Weather taskbar capsule.
/// Mirrors `DynamicMusicPalette` while preserving crisp WCAG text contrast.
#[derive(Debug, Clone, Copy)]
pub struct DynamicWeatherPalette {
    pub bg_tint: D2D1_COLOR_F,
    pub hover_tint: D2D1_COLOR_F,
    pub border_tint: D2D1_COLOR_F,
    pub accent: D2D1_COLOR_F,
    pub icon_glow: D2D1_COLOR_F,
}

impl DynamicWeatherPalette {
    pub fn for_condition(condition: WeatherCondition, theme: ResolvedTheme) -> Self {
        match (theme, condition) {
            // ── Dark theme: rich translucent atmospheric glass behind crisp white text ──
            (ResolvedTheme::Dark, WeatherCondition::ClearDay) => Self {
                bg_tint: rgba(0.14, 0.42, 0.72, 0.34),
                hover_tint: rgba(0.20, 0.50, 0.80, 0.46),
                border_tint: rgba(0.56, 0.82, 1.00, 0.36),
                accent: rgba(1.00, 0.78, 0.28, 0.96),
                icon_glow: rgba(1.00, 0.80, 0.30, 0.34),
            },
            (ResolvedTheme::Dark, WeatherCondition::ClearNight) => Self {
                bg_tint: rgba(0.10, 0.14, 0.34, 0.40),
                hover_tint: rgba(0.16, 0.22, 0.46, 0.52),
                border_tint: rgba(0.56, 0.68, 1.00, 0.34),
                accent: rgba(0.68, 0.78, 1.00, 0.96),
                icon_glow: rgba(0.72, 0.82, 1.00, 0.30),
            },
            (ResolvedTheme::Dark, WeatherCondition::PartlyCloudyDay) => Self {
                bg_tint: rgba(0.20, 0.36, 0.56, 0.34),
                hover_tint: rgba(0.26, 0.44, 0.66, 0.46),
                border_tint: rgba(0.68, 0.84, 1.00, 0.32),
                accent: rgba(1.00, 0.82, 0.40, 0.94),
                icon_glow: rgba(1.00, 0.84, 0.44, 0.28),
            },
            (ResolvedTheme::Dark, WeatherCondition::PartlyCloudyNight) => Self {
                bg_tint: rgba(0.14, 0.18, 0.34, 0.38),
                hover_tint: rgba(0.20, 0.26, 0.46, 0.50),
                border_tint: rgba(0.62, 0.72, 0.92, 0.30),
                accent: rgba(0.74, 0.82, 0.98, 0.94),
                icon_glow: rgba(0.74, 0.82, 0.98, 0.24),
            },
            (ResolvedTheme::Dark, WeatherCondition::Cloudy) => Self {
                bg_tint: rgba(0.24, 0.29, 0.36, 0.36),
                hover_tint: rgba(0.32, 0.38, 0.46, 0.48),
                border_tint: rgba(0.76, 0.82, 0.90, 0.28),
                accent: rgba(0.78, 0.84, 0.92, 0.92),
                icon_glow: rgba(0.84, 0.88, 0.94, 0.20),
            },
            (ResolvedTheme::Dark, WeatherCondition::Fog) => Self {
                bg_tint: rgba(0.28, 0.34, 0.38, 0.36),
                hover_tint: rgba(0.36, 0.42, 0.46, 0.48),
                border_tint: rgba(0.78, 0.84, 0.88, 0.28),
                accent: rgba(0.76, 0.84, 0.88, 0.92),
                icon_glow: rgba(0.82, 0.88, 0.92, 0.22),
            },
            (ResolvedTheme::Dark, WeatherCondition::Drizzle) => Self {
                bg_tint: rgba(0.14, 0.32, 0.46, 0.36),
                hover_tint: rgba(0.20, 0.40, 0.56, 0.48),
                border_tint: rgba(0.52, 0.80, 0.96, 0.32),
                accent: rgba(0.46, 0.80, 1.00, 0.96),
                icon_glow: rgba(0.46, 0.80, 1.00, 0.28),
            },
            (ResolvedTheme::Dark, WeatherCondition::Rain) => Self {
                bg_tint: rgba(0.10, 0.24, 0.46, 0.40),
                hover_tint: rgba(0.16, 0.34, 0.58, 0.52),
                border_tint: rgba(0.42, 0.72, 1.00, 0.34),
                accent: rgba(0.38, 0.74, 1.00, 0.98),
                icon_glow: rgba(0.38, 0.74, 1.00, 0.32),
            },
            (ResolvedTheme::Dark, WeatherCondition::Snow) => Self {
                bg_tint: rgba(0.30, 0.42, 0.56, 0.36),
                hover_tint: rgba(0.38, 0.50, 0.66, 0.48),
                border_tint: rgba(0.80, 0.90, 1.00, 0.38),
                accent: rgba(0.78, 0.90, 1.00, 0.98),
                icon_glow: rgba(0.86, 0.94, 1.00, 0.30),
            },
            (ResolvedTheme::Dark, WeatherCondition::Thunderstorm) => Self {
                bg_tint: rgba(0.20, 0.14, 0.42, 0.42),
                hover_tint: rgba(0.28, 0.20, 0.54, 0.54),
                border_tint: rgba(0.74, 0.62, 1.00, 0.38),
                accent: rgba(0.98, 0.82, 0.32, 0.98),
                icon_glow: rgba(0.78, 0.62, 1.00, 0.34),
            },

            // ── Light theme: crisp frosted pastel glass behind dark slate text ──
            (ResolvedTheme::Light, WeatherCondition::ClearDay) => Self {
                bg_tint: rgba(0.84, 0.92, 1.00, 0.68),
                hover_tint: rgba(0.76, 0.87, 0.99, 0.82),
                border_tint: rgba(0.14, 0.42, 0.78, 0.34),
                accent: rgba(0.90, 0.52, 0.02, 0.98),
                icon_glow: rgba(1.00, 0.70, 0.16, 0.26),
            },
            (ResolvedTheme::Light, WeatherCondition::ClearNight) => Self {
                bg_tint: rgba(0.86, 0.88, 0.97, 0.68),
                hover_tint: rgba(0.78, 0.81, 0.94, 0.82),
                border_tint: rgba(0.24, 0.30, 0.64, 0.32),
                accent: rgba(0.28, 0.34, 0.74, 0.96),
                icon_glow: rgba(0.38, 0.44, 0.84, 0.20),
            },
            (ResolvedTheme::Light, WeatherCondition::PartlyCloudyDay) => Self {
                bg_tint: rgba(0.87, 0.92, 0.98, 0.68),
                hover_tint: rgba(0.79, 0.87, 0.96, 0.82),
                border_tint: rgba(0.22, 0.44, 0.70, 0.30),
                accent: rgba(0.88, 0.52, 0.06, 0.96),
                icon_glow: rgba(1.00, 0.72, 0.22, 0.22),
            },
            (ResolvedTheme::Light, WeatherCondition::PartlyCloudyNight) => Self {
                bg_tint: rgba(0.87, 0.89, 0.95, 0.68),
                hover_tint: rgba(0.79, 0.83, 0.92, 0.82),
                border_tint: rgba(0.26, 0.32, 0.56, 0.30),
                accent: rgba(0.30, 0.38, 0.68, 0.96),
                icon_glow: rgba(0.42, 0.50, 0.80, 0.18),
            },
            (ResolvedTheme::Light, WeatherCondition::Cloudy) => Self {
                bg_tint: rgba(0.89, 0.91, 0.94, 0.70),
                hover_tint: rgba(0.82, 0.85, 0.90, 0.84),
                border_tint: rgba(0.28, 0.34, 0.44, 0.28),
                accent: rgba(0.30, 0.38, 0.50, 0.96),
                icon_glow: rgba(0.42, 0.50, 0.62, 0.16),
            },
            (ResolvedTheme::Light, WeatherCondition::Fog) => Self {
                bg_tint: rgba(0.90, 0.92, 0.93, 0.70),
                hover_tint: rgba(0.83, 0.86, 0.88, 0.84),
                border_tint: rgba(0.28, 0.36, 0.42, 0.28),
                accent: rgba(0.30, 0.42, 0.50, 0.94),
                icon_glow: rgba(0.42, 0.52, 0.58, 0.16),
            },
            (ResolvedTheme::Light, WeatherCondition::Drizzle) => Self {
                bg_tint: rgba(0.84, 0.92, 0.97, 0.68),
                hover_tint: rgba(0.75, 0.86, 0.94, 0.82),
                border_tint: rgba(0.14, 0.44, 0.68, 0.32),
                accent: rgba(0.06, 0.48, 0.80, 0.96),
                icon_glow: rgba(0.20, 0.62, 0.92, 0.20),
            },
            (ResolvedTheme::Light, WeatherCondition::Rain) => Self {
                bg_tint: rgba(0.82, 0.89, 0.98, 0.70),
                hover_tint: rgba(0.73, 0.83, 0.95, 0.84),
                border_tint: rgba(0.12, 0.38, 0.74, 0.34),
                accent: rgba(0.04, 0.42, 0.84, 0.98),
                icon_glow: rgba(0.16, 0.54, 0.94, 0.22),
            },
            (ResolvedTheme::Light, WeatherCondition::Snow) => Self {
                bg_tint: rgba(0.90, 0.94, 0.99, 0.72),
                hover_tint: rgba(0.83, 0.89, 0.97, 0.86),
                border_tint: rgba(0.26, 0.46, 0.72, 0.30),
                accent: rgba(0.18, 0.46, 0.80, 0.98),
                icon_glow: rgba(0.42, 0.68, 0.96, 0.20),
            },
            (ResolvedTheme::Light, WeatherCondition::Thunderstorm) => Self {
                bg_tint: rgba(0.88, 0.85, 0.97, 0.70),
                hover_tint: rgba(0.80, 0.76, 0.94, 0.84),
                border_tint: rgba(0.32, 0.22, 0.68, 0.34),
                accent: rgba(0.38, 0.22, 0.78, 0.98),
                icon_glow: rgba(0.52, 0.34, 0.90, 0.22),
            },
        }
    }

    pub fn lerp(a: &Self, b: &Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            bg_tint: lerp_color(a.bg_tint, b.bg_tint, t),
            hover_tint: lerp_color(a.hover_tint, b.hover_tint, t),
            border_tint: lerp_color(a.border_tint, b.border_tint, t),
            accent: lerp_color(a.accent, b.accent, t),
            icon_glow: lerp_color(a.icon_glow, b.icon_glow, t),
        }
    }
}

#[derive(Debug, Clone)]
pub struct WeatherPaletteTransition {
    from: DynamicWeatherPalette,
    to: DynamicWeatherPalette,
    started_at: Option<Instant>,
    duration: Duration,
}

impl WeatherPaletteTransition {
    pub fn new(initial: DynamicWeatherPalette) -> Self {
        Self {
            from: initial,
            to: initial,
            started_at: None,
            duration: Duration::from_millis(WEATHER_FADE_DURATION_MS),
        }
    }

    pub fn set_target(&mut self, next: DynamicWeatherPalette, now: Instant) {
        self.from = self.current(now);
        self.to = next;
        self.started_at = Some(now);
    }

    pub fn current(&self, now: Instant) -> DynamicWeatherPalette {
        let Some(start) = self.started_at else {
            return self.to;
        };
        let elapsed = now.saturating_duration_since(start).as_secs_f32();
        let total = self.duration.as_secs_f32().max(0.001);
        if elapsed >= total {
            return self.to;
        }
        let u = (elapsed / total).clamp(0.0, 1.0);
        let eased = 1.0 - (1.0 - u).powi(3);
        DynamicWeatherPalette::lerp(&self.from, &self.to, eased)
    }

    pub fn is_active(&self, now: Instant) -> bool {
        self.started_at
            .map(|start| now.saturating_duration_since(start) < self.duration)
            .unwrap_or(false)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DynamicMusicPalette {
    pub bg_tint: D2D1_COLOR_F,
    pub hover_tint: D2D1_COLOR_F,
    pub flyout_glow_top: D2D1_COLOR_F,
    pub flyout_glow_mid: D2D1_COLOR_F,
    pub accent: D2D1_COLOR_F,
    pub accent_secondary: D2D1_COLOR_F,
    pub accent_hover: D2D1_COLOR_F,
    pub accent_fg: D2D1_COLOR_F,
    pub lyric_active_bg: D2D1_COLOR_F,
    pub border_tint: D2D1_COLOR_F,
}

impl DynamicMusicPalette {
    pub fn default_for_theme(theme: ResolvedTheme) -> Self {
        match theme {
            ResolvedTheme::Dark => Self {
                bg_tint: rgba(0.11, 0.73, 0.33, 0.0),
                hover_tint: rgba(1.0, 1.0, 1.0, 0.08),
                flyout_glow_top: rgba(0.10, 0.45, 0.24, 0.22),
                flyout_glow_mid: rgba(0.10, 0.22, 0.16, 0.08),
                accent: rgba(0.12, 0.84, 0.38, 0.95),
                accent_secondary: rgba(0.14, 0.86, 0.64, 0.92),
                accent_hover: rgba(0.18, 0.90, 0.44, 1.0),
                accent_fg: rgba(0.05, 0.08, 0.05, 0.98),
                lyric_active_bg: rgba(0.12, 0.84, 0.38, 0.16),
                border_tint: rgba(1.0, 1.0, 1.0, 0.10),
            },
            ResolvedTheme::Light => Self {
                bg_tint: rgba(0.09, 0.62, 0.28, 0.0),
                hover_tint: rgba(0.0, 0.0, 0.0, 0.06),
                flyout_glow_top: rgba(0.12, 0.62, 0.32, 0.18),
                flyout_glow_mid: rgba(0.12, 0.62, 0.32, 0.05),
                accent: rgba(0.09, 0.58, 0.26, 0.95),
                accent_secondary: rgba(0.10, 0.60, 0.46, 0.92),
                accent_hover: rgba(0.07, 0.50, 0.22, 1.0),
                accent_fg: rgba(1.0, 1.0, 1.0, 0.98),
                lyric_active_bg: rgba(0.09, 0.62, 0.28, 0.14),
                border_tint: rgba(0.0, 0.0, 0.0, 0.10),
            },
        }
    }

    pub fn lerp(a: &Self, b: &Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            bg_tint: lerp_color(a.bg_tint, b.bg_tint, t),
            hover_tint: lerp_color(a.hover_tint, b.hover_tint, t),
            flyout_glow_top: lerp_color(a.flyout_glow_top, b.flyout_glow_top, t),
            flyout_glow_mid: lerp_color(a.flyout_glow_mid, b.flyout_glow_mid, t),
            accent: lerp_color(a.accent, b.accent, t),
            accent_secondary: lerp_color(a.accent_secondary, b.accent_secondary, t),
            accent_hover: lerp_color(a.accent_hover, b.accent_hover, t),
            accent_fg: lerp_color(a.accent_fg, b.accent_fg, t),
            lyric_active_bg: lerp_color(a.lyric_active_bg, b.lyric_active_bg, t),
            border_tint: lerp_color(a.border_tint, b.border_tint, t),
        }
    }
}

#[derive(Debug, Clone)]
pub struct MusicPaletteTransition {
    from: DynamicMusicPalette,
    to: DynamicMusicPalette,
    started_at: Option<Instant>,
    duration: Duration,
}

impl MusicPaletteTransition {
    pub fn new(initial: DynamicMusicPalette) -> Self {
        Self {
            from: initial,
            to: initial,
            started_at: None,
            duration: Duration::from_millis(FADE_DURATION_MS),
        }
    }

    pub fn set_target(&mut self, next: DynamicMusicPalette, now: Instant) {
        self.from = self.current(now);
        self.to = next;
        self.started_at = Some(now);
    }

    pub fn current(&self, now: Instant) -> DynamicMusicPalette {
        let Some(start) = self.started_at else {
            return self.to;
        };
        let elapsed = now.saturating_duration_since(start).as_secs_f32();
        let total = self.duration.as_secs_f32().max(0.001);
        if elapsed >= total {
            return self.to;
        }
        let u = (elapsed / total).clamp(0.0, 1.0);
        // Cubic ease-out
        let eased = 1.0 - (1.0 - u).powi(3);
        DynamicMusicPalette::lerp(&self.from, &self.to, eased)
    }

    pub fn is_active(&self, now: Instant) -> bool {
        self.started_at
            .map(|start| now.saturating_duration_since(start) < self.duration)
            .unwrap_or(false)
    }
}

#[derive(Clone, Copy, Default)]
struct HueBin {
    count: f32,
    sat_sum: f32,
    light_sum: f32,
    hue_cos_sum: f32,
    hue_sin_sum: f32,
}

/// Extracts a harmonious, contrast-clamped `DynamicMusicPalette` from PBGRA32 pixels.
/// Intended to run off the UI thread.
pub fn extract_music_palette(
    pbgra: &[u8],
    width: u32,
    height: u32,
    theme: ResolvedTheme,
) -> DynamicMusicPalette {
    let pixel_count = (width as usize).saturating_mul(height as usize);
    if pixel_count == 0 || pbgra.len() < pixel_count * 4 {
        return DynamicMusicPalette::default_for_theme(theme);
    }

    let stride_px = (pixel_count / 2048).max(1);
    let mut bins = [HueBin::default(); 24];
    let mut total_sampled = 0.0f32;
    let mut max_sat = 0.0f32;

    for idx in (0..pixel_count).step_by(stride_px) {
        let off = idx * 4;
        let a_u8 = pbgra[off + 3];
        if a_u8 < 48 {
            continue;
        }
        let a = a_u8 as f32 / 255.0;
        let b = (pbgra[off] as f32 / 255.0 / a).clamp(0.0, 1.0);
        let g = (pbgra[off + 1] as f32 / 255.0 / a).clamp(0.0, 1.0);
        let r = (pbgra[off + 2] as f32 / 255.0 / a).clamp(0.0, 1.0);

        let (h, s, l) = rgb_to_hsl(r, g, b);
        total_sampled += 1.0;
        if s > max_sat {
            max_sat = s;
        }

        // Skip near-black / near-white noise when binning hues
        if l < 0.05 || l > 0.96 {
            continue;
        }
        let bin_idx = (((h / 360.0) * 24.0).floor() as usize).min(23);
        let rad = h.to_radians();
        let bin = &mut bins[bin_idx];
        bin.count += 1.0;
        bin.sat_sum += s;
        bin.light_sum += l;
        bin.hue_cos_sum += rad.cos();
        bin.hue_sin_sum += rad.sin();
    }

    // Monochrome / B&W album cover fallback: sleek slate tint + classic Spotify green accent
    if total_sampled < 1.0 || max_sat < 0.12 {
        return match theme {
            ResolvedTheme::Dark => DynamicMusicPalette {
                bg_tint: rgba(0.20, 0.22, 0.26, 0.34),
                hover_tint: rgba(0.28, 0.31, 0.36, 0.44),
                flyout_glow_top: rgba(0.24, 0.26, 0.31, 0.42),
                flyout_glow_mid: rgba(0.16, 0.18, 0.22, 0.14),
                accent: rgba(0.12, 0.84, 0.38, 0.95),
                accent_secondary: rgba(0.14, 0.86, 0.64, 0.92),
                accent_hover: rgba(0.18, 0.90, 0.44, 1.0),
                accent_fg: rgba(0.05, 0.08, 0.05, 0.98),
                lyric_active_bg: rgba(0.12, 0.84, 0.38, 0.18),
                border_tint: rgba(1.0, 1.0, 1.0, 0.14),
            },
            ResolvedTheme::Light => DynamicMusicPalette {
                bg_tint: rgba(0.84, 0.86, 0.90, 0.38),
                hover_tint: rgba(0.76, 0.79, 0.84, 0.48),
                flyout_glow_top: rgba(0.80, 0.83, 0.88, 0.38),
                flyout_glow_mid: rgba(0.85, 0.87, 0.91, 0.12),
                accent: rgba(0.09, 0.58, 0.26, 0.95),
                accent_secondary: rgba(0.10, 0.60, 0.46, 0.92),
                accent_hover: rgba(0.07, 0.50, 0.22, 1.0),
                accent_fg: rgba(1.0, 1.0, 1.0, 0.98),
                lyric_active_bg: rgba(0.09, 0.62, 0.28, 0.15),
                border_tint: rgba(0.0, 0.0, 0.0, 0.12),
            },
        };
    }

    // Dominant hue (highest population)
    let mut dom_bin: Option<HueBin> = None;
    let mut dom_score = -1.0f32;
    // Vibrant accent hue (balances frequency, saturation, and mid-lightness)
    let mut acc_bin: Option<HueBin> = None;
    let mut acc_score = -1.0f32;

    for bin in bins {
        if bin.count <= 0.0 {
            continue;
        }
        let avg_s = bin.sat_sum / bin.count;
        let avg_l = bin.light_sum / bin.count;

        if bin.count > dom_score {
            dom_score = bin.count;
            dom_bin = Some(bin);
        }

        let avg_h = bin_hue(&bin);
        // Penalize muddy olive/brown skin-tone washes when cleaner vibrant hues exist.
        let muddy_penalty = if (25.0..=65.0).contains(&avg_h) && avg_s < 0.65 && avg_l < 0.62 {
            0.42
        } else {
            1.0
        };
        let mid_weight = 1.0 - (avg_l - 0.52).abs().min(0.45);
        let vib = bin.count.sqrt() * avg_s.powf(1.6) * mid_weight * muddy_penalty;
        if vib > acc_score {
            acc_score = vib;
            acc_bin = Some(bin);
        }
    }

    let (dom_h, dom_s) = dom_bin
        .map(|b| (bin_hue(&b), b.sat_sum / b.count))
        .unwrap_or((141.0, 0.5));
    let (acc_h, acc_s, acc_l) = acc_bin
        .map(|b| (bin_hue(&b), b.sat_sum / b.count, b.light_sum / b.count))
        .unwrap_or((dom_h, dom_s, 0.60));
    let acc_h_secondary = (acc_h + 28.0).rem_euclid(360.0);

    let (
        bg_tint,
        hover_tint,
        flyout_glow_top,
        flyout_glow_mid,
        accent,
        accent_secondary,
        accent_hover,
        lyric_active_bg,
        border_tint,
    ) = match theme {
        ResolvedTheme::Dark => {
            let bg_s = dom_s.clamp(0.18, 0.45);
            let (br, bg, bb) = hsl_to_rgb(dom_h, bg_s, 0.20);
            let (hr, hg, hb) = hsl_to_rgb(dom_h, (bg_s + 0.06).min(0.52), 0.28);
            let (gr, gg, gb) = hsl_to_rgb(dom_h, dom_s.clamp(0.24, 0.52), 0.25);
            let (mr, mg, mb) = hsl_to_rgb(dom_h, dom_s.clamp(0.18, 0.40), 0.16);

            let a_s = acc_s.clamp(0.54, 0.86);
            let a_l = acc_l.clamp(0.58, 0.66);
            let (ar, ag, ab) = hsl_to_rgb(acc_h, a_s, a_l);
            let (a2r, a2g, a2b) = hsl_to_rgb(
                acc_h_secondary,
                (a_s * 0.96).clamp(0.50, 0.86),
                (a_l + 0.04).clamp(0.60, 0.70),
            );
            let (ahr, ahg, ahb) = hsl_to_rgb(acc_h, a_s, (a_l + 0.08).min(0.74));
            let (bdr, bdg, bdb) = hsl_to_rgb(acc_h, a_s.min(0.65), 0.66);

            (
                rgba(br, bg, bb, 0.34),
                rgba(hr, hg, hb, 0.46),
                rgba(gr, gg, gb, 0.40),
                rgba(mr, mg, mb, 0.14),
                rgba(ar, ag, ab, 0.96),
                rgba(a2r, a2g, a2b, 0.92),
                rgba(ahr, ahg, ahb, 1.0),
                rgba(ar, ag, ab, 0.20),
                rgba(bdr, bdg, bdb, 0.28),
            )
        }
        ResolvedTheme::Light => {
            let bg_s = dom_s.clamp(0.12, 0.32);
            let (br, bg, bb) = hsl_to_rgb(dom_h, bg_s, 0.90);
            let (hr, hg, hb) = hsl_to_rgb(dom_h, (bg_s + 0.05).min(0.40), 0.85);
            let (gr, gg, gb) = hsl_to_rgb(dom_h, dom_s.clamp(0.16, 0.36), 0.87);
            let (mr, mg, mb) = hsl_to_rgb(dom_h, dom_s.clamp(0.10, 0.24), 0.92);

            let a_s = acc_s.clamp(0.50, 0.80);
            let (ar, ag, ab) = hsl_to_rgb(acc_h, a_s, 0.38);
            let (a2r, a2g, a2b) = hsl_to_rgb(acc_h_secondary, (a_s * 0.92).clamp(0.46, 0.80), 0.42);
            let (ahr, ahg, ahb) = hsl_to_rgb(acc_h, a_s, 0.31);
            let (bdr, bdg, bdb) = hsl_to_rgb(acc_h, a_s.min(0.55), 0.34);

            (
                rgba(br, bg, bb, 0.66),
                rgba(hr, hg, hb, 0.78),
                rgba(gr, gg, gb, 0.30),
                rgba(mr, mg, mb, 0.12),
                rgba(ar, ag, ab, 0.96),
                rgba(a2r, a2g, a2b, 0.92),
                rgba(ahr, ahg, ahb, 1.0),
                rgba(ar, ag, ab, 0.15),
                rgba(bdr, bdg, bdb, 0.28),
            )
        }
    };

    // WCAG-friendly relative luminance foreground on top of accent button
    let rel_lum = 0.2126 * accent.r + 0.7152 * accent.g + 0.0722 * accent.b;
    let accent_fg = if rel_lum > 0.40 {
        rgba(0.06, 0.06, 0.08, 0.98)
    } else {
        rgba(1.0, 1.0, 1.0, 0.98)
    };

    DynamicMusicPalette {
        bg_tint,
        hover_tint,
        flyout_glow_top,
        flyout_glow_mid,
        accent,
        accent_secondary,
        accent_hover,
        accent_fg,
        lyric_active_bg,
        border_tint,
    }
}

fn bin_hue(b: &HueBin) -> f32 {
    let angle = b.hue_sin_sum.atan2(b.hue_cos_sum).to_degrees();
    if angle < 0.0 {
        angle + 360.0
    } else {
        angle
    }
}

fn rgb_to_hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d < 1e-5 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - r).abs() < 1e-5 {
        ((g - b) / d + if g < b { 6.0 } else { 0.0 }) * 60.0
    } else if (max - g).abs() < 1e-5 {
        ((b - r) / d + 2.0) * 60.0
    } else {
        ((r - g) / d + 4.0) * 60.0
    };
    (h.rem_euclid(360.0), s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (f32, f32, f32) {
    if s < 1e-5 {
        return (l, l, l);
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hk = h.rem_euclid(360.0) / 360.0;
    (
        hue_to_rgb(p, q, hk + 1.0 / 3.0),
        hue_to_rgb(p, q, hk),
        hue_to_rgb(p, q, hk - 1.0 / 3.0),
    )
}

fn hue_to_rgb(p: f32, q: f32, mut t: f32) -> f32 {
    if t < 0.0 {
        t += 1.0;
    }
    if t > 1.0 {
        t -= 1.0;
    }
    if t < 1.0 / 6.0 {
        p + (q - p) * 6.0 * t
    } else if t < 1.0 / 2.0 {
        q
    } else if t < 2.0 / 3.0 {
        p + (q - p) * (2.0 / 3.0 - t) * 6.0
    } else {
        p
    }
}

const fn rgba(r: f32, g: f32, b: f32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r, g, b, a }
}

fn lerp_color(a: D2D1_COLOR_F, b: D2D1_COLOR_F, t: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid_pbgra(b: u8, g: u8, r: u8, a: u8) -> Vec<u8> {
        let mut out = Vec::with_capacity(16 * 16 * 4);
        for _ in 0..(16 * 16) {
            out.extend_from_slice(&[b, g, r, a]);
        }
        out
    }

    #[test]
    fn bright_neon_yellow_clamps_accent_and_picks_dark_foreground() {
        let pixels = solid_pbgra(0, 255, 255, 255);
        let pal = extract_music_palette(&pixels, 16, 16, ResolvedTheme::Dark);
        // High luminance yellow should pick near-black text for crisp contrast
        assert!(pal.accent_fg.r < 0.2);
        assert!(pal.bg_tint.r <= 0.6);
        assert!(pal.accent.r > 0.5);
    }

    #[test]
    fn very_dark_or_monochrome_cover_stays_readable() {
        let dark = solid_pbgra(8, 8, 8, 255);
        let pal_dark = extract_music_palette(&dark, 16, 16, ResolvedTheme::Dark);
        // Monochrome fallback uses crisp visible Spotify green accent
        assert!(pal_dark.accent.g > 0.7);
        assert!(pal_dark.bg_tint.a > 0.2);

        let blue = solid_pbgra(220, 40, 20, 255);
        let pal_blue = extract_music_palette(&blue, 16, 16, ResolvedTheme::Dark);
        assert!(pal_blue.accent.b > pal_blue.accent.r);
        assert!(pal_blue.accent_fg.r > 0.8); // white text on rich blue
    }

    #[test]
    fn palette_transition_eases_smoothly() {
        let a = DynamicMusicPalette::default_for_theme(ResolvedTheme::Dark);
        let b = extract_music_palette(&solid_pbgra(240, 60, 40, 255), 16, 16, ResolvedTheme::Dark);
        let start = Instant::now();
        let mut tr = MusicPaletteTransition::new(a);
        tr.set_target(b, start);

        assert!(tr.is_active(start + Duration::from_millis(100)));
        let mid = tr.current(start + Duration::from_millis(200));
        assert!(mid.accent.b > a.accent.b && mid.accent.b < b.accent.b);
        assert!(!tr.is_active(start + Duration::from_millis(450)));
        let done = tr.current(start + Duration::from_millis(450));
        assert!((done.accent.b - b.accent.b).abs() < 1e-4);
    }

    #[test]
    fn weather_palettes_cover_all_conditions_and_transition_smoothly() {
        let all = [
            WeatherCondition::ClearDay,
            WeatherCondition::ClearNight,
            WeatherCondition::PartlyCloudyDay,
            WeatherCondition::PartlyCloudyNight,
            WeatherCondition::Cloudy,
            WeatherCondition::Fog,
            WeatherCondition::Drizzle,
            WeatherCondition::Rain,
            WeatherCondition::Snow,
            WeatherCondition::Thunderstorm,
        ];
        for theme in [ResolvedTheme::Dark, ResolvedTheme::Light] {
            for cond in all {
                let p = DynamicWeatherPalette::for_condition(cond, theme);
                for c in [p.bg_tint, p.hover_tint, p.border_tint, p.accent, p.icon_glow] {
                    assert!((0.0..=1.0).contains(&c.r));
                    assert!((0.0..=1.0).contains(&c.g));
                    assert!((0.0..=1.0).contains(&c.b));
                    assert!((0.0..=1.0).contains(&c.a));
                }
                assert!(p.hover_tint.a > p.bg_tint.a);
            }
        }
        let day = DynamicWeatherPalette::for_condition(WeatherCondition::ClearDay, ResolvedTheme::Dark);
        let storm = DynamicWeatherPalette::for_condition(WeatherCondition::Thunderstorm, ResolvedTheme::Dark);
        assert!(day.bg_tint.b > storm.bg_tint.b);

        let start = Instant::now();
        let mut tr = WeatherPaletteTransition::new(day);
        tr.set_target(storm, start);
        assert!(tr.is_active(start + Duration::from_millis(120)));
        let mid = tr.current(start + Duration::from_millis(230));
        assert!(mid.bg_tint.b < day.bg_tint.b && mid.bg_tint.b > storm.bg_tint.b);
        assert!(!tr.is_active(start + Duration::from_millis(500)));
        assert!(color_to_css_rgba(day.accent).starts_with("rgba("));
    }

    #[test]
    fn accent_secondary_is_harmonious_and_bounded() {
        for theme in [ResolvedTheme::Dark, ResolvedTheme::Light] {
            let pixels = solid_pbgra(210, 80, 40, 255);
            let pal = extract_music_palette(&pixels, 16, 16, theme);
            for c in [
                pal.bg_tint,
                pal.hover_tint,
                pal.flyout_glow_top,
                pal.flyout_glow_mid,
                pal.accent,
                pal.accent_secondary,
                pal.accent_hover,
                pal.accent_fg,
                pal.lyric_active_bg,
                pal.border_tint,
            ] {
                assert!((0.0..=1.0).contains(&c.r));
                assert!((0.0..=1.0).contains(&c.g));
                assert!((0.0..=1.0).contains(&c.b));
                assert!((0.0..=1.0).contains(&c.a));
            }
            let (h1, _, _) = rgb_to_hsl(pal.accent.r, pal.accent.g, pal.accent.b);
            let (h2, _, _) = rgb_to_hsl(
                pal.accent_secondary.r,
                pal.accent_secondary.g,
                pal.accent_secondary.b,
            );
            let diff = (h2 - h1).rem_euclid(360.0);
            assert!(
                (diff - 28.0).abs() < 3.0,
                "expected ~+28 deg shift, got h1={h1:.1}, h2={h2:.1}, diff={diff:.1}"
            );
        }
    }
}
