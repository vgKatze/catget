use crate::app::{AppState, EditZone, WidgetKind};
use crate::media::audio_viz::AudioVizSnapshot;
use crate::media::timeline::PlaybackStatus;
use crate::platform::taskbar::AdjacencySide;
use crate::platform::theme::ThemePalette;
use crate::ui::animation::{
    lerp_color, mul_matrix3x2, scale_around_matrix, SpringConfig, SpringValue,
};
use crate::ui::color_extract::{DynamicMusicPalette, DynamicWeatherPalette};
use crate::ui::icons::{
    draw_music_art_placeholder_cached, draw_paused_badge_alpha_cached,
    draw_weather_condition_cached,
};
use crate::ui::ios_glass::{
    album_art_radius, draw_coupled_glass_pill, inset_rect, taskbar_pill_radius, CapsuleCoupling,
};
use crate::ui::renderer::{draw_rounded_bitmap_cached, GraphicsContext, WidgetSurface};
use crate::weather::types::WeatherCondition;
use anyhow::Result;
use windows::core::Interface;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap1, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
    D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
};

pub struct ActiveTaskbarLyric {
    pub text: String,
    pub scroll_progress: f32,
    pub incoming_alpha: f32,
    pub incoming_dy_dip: f32,
    pub incoming_scale: f32,
    pub outgoing: Option<(String, f32, f32)>, // (text, alpha, dy_dip)
}

/// Per-widget spring state for `whileHover`, `whileTap`, album-art pop,
/// rolling temperature transitions, edit-mode badge pop-in, and Dynamic Island coupling.
#[derive(Debug, Clone)]
pub struct TaskbarWidgetMotion {
    pub hover: SpringValue,
    pub press: SpringValue,
    pub art_pop: SpringValue,
    pub art_play: SpringValue,
    pub paused_blend: SpringValue,
    pub last_art_key: String,
    pub temp_roll: SpringValue,
    pub last_temp: String,
    pub prev_temp: Option<String>,
    pub temp_roll_dir: f32,
    pub edit_badge: SpringValue,
    pub neighbor_energy: SpringValue,
    pub active_flyout_energy: SpringValue,
    pub slide_nudge: SpringValue,
    pub viz_bars: [SpringValue; 5],
    pub viz_phase: f32,
}

impl Default for TaskbarWidgetMotion {
    fn default() -> Self {
        let viz_cfg = SpringConfig::from_visual_duration(0.09, 0.10);
        Self {
            hover: SpringValue::new(0.0, SpringConfig::micro()),
            press: SpringValue::new(0.0, SpringConfig::micro()),
            art_pop: SpringValue::new(1.0, SpringConfig::snappy()),
            art_play: SpringValue::new(1.0, SpringConfig::gentle()),
            paused_blend: SpringValue::new(0.0, SpringConfig::gentle()),
            last_art_key: String::new(),
            temp_roll: SpringValue::new(1.0, SpringConfig::snappy()),
            last_temp: String::new(),
            prev_temp: None,
            temp_roll_dir: 1.0,
            edit_badge: SpringValue::new(0.0, SpringConfig::snappy()),
            neighbor_energy: SpringValue::new(0.0, SpringConfig::gentle()),
            active_flyout_energy: SpringValue::new(0.0, SpringConfig::snappy()),
            slide_nudge: SpringValue::new(0.0, SpringConfig::snappy()),
            viz_bars: [
                SpringValue::new(0.18, viz_cfg),
                SpringValue::new(0.18, viz_cfg),
                SpringValue::new(0.18, viz_cfg),
                SpringValue::new(0.18, viz_cfg),
                SpringValue::new(0.18, viz_cfg),
            ],
            viz_phase: 0.0,
        }
    }
}

impl TaskbarWidgetMotion {
    pub fn set_hovered(&mut self, hovered: bool) {
        self.hover.set_target(if hovered { 1.0 } else { 0.0 });
    }

    pub fn set_pressed(&mut self, pressed: bool) {
        self.press.set_target(if pressed { 1.0 } else { 0.0 });
    }

    pub fn set_edit_badge(&mut self, visible: bool) {
        self.edit_badge.set_target(if visible { 1.0 } else { 0.0 });
    }

    pub fn set_neighbor_coupling(&mut self, neighbor_lit: bool, self_flyout_open: bool, adjacency: AdjacencySide) {
        self.neighbor_energy.set_target(if neighbor_lit { 1.0 } else { 0.0 });
        self.active_flyout_energy.set_target(if self_flyout_open { 1.0 } else { 0.0 });
        let nudge_target = if neighbor_lit && !self_flyout_open {
            match adjacency {
                AdjacencySide::RightNeighbor => -1.2,
                AdjacencySide::LeftNeighbor => 1.2,
                AdjacencySide::None => 0.0,
            }
        } else {
            0.0
        };
        self.slide_nudge.set_target(nudge_target);
    }

    pub fn trigger_art_pop(&mut self) {
        self.art_pop.snap(0.84);
        self.art_pop.set_target(1.0);
    }

    pub fn sync_art_key(&mut self, key: &str) {
        if self.last_art_key != key {
            let had_prev = !self.last_art_key.is_empty();
            self.last_art_key = key.to_string();
            if had_prev && !key.is_empty() {
                self.art_pop.snap(0.84);
                self.art_pop.set_target(1.0);
            }
        }
    }

    pub fn sync_temp(&mut self, temp_text: &str) {
        if self.last_temp != temp_text {
            let had_prev = !self.last_temp.is_empty();
            if had_prev && !self.last_temp.starts_with("--") && !temp_text.starts_with("--") {
                let parse_num = |s: &str| -> Option<i32> {
                    s.trim_end_matches('°').trim().parse::<i32>().ok()
                };
                self.temp_roll_dir = match (parse_num(&self.last_temp), parse_num(temp_text)) {
                    (Some(old_n), Some(new_n)) if new_n < old_n => -1.0,
                    _ => 1.0,
                };
                self.prev_temp = Some(self.last_temp.clone());
                self.temp_roll.snap(0.0);
                self.temp_roll.set_target(1.0);
            }
            self.last_temp = temp_text.to_string();
        }
    }

    pub fn step(&mut self, dt_secs: f32) -> bool {
        if dt_secs > 0.0 {
            self.viz_phase = (self.viz_phase + dt_secs.clamp(0.0, 0.05)) % 3600.0;
        }
        let a = self.hover.step(dt_secs);
        let b = self.press.step(dt_secs);
        let c = self.art_pop.step(dt_secs);
        let d = self.temp_roll.step(dt_secs);
        let e = self.edit_badge.step(dt_secs);
        let f = self.art_play.step(dt_secs);
        let g = self.paused_blend.step(dt_secs);
        let h = self.neighbor_energy.step(dt_secs);
        let i = self.active_flyout_energy.step(dt_secs);
        let j = self.slide_nudge.step(dt_secs);
        let mut k = false;
        for bar in &mut self.viz_bars {
            k |= bar.step(dt_secs);
        }
        if !d {
            self.prev_temp = None;
        }
        a || b || c || d || e || f || g || h || i || j || k
    }

    pub fn is_animating(&self) -> bool {
        self.hover.is_animating()
            || self.press.is_animating()
            || self.art_pop.is_animating()
            || self.art_play.is_animating()
            || self.paused_blend.is_animating()
            || self.temp_roll.is_animating()
            || self.edit_badge.is_animating()
            || self.neighbor_energy.is_animating()
            || self.active_flyout_energy.is_animating()
            || self.slide_nudge.is_animating()
            || self.viz_bars.iter().any(|b| b.is_animating())
    }
}

/// Renders the requested widget. Returns `(lyric_overflowed, motion_animating)`.
#[allow(clippy::too_many_arguments, dead_code)]
pub fn render_widget(
    gfx: &GraphicsContext,
    surface: &WidgetSurface,
    state: &AppState,
    kind: WidgetKind,
    album_art: Option<&ID2D1Bitmap1>,
    prev_album_art: Option<&ID2D1Bitmap1>,
    art_crossfade: f32,
    active_lyric: Option<&ActiveTaskbarLyric>,
    audio_viz: AudioVizSnapshot,
    music_palette: Option<&DynamicMusicPalette>,
    weather_palette: Option<&DynamicWeatherPalette>,
    adjacency: AdjacencySide,
    neighbor_active: bool,
    self_flyout_open: bool,
    motion: &mut TaskbarWidgetMotion,
    dt_secs: f32,
) -> Result<(bool, bool)> {
    render_widget_opt(
        gfx,
        surface,
        state,
        kind,
        album_art,
        prev_album_art,
        art_crossfade,
        active_lyric,
        audio_viz,
        music_palette,
        weather_palette,
        adjacency,
        neighbor_active,
        self_flyout_open,
        motion,
        dt_secs,
        true,
    )
}

/// Renders the requested widget with optional deferred DirectComposition `Commit()`.
#[allow(clippy::too_many_arguments)]
pub fn render_widget_opt(
    gfx: &GraphicsContext,
    surface: &WidgetSurface,
    state: &AppState,
    kind: WidgetKind,
    album_art: Option<&ID2D1Bitmap1>,
    prev_album_art: Option<&ID2D1Bitmap1>,
    art_crossfade: f32,
    active_lyric: Option<&ActiveTaskbarLyric>,
    audio_viz: AudioVizSnapshot,
    music_palette: Option<&DynamicMusicPalette>,
    weather_palette: Option<&DynamicWeatherPalette>,
    adjacency: AdjacencySide,
    neighbor_active: bool,
    self_flyout_open: bool,
    motion: &mut TaskbarWidgetMotion,
    dt_secs: f32,
    commit: bool,
) -> Result<(bool, bool)> {
    let ctx = &surface.d2d_context;
    let (w, h) = surface.size_dip();
    let palette = ThemePalette::for_theme(state.theme);
    let hovered = state.is_hovered(kind);
    motion.set_hovered(hovered && !state.move_mode);
    motion.set_neighbor_coupling(neighbor_active && !state.move_mode, self_flyout_open && !state.move_mode, adjacency);
    let badge_visible = matches!(
        state.active_edit.filter(|(k, _)| *k == kind),
        Some((_, EditZone::ResizeLeft | EditZone::ResizeRight))
    );
    motion.set_edit_badge(badge_visible && state.move_mode);
    if kind == WidgetKind::Music {
        let key = if state.media.active {
            state.media.thumbnail_key.as_str()
        } else {
            ""
        };
        motion.sync_art_key(key);
        let is_paused = state.media.active && state.media.status == PlaybackStatus::Paused;
        motion.art_play.set_target(if is_paused { 0.91 } else { 1.0 });
        motion.paused_blend.set_target(if is_paused { 1.0 } else { 0.0 });
        let is_playing = state.media.active && state.media.status == PlaybackStatus::Playing;
        let t = motion.viz_phase;
        let raw_5 = [
            audio_viz.bands[0],
            audio_viz.bands[2],
            audio_viz.bands[3],
            audio_viz.bands[5],
            audio_viz.bands[7],
        ];
        for (i, bar) in motion.viz_bars.iter_mut().enumerate() {
            let target = if !is_playing || audio_viz.muted {
                0.18
            } else if audio_viz.active {
                raw_5[i].clamp(0.18, 1.0)
            } else {
                // Smooth harmonic Apple Dynamic Island pulse fallback when loopback is silent.
                let fi = i as f32;
                let w1 = (t * (4.2 + fi * 0.65) + fi * 1.15).sin() * 0.5 + 0.5;
                let w2 = (t * (2.1 + fi * 0.40) + fi * 2.3).sin() * 0.5 + 0.5;
                let envelope = match i {
                    0 | 4 => 0.62,
                    1 | 3 => 0.84,
                    _ => 1.0,
                };
                (0.22 + (w1 * 0.44 + w2 * 0.24) * envelope).clamp(0.18, 0.92)
            };
            bar.set_target(target);
        }
    } else if let Some(wd) = state.weather.as_ref() {
        let t = wd.format_short_temp();
        motion.sync_temp(&t);
    }
    let motion_active = motion.step(dt_secs);
    let hover_t = motion.hover.value.clamp(0.0, 1.0);
    let press_t = motion.press.value;
    let neighbor_t = motion.neighbor_energy.value.clamp(0.0, 1.0);
    let active_t = motion.active_flyout_energy.value.clamp(0.0, 1.0);
    let nudge_x = motion.slide_nudge.value;
    let widget_scale = (1.0 - 0.045 * press_t).clamp(0.88, 1.04);
    let is_dark = matches!(state.theme, crate::platform::theme::ResolvedTheme::Dark);
    let coupling = match adjacency {
        AdjacencySide::None => CapsuleCoupling::Standalone,
        AdjacencySide::RightNeighbor => CapsuleCoupling::CoupledRight,
        AdjacencySide::LeftNeighbor => CapsuleCoupling::CoupledLeft,
    };

    unsafe {
        ctx.BeginDraw();
        ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        ctx.SetTransform(&Matrix3x2::identity());
        ctx.Clear(Some(&D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        }));
    }

    let press_tf = scale_around_matrix(w * 0.5, h * 0.5, widget_scale, nudge_x, 0.0);
    unsafe {
        ctx.SetTransform(&press_tf);
    }

    let pill_rect = D2D_RECT_F {
        left: 0.5,
        top: 1.5,
        right: (w - 0.5).max(1.5),
        bottom: (h - 1.5).max(2.5),
    };

    let bg_opacity = state.config.general.opacity.clamp(0.0, 1.0);
    match kind {
        WidgetKind::Weather => {
            let show_bg = state.config.weather.show_background && bg_opacity > 0.005;
            let show_border = state.config.weather.show_border;
            if state.move_mode {
                draw_edit_mode_chrome(&surface.cache, ctx, w, h, state, kind);
            } else if let Some(wp) = weather_palette {
                let raw_bg = lerp_color(wp.bg_tint, wp.hover_tint, hover_t.max(active_t * 0.7));
                let bg_col = D2D1_COLOR_F {
                    a: raw_bg.a * bg_opacity,
                    ..raw_bg
                };
                let bg_opt = if show_bg && (bg_col.a > 0.005 || hover_t > 0.01) {
                    Some(bg_col)
                } else {
                    None
                };
                if bg_opt.is_some() || show_border {
                    draw_coupled_glass_pill(
                        ctx,
                        &surface.cache,
                        pill_rect,
                        bg_opt,
                        Some(wp.border_tint),
                        Some(wp.accent),
                        show_border,
                        hover_t,
                        neighbor_t,
                        active_t,
                        coupling,
                        is_dark,
                    );
                }
            } else if (hover_t > 0.01 || active_t > 0.01) && (show_bg || show_border) {
                let bg = D2D1_COLOR_F {
                    a: palette.hover_bg.a * hover_t.max(active_t) * bg_opacity,
                    ..palette.hover_bg
                };
                draw_coupled_glass_pill(
                    ctx,
                    &surface.cache,
                    pill_rect,
                    show_bg.then_some(bg),
                    None,
                    None,
                    show_border,
                    hover_t,
                    neighbor_t,
                    active_t,
                    coupling,
                    is_dark,
                );
            }
            draw_weather_widget(gfx, surface, ctx, w, h, &palette, state, weather_palette, motion)?;
            if state.move_mode || motion.edit_badge.value > 0.02 {
                draw_edit_width_badge(gfx, &surface.cache, ctx, w, h, state, kind, motion.edit_badge.value);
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
            return Ok((false, motion_active));
        }
        WidgetKind::Music => {
            let show_bg = state.config.music.show_background && bg_opacity > 0.005;
            let show_border = state.config.music.show_border;
            if state.move_mode {
                draw_edit_mode_chrome(&surface.cache, ctx, w, h, state, kind);
            } else if let Some(mp) = music_palette.filter(|_| state.media.active) {
                let raw_bg = lerp_color(mp.bg_tint, mp.hover_tint, hover_t.max(active_t * 0.7));
                let bg_col = D2D1_COLOR_F {
                    a: raw_bg.a * bg_opacity,
                    ..raw_bg
                };
                let bg_opt = if show_bg && (bg_col.a > 0.005 || hover_t > 0.01) {
                    Some(bg_col)
                } else {
                    None
                };
                if bg_opt.is_some() || show_border {
                    draw_coupled_glass_pill(
                        ctx,
                        &surface.cache,
                        pill_rect,
                        bg_opt,
                        Some(mp.border_tint),
                        Some(mp.accent),
                        show_border,
                        hover_t,
                        neighbor_t,
                        active_t,
                        coupling,
                        is_dark,
                    );
                }
            } else if (hover_t > 0.01 || active_t > 0.01) && (show_bg || show_border) {
                let bg = D2D1_COLOR_F {
                    a: palette.hover_bg.a * hover_t.max(active_t) * bg_opacity,
                    ..palette.hover_bg
                };
                draw_coupled_glass_pill(
                    ctx,
                    &surface.cache,
                    pill_rect,
                    show_bg.then_some(bg),
                    None,
                    None,
                    show_border,
                    hover_t,
                    neighbor_t,
                    active_t,
                    coupling,
                    is_dark,
                );
            }
            let overflowed = draw_music_widget(
                gfx,
                surface,
                ctx,
                w,
                h,
                &palette,
                state,
                album_art,
                prev_album_art,
                art_crossfade,
                music_palette,
                active_lyric,
                audio_viz,
                motion,
            )?;
            if state.move_mode || motion.edit_badge.value > 0.02 {
                draw_edit_width_badge(gfx, &surface.cache, ctx, w, h, state, kind, motion.edit_badge.value);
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
            return Ok((overflowed, motion_active));
        }
    }
}

fn draw_edit_mode_chrome(
    cache: &std::cell::RefCell<crate::ui::renderer::D2DCache>,
    ctx: &windows::Win32::Graphics::Direct2D::ID2D1DeviceContext,
    w: f32,
    h: f32,
    state: &AppState,
    kind: WidgetKind,
) {
    let (ar, ag, ab) = (0.04_f32, 0.52_f32, 1.0_f32); // iOS systemBlue edit outline
    let active_zone = state
        .active_edit
        .filter(|(k, _)| *k == kind)
        .map(|(_, z)| z);
    let hover_zone = state
        .edit_hover_zone
        .filter(|(k, _)| *k == kind)
        .map(|(_, z)| z);
    let zone = active_zone.or(hover_zone);

    let left_lit = matches!(zone, Some(EditZone::ResizeLeft));
    let right_lit = matches!(zone, Some(EditZone::ResizeRight));

    let Ok(bg) = cache.borrow_mut().solid(ctx, D2D1_COLOR_F { r: ar, g: ag, b: ab, a: 0.16 }) else {
        return;
    };
    let Ok(border) = cache.borrow_mut().solid(ctx, D2D1_COLOR_F { r: ar, g: ag, b: ab, a: 0.95 }) else {
        return;
    };
    let Ok(lit_border) = cache.borrow_mut().solid(
        ctx,
        D2D1_COLOR_F {
            r: (ar * 0.45 + 0.55).min(1.0),
            g: (ag * 0.45 + 0.55).min(1.0),
            b: (ab * 0.45 + 0.55).min(1.0),
            a: 1.0,
        },
    ) else {
        return;
    };
    let Ok(core_white) = cache.borrow_mut().solid(ctx, D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.96 }) else {
        return;
    };

    let radius = taskbar_pill_radius(h);
    let pill = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: 1.0,
            top: 1.5,
            right: (w - 1.0).max(2.0),
            bottom: (h - 1.5).max(2.5),
        },
        radiusX: radius,
        radiusY: radius,
    };
    unsafe {
        ctx.FillRoundedRectangle(&pill, &bg);
        ctx.DrawRoundedRectangle(&pill, &border, 1.5, None);
    }

    // Vertical edge grip bars (left & right)
    let bar_h = (h * 0.44).clamp(10.0, 20.0);
    let bar_top = (h - bar_h) * 0.5;
    let left_bar_w = if left_lit { 3.5 } else { 2.5 };
    let right_bar_w = if right_lit { 3.5 } else { 2.5 };
    unsafe {
        ctx.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: 3.0,
                    top: bar_top,
                    right: 3.0 + left_bar_w,
                    bottom: bar_top + bar_h,
                },
                radiusX: 1.5,
                radiusY: 1.5,
            },
            if left_lit { &core_white } else { &border },
        );
        ctx.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: (w - 3.0 - right_bar_w).max(1.0),
                    top: bar_top,
                    right: (w - 3.0).max(2.0),
                    bottom: bar_top + bar_h,
                },
                radiusX: 1.5,
                radiusY: 1.5,
            },
            if right_lit { &core_white } else { &border },
        );
    }

    // Four crisp corner resize handles (TL, BL, TR, BR)
    let draw_corner = |cx: f32, cy: f32, lit: bool| {
        let half = if lit { 3.2 } else { 2.5 };
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: cx - half,
                top: cy - half,
                right: cx + half,
                bottom: cy + half,
            },
            radiusX: 1.4,
            radiusY: 1.4,
        };
        unsafe {
            ctx.FillRoundedRectangle(&rr, if lit { &core_white } else { &lit_border });
            ctx.DrawRoundedRectangle(&rr, &border, 1.0, None);
        }
    };
    draw_corner(3.5, 3.5, left_lit);
    draw_corner(3.5, (h - 3.5).max(4.0), left_lit);
    draw_corner((w - 3.5).max(4.0), 3.5, right_lit);
    draw_corner((w - 3.5).max(4.0), (h - 3.5).max(4.0), right_lit);
}

fn draw_edit_width_badge(
    gfx: &GraphicsContext,
    cache: &std::cell::RefCell<crate::ui::renderer::D2DCache>,
    ctx: &windows::Win32::Graphics::Direct2D::ID2D1DeviceContext,
    w: f32,
    h: f32,
    _state: &AppState,
    _kind: WidgetKind,
    pop: f32,
) {
    let alpha = pop.clamp(0.0, 1.0);
    if alpha <= 0.02 {
        return;
    }
    let scale = (0.72 + 0.28 * pop).max(0.5);
    let label = format!("{} px", w.round() as i32);
    let badge_w = 46.0_f32.min((w - 4.0).max(28.0));
    let badge_h = 18.0_f32.min((h - 4.0).max(14.0));
    let bx = (w - badge_w) * 0.5;
    let by = (h - badge_h) * 0.5;
    let rr = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: bx,
            top: by,
            right: bx + badge_w,
            bottom: by + badge_h,
        },
        radiusX: 5.0,
        radiusY: 5.0,
    };
    if let Ok(fmt) = gfx.create_aligned_text_format(
        10.0,
        DWRITE_FONT_WEIGHT_SEMI_BOLD,
        windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT_CENTER,
    ) {
        let mut prev_tf = Matrix3x2::identity();
        let local_tf = scale_around_matrix(w * 0.5, h * 0.5, scale, 0.0, 0.0);
        let utf16: Vec<u16> = label.encode_utf16().collect();
        unsafe {
            ctx.GetTransform(&mut prev_tf);
            ctx.SetTransform(&mul_matrix3x2(local_tf, prev_tf));
        }
        if let Ok(bg) = cache
            .borrow_mut()
            .dynamic_solid(ctx, D2D1_COLOR_F { r: 0.06, g: 0.07, b: 0.10, a: 0.90 * alpha })
        {
            unsafe { ctx.FillRoundedRectangle(&rr, &bg) };
        }
        if let Ok(fg) = cache
            .borrow_mut()
            .dynamic_solid(ctx, D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.98 * alpha })
        {
            unsafe {
                ctx.DrawText(
                    &utf16,
                    &fmt,
                    &rr.rect,
                    &fg,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
        }
        unsafe {
            ctx.SetTransform(&prev_tf);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct WeatherCenteredLayout {
    icon_rect: Option<D2D_RECT_F>,
    temp_rect: D2D_RECT_F,
    city_rect: Option<D2D_RECT_F>,
}

/// Computes horizontally and vertically centered rects for weather widget content
/// across all width modes: temp-only (`< 58`), icon + temp, and icon + temp + city (`>= 155`).
fn compute_weather_centered_layout(
    w: f32,
    h: f32,
    pad_x: f32,
    icon_size: f32,
    icon_gap: f32,
    city_gap: f32,
    temp_w: f32,
    city_w_raw: Option<f32>,
) -> WeatherCenteredLayout {
    if w < 58.0 {
        return WeatherCenteredLayout {
            icon_rect: None,
            temp_rect: D2D_RECT_F {
                left: 2.0,
                top: 0.0,
                right: (w - 2.0).max(4.0),
                bottom: h,
            },
            city_rect: None,
        };
    }

    let min_left = pad_x.min(w * 0.25);
    let max_right = (w - min_left).max(min_left + 1.0);
    let avail_w = (max_right - min_left).max(1.0);
    let icon_top = (h - icon_size) * 0.5;
    let temp_w = temp_w.max(1.0);

    if w >= 155.0 {
        if let Some(raw_city) = city_w_raw.filter(|&cw| cw > 0.5) {
            let max_city_w = (avail_w - icon_size - icon_gap - temp_w - city_gap).max(0.0);
            if max_city_w >= 16.0 {
                let city_w = raw_city.min(max_city_w);
                let total_w = (icon_size + icon_gap + temp_w + city_gap + city_w).min(avail_w);
                let start_x = ((w - total_w) * 0.5).max(min_left);
                let icon_rect = D2D_RECT_F {
                    left: start_x,
                    top: icon_top,
                    right: start_x + icon_size,
                    bottom: icon_top + icon_size,
                };
                let temp_left = icon_rect.right + icon_gap;
                let city_left = temp_left + temp_w + city_gap;
                return WeatherCenteredLayout {
                    icon_rect: Some(icon_rect),
                    temp_rect: D2D_RECT_F {
                        left: temp_left,
                        top: 0.0,
                        right: (temp_left + temp_w + 2.0).min(max_right),
                        bottom: h,
                    },
                    city_rect: Some(D2D_RECT_F {
                        left: city_left,
                        top: 0.0,
                        right: (start_x + total_w + 2.0).min(max_right),
                        bottom: h,
                    }),
                };
            }
        }
    }

    let temp_slot_w = temp_w.min((avail_w - icon_size - icon_gap).max(1.0));
    let content_w = (icon_size + icon_gap + temp_slot_w).min(avail_w);
    let start_x = ((w - content_w) * 0.5).max(min_left);
    let icon_rect = D2D_RECT_F {
        left: start_x,
        top: icon_top,
        right: start_x + icon_size,
        bottom: icon_top + icon_size,
    };
    let temp_left = icon_rect.right + icon_gap;
    WeatherCenteredLayout {
        icon_rect: Some(icon_rect),
        temp_rect: D2D_RECT_F {
            left: temp_left,
            top: 0.0,
            right: (start_x + content_w + 2.0).min(max_right),
            bottom: h,
        },
        city_rect: None,
    }
}

fn draw_rolling_temp_text(
    cache: &std::cell::RefCell<crate::ui::renderer::D2DCache>,
    ctx: &windows::Win32::Graphics::Direct2D::ID2D1DeviceContext,
    temp_text: &str,
    format: &windows::Win32::Graphics::DirectWrite::IDWriteTextFormat,
    rect: D2D_RECT_F,
    color: &D2D1_COLOR_F,
    motion: &TaskbarWidgetMotion,
) -> Result<()> {
    let roll = motion.temp_roll.value;
    let dir = motion.temp_roll_dir;
    if let Some(prev) = motion.prev_temp.as_ref().filter(|_| roll < 0.999) {
        let alpha_in = roll.clamp(0.0, 1.0);
        let alpha_out = (1.0 - alpha_in).clamp(0.0, 1.0);
        let dy_out = -dir * alpha_in * 10.0;
        let dy_in = dir * (1.0 - roll) * 10.0;
        let c_out = D2D1_COLOR_F { a: color.a * alpha_out, ..*color };
        let c_in = D2D1_COLOR_F { a: color.a * alpha_in, ..*color };
        let old_u16: Vec<u16> = prev.encode_utf16().collect();
        let new_u16: Vec<u16> = temp_text.encode_utf16().collect();
        unsafe {
            ctx.PushAxisAlignedClip(&rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
        let b_out = cache.borrow_mut().dynamic_solid(ctx, c_out)?;
        unsafe {
            ctx.DrawText(
                &old_u16,
                format,
                &D2D_RECT_F { top: rect.top + dy_out, bottom: rect.bottom + dy_out, ..rect },
                &b_out,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
        let b_in = cache.borrow_mut().dynamic_solid(ctx, c_in)?;
        unsafe {
            ctx.DrawText(
                &new_u16,
                format,
                &D2D_RECT_F { top: rect.top + dy_in, bottom: rect.bottom + dy_in, ..rect },
                &b_in,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
            ctx.PopAxisAlignedClip();
        }
        return Ok(());
    }
    let brush = cache.borrow_mut().solid(ctx, *color)?;
    let utf16: Vec<u16> = temp_text.encode_utf16().collect();
    unsafe {
        ctx.DrawText(
            &utf16,
            format,
            &rect,
            &brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
            DWRITE_MEASURING_MODE_NATURAL,
        );
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn draw_weather_widget(
    gfx: &GraphicsContext,
    surface: &WidgetSurface,
    ctx: &windows::Win32::Graphics::Direct2D::ID2D1DeviceContext,
    w: f32,
    h: f32,
    palette: &ThemePalette,
    state: &AppState,
    weather_palette: Option<&DynamicWeatherPalette>,
    motion: &TaskbarWidgetMotion,
) -> Result<()> {
    let wc = &state.config.weather;
    let w_scale = wc.scale.clamp(0.75, 1.50);
    let grip_pad = if state.move_mode { 5.0 } else { 0.0 };
    let hover_t = motion.hover.value;

    let (condition, temp_text, city_name) = match state.weather.as_ref() {
        Some(wd) => (wd.condition, wd.format_short_temp(), wd.city_name.as_str()),
        None => (WeatherCondition::PartlyCloudyDay, "--°".to_string(), wc.city.as_str()),
    };

    // Ultra-compact mode (< 58 DIP): center temperature cleanly without icon collision.
    if w < 58.0 {
        let format = gfx.create_aligned_text_format(
            (wc.font_size - 0.5).max(10.0),
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_ALIGNMENT_CENTER,
        )?;
        let layout = compute_weather_centered_layout(w, h, 2.0, 0.0, 0.0, 0.0, w, None);
        draw_rolling_temp_text(
            &surface.cache,
            ctx,
            &temp_text,
            &format,
            layout.temp_rect,
            &palette.text_primary,
            motion,
        )?;
        return Ok(());
    }

    let is_compact = w < 74.0;
    let pad_x = if is_compact { 4.0 + grip_pad * 0.6 } else { wc.padding as f32 * w_scale + grip_pad };
    let icon_gap = if is_compact { 3.0 } else { 7.0 * w_scale };
    let city_gap = 7.0 * w_scale;
    let icon_size = if is_compact {
        (h - 16.0).clamp(12.0, 18.0)
    } else {
        ((h - 14.0).clamp(14.0, 26.0) * w_scale).min((h - 6.0).max(12.0))
    };

    let font_sz = if is_compact { (wc.font_size - 1.0).max(10.0) } else { wc.font_size * w_scale };
    let format = gfx.create_text_format(font_sz, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
    let (_, temp_w) =
        gfx.measure_text_layout_cached(&temp_text, font_sz, DWRITE_FONT_WEIGHT_SEMI_BOLD, true, h)?;

    let (sub_fmt_opt, city_w_raw) = if w >= 155.0 && !city_name.is_empty() {
        let sub_sz = (font_sz - 1.5).max(9.5);
        let sub_fmt = gfx.create_text_format(sub_sz, DWRITE_FONT_WEIGHT_NORMAL)?;
        let (_, cw) =
            gfx.measure_text_layout_cached(city_name, sub_sz, DWRITE_FONT_WEIGHT_NORMAL, true, h)?;
        (Some(sub_fmt), Some(cw))
    } else {
        (None, None)
    };

    let layout = compute_weather_centered_layout(
        w,
        h,
        pad_x,
        icon_size,
        icon_gap,
        city_gap,
        temp_w,
        city_w_raw,
    );

    if let Some(icon_rect) = layout.icon_rect {
        // Subtle macOS-style icon lift & scale on hover
        let ic_cx = (icon_rect.left + icon_rect.right) * 0.5;
        let ic_cy = (icon_rect.top + icon_rect.bottom) * 0.5;
        let ic_scale = (1.0 + 0.06 * hover_t).clamp(0.9, 1.15);
        let ic_dy = -1.5 * hover_t;
        let mut prev_tf = Matrix3x2::identity();
        unsafe {
            ctx.GetTransform(&mut prev_tf);
            ctx.SetTransform(&mul_matrix3x2(
                scale_around_matrix(ic_cx, ic_cy, ic_scale, 0.0, ic_dy),
                prev_tf,
            ));
        }
        // Soft optical lume glow behind weather condition icon (unit-opacity stops -> 1 cached brush)
        if let Some(wp) = weather_palette {
            let glow_stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: D2D1_COLOR_F { r: wp.icon_glow.r, g: wp.icon_glow.g, b: wp.icon_glow.b, a: 1.0 },
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: D2D1_COLOR_F { r: wp.icon_glow.r, g: wp.icon_glow.g, b: wp.icon_glow.b, a: 0.0 },
                },
            ];
            let glow_op = (wp.icon_glow.a * (0.75 + 0.25 * hover_t)).clamp(0.0, 1.0);
            if let Ok(rb) = surface.cache.borrow_mut().radial_gradient(
                ctx,
                &glow_stops,
                D2D_POINT_2F { x: ic_cx, y: ic_cy },
                icon_size * 0.92,
                icon_size * 0.92,
                glow_op,
            ) {
                unsafe {
                    ctx.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: D2D_POINT_2F { x: ic_cx, y: ic_cy },
                            radiusX: icon_size * 0.92,
                            radiusY: icon_size * 0.92,
                        },
                        &rb,
                    );
                }
            }
        }
        draw_weather_condition_cached(ctx, Some(&surface.cache), icon_rect, condition, palette);
        unsafe {
            ctx.SetTransform(&prev_tf);
        }
    }

    draw_rolling_temp_text(
        &surface.cache,
        ctx,
        &temp_text,
        &format,
        layout.temp_rect,
        &palette.text_primary,
        motion,
    )?;

    if let (Some(city_rect), Some(sub_fmt)) = (layout.city_rect, sub_fmt_opt) {
        let _ = sub_fmt;
        let sub_brush = surface.cache.borrow_mut().solid(ctx, palette.text_secondary)?;
        gfx.draw_cached_text(
            ctx,
            city_name,
            (font_sz - 1.5).max(9.5),
            DWRITE_FONT_WEIGHT_NORMAL,
            None,
            city_rect,
            &sub_brush,
        );
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn draw_music_widget(
    gfx: &GraphicsContext,
    surface: &WidgetSurface,
    ctx: &windows::Win32::Graphics::Direct2D::ID2D1DeviceContext,
    w: f32,
    h: f32,
    palette: &ThemePalette,
    state: &AppState,
    album_art: Option<&ID2D1Bitmap1>,
    prev_album_art: Option<&ID2D1Bitmap1>,
    art_crossfade: f32,
    music_palette: Option<&DynamicMusicPalette>,
    active_lyric: Option<&ActiveTaskbarLyric>,
    audio_viz: AudioVizSnapshot,
    motion: &TaskbarWidgetMotion,
) -> Result<bool> {
    let mc = &state.config.music;
    let m_scale = mc.scale.clamp(0.75, 1.50);
    let art_only = w < 84.0;
    let compact_music = w < 150.0;
    let grip_pad = if state.move_mode && !art_only { 5.0 } else { 0.0 };
    let pad_x = mc.padding as f32 * m_scale;
    let art_size = ((mc.album_art_size as f32) * m_scale)
        .clamp(16.0, (h - 6.0).max(16.0))
        .min((w - 8.0).max(16.0));
    let art_left = if art_only { (w - art_size) * 0.5 } else { pad_x + grip_pad };
    let art_top = (h - art_size) * 0.5;
    let art_rect = D2D_RECT_F {
        left: art_left,
        top: art_top,
        right: art_left + art_size,
        bottom: art_top + art_size,
    };

    let paused_b = motion.paused_blend.value.clamp(0.0, 1.0);
    let art_scale =
        (motion.art_pop.value * motion.art_play.value * (1.0 + 0.045 * motion.hover.value))
            .clamp(0.7, 1.2);
    let art_cx = (art_rect.left + art_rect.right) * 0.5;
    let art_cy = (art_rect.top + art_rect.bottom) * 0.5;

    let radius = album_art_radius(art_size);

    // Squircle-matched rounded glow behind album art (no circular halo)
    if state.media.active {
        if let Some(mp) = music_palette {
            let glow_spread = 2.5;
            let glow_rect = D2D_RECT_F {
                left: art_rect.left - glow_spread,
                top: art_rect.top - glow_spread,
                right: art_rect.right + glow_spread,
                bottom: art_rect.bottom + glow_spread,
            };
            let glow_a = (0.28 * (1.0 - 0.35 * paused_b) * (0.85 + 0.15 * motion.hover.value))
                .clamp(0.0, 0.40);
            if let Ok(gb) = surface.cache.borrow_mut().dynamic_solid(
                ctx,
                D2D1_COLOR_F {
                    r: mp.accent.r,
                    g: mp.accent.g,
                    b: mp.accent.b,
                    a: glow_a,
                },
            ) {
                let glow_r = radius + glow_spread;
                unsafe {
                    ctx.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: glow_rect,
                            radiusX: glow_r,
                            radiusY: glow_r,
                        },
                        &gb,
                    );
                }
            }
        }
    }

    let mut prev_tf = Matrix3x2::identity();
    unsafe {
        ctx.GetTransform(&mut prev_tf);
        ctx.SetTransform(&mul_matrix3x2(
            scale_around_matrix(art_cx, art_cy, art_scale, 0.0, 0.0),
            prev_tf,
        ));
    }

    let rounded = D2D1_ROUNDED_RECT {
        rect: art_rect,
        radiusX: radius,
        radiusY: radius,
    };
    let fade = art_crossfade.clamp(0.0, 1.0);
    if let Some(bmp) = album_art.filter(|_| state.media.active) {
        let art_opacity = 1.0 - 0.22 * paused_b;
        if let Some(prev) = prev_album_art.filter(|_| fade < 0.999) {
            let _ = draw_rounded_bitmap_cached(ctx, &surface.cache, prev, art_rect, radius, art_opacity * (1.0 - fade), false);
        }
        draw_rounded_bitmap_cached(ctx, &surface.cache, bmp, art_rect, radius, art_opacity * fade, false)?;
        if paused_b > 0.02 {
            draw_paused_badge_alpha_cached(ctx, Some(&surface.cache), art_rect, paused_b);
        }
        if let Ok(border_brush) = surface.cache.borrow_mut().solid(ctx, palette.art_border) {
            unsafe { ctx.DrawRoundedRectangle(&rounded, &border_brush, 1.0, None) };
        }
        // Inner catch-light rim matching Music Flyout & Settings preview
        if let Ok(hi) = surface.cache.borrow_mut().solid(
            ctx,
            D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.22 },
        ) {
            let inner = D2D1_ROUNDED_RECT {
                rect: inset_rect(art_rect, 0.6),
                radiusX: (radius - 0.6).max(1.0),
                radiusY: (radius - 0.6).max(1.0),
            };
            unsafe { ctx.DrawRoundedRectangle(&inner, &hi, 0.6, None) };
        }
    } else if let Some(prev) = prev_album_art.filter(|_| state.media.active) {
        draw_rounded_bitmap_cached(ctx, &surface.cache, prev, art_rect, radius, 1.0 - 0.22 * paused_b, false)?;
        if let Ok(border_brush) = surface.cache.borrow_mut().solid(ctx, palette.art_border) {
            unsafe { ctx.DrawRoundedRectangle(&rounded, &border_brush, 1.0, None) };
        }
    } else {
        draw_music_art_placeholder_cached(ctx, Some(&surface.cache), art_rect, palette);
    }
    let is_paused = state.media.active && state.media.status == PlaybackStatus::Paused;
    unsafe {
        ctx.SetTransform(&prev_tf);
    }

    if art_only {
        return Ok(false);
    }

    let show_waveform =
        state.media.active && state.media.status == PlaybackStatus::Playing && w >= 145.0;
    let wave_reserve = if show_waveform { 23.0 } else { 0.0 };
    if show_waveform {
        // 5 center-mirrored Apple Dynamic Island floating capsules
        let bar_w = 2.2;
        let bar_gap = 1.6;
        let total_wave_w = 5.0 * bar_w + 4.0 * bar_gap;
        let wave_x0 = w - pad_x - total_wave_w;
        let max_h = (h * 0.44).clamp(11.0, 18.0);
        let min_h = 3.2;
        let cy = h * 0.5;
        let (c_top, c_bot) = match music_palette {
            Some(mp) => (mp.accent_secondary, mp.accent),
            None => (palette.text_primary, palette.text_secondary),
        };
        let stops = [
            D2D1_GRADIENT_STOP { position: 0.0, color: c_top },
            D2D1_GRADIENT_STOP { position: 0.5, color: c_bot },
            D2D1_GRADIENT_STOP { position: 1.0, color: c_top },
        ];
        let wave_op = if audio_viz.muted { 0.35 } else { 0.96 };
        if let Ok(gb) = surface.cache.borrow_mut().linear_gradient(
            ctx,
            &stops,
            D2D_POINT_2F { x: wave_x0, y: cy - max_h * 0.5 },
            D2D_POINT_2F { x: wave_x0, y: cy + max_h * 0.5 },
            wave_op,
        ) {
            for i in 0..5 {
                let level = motion.viz_bars[i].value.clamp(0.18, 1.0);
                let bh = min_h + (max_h - min_h) * level;
                let bx = wave_x0 + i as f32 * (bar_w + bar_gap);
                let rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: bx,
                        top: cy - bh * 0.5,
                        right: bx + bar_w,
                        bottom: cy + bh * 0.5,
                    },
                    radiusX: bar_w * 0.5,
                    radiusY: bar_w * 0.5,
                };
                unsafe { ctx.FillRoundedRectangle(&rr, &gb) };
            }
        }
    }

    let text_left = art_rect.right + 9.0 * m_scale;
    let widget_text_right = (w - pad_x - wave_reserve).max(text_left);
    let text_right = if mc.max_lyrics_width > 0 {
        (text_left + mc.max_lyrics_width as f32 * m_scale).min(widget_text_right)
    } else {
        widget_text_right
    };
    let primary_font = mc.font_size * m_scale;
    let secondary_font = (primary_font - 1.5).max(8.5);

    if !state.media.active {
        let rect = D2D_RECT_F {
            left: text_left,
            top: 0.0,
            right: text_right,
            bottom: h,
        };
        let brush = surface.cache.borrow_mut().solid(ctx, palette.text_secondary)?;
        gfx.draw_cached_text(ctx, "Spotify · Idle", 12.0, DWRITE_FONT_WEIGHT_NORMAL, None, rect, &brush);
        return Ok(false);
    }

    let title = if state.media.title.is_empty() {
        "Spotify"
    } else {
        state.media.title.as_str()
    };
    let artist = state.media.artist.as_str();

    // Live synced lyric line mode (only at comfortable width >= 150 DIP)
    if !compact_music {
        if let Some(lyric) = active_lyric.filter(|l| !l.text.trim().is_empty()) {
        if h >= 30.0 {
            let lyric_rect = D2D_RECT_F {
                left: text_left,
                top: 3.0,
                right: text_right,
                bottom: h * 0.56,
            };
            let sub_rect = D2D_RECT_F {
                left: text_left,
                top: h * 0.48,
                right: text_right,
                bottom: h - 3.0,
            };

            let overflowed = draw_animated_lyric_line(
                gfx,
                surface,
                ctx,
                lyric_rect,
                lyric,
                primary_font,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                &palette.text_primary,
            )?;

            let meta = if is_paused {
                format!("Paused · {title}")
            } else if artist.is_empty() {
                title.to_string()
            } else {
                format!("{title} · {artist}")
            };
            let sub_brush = surface.cache.borrow_mut().solid(ctx, palette.text_secondary)?;
            gfx.draw_cached_text(ctx, &meta, secondary_font, DWRITE_FONT_WEIGHT_NORMAL, None, sub_rect, &sub_brush);
            return Ok(overflowed);
        } else {
            let lyric_rect = D2D_RECT_F {
                left: text_left,
                top: 0.0,
                right: text_right,
                bottom: h,
            };
            let overflowed = draw_animated_lyric_line(
                gfx,
                surface,
                ctx,
                lyric_rect,
                lyric,
                primary_font,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                &palette.text_primary,
            )?;
                return Ok(overflowed);
            }
        }
    }

    // Default fallback when no active synced lyric line (intro, instrumental, plain-only, or disabled)
    if h >= 30.0 && !artist.is_empty() {
        let title_rect = D2D_RECT_F {
            left: text_left,
            top: 3.0,
            right: text_right,
            bottom: h * 0.54,
        };
        let subtitle_rect = D2D_RECT_F {
            left: text_left,
            top: h * 0.46,
            right: text_right,
            bottom: h - 3.0,
        };

        let primary_brush = surface.cache.borrow_mut().solid(ctx, palette.text_primary)?;
        let secondary_brush = surface.cache.borrow_mut().solid(ctx, palette.text_secondary)?;

        let subtitle_text = if is_paused {
            format!("Paused · {artist}")
        } else {
            artist.to_string()
        };

        gfx.draw_cached_text(ctx, title, primary_font, DWRITE_FONT_WEIGHT_SEMI_BOLD, None, title_rect, &primary_brush);
        gfx.draw_cached_text(ctx, &subtitle_text, secondary_font, DWRITE_FONT_WEIGHT_NORMAL, None, subtitle_rect, &secondary_brush);
    } else {
        let line = if artist.is_empty() {
            title.to_string()
        } else {
            format!("{title} · {artist}")
        };
        let rect = D2D_RECT_F {
            left: text_left,
            top: 0.0,
            right: text_right,
            bottom: h,
        };
        let brush = surface.cache.borrow_mut().solid(ctx, palette.text_primary)?;
        gfx.draw_cached_text(ctx, &line, primary_font, DWRITE_FONT_WEIGHT_SEMI_BOLD, None, rect, &brush);
    }

    Ok(false)
}

#[allow(clippy::too_many_arguments)]
fn draw_animated_lyric_line(
    gfx: &GraphicsContext,
    surface: &WidgetSurface,
    ctx: &windows::Win32::Graphics::Direct2D::ID2D1DeviceContext,
    rect: D2D_RECT_F,
    lyric: &ActiveTaskbarLyric,
    size_dip: f32,
    weight: windows::Win32::Graphics::DirectWrite::DWRITE_FONT_WEIGHT,
    color: &D2D1_COLOR_F,
) -> Result<bool> {
    let avail_w = (rect.right - rect.left).max(1.0);
    let height = (rect.bottom - rect.top).max(1.0);

    // Outgoing line gently fades out while sliding upward.
    if let Some((out_text, out_alpha, out_dy)) = lyric.outgoing.as_ref() {
        if *out_alpha > 0.01 && !out_text.trim().is_empty() {
            if let Ok((out_layout, _)) =
                gfx.measure_text_layout_cached(out_text, size_dip, weight, false, height)
            {
                let mut out_color = *color;
                out_color.a *= out_alpha.clamp(0.0, 1.0);
                let out_brush = surface.cache.borrow_mut().dynamic_solid(ctx, out_color)?;
                unsafe {
                    ctx.PushAxisAlignedClip(&rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    ctx.DrawTextLayout(
                        D2D_POINT_2F {
                            x: rect.left,
                            y: rect.top + *out_dy,
                        },
                        &out_layout,
                        &out_brush,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                    );
                    ctx.PopAxisAlignedClip();
                }
            }
        }
    }

    let (layout, measured_w) =
        gfx.measure_text_layout_cached(&lyric.text, size_dip, weight, false, height)?;
    let overflow = (measured_w - avail_w).max(0.0);
    let scroll_x = overflow * lyric.scroll_progress.clamp(0.0, 1.0);

    let mut in_color = *color;
    let in_alpha = lyric.incoming_alpha.clamp(0.0, 1.0);
    let in_scale = lyric.incoming_scale.clamp(0.85, 1.15);
    let cy = (rect.top + rect.bottom) * 0.5;

    if overflow > 1.0 {
        // Soft left/right edge fade masks for overflowing scrolling lyrics
        let fade_w = 14.0f32.min(avail_w * 0.25);
        let fade_frac = (fade_w / avail_w).clamp(0.02, 0.35);
        let left_edge_a = if scroll_x > 1.0 { 0.0 } else { 1.0 };
        let right_edge_a = if scroll_x < overflow - 1.0 { 0.0 } else { 1.0 };
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: left_edge_a },
            },
            D2D1_GRADIENT_STOP {
                position: fade_frac,
                color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
            },
            D2D1_GRADIENT_STOP {
                position: (1.0 - fade_frac).max(fade_frac),
                color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: right_edge_a },
            },
        ];
        let mask_res = surface.cache.borrow_mut().linear_gradient(
            ctx,
            &stops,
            D2D_POINT_2F { x: rect.left, y: rect.top },
            D2D_POINT_2F { x: rect.right, y: rect.top },
            1.0,
        );
        if let Ok(mask_brush) = mask_res {
            let solid = surface.cache.borrow_mut().solid(ctx, in_color)?;
            let layer_params = D2D1_LAYER_PARAMETERS1 {
                contentBounds: rect,
                geometricMask: std::mem::ManuallyDrop::new(None),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: in_alpha,
                opacityBrush: std::mem::ManuallyDrop::new(Some(mask_brush.cast()?)),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            let mut prev_tf = Matrix3x2::identity();
            unsafe {
                ctx.PushLayer(&layer_params, None);
                ctx.GetTransform(&mut prev_tf);
                ctx.SetTransform(&mul_matrix3x2(
                    scale_around_matrix(rect.left, cy, in_scale, 0.0, lyric.incoming_dy_dip),
                    prev_tf,
                ));
                ctx.DrawTextLayout(
                    D2D_POINT_2F {
                        x: rect.left - scroll_x,
                        y: rect.top,
                    },
                    &layout,
                    &solid,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
                ctx.SetTransform(&prev_tf);
                ctx.PopLayer();
            }
            drop(std::mem::ManuallyDrop::into_inner(layer_params.opacityBrush));
            return Ok(true);
        }
    }

    in_color.a *= in_alpha;
    let brush = surface.cache.borrow_mut().dynamic_solid(ctx, in_color)?;
    let mut prev_tf = Matrix3x2::identity();
    unsafe {
        ctx.PushAxisAlignedClip(&rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        ctx.GetTransform(&mut prev_tf);
        ctx.SetTransform(&mul_matrix3x2(
            scale_around_matrix(rect.left, cy, in_scale, 0.0, lyric.incoming_dy_dip),
            prev_tf,
        ));
        ctx.DrawTextLayout(
            D2D_POINT_2F {
                x: rect.left - scroll_x,
                y: rect.top,
            },
            &layout,
            &brush,
            D2D1_DRAW_TEXT_OPTIONS_NONE,
        );
        ctx.SetTransform(&prev_tf);
        ctx.PopAxisAlignedClip();
    }

    Ok(overflow > 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn center_x(r: D2D_RECT_F) -> f32 {
        (r.left + r.right) * 0.5
    }

    #[test]
    fn weather_ultra_compact_centers_temp() {
        let l = compute_weather_centered_layout(50.0, 40.0, 4.0, 14.0, 3.0, 7.0, 26.0, None);
        assert!(l.icon_rect.is_none());
        assert!(l.city_rect.is_none());
        assert!((center_x(l.temp_rect) - 25.0).abs() < 0.01);
        assert_eq!(l.temp_rect.top, 0.0);
        assert_eq!(l.temp_rect.bottom, 40.0);
    }

    #[test]
    fn weather_compact_and_normal_center_icon_plus_temp() {
        // Compact (66px)
        let c = compute_weather_centered_layout(66.0, 40.0, 4.0, 16.0, 3.0, 7.0, 24.0, None);
        let ic = c.icon_rect.unwrap();
        let group_center = (ic.left + (c.temp_rect.right - 2.0)) * 0.5;
        assert!((group_center - 33.0).abs() < 0.01, "compact center={group_center}");
        assert!(((ic.top + ic.bottom) * 0.5 - 20.0).abs() < 0.01);

        // Normal (110px)
        let n = compute_weather_centered_layout(110.0, 40.0, 10.0, 22.0, 7.0, 7.0, 26.0, None);
        let nic = n.icon_rect.unwrap();
        let n_center = (nic.left + (n.temp_rect.right - 2.0)) * 0.5;
        assert!((n_center - 55.0).abs() < 0.01, "normal center={n_center}");
        assert!(((nic.top + nic.bottom) * 0.5 - 20.0).abs() < 0.01);
    }

    #[test]
    fn weather_wide_centers_icon_temp_and_city_and_clamps_long_names() {
        // Wide with short city
        let w = compute_weather_centered_layout(220.0, 40.0, 10.0, 22.0, 7.0, 7.0, 26.0, Some(48.0));
        let ic = w.icon_rect.unwrap();
        let cr = w.city_rect.unwrap();
        let group_center = (ic.left + (cr.right - 2.0)) * 0.5;
        assert!((group_center - 110.0).abs() < 0.01, "wide short center={group_center}");
        assert!(ic.left >= 10.0);
        assert!(cr.right <= 212.0);

        // Wide with very long city (clamped within bounds [10, 170], still centered at 90)
        let wl = compute_weather_centered_layout(180.0, 40.0, 10.0, 22.0, 7.0, 7.0, 26.0, Some(300.0));
        let lic = wl.icon_rect.unwrap();
        let lcr = wl.city_rect.unwrap();
        assert!((lic.left - 10.0).abs() < 0.01);
        assert!((lcr.right - 170.0).abs() < 0.01);
        let l_center = (lic.left + lcr.right) * 0.5;
        assert!((l_center - 90.0).abs() < 0.01, "wide long center={l_center}");

        // Wide with city too tight falls back to centered icon + temp
        let fallback = compute_weather_centered_layout(156.0, 40.0, 10.0, 26.0, 7.0, 7.0, 96.0, Some(50.0));
        assert!(fallback.city_rect.is_none());
        let fic = fallback.icon_rect.unwrap();
        assert!(fic.left >= 10.0 - 0.01);
    }
}
