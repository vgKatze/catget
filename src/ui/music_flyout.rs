use crate::app::AppState;
use crate::config::Language;
use crate::i18n;
use crate::lyrics::lrclib::LyricsLoadStatus;
use crate::media::audio_viz::AudioVizSnapshot;
use crate::media::timeline::{now_winrt_ticks, PlaybackStatus};
use crate::platform::flyout::{
    FLYOUT_CORNER_RADIUS, FLYOUT_SHADOW_PAD_DIP, MUSIC_COUPLED_GAP_DIP, MUSIC_MAIN_W_DIP,
};
use crate::platform::theme::{ResolvedTheme, ThemePalette};
use crate::ui::animation::{
    lerp_color, mul_matrix3x2, scale_around_matrix, SpringConfig, SpringRect, SpringValue,
    StaggerWave,
};
use crate::ui::color_extract::DynamicMusicPalette;
use crate::ui::icons::{
    draw_lyrics_icon_cached, draw_music_art_placeholder_cached, draw_next_icon_cached,
    draw_pause_icon_cached, draw_paused_badge_alpha_cached, draw_play_icon_cached,
    draw_prev_icon_cached,
};
use crate::ui::ios_glass::{
    album_art_radius, capsule_radius, draw_click_ripple_cached, draw_flyout_drop_shadow_cached,
    draw_ios_capsule_button_cached, draw_liquid_glass_rect_cached,
};
use crate::ui::renderer::{draw_rounded_bitmap_cached, D2DCache, GraphicsContext, WidgetSurface};
use anyhow::Result;
use std::cell::RefCell;
use std::collections::HashMap;
use std::mem::ManuallyDrop;
use std::time::{Duration, Instant};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap1, ID2D1DeviceContext, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
    D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextLayout, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MusicFlyoutAction {
    Previous,
    TogglePlayPause,
    Next,
    ToggleTaskbarLyrics,
    SeekBar,
    SeekLyric { index: usize, target_ms: u64 },
    VolumeSlider,
    ToggleMute,
}

pub struct MusicFlyoutState {
    pub hovered_action: Option<MusicFlyoutAction>,
    pub pressed_action: Option<MusicFlyoutAction>,
    pub hit_targets: Vec<(D2D_RECT_F, MusicFlyoutAction)>,
    pub scroll_y: f32,
    pub target_scroll_y: f32,
    pub max_scroll_y: f32,
    pub manual_scroll_until: Option<Instant>,
    pub last_track_key: String,
    pub scrubbing: bool,
    pub scrub_frac: f32,
    pub hover_bar_frac: Option<f32>,
    pub progress_bar_rect: D2D_RECT_F,
    pub volume_scrubbing: bool,
    pub volume_bar_rect: D2D_RECT_F,
    pub optimistic_seek: Option<(u64, Instant)>,
    pub open_stagger: StaggerWave,
    button_scales: HashMap<MusicFlyoutAction, SpringValue>,
    bar_hover: SpringValue,
    lyrics_toggle_fill: SpringValue,
    art_pop: SpringValue,
    art_play: SpringValue,
    paused_blend: SpringValue,
    prev_nudge: SpringValue,
    next_nudge: SpringValue,
    play_pause_morph: SpringValue,
    viz_bars: [SpringValue; 6],
    bass_glow: SpringValue,
    volume_spring: SpringValue,
    click_ripple: Option<(D2D_RECT_F, f32, bool)>,
    scroll_spring: SpringValue,
    active_lyric_pill: SpringRect,
    last_active_lyric_idx: Option<usize>,
    cached_lyrics_key: (String, usize, i32, bool),
    cached_synced: Vec<(f32, f32, IDWriteTextLayout, IDWriteTextLayout)>,
    cached_plain: Vec<(f32, f32, IDWriteTextLayout)>,
}

impl Default for MusicFlyoutState {
    fn default() -> Self {
        let viz_cfg = SpringConfig::from_visual_duration(0.11, 0.12);
        Self {
            hovered_action: None,
            pressed_action: None,
            hit_targets: Vec::new(),
            scroll_y: 0.0,
            target_scroll_y: 0.0,
            max_scroll_y: 0.0,
            manual_scroll_until: None,
            last_track_key: String::new(),
            scrubbing: false,
            scrub_frac: 0.0,
            hover_bar_frac: None,
            progress_bar_rect: D2D_RECT_F::default(),
            volume_scrubbing: false,
            volume_bar_rect: D2D_RECT_F::default(),
            optimistic_seek: None,
            open_stagger: StaggerWave::new(0.032, SpringConfig::gentle()),
            button_scales: HashMap::new(),
            bar_hover: SpringValue::new(0.0, SpringConfig::micro()),
            lyrics_toggle_fill: SpringValue::uninitialized(SpringConfig::toggle()),
            art_pop: SpringValue::new(1.0, SpringConfig::snappy()),
            art_play: SpringValue::new(1.0, SpringConfig::gentle()),
            paused_blend: SpringValue::new(0.0, SpringConfig::gentle()),
            prev_nudge: SpringValue::new(
                0.0,
                SpringConfig::from_visual_duration(0.24, 0.24).with_rest(0.05, 0.4),
            ),
            next_nudge: SpringValue::new(
                0.0,
                SpringConfig::from_visual_duration(0.24, 0.24).with_rest(0.05, 0.4),
            ),
            play_pause_morph: SpringValue::uninitialized(SpringConfig::snappy()),
            viz_bars: [
                SpringValue::new(0.08, viz_cfg),
                SpringValue::new(0.08, viz_cfg),
                SpringValue::new(0.08, viz_cfg),
                SpringValue::new(0.08, viz_cfg),
                SpringValue::new(0.08, viz_cfg),
                SpringValue::new(0.08, viz_cfg),
            ],
            bass_glow: SpringValue::new(0.0, SpringConfig::from_visual_duration(0.10, 0.18)),
            volume_spring: SpringValue::new(1.0, SpringConfig::micro()),
            click_ripple: None,
            scroll_spring: SpringValue::new(0.0, SpringConfig::scroll()),
            active_lyric_pill: SpringRect::new(SpringConfig::snappy()),
            last_active_lyric_idx: None,
            cached_lyrics_key: (String::new(), 0, 0, false),
            cached_synced: Vec::new(),
            cached_plain: Vec::new(),
        }
    }
}

impl MusicFlyoutState {
    #[allow(dead_code)]
    pub fn on_open(&mut self, _now: Instant) {
        // Popup open transition runs entirely in dwm.exe via DComp hardware spring animation
        // to avoid 4 full-window offscreen PushLayer/PopLayer passes per frame on open.
    }

    pub fn is_animating(&self, now: Instant) -> bool {
        self.open_stagger.is_animating(4, now)
            || self.scroll_spring.is_animating()
            || self.bar_hover.is_animating()
            || self.lyrics_toggle_fill.is_animating()
            || self.art_pop.is_animating()
            || self.art_play.is_animating()
            || self.paused_blend.is_animating()
            || self.prev_nudge.is_animating()
            || self.next_nudge.is_animating()
            || self.play_pause_morph.is_animating()
            || self.viz_bars.iter().any(|b| b.is_animating())
            || self.bass_glow.is_animating()
            || self.volume_spring.is_animating()
            || self.click_ripple.is_some()
            || self.active_lyric_pill.is_animating()
            || self.button_scales.values().any(|s| s.is_animating())
    }

    pub fn trigger_click(&mut self, action: MusicFlyoutAction) {
        let impulse = match action {
            MusicFlyoutAction::ToggleTaskbarLyrics | MusicFlyoutAction::VolumeSlider => 1.8,
            MusicFlyoutAction::ToggleMute => 2.4,
            MusicFlyoutAction::Previous
            | MusicFlyoutAction::TogglePlayPause
            | MusicFlyoutAction::Next => 2.8,
            _ => return,
        };
        let sp = self
            .button_scales
            .entry(action)
            .or_insert_with(|| SpringValue::new(1.0, SpringConfig::micro()));
        sp.impulse(impulse);

        match action {
            MusicFlyoutAction::Previous => self.prev_nudge.impulse(-48.0),
            MusicFlyoutAction::Next => self.next_nudge.impulse(48.0),
            _ => {}
        }

        if let Some((rect, _)) = self.hit_targets.iter().find(|(_, a)| *a == action) {
            let accent_tinted = matches!(
                action,
                MusicFlyoutAction::TogglePlayPause
                    | MusicFlyoutAction::ToggleTaskbarLyrics
                    | MusicFlyoutAction::ToggleMute
            );
            self.click_ripple = Some((*rect, 0.0, accent_tinted));
        }
    }

    fn step_button_scale(
        &mut self,
        action: MusicFlyoutAction,
        hover_scale: f32,
        tap_scale: f32,
        dt: f32,
    ) -> f32 {
        let target = if self.pressed_action == Some(action) {
            tap_scale
        } else if self.hovered_action == Some(action) {
            hover_scale
        } else {
            1.0
        };
        let sp = self
            .button_scales
            .entry(action)
            .or_insert_with(|| SpringValue::new(1.0, SpringConfig::micro()));
        sp.set_target(target);
        sp.step(dt);
        sp.value.clamp(0.75, 1.25)
    }

    pub fn hit_test(&self, x_dip: f32, y_dip: f32) -> Option<MusicFlyoutAction> {
        for (rect, action) in &self.hit_targets {
            if x_dip >= rect.left && x_dip <= rect.right && y_dip >= rect.top && y_dip <= rect.bottom
            {
                return Some(*action);
            }
        }
        None
    }

    pub fn on_mouse_wheel(&mut self, delta: i16) {
        let step = -(delta as f32 / 120.0) * 56.0;
        self.target_scroll_y = (self.target_scroll_y + step).clamp(0.0, self.max_scroll_y);
        self.scroll_spring.set_target(self.target_scroll_y);
        self.manual_scroll_until = Some(Instant::now() + Duration::from_secs(4));
    }

    pub fn is_manual_scrolling(&self) -> bool {
        self.manual_scroll_until
            .map(|until| Instant::now() < until)
            .unwrap_or(false)
    }

    pub fn sync_track(&mut self, track_key: &str) {
        if self.last_track_key != track_key {
            let had_prev = !self.last_track_key.is_empty();
            self.last_track_key = track_key.to_string();
            self.scroll_y = 0.0;
            self.target_scroll_y = 0.0;
            self.scroll_spring.snap(0.0);
            self.max_scroll_y = 0.0;
            self.manual_scroll_until = None;
            self.scrubbing = false;
            self.hover_bar_frac = None;
            self.optimistic_seek = None;
            self.active_lyric_pill = SpringRect::new(SpringConfig::snappy());
            self.last_active_lyric_idx = None;
            if had_prev && !track_key.is_empty() {
                self.art_pop.snap(0.90);
                self.art_pop.set_target(1.0);
            }
            self.cached_lyrics_key = (String::new(), 0, 0, false);
            self.cached_synced.clear();
            self.cached_plain.clear();
        }
    }

    pub fn trigger_art_pop(&mut self) {
        self.art_pop.snap(0.91);
        self.art_pop.set_target(1.0);
    }
}

pub fn lyric_seek_target_ms(
    line_time_ms: u64,
    lrc_offset_ms: i64,
    user_offset_ms: i64,
    end_ms: u64,
) -> u64 {
    let raw = (line_time_ms as i64)
        .saturating_sub(lrc_offset_ms)
        .saturating_sub(user_offset_ms)
        .saturating_add(20)
        .max(0) as u64;
    if end_ms > 0 {
        raw.min(end_ms)
    } else {
        raw
    }
}

pub fn bar_x_to_fraction(x_dip: f32, bar_left: f32, bar_right: f32) -> f32 {
    ((x_dip - bar_left) / (bar_right - bar_left).max(1.0)).clamp(0.0, 1.0)
}

pub fn fraction_to_seek_ms(frac: f32, start_ms: u64, end_ms: u64) -> u64 {
    let span = end_ms.saturating_sub(start_ms);
    start_ms.saturating_add((frac.clamp(0.0, 1.0) * span as f32).round() as u64)
}

pub fn format_duration_ms(ms: u64) -> String {
    let total_secs = ms / 1000;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins}:{secs:02}")
}

/// Renders the Music flyout. Returns `true` if the synced lyrics smooth scroll is still settling
/// (so the caller keeps the hardware VSync pacer running until motion lands cleanly).
#[allow(clippy::too_many_arguments, dead_code)]
pub fn render_music_flyout(
    gfx: &GraphicsContext,
    surface: &WidgetSurface,
    state: &AppState,
    flyout: &mut MusicFlyoutState,
    album_art: Option<&ID2D1Bitmap1>,
    prev_album_art: Option<&ID2D1Bitmap1>,
    art_crossfade: f32,
    backdrop_supported: bool,
    music_palette: &DynamicMusicPalette,
    audio_viz: AudioVizSnapshot,
    anim_secs: f32,
    dt_secs: f32,
) -> Result<bool> {
    render_music_flyout_opt(
        gfx,
        surface,
        state,
        flyout,
        album_art,
        prev_album_art,
        art_crossfade,
        backdrop_supported,
        music_palette,
        audio_viz,
        anim_secs,
        dt_secs,
        true,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn render_music_flyout_opt(
    gfx: &GraphicsContext,
    surface: &WidgetSurface,
    state: &AppState,
    flyout: &mut MusicFlyoutState,
    album_art: Option<&ID2D1Bitmap1>,
    prev_album_art: Option<&ID2D1Bitmap1>,
    art_crossfade: f32,
    backdrop_supported: bool,
    music_palette: &DynamicMusicPalette,
    audio_viz: AudioVizSnapshot,
    anim_secs: f32,
    dt_secs: f32,
    commit: bool,
) -> Result<bool> {
    flyout.sync_track(&state.media.thumbnail_key);
    flyout.hit_targets.clear();
    let now = Instant::now();
    let dt = dt_secs.clamp(0.0, 0.05);
    let mut scroll_settling = false;

    flyout.art_pop.step(dt);
    let is_paused_now = state.media.active && state.media.status == PlaybackStatus::Paused;
    let art_play_target = if is_paused_now { 0.91 } else { 1.0 };
    flyout.art_play.set_target(art_play_target);
    flyout.art_play.step(dt);
    flyout.paused_blend.set_target(if is_paused_now { 1.0 } else { 0.0 });
    flyout.paused_blend.step(dt);
    let is_dark = state.theme == ResolvedTheme::Dark;
    let lyrics_on_now = state.config.music.show_lyrics_on_taskbar;
    flyout
        .lyrics_toggle_fill
        .set_target(if lyrics_on_now { 1.0 } else { 0.0 });
    flyout.lyrics_toggle_fill.step(dt);

    let prev_scale = flyout.step_button_scale(MusicFlyoutAction::Previous, 1.07, 0.90, dt);
    let play_scale = flyout.step_button_scale(MusicFlyoutAction::TogglePlayPause, 1.07, 0.90, dt);
    let next_scale = flyout.step_button_scale(MusicFlyoutAction::Next, 1.07, 0.90, dt);
    let lyrics_pill_scale =
        flyout.step_button_scale(MusicFlyoutAction::ToggleTaskbarLyrics, 1.05, 0.94, dt);
    let mute_scale = flyout.step_button_scale(MusicFlyoutAction::ToggleMute, 1.12, 0.88, dt);

    let is_playing_now = state.media.active && state.media.status == PlaybackStatus::Playing;
    flyout.play_pause_morph.set_target(if is_playing_now { 1.0 } else { 0.0 });
    flyout.play_pause_morph.step(dt);
    flyout.prev_nudge.set_target(0.0);
    flyout.prev_nudge.step(dt);
    flyout.next_nudge.set_target(0.0);
    flyout.next_nudge.step(dt);

    // Smooth 6-band spectrum springs from 8 WASAPI FFT bands, with organic Dynamic Island
    // harmonic fallback when Spotify is actively playing and unmuted while loopback is silent.
    let raw_6 = [
        audio_viz.bands[0],
        audio_viz.bands[1],
        audio_viz.bands[2],
        (audio_viz.bands[3] + audio_viz.bands[4]) * 0.5,
        audio_viz.bands[5],
        (audio_viz.bands[6] + audio_viz.bands[7]) * 0.5,
    ];
    let use_harmonic_fallback = is_playing_now && !audio_viz.muted && !audio_viz.active;
    for (i, bar) in flyout.viz_bars.iter_mut().enumerate() {
        let target = if audio_viz.muted {
            0.10
        } else if audio_viz.active {
            raw_6[i].clamp(0.10, 1.0)
        } else if use_harmonic_fallback {
            let fi = i as f32;
            let w1 = (anim_secs * (3.8 + fi * 0.55) + fi * 1.1).sin() * 0.5 + 0.5;
            let w2 = (anim_secs * (1.9 + fi * 0.35) + fi * 2.2).sin() * 0.5 + 0.5;
            let envelope = match i {
                0 | 5 => 0.62,
                1 | 4 => 0.86,
                _ => 1.0,
            };
            (0.22 + (w1 * 0.42 + w2 * 0.22) * envelope).clamp(0.14, 0.84)
        } else {
            0.10
        };
        bar.set_target(target);
        bar.step(dt);
    }
    let bass_target = if audio_viz.muted {
        0.0
    } else if audio_viz.active {
        audio_viz.bass.clamp(0.0, 1.0)
    } else if use_harmonic_fallback {
        (0.28 + 0.22 * (anim_secs * 2.8).sin().abs()).clamp(0.0, 1.0)
    } else {
        0.0
    };
    flyout.bass_glow.set_target(bass_target);
    flyout.bass_glow.step(dt);

    let vol_target = if audio_viz.muted {
        0.0
    } else {
        audio_viz.volume.clamp(0.0, 1.0)
    };
    flyout.volume_spring.set_target(vol_target);
    flyout.volume_spring.step(dt);

    if dt > 0.0 {
        if let Some((_, ref mut p, _)) = flyout.click_ripple {
            *p += dt / 0.28;
            if *p >= 1.0 {
                flyout.click_ripple = None;
            }
        }
    }

    let (stagger_hdr_p, stagger_hdr_a) = flyout.open_stagger.sample(0, now);
    let (stagger_bar_p, stagger_bar_a) = flyout.open_stagger.sample(1, now);
    let (stagger_ctrl_p, stagger_ctrl_a) = flyout.open_stagger.sample(2, now);
    let (stagger_card_p, stagger_card_a) = flyout.open_stagger.sample(3, now);

    let ctx = &surface.d2d_context;
    let bleed = FLYOUT_SHADOW_PAD_DIP;
    let (sw, sh) = surface.size_dip();
    let total_w = (sw - 2.0 * bleed).max(1.0);
    let h = (sh - 2.0 * bleed).max(1.0);
    let main_w = MUSIC_MAIN_W_DIP.min(total_w);
    let wing_left = main_w + MUSIC_COUPLED_GAP_DIP;
    let show_wing = total_w > wing_left + 20.0;
    let wing_w = (total_w - wing_left).max(0.0);
    let w = main_w;
    let palette = ThemePalette::for_theme(state.theme);
    let lang = state.config.general.language;
    let base_tf = Matrix3x2::translation(bleed, bleed);

    unsafe {
        ctx.BeginDraw();
        ctx.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        ctx.SetTransform(&Matrix3x2::identity());
        ctx.Clear(Some(&D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        }));
    }

    let full_panel_rect = D2D_RECT_F {
        left: 0.0,
        top: 0.0,
        right: total_w,
        bottom: h,
    };
    let wing_panel_rect = D2D_RECT_F {
        left: wing_left,
        top: 0.0,
        right: total_w,
        bottom: h,
    };

    // Soft layered Apple drop shadow inside the transparent bleed margin.
    if FLYOUT_SHADOW_PAD_DIP > 0.0 {
        draw_flyout_drop_shadow_cached(
            ctx,
            &surface.cache,
            D2D_RECT_F {
                left: bleed + full_panel_rect.left,
                top: bleed + full_panel_rect.top,
                right: bleed + full_panel_rect.right,
                bottom: bleed + full_panel_rect.bottom,
            },
            FLYOUT_CORNER_RADIUS,
            is_dark,
        );
    }

    unsafe {
        ctx.SetTransform(&base_tf);
    }

    // Frosted Liquid Glass backdrop matching Settings' Living Liquid Glass readability & contrast.
    let bg_color = if backdrop_supported {
        match state.theme {
            ResolvedTheme::Dark => D2D1_COLOR_F { r: 0.075, g: 0.09, b: 0.13, a: 0.78 },
            ResolvedTheme::Light => D2D1_COLOR_F { r: 0.95, g: 0.965, b: 0.99, a: 0.82 },
        }
    } else {
        match state.theme {
            ResolvedTheme::Dark => D2D1_COLOR_F { r: 0.06, g: 0.075, b: 0.11, a: 0.95 },
            ResolvedTheme::Light => D2D1_COLOR_F { r: 0.95, g: 0.965, b: 0.99, a: 0.97 },
        }
    };

    let full_frame = D2D1_ROUNDED_RECT {
        rect: full_panel_rect,
        radiusX: FLYOUT_CORNER_RADIUS,
        radiusY: FLYOUT_CORNER_RADIUS,
    };

    // Draw unified single-sheet glass backdrop.
    let bg_brush = surface.cache.borrow_mut().solid(ctx, bg_color)?;
    unsafe { ctx.FillRoundedRectangle(&full_frame, &bg_brush) };

    // Dynamic ambient album-art gradient glow spanning smoothly across the unified sheet.
    if state.media.active {
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: music_palette.flyout_glow_top,
            },
            D2D1_GRADIENT_STOP {
                position: 0.42,
                color: music_palette.flyout_glow_mid,
            },
            D2D1_GRADIENT_STOP {
                position: 0.85,
                color: D2D1_COLOR_F {
                    r: music_palette.flyout_glow_mid.r,
                    g: music_palette.flyout_glow_mid.g,
                    b: music_palette.flyout_glow_mid.b,
                    a: 0.0,
                },
            },
        ];
        let grad_brush_opt = surface
            .cache
            .borrow_mut()
            .linear_gradient(
                ctx,
                &stops,
                D2D_POINT_2F { x: main_w * 0.25, y: 0.0 },
                D2D_POINT_2F { x: total_w * 0.65, y: h * 0.82 },
                if is_dark { 0.55 } else { 0.38 },
            )
            .ok();
        if let Some(ref grad_brush) = grad_brush_opt {
            unsafe { ctx.FillRoundedRectangle(&full_frame, grad_brush) };
        }
    }

    let pad = 16.0;
    let inner_w = (w - pad * 2.0).max(10.0);

    // 1. Header: Album cover with squircle-hugging ambient shadow + color-matched glow + unified rim
    let hdr_pushed = push_stagger_layer(ctx, w, h, stagger_hdr_p, stagger_hdr_a);
    let art_size = 72.0;
    let art_rect = D2D_RECT_F {
        left: pad,
        top: pad,
        right: pad + art_size,
        bottom: pad + art_size,
    };
    let art_radius = album_art_radius(art_size);
    let bass_v = flyout.bass_glow.value.clamp(0.0, 1.0);

    // Squircle-hugging soft ambient shadow + color-matched rounded glow (zero circular halo!)
    if state.media.active {
        let paused_dim = 1.0 - 0.35 * flyout.paused_blend.value.clamp(0.0, 1.0);
        let shadow_spread = 3.0 + 1.5 * bass_v;
        let shadow_rect = D2D_RECT_F {
            left: art_rect.left - shadow_spread * 0.6,
            top: art_rect.top + 3.0,
            right: art_rect.right + shadow_spread * 0.6,
            bottom: art_rect.bottom + shadow_spread + 2.0,
        };
        if let Ok(sh_brush) = surface.cache.borrow_mut().dynamic_solid(
            ctx,
            D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: (if is_dark { 0.34 } else { 0.16 }) * paused_dim,
            },
        ) {
            unsafe {
                ctx.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: shadow_rect,
                        radiusX: art_radius + shadow_spread,
                        radiusY: art_radius + shadow_spread,
                    },
                    &sh_brush,
                );
            }
        }
        for (spread, alpha_mult) in [(6.0 + 3.0 * bass_v, 0.11), (2.5 + 1.5 * bass_v, 0.19)] {
            let glow_rect = D2D_RECT_F {
                left: art_rect.left - spread,
                top: art_rect.top - spread * 0.5 + 2.0,
                right: art_rect.right + spread,
                bottom: art_rect.bottom + spread + 1.5,
            };
            let glow_a = (alpha_mult * (0.85 + 0.55 * bass_v) * paused_dim
                * if is_dark { 1.0 } else { 0.72 })
            .clamp(0.0, 0.42);
            if let Ok(gb) = surface.cache.borrow_mut().dynamic_solid(
                ctx,
                D2D1_COLOR_F {
                    r: music_palette.accent.r,
                    g: music_palette.accent.g,
                    b: music_palette.accent.b,
                    a: glow_a,
                },
            ) {
                unsafe {
                    ctx.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: glow_rect,
                            radiusX: art_radius + spread,
                            radiusY: art_radius + spread,
                        },
                        &gb,
                    );
                }
            }
        }
    }
    let art_animating = flyout.art_pop.is_animating() || flyout.art_play.is_animating();
    let art_pop_s = (flyout.art_pop.value * flyout.art_play.value).clamp(0.78, 1.15);
    let mut art_prev_tf = Matrix3x2::identity();
    unsafe {
        ctx.GetTransform(&mut art_prev_tf);
        ctx.SetTransform(&mul_matrix3x2(
            scale_around_matrix(
                (art_rect.left + art_rect.right) * 0.5,
                (art_rect.top + art_rect.bottom) * 0.5,
                art_pop_s,
                0.0,
                0.0,
            ),
            art_prev_tf,
        ));
    }
    draw_rounded_art(
        &surface.cache,
        ctx,
        art_rect,
        album_art,
        prev_album_art,
        art_crossfade,
        flyout.paused_blend.value.clamp(0.0, 1.0),
        state.media.active,
        !art_animating,
        music_palette,
        &palette,
    )?;
    unsafe {
        ctx.SetTransform(&art_prev_tf);
    }

    let info_left = art_rect.right + 14.0;
    let info_right = w - pad;
    let primary_brush = surface.cache.borrow_mut().solid(ctx, palette.text_primary)?;
    let secondary_brush = surface.cache.borrow_mut().solid(ctx, palette.text_secondary)?;
    let muted_brush = surface.cache.borrow_mut().solid(ctx, palette.text_muted)?;

    let app_name = if state.media.source_app_name.is_empty() {
        "Spotify"
    } else {
        state.media.source_app_name.as_str()
    };
    let status_owned;
    let (title_s, artist_s, album_s, status_s) = if state.media.active {
        let status_label = match state.media.status {
            PlaybackStatus::Playing => {
                status_owned = i18n::music_playing_app(lang, app_name);
                status_owned.as_str()
            }
            PlaybackStatus::Paused => {
                status_owned = i18n::music_paused_app(lang, app_name);
                status_owned.as_str()
            }
            _ => app_name,
        };
        (
            if state.media.title.is_empty() {
                i18n::music_unknown_track(lang)
            } else {
                state.media.title.as_str()
            },
            if state.media.artist.is_empty() {
                i18n::music_unknown_artist(lang)
            } else {
                state.media.artist.as_str()
            },
            state.media.album.as_str(),
            status_label,
        )
    } else {
        (
            i18n::music_nothing_playing(lang),
            i18n::music_open_spotify(lang),
            "",
            i18n::music_idle(lang),
        )
    };

    let accent_brush = surface.cache.borrow_mut().solid(ctx, music_palette.accent)?;
    gfx.draw_cached_text(ctx, status_s, 10.5, DWRITE_FONT_WEIGHT_SEMI_BOLD, None, D2D_RECT_F { left: info_left, top: pad - 1.0, right: info_right, bottom: pad + 15.0 }, &accent_brush);
    gfx.draw_cached_text(ctx, title_s, 15.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, None, D2D_RECT_F { left: info_left, top: pad + 14.0, right: info_right, bottom: pad + 37.0 }, &primary_brush);
    gfx.draw_cached_text(ctx, artist_s, 12.5, DWRITE_FONT_WEIGHT_NORMAL, None, D2D_RECT_F { left: info_left, top: pad + 36.0, right: info_right, bottom: pad + 55.0 }, &secondary_brush);
    if !album_s.is_empty() {
        gfx.draw_cached_text(ctx, album_s, 11.0, DWRITE_FONT_WEIGHT_NORMAL, None, D2D_RECT_F { left: info_left, top: pad + 54.0, right: info_right, bottom: pad + 72.0 }, &muted_brush);
    }
    pop_stagger_layer(ctx, hdr_pushed);

    // 2. Progress bar + timestamps (staggered entrance + spring hover expansion)
    let bar_pushed = push_stagger_layer(ctx, w, h, stagger_bar_p, stagger_bar_a);
    let start_ms = state.media.timeline.start_ms;
    let end_ms = state.media.timeline.end_ms;
    let span_ms = end_ms.saturating_sub(start_ms);
    if let Some((_, when)) = flyout.optimistic_seek {
        if when.elapsed() > Duration::from_millis(650) {
            flyout.optimistic_seek = None;
        }
    }
    let pos_ms = if !state.media.active {
        0
    } else if flyout.scrubbing && span_ms > 0 {
        fraction_to_seek_ms(flyout.scrub_frac, start_ms, end_ms)
    } else if let Some((opt_ms, _)) = flyout.optimistic_seek {
        if end_ms > 0 {
            opt_ms.min(end_ms)
        } else {
            opt_ms
        }
    } else {
        state.media.timeline.effective_position_ms(
            state.media.status,
            now_winrt_ticks(),
            Instant::now(),
        )
    };
    let progress = if state.media.active && span_ms > 0 {
        (pos_ms.saturating_sub(start_ms) as f32 / span_ms as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let bar_interactive = state.media.active && span_ms > 0;
    let bar_hovered = bar_interactive
        && (flyout.scrubbing || flyout.hovered_action == Some(MusicFlyoutAction::SeekBar));
    flyout.bar_hover.set_target(if bar_hovered { 1.0 } else { 0.0 });
    flyout.bar_hover.step(dt);
    let bar_t = flyout.bar_hover.value.max(0.0);
    let bar_a = bar_t.clamp(0.0, 1.0);
    let bar_cy = 106.0;
    let bar_h = (4.0 + 2.5 * bar_t).clamp(3.0, 8.0);
    let bar_radius = bar_h * 0.5;
    let bar_rect = D2D_RECT_F {
        left: pad,
        top: bar_cy - bar_h * 0.5,
        right: pad + inner_w,
        bottom: bar_cy + bar_h * 0.5,
    };
    flyout.progress_bar_rect = bar_rect;
    if bar_interactive {
        let hit_bar = D2D_RECT_F {
            left: bar_rect.left - 4.0,
            top: 104.0 - 9.0,
            right: bar_rect.right + 4.0,
            bottom: 108.0 + 11.0,
        };
        flyout.hit_targets.push((hit_bar, MusicFlyoutAction::SeekBar));
    }

    let track_brush = surface.cache.borrow_mut().solid(ctx, palette.bar_track)?;
    unsafe {
        ctx.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT { rect: bar_rect, radiusX: bar_radius, radiusY: bar_radius },
            &track_brush,
        );
        if bar_a > 0.02 && !flyout.scrubbing {
            if let Some(hf) = flyout.hover_bar_frac {
                let hover_w = (inner_w * hf.clamp(0.0, 1.0)).max(bar_h).min(inner_w);
                let hover_fill = D2D1_COLOR_F {
                    r: palette.text_primary.r,
                    g: palette.text_primary.g,
                    b: palette.text_primary.b,
                    a: 0.22 * bar_a,
                };
                if let Ok(hover_brush) = surface.cache.borrow_mut().dynamic_solid(ctx, hover_fill) {
                    ctx.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: bar_rect.left,
                                top: bar_rect.top,
                                right: bar_rect.left + hover_w,
                                bottom: bar_rect.bottom,
                            },
                            radiusX: bar_radius,
                            radiusY: bar_radius,
                        },
                        &hover_brush,
                    );
                }
            }
        }
        if progress > 0.0 {
            let fill_w = (inner_w * progress).max(bar_h).min(inner_w);
            ctx.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: bar_rect.left,
                        top: bar_rect.top,
                        right: bar_rect.left + fill_w,
                        bottom: bar_rect.bottom,
                    },
                    radiusX: bar_radius,
                    radiusY: bar_radius,
                },
                &accent_brush,
            );
        }
        if bar_t > 0.02 {
            let thumb_x = (bar_rect.left + inner_w * progress).clamp(bar_rect.left, bar_rect.right);
            let halo_r = (9.0 * bar_t).max(0.1);
            let thumb_r = (5.8 * bar_t).max(0.1);
            let halo_color = D2D1_COLOR_F {
                r: music_palette.accent.r,
                g: music_palette.accent.g,
                b: music_palette.accent.b,
                a: 0.34 * bar_a,
            };
            if let Ok(halo_brush) = surface.cache.borrow_mut().dynamic_solid(ctx, halo_color) {
                ctx.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F { x: thumb_x, y: bar_cy },
                        radiusX: halo_r,
                        radiusY: halo_r,
                    },
                    &halo_brush,
                );
            }
            let thumb_brush = surface.cache.borrow_mut().dynamic_solid(
                ctx,
                D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.99 * bar_a },
            )?;
            let thumb_ellipse = D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: thumb_x, y: bar_cy },
                radiusX: thumb_r,
                radiusY: thumb_r,
            };
            ctx.FillEllipse(&thumb_ellipse, &thumb_brush);
            if !is_dark {
                if let Ok(ring_b) = surface.cache.borrow_mut().dynamic_solid(
                    ctx,
                    D2D1_COLOR_F { a: music_palette.accent.a * 0.85 * bar_a, ..music_palette.accent },
                ) {
                    ctx.DrawEllipse(&thumb_ellipse, &ring_b, 1.5, None);
                }
            }
        }
    }

    if bar_a > 0.03 {
        if let Some(tip_frac) = if flyout.scrubbing {
            Some(flyout.scrub_frac)
        } else {
            flyout.hover_bar_frac
        } {
            let tip_frac = tip_frac.clamp(0.0, 1.0);
            let tip_ms = fraction_to_seek_ms(tip_frac, start_ms, end_ms);
            let tip_label = format_duration_ms(tip_ms);
            let tip_w = 42.0;
            let tip_h = 18.0;
            let raw_cx = bar_rect.left + inner_w * tip_frac;
            let tip_l = (raw_cx - tip_w * 0.5).clamp(pad, (w - pad - tip_w).max(pad));
            let tip_rect = D2D_RECT_F {
                left: tip_l,
                top: bar_cy - 10.0 - tip_h,
                right: tip_l + tip_w,
                bottom: bar_cy - 10.0,
            };
            let tip_scale = (0.85 + 0.15 * bar_t).clamp(0.6, 1.15);
            let tip_dy = (1.0 - bar_t) * 4.0;
            let mut tip_prev_tf = Matrix3x2::identity();
            let tip_rr = D2D1_ROUNDED_RECT { rect: tip_rect, radiusX: 5.0, radiusY: 5.0 };
            unsafe {
                ctx.GetTransform(&mut tip_prev_tf);
                ctx.SetTransform(&mul_matrix3x2(
                    scale_around_matrix(
                        (tip_rect.left + tip_rect.right) * 0.5,
                        tip_rect.bottom,
                        tip_scale,
                        0.0,
                        tip_dy,
                    ),
                    tip_prev_tf,
                ));
            }
            let tip_bg = surface.cache.borrow_mut().dynamic_solid(
                ctx,
                if is_dark {
                    D2D1_COLOR_F { r: 0.08, g: 0.10, b: 0.14, a: 0.88 * bar_a }
                } else {
                    D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.96 * bar_a }
                },
            )?;
            unsafe { ctx.FillRoundedRectangle(&tip_rr, &tip_bg) };
            let tip_border = surface.cache.borrow_mut().dynamic_solid(
                ctx,
                D2D1_COLOR_F { a: music_palette.accent.a * bar_a, ..music_palette.accent },
            )?;
            unsafe { ctx.DrawRoundedRectangle(&tip_rr, &tip_border, 1.0, None) };
            let tip_text = surface.cache.borrow_mut().dynamic_solid(
                ctx,
                if is_dark {
                    D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.98 * bar_a }
                } else {
                    D2D1_COLOR_F { r: 0.08, g: 0.10, b: 0.14, a: 0.96 * bar_a }
                },
            )?;
            gfx.draw_cached_text(ctx, &tip_label, 10.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, Some(DWRITE_TEXT_ALIGNMENT_CENTER), tip_rect, &tip_text);
            unsafe {
                ctx.SetTransform(&tip_prev_tf);
            }
        }
    }

    let elapsed_s = if state.media.active { format_duration_ms(pos_ms) } else { "0:00".to_string() };
    let total_s = if state.media.active && end_ms > 0 { format_duration_ms(end_ms) } else { "--:--".to_string() };
    gfx.draw_cached_text(
        ctx,
        &elapsed_s,
        10.5,
        DWRITE_FONT_WEIGHT_NORMAL,
        Some(DWRITE_TEXT_ALIGNMENT_LEADING),
        D2D_RECT_F { left: pad, top: 112.0, right: pad + 70.0, bottom: 127.0 },
        if flyout.scrubbing { &accent_brush } else { &muted_brush },
    );
    gfx.draw_cached_text(
        ctx,
        &total_s,
        10.5,
        DWRITE_FONT_WEIGHT_NORMAL,
        Some(DWRITE_TEXT_ALIGNMENT_TRAILING),
        D2D_RECT_F { left: w - pad - 70.0, top: 112.0, right: w - pad, bottom: 127.0 },
        &muted_brush,
    );
    pop_stagger_layer(ctx, bar_pushed);

    // 3. Transport controls + Taskbar Lyrics pill toggle (staggered entrance + spring hover/tap)
    let ctrl_pushed = push_stagger_layer(ctx, w, h, stagger_ctrl_p, stagger_ctrl_a);
    let ctrl_cy = 154.0;
    let play_r = 20.0;
    let play_cx = w * 0.5 - 38.0;
    let side_size = 34.0;

    let prev_rect = D2D_RECT_F {
        left: play_cx - play_r - 12.0 - side_size,
        top: ctrl_cy - side_size * 0.5,
        right: play_cx - play_r - 12.0,
        bottom: ctrl_cy + side_size * 0.5,
    };
    let play_rect = D2D_RECT_F {
        left: play_cx - play_r,
        top: ctrl_cy - play_r,
        right: play_cx + play_r,
        bottom: ctrl_cy + play_r,
    };
    let next_rect = D2D_RECT_F {
        left: play_cx + play_r + 12.0,
        top: ctrl_cy - side_size * 0.5,
        right: play_cx + play_r + 12.0 + side_size,
        bottom: ctrl_cy + side_size * 0.5,
    };

    // Transport buttons use iOS 26 Liquid Glass capsules (`draw_ios_capsule_button`).

    // Prev button (iOS Liquid Glass circle + directional click nudge)
    let prev_hovered = flyout.hovered_action == Some(MusicFlyoutAction::Previous);
    let prev_pressed = flyout.pressed_action == Some(MusicFlyoutAction::Previous);
    let prev_dx = flyout.prev_nudge.value.clamp(-6.0, 6.0);
    with_rect_scale(ctx, prev_rect, prev_scale, || {
        draw_ios_capsule_button_cached(ctx, Some(&surface.cache), prev_rect, prev_hovered, prev_pressed, None, is_dark);
        let mut ir = inset_rect(prev_rect, 8.0);
        ir.left += prev_dx;
        ir.right += prev_dx;
        draw_prev_icon_cached(ctx, Some(&surface.cache), ir, &palette.text_primary);
    });
    flyout.hit_targets.push((prev_rect, MusicFlyoutAction::Previous));

    // Play/Pause button (iOS Liquid Glass accent orb + smooth glyph cross-morph)
    let play_hovered = flyout.hovered_action == Some(MusicFlyoutAction::TogglePlayPause);
    let play_pressed = flyout.pressed_action == Some(MusicFlyoutAction::TogglePlayPause);
    let pp = flyout.play_pause_morph.value.clamp(0.0, 1.0);
    with_rect_scale(ctx, play_rect, play_scale, || {
        draw_ios_capsule_button_cached(
            ctx,
            Some(&surface.cache),
            play_rect,
            play_hovered,
            play_pressed,
            Some(music_palette.accent),
            is_dark,
        );
        let p_cx = (play_rect.left + play_rect.right) * 0.5;
        let p_cy = (play_rect.top + play_rect.bottom) * 0.5;
        if pp > 0.04 {
            let pause_s = (0.55 + 0.45 * pp).clamp(0.4, 1.15);
            let pause_rot = (1.0 - pp) * -18.0;
            let pause_col = D2D1_COLOR_F {
                a: music_palette.accent_fg.a * pp,
                ..music_palette.accent_fg
            };
            let mut old_tf = Matrix3x2::identity();
            unsafe {
                ctx.GetTransform(&mut old_tf);
                let local = mul_matrix3x2(
                    scale_around_matrix(p_cx, p_cy, pause_s, 0.0, 0.0),
                    Matrix3x2::rotation(pause_rot, p_cx, p_cy),
                );
                ctx.SetTransform(&mul_matrix3x2(local, old_tf));
            }
            draw_pause_icon_cached(ctx, Some(&surface.cache), inset_rect(play_rect, 11.0), &pause_col);
            unsafe { ctx.SetTransform(&old_tf) };
        }
        if pp < 0.96 {
            let inv = 1.0 - pp;
            let play_s = (0.55 + 0.45 * inv).clamp(0.4, 1.15);
            let play_rot = pp * 18.0;
            let play_col = D2D1_COLOR_F {
                a: music_palette.accent_fg.a * inv,
                ..music_palette.accent_fg
            };
            let mut old_tf = Matrix3x2::identity();
            unsafe {
                ctx.GetTransform(&mut old_tf);
                let local = mul_matrix3x2(
                    scale_around_matrix(p_cx, p_cy, play_s, 0.0, 0.0),
                    Matrix3x2::rotation(play_rot, p_cx, p_cy),
                );
                ctx.SetTransform(&mul_matrix3x2(local, old_tf));
            }
            draw_play_icon_cached(ctx, Some(&surface.cache), inset_rect(play_rect, 10.0), &play_col);
            unsafe { ctx.SetTransform(&old_tf) };
        }
    });
    flyout.hit_targets.push((play_rect, MusicFlyoutAction::TogglePlayPause));

    // Next button (iOS Liquid Glass circle + directional click nudge)
    let next_hovered = flyout.hovered_action == Some(MusicFlyoutAction::Next);
    let next_pressed = flyout.pressed_action == Some(MusicFlyoutAction::Next);
    let next_dx = flyout.next_nudge.value.clamp(-6.0, 6.0);
    with_rect_scale(ctx, next_rect, next_scale, || {
        draw_ios_capsule_button_cached(ctx, Some(&surface.cache), next_rect, next_hovered, next_pressed, None, is_dark);
        let mut ir = inset_rect(next_rect, 8.0);
        ir.left += next_dx;
        ir.right += next_dx;
        draw_next_icon_cached(ctx, Some(&surface.cache), ir, &palette.text_primary);
    });
    flyout.hit_targets.push((next_rect, MusicFlyoutAction::Next));

    // Taskbar Lyrics On/Off toggle pill — draw each dynamic_solid sequentially (never hold two!)
    // so text never collides with fill color.
    let lyrics_on = state.config.music.show_lyrics_on_taskbar;
    let toggle_rect = D2D_RECT_F {
        left: w - pad - 92.0,
        top: ctrl_cy - 14.0,
        right: w - pad,
        bottom: ctrl_cy + 14.0,
    };
    let toggle_hovered = flyout.hovered_action == Some(MusicFlyoutAction::ToggleTaskbarLyrics);
    let tf = flyout.lyrics_toggle_fill.value.clamp(0.0, 1.0);
    let off_col = if toggle_hovered { palette.button_hover_bg } else { palette.button_bg };
    let on_bg = D2D1_COLOR_F {
        a: (music_palette.lyric_active_bg.a + 0.06).clamp(0.18, 0.30),
        ..music_palette.lyric_active_bg
    };
    let toggle_col = lerp_color(off_col, on_bg, tf);
    let bright_accent = if is_dark {
        lerp_color(
            music_palette.accent,
            D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
            0.55,
        )
    } else {
        music_palette.accent
    };
    let pill_text_col = lerp_color(palette.text_secondary, bright_accent, tf);
    let pill_label = if lyrics_on {
        i18n::music_lyrics_on(lang)
    } else {
        i18n::music_lyrics_off(lang)
    };
    with_rect_scale(ctx, toggle_rect, lyrics_pill_scale, || {
        let rr = D2D1_ROUNDED_RECT { rect: toggle_rect, radiusX: 14.0, radiusY: 14.0 };
        if let Ok(fill_b) = surface.cache.borrow_mut().dynamic_solid(ctx, toggle_col) {
            unsafe { ctx.FillRoundedRectangle(&rr, &fill_b) };
        }
        if tf > 0.02 || toggle_hovered {
            let b_col = if tf > 0.02 {
                lerp_color(palette.flyout_border, music_palette.accent, tf)
            } else {
                palette.flyout_border
            };
            if let Ok(b) = surface.cache.borrow_mut().dynamic_solid(ctx, b_col) {
                unsafe { ctx.DrawRoundedRectangle(&rr, &b, 1.0, None) };
            }
        }
        if let Ok(text_b) = surface.cache.borrow_mut().dynamic_solid(ctx, pill_text_col) {
            gfx.draw_cached_text(
                ctx,
                pill_label,
                11.0,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                Some(DWRITE_TEXT_ALIGNMENT_CENTER),
                toggle_rect,
                &text_b,
            );
        }
    });
    flyout.hit_targets.push((toggle_rect, MusicFlyoutAction::ToggleTaskbarLyrics));
    pop_stagger_layer(ctx, ctrl_pushed);

    // 4. Synced Lyrics Card (staggered entrance)
    let card_pushed = push_stagger_layer(ctx, w, h, stagger_card_p, stagger_card_a);
    let card_rect = D2D_RECT_F {
        left: pad,
        top: 186.0,
        right: w - pad,
        bottom: h - pad,
    };
    let lyrics_card_fill = if is_dark {
        D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.075 }
    } else {
        D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.62 }
    };
    draw_liquid_glass_rect_cached(
        ctx,
        Some(&surface.cache),
        card_rect,
        16.0,
        Some(lyrics_card_fill),
        Some(if is_dark {
            D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.14 }
        } else {
            palette.card_border
        }),
        true,
        0.0,
        None,
        is_dark,
    );

    let has_synced = state.media.active && state.lyrics.has_synced_for(&state.media.thumbnail_key);
    let matches_track = state.media.active && state.lyrics.track_key == state.media.thumbnail_key;

    let section_label = if !state.media.active {
        i18n::music_section_lyrics(lang)
    } else if has_synced {
        i18n::music_section_synced(lang)
    } else if matches_track && state.lyrics.status == LyricsLoadStatus::Loading {
        i18n::music_section_fetching(lang)
    } else if matches_track {
        match state.lyrics.lyrics.as_ref() {
            Some(l) if l.instrumental => i18n::music_section_instrumental(lang),
            Some(l) if !l.plain.is_empty() => i18n::music_section_plain(lang),
            _ => i18n::music_section_lyrics(lang),
        }
    } else {
        i18n::music_section_lyrics(lang)
    };

    draw_lyrics_icon_cached(
        ctx,
        Some(&surface.cache),
        D2D_RECT_F {
            left: card_rect.left + 12.0,
            top: card_rect.top + 10.5,
            right: card_rect.left + 23.0,
            bottom: card_rect.top + 21.5,
        },
        &palette.text_muted,
    );
    gfx.draw_cached_text(
        ctx,
        section_label,
        10.5,
        DWRITE_FONT_WEIGHT_SEMI_BOLD,
        None,
        D2D_RECT_F {
            left: card_rect.left + 28.0,
            top: card_rect.top + 8.0,
            right: card_rect.right - 12.0,
            bottom: card_rect.top + 24.0,
        },
        &muted_brush,
    );

    let vp = D2D_RECT_F {
        left: card_rect.left + 10.0,
        top: card_rect.top + 28.0,
        right: card_rect.right - 10.0,
        bottom: card_rect.bottom - 10.0,
    };
    let vp_h = (vp.bottom - vp.top).max(1.0);
    let vp_w = (vp.right - vp.left).max(1.0);

    if has_synced {
        let parsed = state.lyrics.lyrics.as_ref().unwrap();
        let active_idx = parsed
            .active_line_at(pos_ms, state.config.music.lyric_offset_ms)
            .map(|a| a.index);

        let line_pad_x = 8.0;
        let text_max_w = (vp_w - line_pad_x * 2.0).max(10.0);
        let gap_y = 8.0;

        let cache_key = (
            state.media.thumbnail_key.clone(),
            parsed.synced.len(),
            text_max_w.round() as i32,
            true,
        );
        if flyout.cached_lyrics_key != cache_key {
            let active_fmt = gfx.create_wrapped_text_format(13.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING)?;
            let normal_fmt = gfx.create_wrapped_text_format(12.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING)?;
            flyout.cached_synced.clear();
            flyout.cached_plain.clear();
            let mut cursor_y = 4.0f32;
            for line in &parsed.synced {
                let text = if line.text.trim().is_empty() { "♪" } else { line.text.as_str() };
                let (layout_active, h_active) = gfx.measure_wrapped_text_layout(text, &active_fmt, text_max_w)?;
                let (layout_normal, h_normal) = gfx.measure_wrapped_text_layout(text, &normal_fmt, text_max_w)?;
                let row_h = h_active.max(h_normal) + 6.0;
                flyout.cached_synced.push((cursor_y, row_h, layout_active, layout_normal));
                cursor_y += row_h + gap_y;
            }
            flyout.cached_lyrics_key = cache_key;
        }

        let mut active_center_y = None;
        let mut content_h = 4.0f32;
        if let Some((last_y, last_h, _, _)) = flyout.cached_synced.last() {
            content_h = last_y + last_h + gap_y;
        }
        if let Some(idx) = active_idx {
            if let Some((y, row_h, _, _)) = flyout.cached_synced.get(idx) {
                active_center_y = Some(y + row_h * 0.5);
            }
        }
        flyout.max_scroll_y = (content_h - vp_h).max(0.0);

        if !flyout.is_manual_scrolling() {
            flyout.target_scroll_y = active_center_y
                .map(|cy| (cy - vp_h * 0.44).clamp(0.0, flyout.max_scroll_y))
                .unwrap_or(0.0);
        }
        flyout.target_scroll_y = flyout.target_scroll_y.clamp(0.0, flyout.max_scroll_y);
        flyout.scroll_spring.set_target(flyout.target_scroll_y);
        if flyout.scroll_spring.step(dt) {
            scroll_settling = true;
        }
        flyout.scroll_y = flyout.scroll_spring.value.clamp(0.0, flyout.max_scroll_y);

        // Track active synced lyric pill in content coordinates (`layoutId` shared glide)
        if let Some(idx) = active_idx {
            if let Some((y, row_h, _, _)) = flyout.cached_synced.get(idx) {
                let target_pill = D2D_RECT_F {
                    left: vp.left,
                    top: *y,
                    right: vp.right,
                    bottom: y + row_h,
                };
                if flyout.last_active_lyric_idx != Some(idx) || !flyout.active_lyric_pill.is_initialized() {
                    flyout.last_active_lyric_idx = Some(idx);
                    flyout.active_lyric_pill.set_target(target_pill);
                }
            }
        } else {
            flyout.last_active_lyric_idx = None;
        }
        if flyout.active_lyric_pill.step(dt) {
            scroll_settling = true;
        }

        let active_bg = surface.cache.borrow_mut().solid(ctx, music_palette.lyric_active_bg)?;
        let active_hover_color = D2D1_COLOR_F {
            r: music_palette.lyric_active_bg.r,
            g: music_palette.lyric_active_bg.g,
            b: music_palette.lyric_active_bg.b,
            a: (music_palette.lyric_active_bg.a + 0.14).min(1.0),
        };
        let active_hover_bg = surface.cache.borrow_mut().solid(ctx, active_hover_color)?;
        let is_light_theme = state.theme == crate::platform::theme::ResolvedTheme::Light;
        let hover_pill_color = if is_light_theme {
            D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.06 }
        } else {
            D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.09 }
        };
        let hover_bg = surface.cache.borrow_mut().solid(ctx, hover_pill_color)?;

        unsafe {
            ctx.PushAxisAlignedClip(&vp, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            // Draw gliding active lyric highlight pill once behind text lines
            if active_idx.is_some() && flyout.active_lyric_pill.is_initialized() {
                let p = flyout.active_lyric_pill.current();
                let pill_rect = D2D_RECT_F {
                    left: p.left,
                    top: vp.top + p.top - flyout.scroll_y,
                    right: p.right,
                    bottom: vp.top + p.bottom - flyout.scroll_y,
                };
                if pill_rect.bottom >= vp.top - 12.0 && pill_rect.top <= vp.bottom + 12.0 {
                    let active_is_hov = matches!(
                        (active_idx, flyout.hovered_action),
                        (Some(a), Some(MusicFlyoutAction::SeekLyric { index, .. })) if index == a
                    );
                    ctx.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT { rect: pill_rect, radiusX: 10.0, radiusY: 10.0 },
                        if active_is_hov { &active_hover_bg } else { &active_bg },
                    );
                }
            }
            for (idx, (y, row_h, layout_active, layout_normal)) in flyout.cached_synced.iter().enumerate() {
                let top = vp.top + y - flyout.scroll_y;
                let bottom = top + row_h;
                if bottom < vp.top - 10.0 || top > vp.bottom + 10.0 {
                    continue;
                }
                let hit_top = top.max(vp.top);
                let hit_bottom = bottom.min(vp.bottom);
                if hit_bottom > hit_top {
                    let target_ms = lyric_seek_target_ms(
                        parsed.synced[idx].time_ms,
                        parsed.offset_ms,
                        state.config.music.lyric_offset_ms,
                        end_ms,
                    );
                    flyout.hit_targets.push((
                        D2D_RECT_F {
                            left: vp.left,
                            top: hit_top,
                            right: vp.right,
                            bottom: hit_bottom,
                        },
                        MusicFlyoutAction::SeekLyric {
                            index: idx,
                            target_ms,
                        },
                    ));
                }
                let is_active = Some(idx) == active_idx;
                let is_hovered = matches!(
                    flyout.hovered_action,
                    Some(MusicFlyoutAction::SeekLyric { index, .. }) if index == idx
                );
                if !is_active && is_hovered {
                    let pill = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: vp.left,
                            top,
                            right: vp.right,
                            bottom,
                        },
                        radiusX: 10.0,
                        radiusY: 10.0,
                    };
                    ctx.FillRoundedRectangle(&pill, &hover_bg);
                }
                ctx.DrawTextLayout(
                    D2D_POINT_2F {
                        x: vp.left + line_pad_x,
                        y: top + 3.0,
                    },
                    if is_active { layout_active } else { layout_normal },
                    if is_active || is_hovered { &primary_brush } else { &secondary_brush },
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
            ctx.PopAxisAlignedClip();
        }
    } else if matches_track && state.lyrics.lyrics.as_ref().map(|l| !l.plain.is_empty()).unwrap_or(false) {
        let plain = &state.lyrics.lyrics.as_ref().unwrap().plain;
        let text_max_w = (vp_w - 16.0).max(10.0);
        let cache_key = (
            state.media.thumbnail_key.clone(),
            plain.len(),
            text_max_w.round() as i32,
            false,
        );
        if flyout.cached_lyrics_key != cache_key {
            let normal_fmt = gfx.create_wrapped_text_format(12.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING)?;
            flyout.cached_synced.clear();
            flyout.cached_plain.clear();
            let mut cursor_y = 4.0f32;
            for line in plain {
                let text = if line.is_empty() { " " } else { line.as_str() };
                let (layout, h_line) = gfx.measure_wrapped_text_layout(text, &normal_fmt, text_max_w)?;
                flyout.cached_plain.push((cursor_y, h_line, layout));
                cursor_y += h_line + 5.0;
            }
            flyout.cached_lyrics_key = cache_key;
        }
        let content_h = flyout
            .cached_plain
            .last()
            .map(|(y, h, _)| y + h + 5.0)
            .unwrap_or(4.0);
        flyout.max_scroll_y = (content_h - vp_h).max(0.0);
        flyout.target_scroll_y = flyout.target_scroll_y.clamp(0.0, flyout.max_scroll_y);
        flyout.scroll_spring.set_target(flyout.target_scroll_y);
        if flyout.scroll_spring.step(dt) {
            scroll_settling = true;
        }
        flyout.scroll_y = flyout.scroll_spring.value.clamp(0.0, flyout.max_scroll_y);
        unsafe {
            ctx.PushAxisAlignedClip(&vp, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            for (y, h_line, layout) in &flyout.cached_plain {
                let top = vp.top + y - flyout.scroll_y;
                if top + h_line < vp.top || top > vp.bottom {
                    continue;
                }
                ctx.DrawTextLayout(
                    D2D_POINT_2F { x: vp.left + 8.0, y: top },
                    layout,
                    &secondary_brush,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
            ctx.PopAxisAlignedClip();
        }
    } else {
        flyout.max_scroll_y = 0.0;
        flyout.scroll_y = 0.0;
        flyout.target_scroll_y = 0.0;
        let msg = if !state.media.active {
            i18n::music_empty_idle(lang)
        } else if matches_track && state.lyrics.status == LyricsLoadStatus::Loading {
            i18n::music_empty_loading(lang)
        } else if matches_track && state.lyrics.lyrics.as_ref().map(|l| l.instrumental).unwrap_or(false) {
            i18n::music_empty_instrumental(lang)
        } else {
            i18n::music_empty_none(lang)
        };
        let msg_fmt = gfx.create_wrapped_text_format(12.5, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER)?;
        if let Ok((layout, lh)) = gfx.measure_wrapped_text_layout(msg, &msg_fmt, vp_w - 20.0) {
            let ty = vp.top + (vp_h - lh) * 0.45;
            unsafe {
                ctx.DrawTextLayout(
                    D2D_POINT_2F { x: vp.left + 10.0, y: ty },
                    &layout,
                    &muted_brush,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
        }
    }

    pop_stagger_layer(ctx, card_pushed);

    // 5. Right Wing inside unified sheet: Apple Live Spectrum Visualizer + iOS Control Center Volume Capsule
    if show_wing {
        render_audio_wing(
            gfx,
            &surface.cache,
            ctx,
            wing_panel_rect,
            wing_w,
            h,
            music_palette,
            &palette,
            audio_viz,
            flyout,
            mute_scale,
            lang,
            is_dark,
            state.media.active,
        );
    }

    // ONE crisp outer specular glass rim around the unified card matching DWMWCP_ROUND (8.0 DIP).
    draw_liquid_glass_rect_cached(
        ctx,
        Some(&surface.cache),
        full_panel_rect,
        FLYOUT_CORNER_RADIUS,
        None,
        if state.media.active {
            Some(music_palette.border_tint)
        } else if !is_dark {
            Some(palette.flyout_border)
        } else {
            None
        },
        true,
        0.0,
        None,
        is_dark,
    );

    // Expanding tactile specular ripple ring on button clicks, clipped strictly to the flyout frame.
    if let Some((r, p, accent_tinted)) = flyout.click_ripple {
        let rw = (r.right - r.left).max(1.0);
        let rh = (r.bottom - r.top).max(1.0);
        unsafe {
            ctx.PushAxisAlignedClip(&full_panel_rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
        draw_click_ripple_cached(
            ctx,
            &surface.cache,
            r,
            capsule_radius(rw, rh),
            p,
            accent_tinted.then_some(music_palette.accent),
        );
        unsafe {
            ctx.PopAxisAlignedClip();
        }
    }

    unsafe {
        ctx.SetTransform(&Matrix3x2::identity());
        ctx.EndDraw(None, None)?;
    }
    if commit {
        surface.present(&gfx.dcomp_device)?;
    } else {
        surface.present_without_commit()?;
    }
    Ok(scroll_settling || flyout.is_animating(now))
}

fn push_stagger_layer(
    ctx: &windows::Win32::Graphics::Direct2D::ID2D1DeviceContext,
    w: f32,
    h: f32,
    progress: f32,
    opacity: f32,
) -> Option<Matrix3x2> {
    if (progress - 1.0).abs() < 0.001 && opacity >= 0.999 {
        return None;
    }
    let mut prev_tf = Matrix3x2::identity();
    let dy = (1.0 - progress) * 12.0;
    let params = D2D1_LAYER_PARAMETERS1 {
        contentBounds: D2D_RECT_F { left: 0.0, top: 0.0, right: w, bottom: h },
        geometricMask: ManuallyDrop::new(None),
        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        maskTransform: Matrix3x2::identity(),
        opacity: opacity.clamp(0.0, 1.0),
        opacityBrush: ManuallyDrop::new(None),
        layerOptions: D2D1_LAYER_OPTIONS1_NONE,
    };
    unsafe {
        ctx.GetTransform(&mut prev_tf);
        ctx.PushLayer(&params, None);
        ctx.SetTransform(&mul_matrix3x2(Matrix3x2::translation(0.0, dy), prev_tf));
    }
    drop(ManuallyDrop::into_inner(params.geometricMask));
    drop(ManuallyDrop::into_inner(params.opacityBrush));
    Some(prev_tf)
}

fn pop_stagger_layer(
    ctx: &windows::Win32::Graphics::Direct2D::ID2D1DeviceContext,
    saved: Option<Matrix3x2>,
) {
    if let Some(prev_tf) = saved {
        unsafe {
            ctx.SetTransform(&prev_tf);
            ctx.PopLayer();
        }
    }
}

fn with_rect_scale<F: FnOnce()>(
    ctx: &windows::Win32::Graphics::Direct2D::ID2D1DeviceContext,
    rect: D2D_RECT_F,
    scale: f32,
    draw: F,
) {
    if (scale - 1.0).abs() < 0.001 {
        draw();
        return;
    }
    let mut prev_tf = Matrix3x2::identity();
    let local = scale_around_matrix(
        (rect.left + rect.right) * 0.5,
        (rect.top + rect.bottom) * 0.5,
        scale,
        0.0,
        0.0,
    );
    unsafe {
        ctx.GetTransform(&mut prev_tf);
        ctx.SetTransform(&mul_matrix3x2(local, prev_tf));
    }
    draw();
    unsafe {
        ctx.SetTransform(&prev_tf);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_audio_wing(
    gfx: &GraphicsContext,
    cache: &RefCell<D2DCache>,
    ctx: &ID2D1DeviceContext,
    wing_rect: D2D_RECT_F,
    wing_w: f32,
    h: f32,
    music_palette: &DynamicMusicPalette,
    palette: &ThemePalette,
    audio_viz: AudioVizSnapshot,
    flyout: &mut MusicFlyoutState,
    mute_scale: f32,
    lang: Language,
    is_dark: bool,
    media_active: bool,
) {
    // 1. Subtle right-side album-accent ambient wash + translucent glass divider seam (single unified sheet).
    let wing_geo_opt = cache
        .borrow_mut()
        .asymmetric_pill_geo(ctx, wing_rect, 0.0, FLYOUT_CORNER_RADIUS)
        .ok();
    let ambient_stops = [
        D2D1_GRADIENT_STOP {
            position: 0.0,
            color: D2D1_COLOR_F {
                r: music_palette.accent.r,
                g: music_palette.accent.g,
                b: music_palette.accent.b,
                a: if is_dark { 0.14 } else { 0.10 },
            },
        },
        D2D1_GRADIENT_STOP {
            position: 0.65,
            color: D2D1_COLOR_F {
                r: music_palette.accent_secondary.r,
                g: music_palette.accent_secondary.g,
                b: music_palette.accent_secondary.b,
                a: 0.0,
            },
        },
    ];
    let amb_brush_opt = cache
        .borrow_mut()
        .linear_gradient(
            ctx,
            &ambient_stops,
            D2D_POINT_2F { x: wing_rect.left, y: wing_rect.top },
            D2D_POINT_2F { x: wing_rect.right, y: wing_rect.bottom * 0.72 },
            1.0,
        )
        .ok();
    if let (Some(ref geo), Some(ref amb_brush)) = (&wing_geo_opt, &amb_brush_opt) {
        unsafe { ctx.FillGeometry(geo, amb_brush, None) };
    }

    // Subtle album-accent luminance glow along the vertical divider seam (`x = wing_rect.left`).
    let seam_x = wing_rect.left;
    if media_active {
        let glow_stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: D2D1_COLOR_F {
                    r: music_palette.accent.r,
                    g: music_palette.accent.g,
                    b: music_palette.accent.b,
                    a: 0.0,
                },
            },
            D2D1_GRADIENT_STOP {
                position: 0.42,
                color: D2D1_COLOR_F {
                    r: music_palette.accent.r,
                    g: music_palette.accent.g,
                    b: music_palette.accent.b,
                    a: if is_dark { 0.24 } else { 0.16 },
                },
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: D2D1_COLOR_F {
                    r: music_palette.accent_secondary.r,
                    g: music_palette.accent_secondary.g,
                    b: music_palette.accent_secondary.b,
                    a: 0.0,
                },
            },
        ];
        let seam_glow_opt = cache
            .borrow_mut()
            .linear_gradient(
                ctx,
                &glow_stops,
                D2D_POINT_2F { x: seam_x, y: 12.0 },
                D2D_POINT_2F { x: seam_x, y: (h - 12.0).max(16.0) },
                1.0,
            )
            .ok();
        if let Some(ref sg) = seam_glow_opt {
            unsafe {
                ctx.DrawLine(
                    D2D_POINT_2F { x: seam_x, y: 12.0 },
                    D2D_POINT_2F { x: seam_x, y: (h - 12.0).max(16.0) },
                    sg,
                    2.5,
                    None,
                );
            }
        }
    }

    // Crisp translucent vertical hairline glass divider separating Music panel & Sound Wing.
    let seam_col = if is_dark {
        D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.14 }
    } else {
        D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.10 }
    };
    let seam_brush_opt = cache.borrow_mut().solid(ctx, seam_col).ok();
    if let Some(ref sb) = seam_brush_opt {
        unsafe {
            ctx.DrawLine(
                D2D_POINT_2F { x: seam_x, y: 12.0 },
                D2D_POINT_2F { x: seam_x, y: (h - 12.0).max(16.0) },
                sb,
                1.0,
                None,
            );
        }
    }

    let pad_x = 12.0;
    let inner_l = wing_rect.left + pad_x;
    let inner_r = (wing_rect.right - pad_x).max(inner_l + 8.0);
    let inner_w = inner_r - inner_l;
    let cx = wing_rect.left + wing_w * 0.5;

    // 2. Top Section (y: 14..186): Apple Live Spectrum Visualizer
    let header_label = match lang {
        Language::Tr => "SES",
        Language::En => "AUDIO",
    };
    if let Ok(muted_brush) = cache.borrow_mut().solid(ctx, palette.text_muted) {
        gfx.draw_cached_text(
            ctx,
            header_label,
            9.5,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            Some(DWRITE_TEXT_ALIGNMENT_LEADING),
            D2D_RECT_F {
                left: inner_l,
                top: 14.0,
                right: inner_r - 10.0,
                bottom: 28.0,
            },
            &muted_brush,
        );
    }

    let bass_v = flyout.bass_glow.value.clamp(0.0, 1.0);
    let dot_r = 2.6 + 1.4 * bass_v;
    let dot_col = if (audio_viz.active || media_active) && !audio_viz.muted {
        D2D1_COLOR_F {
            r: music_palette.accent.r,
            g: music_palette.accent.g,
            b: music_palette.accent.b,
            a: (0.45 + 0.55 * bass_v).clamp(0.0, 1.0),
        }
    } else {
        D2D1_COLOR_F {
            r: palette.text_muted.r,
            g: palette.text_muted.g,
            b: palette.text_muted.b,
            a: 0.45,
        }
    };
    if let Ok(dot_brush) = cache.borrow_mut().dynamic_solid(ctx, dot_col) {
        unsafe {
            ctx.FillEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: inner_r - 4.0, y: 21.0 },
                    radiusX: dot_r,
                    radiusY: dot_r,
                },
                &dot_brush,
            );
        }
    }

    // Recessed frosted Dynamic Island stage + center-symmetrical floating capsule waveform
    let viz_top: f32 = 42.0;
    let viz_bot: f32 = 172.0;
    let viz_h = (viz_bot - viz_top).max(24.0);
    let viz_cy = (viz_top + viz_bot) * 0.5;
    let stage_rect = D2D_RECT_F {
        left: inner_l - 2.0,
        top: viz_top,
        right: inner_r + 2.0,
        bottom: viz_bot,
    };
    let stage_bg = if is_dark {
        D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.05 }
    } else {
        D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.05 }
    };
    let stage_rr = D2D1_ROUNDED_RECT {
        rect: stage_rect,
        radiusX: 14.0,
        radiusY: 14.0,
    };
    if let Ok(sb) = cache.borrow_mut().solid(ctx, stage_bg) {
        unsafe { ctx.FillRoundedRectangle(&stage_rr, &sb) };
    }
    if bass_v > 0.02 {
        let bloom_stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: D2D1_COLOR_F {
                    r: music_palette.accent.r,
                    g: music_palette.accent.g,
                    b: music_palette.accent.b,
                    a: 1.0,
                },
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: D2D1_COLOR_F {
                    r: music_palette.accent_secondary.r,
                    g: music_palette.accent_secondary.g,
                    b: music_palette.accent_secondary.b,
                    a: 0.0,
                },
            },
        ];
        if let Ok(rb) = cache.borrow_mut().radial_gradient(
            ctx,
            &bloom_stops,
            D2D_POINT_2F { x: cx, y: viz_cy },
            inner_w * 0.72,
            viz_h * 0.50,
            (0.26 * bass_v).clamp(0.0, 1.0),
        ) {
            unsafe { ctx.FillRoundedRectangle(&stage_rr, &rb) };
        }
    }

    // 6 luminous center-mirrored Apple Dynamic Island capsule bars
    let bar_count = 6usize;
    let gap = 4.5;
    let bar_w = ((inner_w - 8.0 - gap * (bar_count - 1) as f32) / bar_count as f32).clamp(3.2, 7.5);
    let total_bars_w = bar_w * bar_count as f32 + gap * (bar_count - 1) as f32;
    let bars_x0 = cx - total_bars_w * 0.5;
    let bar_max_h = (viz_h - 24.0).max(20.0);
    let bar_stops = [
        D2D1_GRADIENT_STOP { position: 0.0, color: music_palette.accent_secondary },
        D2D1_GRADIENT_STOP { position: 0.5, color: music_palette.accent },
        D2D1_GRADIENT_STOP { position: 1.0, color: music_palette.accent_secondary },
    ];
    let bar_grad_opt = cache
        .borrow_mut()
        .linear_gradient(
            ctx,
            &bar_stops,
            D2D_POINT_2F { x: cx, y: viz_cy - bar_max_h * 0.5 },
            D2D_POINT_2F { x: cx, y: viz_cy + bar_max_h * 0.5 },
            if audio_viz.muted { 0.35 } else { 0.98 },
        )
        .ok();
    let cap_brush_opt = cache
        .borrow_mut()
        .solid(
            ctx,
            D2D1_COLOR_F {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: if audio_viz.muted { 0.14 } else { 0.38 },
            },
        )
        .ok();

    for i in 0..bar_count {
        let bx = bars_x0 + i as f32 * (bar_w + gap);
        let r = bar_w * 0.5;
        let level = flyout.viz_bars[i].value.clamp(0.10, 1.0);
        let fill_h = (bar_max_h * level).max(bar_w * 1.4);
        let top_y = viz_cy - fill_h * 0.5;
        let bot_y = viz_cy + fill_h * 0.5;
        let fill_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: bx,
                top: top_y,
                right: bx + bar_w,
                bottom: bot_y,
            },
            radiusX: r,
            radiusY: r,
        };
        if let Some(ref bg) = bar_grad_opt {
            unsafe { ctx.FillRoundedRectangle(&fill_rr, bg) };
        }
        if let Some(ref cb) = cap_brush_opt {
            unsafe {
                ctx.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F { x: bx + r, y: top_y + r },
                        radiusX: r * 0.65,
                        radiusY: r * 0.55,
                    },
                    cb,
                );
            }
        }
    }

    // Subtle hairline divider between visualizer and volume capsule
    let div_col = if is_dark {
        D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.08 }
    } else {
        D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.08 }
    };
    if let Ok(div_brush) = cache.borrow_mut().solid(ctx, div_col) {
        unsafe {
            ctx.DrawLine(
                D2D_POINT_2F { x: inner_l + 4.0, y: 186.0 },
                D2D_POINT_2F { x: inner_r - 4.0, y: 186.0 },
                &div_brush,
                1.0,
                None,
            );
        }
    }

    // 3. Bottom Section (y: 196..h-14): Apple iOS Control Center Vertical Volume Capsule
    let vol_cap_w = inner_w.clamp(38.0, 56.0);
    let vol_l = cx - vol_cap_w * 0.5;
    let vol_r = vol_l + vol_cap_w;
    let vol_top = 198.0;
    let mute_btn_size = 30.0;
    let mute_btn_top = (h - 14.0 - mute_btn_size).max(vol_top + 70.0);
    let vol_bot = (mute_btn_top - 8.0).max(vol_top + 60.0);
    let vol_rect = D2D_RECT_F {
        left: vol_l,
        top: vol_top,
        right: vol_r,
        bottom: vol_bot,
    };
    let vol_radius = 16.0_f32.min(vol_cap_w * 0.5);
    let vol_rr = D2D1_ROUNDED_RECT {
        rect: vol_rect,
        radiusX: vol_radius,
        radiusY: vol_radius,
    };

    flyout.volume_bar_rect = vol_rect;
    flyout.hit_targets.push((vol_rect, MusicFlyoutAction::VolumeSlider));

    let vol_hovered = flyout.hovered_action == Some(MusicFlyoutAction::VolumeSlider) || flyout.volume_scrubbing;
    let vol_track_col = if is_dark {
        D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: if vol_hovered { 0.14 } else { 0.10 } }
    } else {
        D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: if vol_hovered { 0.12 } else { 0.08 } }
    };
    if let Ok(vb) = cache.borrow_mut().dynamic_solid(ctx, vol_track_col) {
        unsafe { ctx.FillRoundedRectangle(&vol_rr, &vb) };
    }

    // Bottom-to-top luminous volume fill clipped cleanly to capsule radius
    let vol_frac = flyout.volume_spring.value.clamp(0.0, 1.0);
    let vol_h = (vol_rect.bottom - vol_rect.top).max(1.0);
    if vol_frac > 0.005 {
        let fill_top = vol_rect.bottom - vol_h * vol_frac;
        let fill_op = if audio_viz.muted { 0.28 } else { 0.92 };
        let vol_stops = [
            D2D1_GRADIENT_STOP { position: 0.0, color: music_palette.accent_secondary },
            D2D1_GRADIENT_STOP { position: 1.0, color: music_palette.accent },
        ];
        if let Ok(vgrad) = cache.borrow_mut().linear_gradient(
            ctx,
            &vol_stops,
            D2D_POINT_2F { x: cx, y: vol_rect.top },
            D2D_POINT_2F { x: cx, y: vol_rect.bottom },
            fill_op,
        ) {
            let clip_rect = D2D_RECT_F {
                left: vol_rect.left,
                top: fill_top.max(vol_rect.top),
                right: vol_rect.right,
                bottom: vol_rect.bottom,
            };
            unsafe {
                ctx.PushAxisAlignedClip(&clip_rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                ctx.FillRoundedRectangle(&vol_rr, &vgrad);
                ctx.PopAxisAlignedClip();
            }
        }
    }

    // Subtle volume capsule rim
    let vol_rim_col = if vol_hovered {
        D2D1_COLOR_F {
            r: music_palette.accent.r,
            g: music_palette.accent.g,
            b: music_palette.accent.b,
            a: 0.55,
        }
    } else if is_dark {
        D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.14 }
    } else {
        D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.12 }
    };
    if let Ok(rb) = cache.borrow_mut().dynamic_solid(ctx, vol_rim_col) {
        unsafe { ctx.DrawRoundedRectangle(&vol_rr, &rb, 1.0, None) };
    }

    // Tiny percentage readout inside top of volume capsule
    let pct_text = if !audio_viz.volume_available {
        "--".to_string()
    } else if audio_viz.muted {
        "0%".to_string()
    } else {
        format!("{}%", (audio_viz.volume.clamp(0.0, 1.0) * 100.0).round() as u32)
    };
    let label_covered = audio_viz.volume_available && !audio_viz.muted && vol_frac >= 0.86;
    let pct_col = if label_covered {
        D2D1_COLOR_F {
            a: 0.96,
            ..music_palette.accent_fg
        }
    } else {
        D2D1_COLOR_F {
            r: palette.text_primary.r,
            g: palette.text_primary.g,
            b: palette.text_primary.b,
            a: if !audio_viz.volume_available || audio_viz.muted {
                0.45
            } else {
                0.85
            },
        }
    };
    if let Ok(pb) = cache.borrow_mut().dynamic_solid(ctx, pct_col) {
        gfx.draw_cached_text(
            ctx,
            &pct_text,
            9.5,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            Some(DWRITE_TEXT_ALIGNMENT_CENTER),
            D2D_RECT_F {
                left: vol_rect.left,
                top: vol_rect.top + 6.0,
                right: vol_rect.right,
                bottom: vol_rect.top + 20.0,
            },
            &pb,
        );
    }

    // Tactile mute toggle button directly beneath capsule
    let mute_rect = D2D_RECT_F {
        left: cx - mute_btn_size * 0.5,
        top: mute_btn_top,
        right: cx + mute_btn_size * 0.5,
        bottom: mute_btn_top + mute_btn_size,
    };
    let mute_hovered = flyout.hovered_action == Some(MusicFlyoutAction::ToggleMute);
    let mute_pressed = flyout.pressed_action == Some(MusicFlyoutAction::ToggleMute);
    with_rect_scale(ctx, mute_rect, mute_scale, || {
        let tint = if audio_viz.muted {
            Some(music_palette.accent)
        } else {
            None
        };
        draw_ios_capsule_button_cached(ctx, Some(cache), mute_rect, mute_hovered, mute_pressed, tint, is_dark);
        let icon_col = if audio_viz.muted {
            music_palette.accent_fg
        } else {
            palette.text_primary
        };
        draw_speaker_icon(cache, ctx, inset_rect(mute_rect, 7.5), icon_col, audio_viz.muted, audio_viz.volume);
    });
    flyout.hit_targets.push((mute_rect, MusicFlyoutAction::ToggleMute));
}

fn draw_speaker_icon(
    cache: &RefCell<D2DCache>,
    ctx: &ID2D1DeviceContext,
    rect: D2D_RECT_F,
    color: D2D1_COLOR_F,
    muted: bool,
    volume: f32,
) {
    let Ok(brush) = cache.borrow_mut().dynamic_solid(ctx, color) else {
        return;
    };
    let cx = (rect.left + rect.right) * 0.5;
    let cy = (rect.top + rect.bottom) * 0.5;
    let w = (rect.right - rect.left).max(4.0);
    let h = (rect.bottom - rect.top).max(4.0);

    // Speaker body box + cone triangle
    let body_l = cx - w * 0.42;
    let body_r = cx - w * 0.18;
    let body_t = cy - h * 0.18;
    let body_b = cy + h * 0.18;
    let cone_r = cx + w * 0.04;
    let cone_t = cy - h * 0.36;
    let cone_b = cy + h * 0.36;
    unsafe {
        ctx.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: body_l,
                    top: body_t,
                    right: body_r + 1.0,
                    bottom: body_b,
                },
                radiusX: 1.0,
                radiusY: 1.0,
            },
            &brush,
        );
        // Draw simple crisp angled cone lines + fill center
        ctx.DrawLine(D2D_POINT_2F { x: body_r, y: body_t }, D2D_POINT_2F { x: cone_r, y: cone_t }, &brush, 1.4, None);
        ctx.DrawLine(D2D_POINT_2F { x: cone_r, y: cone_t }, D2D_POINT_2F { x: cone_r, y: cone_b }, &brush, 1.4, None);
        ctx.DrawLine(D2D_POINT_2F { x: cone_r, y: cone_b }, D2D_POINT_2F { x: body_r, y: body_b }, &brush, 1.4, None);
        if muted || volume <= 0.01 {
            // Crisp 'X' mute mark
            let x1 = cx + w * 0.18;
            let x2 = cx + w * 0.42;
            let y1 = cy - h * 0.16;
            let y2 = cy + h * 0.16;
            ctx.DrawLine(D2D_POINT_2F { x: x1, y: y1 }, D2D_POINT_2F { x: x2, y: y2 }, &brush, 1.5, None);
            ctx.DrawLine(D2D_POINT_2F { x: x2, y: y1 }, D2D_POINT_2F { x: x1, y: y2 }, &brush, 1.5, None);
        } else {
            // Small + medium sound wave ticks
            let wx1 = cx + w * 0.21;
            ctx.DrawLine(
                D2D_POINT_2F { x: wx1, y: cy - h * 0.15 },
                D2D_POINT_2F { x: wx1 + 1.0, y: cy },
                &brush,
                1.35,
                None,
            );
            ctx.DrawLine(
                D2D_POINT_2F { x: wx1 + 1.0, y: cy },
                D2D_POINT_2F { x: wx1, y: cy + h * 0.15 },
                &brush,
                1.35,
                None,
            );
            if volume > 0.45 {
                let wx2 = cx + w * 0.37;
                ctx.DrawLine(
                    D2D_POINT_2F { x: wx2, y: cy - h * 0.28 },
                    D2D_POINT_2F { x: wx2 + 1.2, y: cy },
                    &brush,
                    1.35,
                    None,
                );
                ctx.DrawLine(
                    D2D_POINT_2F { x: wx2 + 1.2, y: cy },
                    D2D_POINT_2F { x: wx2, y: cy + h * 0.28 },
                    &brush,
                    1.35,
                    None,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_rounded_art(
    cache: &RefCell<D2DCache>,
    ctx: &windows::Win32::Graphics::Direct2D::ID2D1DeviceContext,
    rect: D2D_RECT_F,
    album_art: Option<&ID2D1Bitmap1>,
    prev_album_art: Option<&ID2D1Bitmap1>,
    crossfade: f32,
    paused_blend: f32,
    active: bool,
    high_quality: bool,
    music_palette: &DynamicMusicPalette,
    palette: &ThemePalette,
) -> Result<()> {
    let art_size = (rect.right - rect.left).min(rect.bottom - rect.top).max(1.0);
    let radius = album_art_radius(art_size);
    let rounded = D2D1_ROUNDED_RECT {
        rect,
        radiusX: radius,
        radiusY: radius,
    };
    // Single tight, album-harmonized specular squircle rim flush on cover art
    let rim_color = D2D1_COLOR_F {
        r: (music_palette.border_tint.r * 0.55 + music_palette.accent.r * 0.25 + 0.20).clamp(0.0, 1.0),
        g: (music_palette.border_tint.g * 0.55 + music_palette.accent.g * 0.25 + 0.20).clamp(0.0, 1.0),
        b: (music_palette.border_tint.b * 0.55 + music_palette.accent.b * 0.25 + 0.20).clamp(0.0, 1.0),
        a: 0.42,
    };
    let fade = crossfade.clamp(0.0, 1.0);
    if let Some(bmp) = album_art.filter(|_| active) {
        let base_op = 1.0 - 0.16 * paused_blend;
        if let Some(prev) = prev_album_art.filter(|_| fade < 0.999) {
            let _ = draw_rounded_bitmap_cached(ctx, cache, prev, rect, radius, base_op * (1.0 - fade), high_quality);
        }
        draw_rounded_bitmap_cached(ctx, cache, bmp, rect, radius, base_op * fade, high_quality)?;
        if paused_blend > 0.02 {
            draw_paused_badge_alpha_cached(ctx, Some(cache), rect, paused_blend);
        }
        if let Ok(border) = cache.borrow_mut().dynamic_solid(ctx, rim_color) {
            unsafe { ctx.DrawRoundedRectangle(&rounded, &border, 1.0, None) };
        }
    } else if let Some(prev) = prev_album_art.filter(|_| active) {
        draw_rounded_bitmap_cached(ctx, cache, prev, rect, radius, 1.0 - 0.16 * paused_blend, high_quality)?;
        if let Ok(border) = cache.borrow_mut().dynamic_solid(ctx, rim_color) {
            unsafe { ctx.DrawRoundedRectangle(&rounded, &border, 1.0, None) };
        }
    } else {
        draw_music_art_placeholder_cached(ctx, Some(cache), rect, palette);
    }
    Ok(())
}

fn inset_rect(r: D2D_RECT_F, amount: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.left + amount,
        top: r.top + amount,
        right: r.right - amount,
        bottom: r.bottom - amount,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_duration_cleanly() {
        assert_eq!(format_duration_ms(0), "0:00");
        assert_eq!(format_duration_ms(65_400), "1:05");
        assert_eq!(format_duration_ms(266_000), "4:26");
        assert_eq!(format_duration_ms(3_605_000), "60:05");
    }

    #[test]
    fn lyric_seek_target_accounts_for_offsets_and_clamps() {
        assert_eq!(lyric_seek_target_ms(12_000, 0, 0, 180_000), 12_020);
        assert_eq!(lyric_seek_target_ms(12_000, 200, 300, 180_000), 11_520);
        assert_eq!(lyric_seek_target_ms(12_000, -500, 0, 180_000), 12_520);
        assert_eq!(lyric_seek_target_ms(100, 500, 500, 180_000), 0);
        assert_eq!(lyric_seek_target_ms(180_500, 0, 0, 180_000), 180_000);
        assert_eq!(lyric_seek_target_ms(45_000, 0, 0, 0), 45_020);
    }

    #[test]
    fn bar_fraction_and_seek_ms_clamp_cleanly() {
        assert_eq!(bar_x_to_fraction(-10.0, 16.0, 344.0), 0.0);
        assert_eq!(bar_x_to_fraction(16.0, 16.0, 344.0), 0.0);
        assert!((bar_x_to_fraction(180.0, 16.0, 344.0) - 0.5).abs() < 1e-4);
        assert_eq!(bar_x_to_fraction(999.0, 16.0, 344.0), 1.0);

        assert_eq!(fraction_to_seek_ms(-0.2, 0, 200_000), 0);
        assert_eq!(fraction_to_seek_ms(0.25, 0, 200_000), 50_000);
        assert_eq!(fraction_to_seek_ms(0.5, 10_000, 210_000), 110_000);
        assert_eq!(fraction_to_seek_ms(1.5, 0, 200_000), 200_000);
    }
}
