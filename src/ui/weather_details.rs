use crate::config::Language;
use crate::i18n;
use crate::platform::flyout::FLYOUT_CORNER_RADIUS;
use crate::platform::theme::{ResolvedTheme, ThemePalette};
use crate::ui::animation::{mul_matrix3x2, scale_around_matrix, SpringRect};
use crate::ui::icons::{
    draw_back_arrow_cached as fluent_back_arrow_cached,
    draw_chevron_right_cached as fluent_chevron_right_cached, draw_droplet_icon_cached,
    draw_weather_condition_cached,
};
use crate::ui::fluent_surface::draw_liquid_glass_rect_cached;
use crate::ui::renderer::{D2DCache, GraphicsContext};
use crate::ui::weather_backdrop;
use crate::ui::weather_flyout::{draw_single_line, rgba, WeatherFlyoutAction, WeatherScreen};
use crate::weather::types::{
    aqi_category_loc, compute_solar_progress, format_daylight_duration, format_hhmm,
    format_short_day_label_loc, pressure_trend_loc, uv_risk_label_loc, wind_compass_label_loc,
    wmo_description_loc, wmo_to_condition, WeatherData,
};
use anyhow::Result;
use std::cell::RefCell;
use std::mem::ManuallyDrop;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN,
    D2D1_GRADIENT_STOP, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, ID2D1RenderTarget, ID2D1SolidColorBrush,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE,
    D2D1_ARC_SIZE_SMALL, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2,
    D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_ROUNDED_RECT, D2D1_SWEEP_DIRECTION_CLOCKWISE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_WEIGHT_LIGHT, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
};

pub struct DetailRenderCtx<'a> {
    pub gfx: &'a GraphicsContext,
    pub ctx: &'a ID2D1DeviceContext,
    pub cache: &'a RefCell<D2DCache>,
    pub w: f32,
    pub h: f32,
    pub scroll_y: f32,
    pub icon_palette: &'a ThemePalette,
    pub hovered_action: Option<WeatherFlyoutAction>,
    pub hit_targets: &'a mut Vec<(D2D_RECT_F, WeatherFlyoutAction)>,
    pub selected_day: usize,
    pub capture_hits: bool,
    pub lang: Language,
    pub daily_pill: &'a mut SpringRect,
    pub back_scale: f32,
    pub is_dark: bool,
    pub windows_accent: (f32, f32, f32),
}

impl<'a> DetailRenderCtx<'a> {
    pub fn push_hit(&mut self, rect: D2D_RECT_F, action: WeatherFlyoutAction) {
        if self.capture_hits {
            self.hit_targets.push((rect, action));
        }
    }
}

/// Draws a crisp translucent nested Fluent 2 inner card over the Acrylic flyout sheet.
pub fn draw_glass_card_frosted(
    ctx: &ID2D1DeviceContext,
    cache: &RefCell<D2DCache>,
    rect: D2D_RECT_F,
    hovered: bool,
    interactive: bool,
    radius: f32,
    is_dark: bool,
) -> Result<()> {
    let h_t = if hovered { 1.0 } else { 0.0 };
    let r = radius;
    if weather_backdrop::draw_frosted_weather_card_backdrop(ctx, cache, rect, h_t, r, is_dark) {
        return Ok(());
    }
    let (fill, border) = if is_dark {
        (
            rgba(0.05, 0.07, 0.11, if hovered && interactive { 0.52 } else { 0.44 }),
            rgba(1.0, 1.0, 1.0, if hovered { 0.24 } else { 0.14 }),
        )
    } else {
        (
            rgba(0.96, 0.98, 1.0, if hovered && interactive { 0.66 } else { 0.56 }),
            rgba(0.08, 0.12, 0.22, if hovered { 0.18 } else { 0.12 }),
        )
    };
    draw_liquid_glass_rect_cached(
        ctx,
        Some(cache),
        rect,
        r,
        Some(fill),
        Some(border),
        true,
        h_t * 0.5,
        None,
        is_dark,
    );
    Ok(())
}

/// Draws a crisp small chevron `>` indicating a clickable card.
pub fn draw_chevron_right(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    x: f32,
    cy: f32,
    color: &D2D1_COLOR_F,
) {
    fluent_chevron_right_cached(ctx, cache, x, cy, color);
}

/// Draws a crisp back arrow `←`.
pub fn draw_back_arrow(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    cx: f32,
    cy: f32,
    color: &D2D1_COLOR_F,
) {
    fluent_back_arrow_cached(ctx, cache, cx, cy, color);
}

/// Draws a smooth cubic Bezier metric line chart with horizontal guides, dots, and axis labels.
pub fn draw_smooth_metric_chart(
    gfx: &GraphicsContext,
    ctx: &ID2D1DeviceContext,
    cache: &RefCell<D2DCache>,
    rect: D2D_RECT_F,
    values: &[f32],
    labels: &[String],
    line_color: D2D1_COLOR_F,
    value_suffix: &str,
    forced_range: Option<(f32, f32)>,
    is_dark: bool,
) -> Result<()> {
    if values.is_empty() {
        return Ok(());
    }
    let pad_l = 32.0;
    let pad_r = 10.0;
    let pad_t = 12.0;
    let pad_b = 20.0;
    let plot_l = rect.left + pad_l;
    let plot_r = (rect.right - pad_r).max(plot_l + 20.0);
    let plot_t = rect.top + pad_t;
    let plot_b = (rect.bottom - pad_b).max(plot_t + 20.0);
    let plot_w = plot_r - plot_l;
    let plot_h = plot_b - plot_t;

    let (min_v, max_v) = forced_range.unwrap_or_else(|| {
        let lo = values.iter().copied().fold(f32::INFINITY, f32::min);
        let hi = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let pad = ((hi - lo) * 0.15).max(1.0);
        (lo - pad, hi + pad)
    });
    let span = (max_v - min_v).max(0.1);

    let guide_brush = cache.borrow_mut().solid(
        ctx,
        if is_dark { rgba(1.0, 1.0, 1.0, 0.12) } else { rgba(0.08, 0.12, 0.22, 0.12) },
    )?;
    let label_brush = cache.borrow_mut().solid(
        ctx,
        if is_dark { rgba(1.0, 1.0, 1.0, 0.65) } else { rgba(0.24, 0.28, 0.36, 0.80) },
    )?;
    let line_brush = cache.borrow_mut().solid(ctx, line_color)?;
    let glow_brush = cache.borrow_mut().solid(
        ctx,
        D2D1_COLOR_F {
            a: 0.22,
            ..line_color
        },
    )?;
    let dot_fill = cache.borrow_mut().solid(
        ctx,
        if is_dark { rgba(1.0, 1.0, 1.0, 0.96) } else { rgba(0.08, 0.12, 0.22, 0.92) },
    )?;
    let axis_fmt =
        gfx.create_aligned_text_format(9.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_TRAILING)?;
    let x_fmt =
        gfx.create_aligned_text_format(9.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER)?;

    for frac in [0.0f32, 0.5, 1.0] {
        let y = plot_b - frac * plot_h;
        unsafe {
            ctx.DrawLine(
                D2D_POINT_2F { x: plot_l, y },
                D2D_POINT_2F { x: plot_r, y },
                &guide_brush,
                1.0,
                None,
            );
        }
        let v = min_v + frac * span;
        let lbl = if value_suffix.is_empty() && v >= 100.0 {
            format!("{:.0}", v)
        } else {
            format!("{:.0}{value_suffix}", v)
        };
        draw_single_line(
            ctx,
            &lbl,
            &axis_fmt,
            D2D_RECT_F {
                left: rect.left,
                top: y - 7.0,
                right: plot_l - 5.0,
                bottom: y + 7.0,
            },
            &label_brush,
        );
    }

    let n = values.len();
    let pts: Vec<(f32, f32)> = values
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let x = if n <= 1 {
                (plot_l + plot_r) * 0.5
            } else {
                plot_l + (i as f32 / (n - 1) as f32) * plot_w
            };
            let norm = ((v - min_v) / span).clamp(0.0, 1.0);
            let y = plot_b - norm * plot_h;
            (x, y)
        })
        .collect();

    if pts.len() >= 2 {
        let factory = unsafe { ctx.GetFactory()? };
        let path = unsafe { factory.CreatePathGeometry()? };
        let sink = unsafe { path.Open()? };
        unsafe {
            sink.BeginFigure(
                D2D_POINT_2F { x: pts[0].0, y: pts[0].1 },
                D2D1_FIGURE_BEGIN_HOLLOW,
            );
            for i in 0..(pts.len() - 1) {
                let p0 = if i > 0 { pts[i - 1] } else { pts[i] };
                let p1 = pts[i];
                let p2 = pts[i + 1];
                let p3 = if i + 2 < pts.len() { pts[i + 2] } else { pts[i + 1] };
                let c1 = D2D_POINT_2F {
                    x: p1.0 + (p2.0 - p0.0) / 6.0,
                    y: p1.1 + (p2.1 - p0.1) / 6.0,
                };
                let c2 = D2D_POINT_2F {
                    x: p2.0 - (p3.0 - p1.0) / 6.0,
                    y: p2.1 - (p3.1 - p1.1) / 6.0,
                };
                sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: c1,
                    point2: c2,
                    point3: D2D_POINT_2F { x: p2.0, y: p2.1 },
                });
            }
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
            ctx.DrawGeometry(&path, &glow_brush, 5.0, None);
            ctx.DrawGeometry(&path, &line_brush, 2.0, None);
        }
    }

    let step = (n / 6).max(1);
    for (i, &(x, y)) in pts.iter().enumerate() {
        if i == 0 || i == n - 1 || i % step == 0 {
            unsafe {
                ctx.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: D2D_POINT_2F { x, y },
                        radiusX: 2.6,
                        radiusY: 2.6,
                    },
                    &dot_fill,
                );
            }
            if let Some(lbl) = labels.get(i) {
                draw_single_line(
                    ctx,
                    lbl,
                    &x_fmt,
                    D2D_RECT_F {
                        left: x - 20.0,
                        top: plot_b + 4.0,
                        right: x + 20.0,
                        bottom: rect.bottom,
                    },
                    &label_brush,
                );
            }
        }
    }
    Ok(())
}

/// Draws a bar chart for hourly precipitation probability (%) with rainfall volume bars overlaid.
pub fn draw_precip_bar_chart(
    gfx: &GraphicsContext,
    ctx: &ID2D1DeviceContext,
    cache: &RefCell<D2DCache>,
    rect: D2D_RECT_F,
    probs: &[u8],
    mms: &[f32],
    labels: &[String],
    is_dark: bool,
) -> Result<()> {
    let n = probs.len();
    if n == 0 {
        return Ok(());
    }
    let pad_l = 28.0;
    let pad_r = 8.0;
    let pad_t = 12.0;
    let pad_b = 20.0;
    let plot_l = rect.left + pad_l;
    let plot_r = (rect.right - pad_r).max(plot_l + 20.0);
    let plot_t = rect.top + pad_t;
    let plot_b = (rect.bottom - pad_b).max(plot_t + 20.0);
    let plot_w = plot_r - plot_l;
    let plot_h = plot_b - plot_t;

    let guide = cache.borrow_mut().solid(
        ctx,
        if is_dark { rgba(1.0, 1.0, 1.0, 0.12) } else { rgba(0.08, 0.12, 0.22, 0.12) },
    )?;
    let label_b = cache.borrow_mut().solid(
        ctx,
        if is_dark { rgba(1.0, 1.0, 1.0, 0.65) } else { rgba(0.24, 0.28, 0.36, 0.80) },
    )?;
    let prob_b = cache.borrow_mut().solid(
        ctx,
        if is_dark { rgba(0.42, 0.78, 1.0, 0.72) } else { rgba(0.18, 0.56, 0.94, 0.62) },
    )?;
    let mm_b = cache.borrow_mut().solid(
        ctx,
        if is_dark { rgba(0.24, 0.56, 0.98, 0.96) } else { rgba(0.04, 0.36, 0.82, 0.94) },
    )?;
    let track_b = cache.borrow_mut().solid(
        ctx,
        if is_dark { rgba(1.0, 1.0, 1.0, 0.08) } else { rgba(0.08, 0.12, 0.22, 0.08) },
    )?;
    let axis_fmt =
        gfx.create_aligned_text_format(9.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_TRAILING)?;
    let x_fmt =
        gfx.create_aligned_text_format(9.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER)?;

    for frac in [0.0f32, 0.5, 1.0] {
        let y = plot_b - frac * plot_h;
        unsafe {
            ctx.DrawLine(
                D2D_POINT_2F { x: plot_l, y },
                D2D_POINT_2F { x: plot_r, y },
                &guide,
                1.0,
                None,
            );
        }
        draw_single_line(
            ctx,
            &format!("{}%", (frac * 100.0).round() as i32),
            &axis_fmt,
            D2D_RECT_F {
                left: rect.left,
                top: y - 7.0,
                right: plot_l - 4.0,
                bottom: y + 7.0,
            },
            &label_b,
        );
    }

    let max_mm = mms.iter().copied().fold(2.0f32, f32::max);
    let slot_w = plot_w / n as f32;
    let bar_w = (slot_w * 0.56).clamp(5.0, 18.0);
    let step = (n / 6).max(1);

    for i in 0..n {
        let cx = plot_l + (i as f32 + 0.5) * slot_w;
        let x0 = cx - bar_w * 0.5;
        let x1 = cx + bar_w * 0.5;
        unsafe {
            ctx.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: x0,
                        top: plot_t,
                        right: x1,
                        bottom: plot_b,
                    },
                    radiusX: 3.0,
                    radiusY: 3.0,
                },
                &track_b,
            );
        }
        let p_h = (probs[i] as f32 / 100.0).clamp(0.0, 1.0) * plot_h;
        if p_h > 1.0 {
            unsafe {
                ctx.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: x0,
                            top: plot_b - p_h,
                            right: x1,
                            bottom: plot_b,
                        },
                        radiusX: 3.0,
                        radiusY: 3.0,
                    },
                    &prob_b,
                );
            }
        }
        let mm = mms.get(i).copied().unwrap_or(0.0);
        if mm > 0.01 {
            let mm_h = ((mm / max_mm).clamp(0.0, 1.0) * plot_h).max(3.0);
            unsafe {
                ctx.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: cx - bar_w * 0.24,
                            top: plot_b - mm_h,
                            right: cx + bar_w * 0.24,
                            bottom: plot_b,
                        },
                        radiusX: 1.5,
                        radiusY: 1.5,
                    },
                    &mm_b,
                );
            }
        }
        if i == 0 || i == n - 1 || i % step == 0 {
            if let Some(lbl) = labels.get(i) {
                draw_single_line(
                    ctx,
                    lbl,
                    &x_fmt,
                    D2D_RECT_F {
                        left: cx - 20.0,
                        top: plot_b + 4.0,
                        right: cx + 20.0,
                        bottom: rect.bottom,
                    },
                    &label_b,
                );
            }
        }
    }
    Ok(())
}

/// Draws a clean compass dial with rotating direction arrow.
pub fn draw_wind_compass(
    gfx: &GraphicsContext,
    ctx: &ID2D1DeviceContext,
    cache: &RefCell<D2DCache>,
    cx: f32,
    cy: f32,
    radius: f32,
    direction_deg: f32,
    is_dark: bool,
) -> Result<()> {
    let ring = cache.borrow_mut().solid(
        ctx,
        if is_dark { rgba(1.0, 1.0, 1.0, 0.26) } else { rgba(0.08, 0.12, 0.22, 0.24) },
    )?;
    let tick = cache.borrow_mut().solid(
        ctx,
        if is_dark { rgba(1.0, 1.0, 1.0, 0.42) } else { rgba(0.08, 0.12, 0.22, 0.36) },
    )?;
    let arrow = cache.borrow_mut().solid(
        ctx,
        if is_dark { rgba(0.55, 0.88, 1.0, 0.96) } else { rgba(0.00, 0.42, 0.88, 0.96) },
    )?;
    let text_b = cache.borrow_mut().solid(
        ctx,
        if is_dark { rgba(1.0, 1.0, 1.0, 0.88) } else { rgba(0.08, 0.10, 0.14, 0.92) },
    )?;
    let cardinal_fmt =
        gfx.create_aligned_text_format(10.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER)?;

    unsafe {
        ctx.DrawEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: radius,
                radiusY: radius,
            },
            &ring,
            1.5,
            None,
        );
    }

    for i in 0..12 {
        let a = (i as f32) * std::f32::consts::TAU / 12.0;
        let (s, c) = a.sin_cos();
        let inner = if i % 3 == 0 { radius - 7.0 } else { radius - 4.0 };
        unsafe {
            ctx.DrawLine(
                D2D_POINT_2F { x: cx + c * inner, y: cy + s * inner },
                D2D_POINT_2F { x: cx + c * radius, y: cy + s * radius },
                &tick,
                if i % 3 == 0 { 1.6 } else { 1.0 },
                None,
            );
        }
    }

    for (lbl, ox, oy) in [
        ("N", 0.0, -radius + 13.0),
        ("S", 0.0, radius - 14.0),
        ("E", radius - 13.0, 0.0),
        ("W", -radius + 13.0, 0.0),
    ] {
        draw_single_line(
            ctx,
            lbl,
            &cardinal_fmt,
            D2D_RECT_F {
                left: cx + ox - 10.0,
                top: cy + oy - 7.0,
                right: cx + ox + 10.0,
                bottom: cy + oy + 7.0,
            },
            &text_b,
        );
    }

    // Meteorological wind direction is where wind comes FROM (0 = North).
    let rad = (direction_deg - 90.0).to_radians();
    let (sin, cos) = rad.sin_cos();
    let tip_x = cx + cos * (radius - 16.0);
    let tip_y = cy + sin * (radius - 16.0);
    let tail_x = cx - cos * (radius - 20.0);
    let tail_y = cy - sin * (radius - 20.0);
    unsafe {
        ctx.DrawLine(
            D2D_POINT_2F { x: tail_x, y: tail_y },
            D2D_POINT_2F { x: tip_x, y: tip_y },
            &arrow,
            2.4,
            None,
        );
        ctx.FillEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: tip_x, y: tip_y },
                radiusX: 4.0,
                radiusY: 4.0,
            },
            &arrow,
        );
        ctx.FillEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: 3.0,
                radiusY: 3.0,
            },
            &text_b,
        );
    }
    Ok(())
}

/// Draws a clean semi-circular solar arc with horizon line and sun position marker.
pub fn draw_solar_arc(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    rect: D2D_RECT_F,
    progress: f32,
    mini: bool,
    is_dark: bool,
) -> Result<()> {
    let w = rect.right - rect.left;
    let h = rect.bottom - rect.top;
    let cx = (rect.left + rect.right) * 0.5;
    let horizon_y = rect.bottom - if mini { 4.0 } else { 10.0 };
    let r = (w * 0.42).min(h - if mini { 8.0 } else { 18.0 }).max(14.0);

    let get_b = |c: D2D1_COLOR_F| -> Result<ID2D1SolidColorBrush> {
        if let Some(cc) = cache {
            cc.borrow_mut().solid(ctx, c)
        } else {
            Ok(unsafe { ctx.CreateSolidColorBrush(&c, None)? })
        }
    };
    let horizon_b = get_b(if is_dark { rgba(1.0, 1.0, 1.0, 0.25) } else { rgba(0.08, 0.12, 0.22, 0.22) })?;
    let track_b = get_b(if is_dark { rgba(1.0, 1.0, 1.0, 0.22) } else { rgba(0.08, 0.12, 0.22, 0.16) })?;
    let lit_b = get_b(if is_dark { rgba(1.0, 0.80, 0.30, 0.94) } else { rgba(0.92, 0.54, 0.04, 0.94) })?;
    let glow_b = get_b(if is_dark { rgba(1.0, 0.82, 0.32, 0.28) } else { rgba(0.96, 0.62, 0.10, 0.24) })?;
    let sun_b = get_b(if is_dark { rgba(1.0, 0.92, 0.55, 1.0) } else { rgba(0.96, 0.58, 0.02, 1.0) })?;

    unsafe {
        ctx.DrawLine(
            D2D_POINT_2F { x: rect.left + 4.0, y: horizon_y },
            D2D_POINT_2F { x: rect.right - 4.0, y: horizon_y },
            &horizon_b,
            1.0,
            None,
        );
    }

    let factory = unsafe { ctx.GetFactory()? };
    // Full background semicircle arc (left -> top -> right)
    let bg_path = unsafe { factory.CreatePathGeometry()? };
    let sink = unsafe { bg_path.Open()? };
    unsafe {
        sink.BeginFigure(
            D2D_POINT_2F { x: cx - r, y: horizon_y },
            D2D1_FIGURE_BEGIN_HOLLOW,
        );
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: D2D_POINT_2F { x: cx + r, y: horizon_y },
            size: D2D_SIZE_F { width: r, height: r },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        sink.Close()?;
        ctx.DrawGeometry(&bg_path, &track_b, if mini { 2.0 } else { 3.0 }, None);
    }

    let p = progress.clamp(0.0, 1.0);
    let angle = std::f32::consts::PI * (1.0 - p);
    let sun_x = cx + r * angle.cos();
    let sun_y = horizon_y - r * angle.sin();

    if p > 0.01 {
        let lit_path = unsafe { factory.CreatePathGeometry()? };
        let l_sink = unsafe { lit_path.Open()? };
        unsafe {
            l_sink.BeginFigure(
                D2D_POINT_2F { x: cx - r, y: horizon_y },
                D2D1_FIGURE_BEGIN_HOLLOW,
            );
            l_sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: sun_x, y: sun_y },
                size: D2D_SIZE_F { width: r, height: r },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            l_sink.EndFigure(D2D1_FIGURE_END_OPEN);
            l_sink.Close()?;
            ctx.DrawGeometry(&lit_path, &lit_b, if mini { 2.2 } else { 3.2 }, None);
        }
    }

    let dot_r = if mini { 3.4 } else { 5.2 };
    unsafe {
        ctx.FillEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: sun_x, y: sun_y },
                radiusX: dot_r * 1.9,
                radiusY: dot_r * 1.9,
            },
            &glow_b,
        );
        ctx.FillEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: sun_x, y: sun_y },
                radiusX: dot_r,
                radiusY: dot_r,
            },
            &sun_b,
        );
    }
    Ok(())
}

/// Draws a multi-segment color scale bar (used by AQI and UV) with a crisp marker dot.
pub fn draw_segmented_scale_bar(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    rect: D2D_RECT_F,
    segments: &[D2D1_COLOR_F],
    marker_frac: f32,
) -> Result<()> {
    let n = segments.len();
    if n == 0 {
        return Ok(());
    }
    let w = (rect.right - rect.left).max(10.0);
    let h = (rect.bottom - rect.top).max(4.0);
    let gap = 2.0;
    let seg_w = ((w - gap * (n.saturating_sub(1)) as f32) / n as f32).max(2.0);
    for (i, col) in segments.iter().enumerate() {
        let x0 = rect.left + i as f32 * (seg_w + gap);
        let b = if let Some(cc) = cache {
            cc.borrow_mut().solid(ctx, *col)?
        } else {
            unsafe { ctx.CreateSolidColorBrush(col, None)? }
        };
        unsafe {
            ctx.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: x0,
                        top: rect.top,
                        right: (x0 + seg_w).min(rect.right),
                        bottom: rect.bottom,
                    },
                    radiusX: h * 0.5,
                    radiusY: h * 0.5,
                },
                &b,
            );
        }
    }
    let mx = rect.left + marker_frac.clamp(0.0, 1.0) * w;
    let my = (rect.top + rect.bottom) * 0.5;
    let ring = if let Some(cc) = cache {
        cc.borrow_mut().solid(ctx, rgba(0.08, 0.12, 0.22, 0.85))?
    } else {
        unsafe { ctx.CreateSolidColorBrush(&rgba(0.08, 0.12, 0.22, 0.85), None)? }
    };
    let dot = if let Some(cc) = cache {
        cc.borrow_mut().solid(ctx, rgba(1.0, 1.0, 1.0, 1.0))?
    } else {
        unsafe { ctx.CreateSolidColorBrush(&rgba(1.0, 1.0, 1.0, 1.0), None)? }
    };
    unsafe {
        ctx.FillEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: mx, y: my },
                radiusX: h * 0.85 + 1.5,
                radiusY: h * 0.85 + 1.5,
            },
            &ring,
        );
        ctx.FillEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: mx, y: my },
                radiusX: h * 0.85,
                radiusY: h * 0.85,
            },
            &dot,
        );
    }
    Ok(())
}

/// Renders one of the 8 interactive detail screens inside a translated slide layer.
/// Returns the total scrollable content height (in DIPs) so the flyout knows `max_scroll`.
pub fn render_detail_screen(
    screen: WeatherScreen,
    weather: &WeatherData,
    d: &mut DetailRenderCtx<'_>,
) -> Result<f32> {
    let theme_pal = ThemePalette::for_theme_with_accent(
        if d.is_dark {
            ResolvedTheme::Dark
        } else {
            ResolvedTheme::Light
        },
        d.windows_accent,
    );
    let text_primary = d.cache.borrow_mut().solid(d.ctx, theme_pal.text_primary)?;
    let text_secondary = d.cache.borrow_mut().solid(d.ctx, theme_pal.text_secondary)?;
    let text_muted = d.cache.borrow_mut().solid(d.ctx, theme_pal.text_muted)?;

    let title = match screen {
        WeatherScreen::DailyForecast => i18n::weather_detail_daily(d.lang),
        WeatherScreen::Precipitation => i18n::weather_detail_precip(d.lang),
        WeatherScreen::Wind => i18n::weather_detail_wind(d.lang),
        WeatherScreen::AirQuality => i18n::weather_detail_aqi(d.lang),
        WeatherScreen::Humidity => i18n::weather_detail_humidity(d.lang),
        WeatherScreen::SunriseSunset => i18n::weather_detail_sun(d.lang),
        WeatherScreen::UvIndex => i18n::weather_detail_uv(d.lang),
        WeatherScreen::Pressure => i18n::weather_detail_pressure(d.lang),
        WeatherScreen::Overview => "",
    };

    // Sticky frosted detail header (y: 0..46) when scrolled — PushAxisAlignedClip + rounded rect (0 PushLayer!)
    if d.scroll_y > 14.0 {
        let alpha = ((d.scroll_y - 14.0) / 30.0).clamp(0.0, 1.0);
        let clip = D2D_RECT_F {
            left: 0.0,
            top: 0.0,
            right: d.w,
            bottom: 46.0,
        };
        let hdr_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: d.w,
                bottom: 72.0,
            },
            radiusX: FLYOUT_CORNER_RADIUS,
            radiusY: FLYOUT_CORNER_RADIUS,
        };
        let hb_opt = d
            .cache
            .borrow_mut()
            .dynamic_solid(
                d.ctx,
                if d.is_dark {
                    rgba(0.06, 0.08, 0.14, 0.30 * alpha)
                } else {
                    rgba(0.95, 0.97, 1.0, 0.72 * alpha)
                },
            )
            .ok();
        let line_opt = d
            .cache
            .borrow_mut()
            .dynamic_solid(
                d.ctx,
                if d.is_dark {
                    rgba(1.0, 1.0, 1.0, 0.16 * alpha)
                } else {
                    rgba(0.08, 0.12, 0.22, 0.12 * alpha)
                },
            )
            .ok();
        unsafe {
            d.ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            if let Some(hb) = hb_opt {
                d.ctx.FillRoundedRectangle(&hdr_rr, &hb);
            }
            if let Some(line_b) = line_opt {
                d.ctx.DrawLine(
                    D2D_POINT_2F { x: 0.0, y: 45.5 },
                    D2D_POINT_2F { x: d.w, y: 45.5 },
                    &line_b,
                    1.0,
                    None,
                );
            }
            d.ctx.PopAxisAlignedClip();
        }
    }

    // Sticky detail header (y: 10..38)
    let back_rect = D2D_RECT_F {
        left: 10.0,
        top: 10.0,
        right: 84.0,
        bottom: 38.0,
    };
    let back_hov = d.hovered_action == Some(WeatherFlyoutAction::NavigateBack);
    let btn_b = d.cache.borrow_mut().solid(
        d.ctx,
        if back_hov { theme_pal.button_hover_bg } else { theme_pal.button_bg },
    )?;
    let mut prev_tf = Matrix3x2::identity();
    let back_local = scale_around_matrix(
        (back_rect.left + back_rect.right) * 0.5,
        (back_rect.top + back_rect.bottom) * 0.5,
        d.back_scale.clamp(0.8, 1.2),
        0.0,
        0.0,
    );
    unsafe {
        d.ctx.GetTransform(&mut prev_tf);
        d.ctx.SetTransform(&mul_matrix3x2(back_local, prev_tf));
    }
    if !weather_backdrop::draw_frosted_weather_card_backdrop(
        d.ctx,
        d.cache,
        back_rect,
        if back_hov { 1.0 } else { 0.0 },
        8.0,
        d.is_dark,
    ) {
        unsafe {
            d.ctx.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: back_rect,
                    radiusX: 8.0,
                    radiusY: 8.0,
                },
                &btn_b,
            );
        }
    }
    draw_back_arrow(d.ctx, Some(d.cache), back_rect.left + 14.0, 24.0, &theme_pal.text_primary);
    d.gfx.draw_cached_text(
        d.ctx,
        i18n::weather_back(d.lang),
        12.0,
        DWRITE_FONT_WEIGHT_SEMI_BOLD,
        Some(DWRITE_TEXT_ALIGNMENT_LEADING),
        D2D_RECT_F {
            left: back_rect.left + 26.0,
            top: back_rect.top,
            right: back_rect.right - 6.0,
            bottom: back_rect.bottom,
        },
        &text_primary,
    );
    unsafe {
        d.ctx.SetTransform(&prev_tf);
    }
    d.push_hit(back_rect, WeatherFlyoutAction::NavigateBack);

    d.gfx.draw_cached_text(
        d.ctx,
        title,
        15.0,
        DWRITE_FONT_WEIGHT_SEMI_BOLD,
        Some(DWRITE_TEXT_ALIGNMENT_CENTER),
        D2D_RECT_F {
            left: 92.0,
            top: 10.0,
            right: d.w - 92.0,
            bottom: 38.0,
        },
        &text_primary,
    );

    let content_top = 48.0;
    let scroll_h = (d.h - content_top).max(1.0);
    let top_a = if d.scroll_y > 2.0 { 0.0 } else { 1.0 };
    let top_feather = (18.0 / scroll_h).clamp(0.01, 0.16);
    let bot_feather_start = (1.0 - 36.0 / scroll_h).clamp(0.70, 0.96);
    let bot_feather_end = (1.0 - 4.0 / scroll_h).clamp(0.88, 0.995);
    let fade_stops = [
        D2D1_GRADIENT_STOP { position: 0.0, color: rgba(1.0, 1.0, 1.0, top_a) },
        D2D1_GRADIENT_STOP { position: top_feather, color: rgba(1.0, 1.0, 1.0, 1.0) },
        D2D1_GRADIENT_STOP { position: bot_feather_start, color: rgba(1.0, 1.0, 1.0, 1.0) },
        D2D1_GRADIENT_STOP { position: bot_feather_end, color: rgba(1.0, 1.0, 1.0, 0.0) },
        D2D1_GRADIENT_STOP { position: 1.0, color: rgba(1.0, 1.0, 1.0, 0.0) },
    ];
    let fade_brush = unsafe {
        ID2D1RenderTarget::CreateGradientStopCollection(
            d.ctx,
            &fade_stops,
            D2D1_GAMMA_2_2,
            D2D1_EXTEND_MODE_CLAMP,
        )
        .ok()
        .and_then(|sc| {
            let lprops = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F { x: 0.0, y: content_top },
                endPoint: D2D_POINT_2F { x: 0.0, y: d.h },
            };
            d.ctx.CreateLinearGradientBrush(&lprops, None, &sc).ok()
        })
    };
    let scroll_bounds = D2D_RECT_F {
        left: 0.0,
        top: content_top,
        right: d.w,
        bottom: d.h,
    };
    let scroll_layer = D2D1_LAYER_PARAMETERS1 {
        contentBounds: scroll_bounds,
        geometricMask: ManuallyDrop::new(None),
        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        maskTransform: Matrix3x2::identity(),
        opacity: 1.0,
        opacityBrush: ManuallyDrop::new(fade_brush.map(|b| b.into())),
        layerOptions: D2D1_LAYER_OPTIONS1_NONE,
    };
    unsafe {
        d.ctx.PushLayer(&scroll_layer, None);
        drop(ManuallyDrop::into_inner(scroll_layer.geometricMask));
        drop(ManuallyDrop::into_inner(scroll_layer.opacityBrush));
    }
    let mut prev_transform = Matrix3x2::identity();
    unsafe {
        d.ctx.GetTransform(&mut prev_transform);
        let scroll_tx = Matrix3x2::translation(0.0, -d.scroll_y) * prev_transform;
        d.ctx.SetTransform(&scroll_tx);
    }

    let pad = 10.0;
    let card_w = (d.w - pad * 2.0).max(100.0);
    let content_h = match screen {
        WeatherScreen::DailyForecast => render_daily_detail(
            d,
            weather,
            pad,
            content_top,
            card_w,
            &text_primary,
            &text_secondary,
            &text_muted,
        )?,
        WeatherScreen::Precipitation => render_precip_detail(
            d,
            weather,
            pad,
            content_top,
            card_w,
            &text_primary,
            &text_secondary,
            &text_muted,
        )?,
        WeatherScreen::Wind => render_wind_detail(
            d,
            weather,
            pad,
            content_top,
            card_w,
            &text_primary,
            &text_secondary,
            &text_muted,
        )?,
        WeatherScreen::AirQuality => render_aqi_detail(
            d,
            weather,
            pad,
            content_top,
            card_w,
            &text_primary,
            &text_secondary,
            &text_muted,
        )?,
        WeatherScreen::Humidity => render_humidity_detail(
            d,
            weather,
            pad,
            content_top,
            card_w,
            &text_primary,
            &text_secondary,
            &text_muted,
        )?,
        WeatherScreen::SunriseSunset => render_sunrise_detail(
            d,
            weather,
            pad,
            content_top,
            card_w,
            &text_primary,
            &text_secondary,
            &text_muted,
        )?,
        WeatherScreen::UvIndex => render_uv_detail(
            d,
            weather,
            pad,
            content_top,
            card_w,
            &text_primary,
            &text_secondary,
            &text_muted,
        )?,
        WeatherScreen::Pressure => render_pressure_detail(
            d,
            weather,
            pad,
            content_top,
            card_w,
            &text_primary,
            &text_secondary,
            &text_muted,
        )?,
        WeatherScreen::Overview => 0.0,
    };

    unsafe {
        d.ctx.SetTransform(&prev_transform);
        d.ctx.PopLayer();
    }

    let _ = D2D1_ARC_SIZE_LARGE;
    Ok(content_h)
}

#[allow(clippy::too_many_arguments)]
fn render_daily_detail(
    d: &mut DetailRenderCtx<'_>,
    weather: &WeatherData,
    pad: f32,
    y0: f32,
    card_w: f32,
    tp: &ID2D1SolidColorBrush,
    ts: &ID2D1SolidColorBrush,
    tm: &ID2D1SolidColorBrush,
) -> Result<f32> {
    let mut y = y0 + 2.0;
    let days = &weather.daily;
    if days.is_empty() {
        return Ok(0.0);
    }
    let selected = d.selected_day.min(days.len() - 1);
    let week_min = days.iter().map(|x| x.temp_min).fold(f32::INFINITY, f32::min);
    let week_max = days.iter().map(|x| x.temp_max).fold(f32::NEG_INFINITY, f32::max);
    let span = (week_max - week_min).max(1.0);

    let list_h = days.len() as f32 * 36.0 + 16.0;
    let list_rect = D2D_RECT_F {
        left: pad,
        top: y,
        right: pad + card_w,
        bottom: y + list_h,
    };
    draw_glass_card_frosted(d.ctx, d.cache, list_rect, false, false, 16.0, d.is_dark)?;

    let day_fmt = d
        .gfx
        .create_aligned_text_format(12.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING)?;
    let pct_fmt = d
        .gfx
        .create_aligned_text_format(10.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING)?;
    let lo_fmt = d
        .gfx
        .create_aligned_text_format(11.5, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_TRAILING)?;
    let hi_fmt = d
        .gfx
        .create_aligned_text_format(12.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING)?;
    let track_b = d.cache.borrow_mut().solid(
        d.ctx,
        if d.is_dark { rgba(1.0, 1.0, 1.0, 0.18) } else { rgba(0.08, 0.12, 0.22, 0.14) },
    )?;
    let range_b = d.cache.borrow_mut().solid(
        d.ctx,
        if d.is_dark { rgba(1.0, 0.80, 0.34, 0.94) } else { rgba(0.95, 0.56, 0.10, 0.94) },
    )?;
    let sel_b = d.cache.borrow_mut().solid(
        d.ctx,
        if d.is_dark { rgba(1.0, 1.0, 1.0, 0.16) } else { rgba(0.08, 0.12, 0.22, 0.10) },
    )?;
    let hov_b = d.cache.borrow_mut().solid(
        d.ctx,
        if d.is_dark { rgba(1.0, 1.0, 1.0, 0.08) } else { rgba(0.08, 0.12, 0.22, 0.055) },
    )?;
    let cyan = if d.is_dark { rgba(0.61, 0.87, 1.0, 0.96) } else { rgba(0.00, 0.42, 0.88, 0.96) };
    let precip_b = d.cache.borrow_mut().solid(d.ctx, cyan)?;

    // Shared `layoutId`-style gliding highlight pill for the selected day
    let sel_row_y = y + 8.0 + selected as f32 * 36.0;
    let sel_target = D2D_RECT_F {
        left: pad + 8.0,
        top: sel_row_y,
        right: pad + card_w - 8.0,
        bottom: sel_row_y + 34.0,
    };
    if d.capture_hits || !d.daily_pill.is_initialized() {
        d.daily_pill.set_target(sel_target);
    }
    let pill_r = d.daily_pill.current();
    unsafe {
        d.ctx.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: pill_r,
                radiusX: 8.0,
                radiusY: 8.0,
            },
            &sel_b,
        );
    }

    for (i, item) in days.iter().enumerate() {
        let row_y = y + 8.0 + i as f32 * 36.0;
        let row_rect = D2D_RECT_F {
            left: pad + 8.0,
            top: row_y,
            right: pad + card_w - 8.0,
            bottom: row_y + 34.0,
        };
        let cy = (row_rect.top + row_rect.bottom) * 0.5;
        let is_hov = d.hovered_action == Some(WeatherFlyoutAction::SelectDailyDay(i));
        if i != selected && is_hov {
            unsafe {
                d.ctx.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: row_rect,
                        radiusX: 8.0,
                        radiusY: 8.0,
                    },
                    &hov_b,
                );
            }
        }
        // Hit target adjusted to window coordinates (-scroll_y) and clamped to visible scroll viewport.
        let hit_top = (row_rect.top - d.scroll_y).max(52.0);
        let hit_bottom = (row_rect.bottom - d.scroll_y).min(d.h - 18.0);
        if hit_bottom > hit_top + 1.0 {
            let hit_rect = D2D_RECT_F {
                left: row_rect.left,
                top: hit_top,
                right: row_rect.right,
                bottom: hit_bottom,
            };
            d.push_hit(hit_rect, WeatherFlyoutAction::SelectDailyDay(i));
        }

        draw_single_line(
            d.ctx,
            &format_short_day_label_loc(&item.date, i, d.lang),
            &day_fmt,
            D2D_RECT_F {
                left: row_rect.left + 8.0,
                top: row_rect.top,
                right: row_rect.left + 82.0,
                bottom: row_rect.bottom,
            },
            if i == selected { tp } else { ts },
        );
        draw_weather_condition_cached(
            d.ctx,
            Some(d.cache),
            D2D_RECT_F {
                left: row_rect.left + 86.0,
                top: cy - 9.0,
                right: row_rect.left + 104.0,
                bottom: cy + 9.0,
            },
            wmo_to_condition(item.weather_code, true),
            d.icon_palette,
        );
        if let Some(p) = item.precip_prob_max.filter(|&p| p >= 10) {
            draw_droplet_icon_cached(
                d.ctx,
                Some(d.cache),
                D2D_RECT_F {
                    left: row_rect.left + 114.0,
                    top: cy - 5.0,
                    right: row_rect.left + 122.0,
                    bottom: cy + 5.0,
                },
                &cyan,
            );
            draw_single_line(
                d.ctx,
                &format!("{p}%"),
                &pct_fmt,
                D2D_RECT_F {
                    left: row_rect.left + 125.0,
                    top: row_rect.top,
                    right: row_rect.left + 160.0,
                    bottom: row_rect.bottom,
                },
                &precip_b,
            );
        }

        draw_single_line(
            d.ctx,
            &format!("{}°", item.temp_min.round() as i32),
            &lo_fmt,
            D2D_RECT_F {
                left: row_rect.right - 144.0,
                top: row_rect.top,
                right: row_rect.right - 114.0,
                bottom: row_rect.bottom,
            },
            tm,
        );
        let bl = row_rect.right - 106.0;
        let br = row_rect.right - 40.0;
        let bw = (br - bl).max(12.0);
        let f0 = ((item.temp_min - week_min) / span).clamp(0.0, 1.0);
        let f1 = ((item.temp_max - week_min) / span).clamp(f0, 1.0);
        unsafe {
            d.ctx.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: bl,
                        top: cy - 2.5,
                        right: br,
                        bottom: cy + 2.5,
                    },
                    radiusX: 2.5,
                    radiusY: 2.5,
                },
                &track_b,
            );
            d.ctx.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: bl + f0 * bw,
                        top: cy - 2.5,
                        right: (bl + f1 * bw).max(bl + f0 * bw + 4.0).min(br),
                        bottom: cy + 2.5,
                    },
                    radiusX: 2.5,
                    radiusY: 2.5,
                },
                &range_b,
            );
        }
        draw_single_line(
            d.ctx,
            &format!("{}°", item.temp_max.round() as i32),
            &hi_fmt,
            D2D_RECT_F {
                left: row_rect.right - 36.0,
                top: row_rect.top,
                right: row_rect.right - 4.0,
                bottom: row_rect.bottom,
            },
            tp,
        );
    }

    y += list_h + 12.0;

    // Selected Day Breakdown Card
    let sel = &days[selected];
    let det_h = 186.0;
    let det_rect = D2D_RECT_F {
        left: pad,
        top: y,
        right: pad + card_w,
        bottom: y + det_h,
    };
    draw_glass_card_frosted(d.ctx, d.cache, det_rect, false, false, 16.0, d.is_dark)?;

    let head_fmt = d.gfx.create_text_format(13.5, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
    let lbl_fmt = d.gfx.create_text_format(11.0, DWRITE_FONT_WEIGHT_NORMAL)?;
    let val_fmt = d.gfx.create_text_format(12.5, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;

    draw_single_line(
        d.ctx,
        &format!(
            "{}  ·  {}",
            format_short_day_label_loc(&sel.date, selected, d.lang),
            wmo_description_loc(sel.weather_code, d.lang)
        ),
        &head_fmt,
        D2D_RECT_F {
            left: det_rect.left + 14.0,
            top: det_rect.top + 12.0,
            right: det_rect.right - 46.0,
            bottom: det_rect.top + 34.0,
        },
        tp,
    );
    draw_weather_condition_cached(
        d.ctx,
        Some(d.cache),
        D2D_RECT_F {
            left: det_rect.right - 38.0,
            top: det_rect.top + 10.0,
            right: det_rect.right - 14.0,
            bottom: det_rect.top + 34.0,
        },
        wmo_to_condition(sel.weather_code, true),
        d.icon_palette,
    );

    let feels_range = match (sel.apparent_min, sel.apparent_max) {
        (Some(lo), Some(hi)) => format!("{}° / {}°", lo.round() as i32, hi.round() as i32),
        _ => format!("{}° / {}°", sel.temp_min.round() as i32, sel.temp_max.round() as i32),
    };
    let rows = [
        (i18n::weather_feels_range(d.lang), feels_range),
        (
            i18n::weather_detail_precip(d.lang),
            format!(
                "{}%  ·  {:.1} mm",
                sel.precip_prob_max.unwrap_or(0),
                sel.precip_sum_mm
            ),
        ),
        (i18n::weather_max_wind(d.lang), format!("{:.0} km/h", sel.wind_max_kmh)),
        (
            i18n::weather_uv_peak(d.lang),
            format!("{:.1}  ({})", sel.uv_max, uv_risk_label_loc(sel.uv_max, d.lang)),
        ),
        (
            i18n::weather_detail_sun(d.lang),
            format!(
                "{} / {}",
                sel.sunrise.as_deref().map(format_hhmm).unwrap_or_else(|| "--".into()),
                sel.sunset.as_deref().map(format_hhmm).unwrap_or_else(|| "--".into()),
            ),
        ),
    ];
    let mut ry = det_rect.top + 44.0;
    for (k, v) in rows {
        draw_single_line(
            d.ctx,
            k,
            &lbl_fmt,
            D2D_RECT_F {
                left: det_rect.left + 14.0,
                top: ry,
                right: det_rect.left + 160.0,
                bottom: ry + 22.0,
            },
            tm,
        );
        draw_single_line(
            d.ctx,
            &v,
            &val_fmt,
            D2D_RECT_F {
                left: det_rect.left + 150.0,
                top: ry,
                right: det_rect.right - 14.0,
                bottom: ry + 22.0,
            },
            ts,
        );
        ry += 26.0;
    }

    y += det_h + 12.0;
    Ok(y - y0)
}

#[allow(clippy::too_many_arguments)]
fn render_precip_detail(
    d: &mut DetailRenderCtx<'_>,
    weather: &WeatherData,
    pad: f32,
    y0: f32,
    card_w: f32,
    tp: &ID2D1SolidColorBrush,
    ts: &ID2D1SolidColorBrush,
    tm: &ID2D1SolidColorBrush,
) -> Result<f32> {
    let mut y = y0 + 2.0;
    let hero_h = 84.0;
    let hero_r = D2D_RECT_F { left: pad, top: y, right: pad + card_w, bottom: y + hero_h };
    draw_glass_card_frosted(d.ctx, d.cache, hero_r, false, false, 16.0, d.is_dark)?;

    let big_fmt = d.gfx.create_text_format(36.0, DWRITE_FONT_WEIGHT_LIGHT)?;
    let sub_fmt = d.gfx.create_text_format(12.0, DWRITE_FONT_WEIGHT_NORMAL)?;
    let today_sum = weather.daily.first().map(|x| x.precip_sum_mm).unwrap_or(0.0);
    let today_prob = weather.daily.first().and_then(|x| x.precip_prob_max).unwrap_or(0);

    draw_single_line(
        d.ctx,
        &format!("{today_prob}%"),
        &big_fmt,
        D2D_RECT_F { left: pad + 16.0, top: y + 10.0, right: pad + 160.0, bottom: y + 54.0 },
        tp,
    );
    let (precip_sub, chart_hdr, note) = match d.lang {
        Language::En => (
            format!("Today total: {today_sum:.1} mm  ·  Current: {:.1} mm/h", weather.precip_mm),
            "Next 12 hours (Chance % & mm)",
            if today_prob >= 60 {
                "Rain is likely today. Light blue bars show probability; inner dark bars show volume."
            } else if today_prob >= 25 {
                "Scattered showers are possible during the next 12 hours."
            } else {
                "Mostly dry conditions expected across the next 12 hours."
            },
        ),
        Language::Tr => (
            format!("Bugün toplam: {today_sum:.1} mm  ·  Anlık: {:.1} mm/sa", weather.precip_mm),
            "Gelecek 12 saat (Olasılık % ve mm)",
            if today_prob >= 60 {
                "Bugün yağış olasılığı yüksek. Açık mavi çubuklar olasılığı, koyu çubuklar miktarı gösterir."
            } else if today_prob >= 25 {
                "Gelecek 12 saatte yerel sağanak ihtimali bulunuyor."
            } else {
                "Gelecek 12 saat boyunca çoğunlukla yağışsız hava bekleniyor."
            },
        ),
    };
    draw_single_line(
        d.ctx,
        &precip_sub,
        &sub_fmt,
        D2D_RECT_F { left: pad + 16.0, top: y + 54.0, right: pad + card_w - 16.0, bottom: y + 74.0 },
        ts,
    );
    y += hero_h + 12.0;

    let chart_h = 200.0;
    let chart_r = D2D_RECT_F { left: pad, top: y, right: pad + card_w, bottom: y + chart_h };
    draw_glass_card_frosted(d.ctx, d.cache, chart_r, false, false, 16.0, d.is_dark)?;
    let hdr_fmt = d.gfx.create_text_format(12.5, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
    draw_single_line(
        d.ctx,
        chart_hdr,
        &hdr_fmt,
        D2D_RECT_F { left: pad + 14.0, top: y + 10.0, right: pad + card_w - 14.0, bottom: y + 30.0 },
        tp,
    );

    let upcoming = weather.upcoming_hourly(12);
    let probs: Vec<u8> = upcoming.iter().map(|h| h.precip_prob.unwrap_or(0)).collect();
    let mms: Vec<f32> = upcoming.iter().map(|h| h.precip_mm).collect();
    let labels: Vec<String> = upcoming.iter().map(|h| format_hhmm(&h.time)).collect();
    draw_precip_bar_chart(
        d.gfx,
        d.ctx,
        d.cache,
        D2D_RECT_F { left: pad + 8.0, top: y + 34.0, right: pad + card_w - 8.0, bottom: y + chart_h - 10.0 },
        &probs,
        &mms,
        &labels,
        d.is_dark,
    )?;
    y += chart_h + 12.0;

    let info_h = 68.0;
    let info_r = D2D_RECT_F { left: pad, top: y, right: pad + card_w, bottom: y + info_h };
    draw_glass_card_frosted(d.ctx, d.cache, info_r, false, false, 16.0, d.is_dark)?;
    let wrap_fmt =
        d.gfx.create_wrapped_text_format(11.5, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING)?;
    if let Ok((layout, _)) = d.gfx.measure_wrapped_text_layout(note, &wrap_fmt, card_w - 28.0) {
        unsafe {
            d.ctx.DrawTextLayout(
                D2D_POINT_2F { x: pad + 14.0, y: y + 14.0 },
                &layout,
                tm,
                windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
    }
    y += info_h + 12.0;
    Ok(y - y0)
}

#[allow(clippy::too_many_arguments)]
fn render_wind_detail(
    d: &mut DetailRenderCtx<'_>,
    weather: &WeatherData,
    pad: f32,
    y0: f32,
    card_w: f32,
    tp: &ID2D1SolidColorBrush,
    ts: &ID2D1SolidColorBrush,
    tm: &ID2D1SolidColorBrush,
) -> Result<f32> {
    let mut y = y0 + 2.0;
    let hero_h = 140.0;
    let hero_r = D2D_RECT_F { left: pad, top: y, right: pad + card_w, bottom: y + hero_h };
    draw_glass_card_frosted(d.ctx, d.cache, hero_r, false, false, 16.0, d.is_dark)?;

    let big_fmt = d.gfx.create_text_format(36.0, DWRITE_FONT_WEIGHT_LIGHT)?;
    let lbl_fmt = d.gfx.create_text_format(12.0, DWRITE_FONT_WEIGHT_NORMAL)?;
    let strong_fmt = d.gfx.create_text_format(13.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;

    draw_single_line(
        d.ctx,
        &format!("{:.0}", weather.wind_speed_kmh),
        &big_fmt,
        D2D_RECT_F { left: pad + 16.0, top: y + 16.0, right: pad + 120.0, bottom: y + 60.0 },
        tp,
    );
    draw_single_line(
        d.ctx,
        "km/h",
        &lbl_fmt,
        D2D_RECT_F { left: pad + 18.0, top: y + 60.0, right: pad + 140.0, bottom: y + 78.0 },
        tm,
    );
    draw_single_line(
        d.ctx,
        &format!(
            "{}: {:.0} km/h",
            i18n::weather_gusts_short(d.lang),
            weather.wind_gusts_kmh.max(weather.wind_speed_kmh)
        ),
        &strong_fmt,
        D2D_RECT_F { left: pad + 16.0, top: y + 88.0, right: pad + 190.0, bottom: y + 108.0 },
        ts,
    );
    let from_lbl = match d.lang {
        Language::En => format!("From {} ({:.0}°)", wind_compass_label_loc(weather.wind_direction_deg, d.lang), weather.wind_direction_deg),
        Language::Tr => format!("Yön: {} ({:.0}°)", wind_compass_label_loc(weather.wind_direction_deg, d.lang), weather.wind_direction_deg),
    };
    draw_single_line(
        d.ctx,
        &from_lbl,
        &lbl_fmt,
        D2D_RECT_F { left: pad + 16.0, top: y + 110.0, right: pad + 190.0, bottom: y + 130.0 },
        tm,
    );

    draw_wind_compass(
        d.gfx,
        d.ctx,
        d.cache,
        pad + card_w - 72.0,
        y + hero_h * 0.5,
        52.0,
        weather.wind_direction_deg,
        d.is_dark,
    )?;
    y += hero_h + 12.0;

    let chart_h = 200.0;
    let chart_r = D2D_RECT_F { left: pad, top: y, right: pad + card_w, bottom: y + chart_h };
    draw_glass_card_frosted(d.ctx, d.cache, chart_r, false, false, 16.0, d.is_dark)?;
    let upcoming = weather.upcoming_hourly(12);
    let max_gust = upcoming
        .iter()
        .map(|h| h.wind_gusts_kmh)
        .fold(weather.wind_gusts_kmh, f32::max);
    let hdr_fmt = d.gfx.create_text_format(12.5, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
    let wind_hdr = match d.lang {
        Language::En => format!("Hourly wind speed (peak gusts {:.0} km/h)", max_gust),
        Language::Tr => format!("Saatlik rüzgar hızı (en yüksek hamle {:.0} km/h)", max_gust),
    };
    draw_single_line(
        d.ctx,
        &wind_hdr,
        &hdr_fmt,
        D2D_RECT_F { left: pad + 14.0, top: y + 10.0, right: pad + card_w - 14.0, bottom: y + 30.0 },
        tp,
    );
    let speeds: Vec<f32> = upcoming.iter().map(|h| h.wind_speed_kmh).collect();
    let labels: Vec<String> = upcoming.iter().map(|h| format_hhmm(&h.time)).collect();
    draw_smooth_metric_chart(
        d.gfx,
        d.ctx,
        d.cache,
        D2D_RECT_F { left: pad + 8.0, top: y + 34.0, right: pad + card_w - 8.0, bottom: y + chart_h - 10.0 },
        &speeds,
        &labels,
        if d.is_dark { rgba(0.55, 0.88, 1.0, 0.94) } else { rgba(0.00, 0.42, 0.88, 0.94) },
        "",
        None,
        d.is_dark,
    )?;
    y += chart_h + 12.0;
    Ok(y - y0)
}

#[allow(clippy::too_many_arguments)]
fn render_aqi_detail(
    d: &mut DetailRenderCtx<'_>,
    weather: &WeatherData,
    pad: f32,
    y0: f32,
    card_w: f32,
    tp: &ID2D1SolidColorBrush,
    ts: &ID2D1SolidColorBrush,
    tm: &ID2D1SolidColorBrush,
) -> Result<f32> {
    let mut y = y0 + 2.0;
    let hero_h = 132.0;
    let hero_r = D2D_RECT_F { left: pad, top: y, right: pad + card_w, bottom: y + hero_h };
    draw_glass_card_frosted(d.ctx, d.cache, hero_r, false, false, 16.0, d.is_dark)?;

    let aq = weather.air_quality.as_ref();
    let score = aq.and_then(|a| a.us_aqi.or(a.eu_aqi)).unwrap_or(0);
    let has_score = aq.and_then(|a| a.us_aqi.or(a.eu_aqi)).is_some();
    let (cat, advice) = if has_score {
        aqi_category_loc(score, d.lang)
    } else {
        (i18n::weather_unavailable(d.lang), i18n::weather_aqi_loading_desc(d.lang))
    };

    let big_fmt = d.gfx.create_text_format(36.0, DWRITE_FONT_WEIGHT_LIGHT)?;
    let cat_fmt = d.gfx.create_text_format(15.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
    let lbl_fmt = d.gfx.create_text_format(11.5, DWRITE_FONT_WEIGHT_NORMAL)?;

    draw_single_line(
        d.ctx,
        &if has_score { format!("{score}") } else { "--".into() },
        &big_fmt,
        D2D_RECT_F { left: pad + 16.0, top: y + 12.0, right: pad + 100.0, bottom: y + 54.0 },
        tp,
    );
    draw_single_line(
        d.ctx,
        cat,
        &cat_fmt,
        D2D_RECT_F { left: pad + 102.0, top: y + 20.0, right: pad + card_w - 14.0, bottom: y + 46.0 },
        tp,
    );
    draw_segmented_scale_bar(
        d.ctx,
        Some(d.cache),
        D2D_RECT_F { left: pad + 16.0, top: y + 66.0, right: pad + card_w - 16.0, bottom: y + 74.0 },
        &[
            rgba(0.24, 0.82, 0.45, 0.94),
            rgba(0.95, 0.82, 0.25, 0.94),
            rgba(0.98, 0.56, 0.22, 0.94),
            rgba(0.92, 0.30, 0.32, 0.94),
            rgba(0.66, 0.32, 0.82, 0.94),
        ],
        (score as f32 / 300.0).clamp(0.0, 1.0),
    )?;
    let wrap_fmt =
        d.gfx.create_wrapped_text_format(11.5, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING)?;
    if let Ok((layout, _)) = d.gfx.measure_wrapped_text_layout(advice, &wrap_fmt, card_w - 32.0) {
        unsafe {
            d.ctx.DrawTextLayout(
                D2D_POINT_2F { x: pad + 16.0, y: y + 88.0 },
                &layout,
                ts,
                windows::Win32::Graphics::Direct2D::D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
    }
    y += hero_h + 12.0;

    let pol_h = 188.0;
    let pol_r = D2D_RECT_F { left: pad, top: y, right: pad + card_w, bottom: y + pol_h };
    draw_glass_card_frosted(d.ctx, d.cache, pol_r, false, false, 16.0, d.is_dark)?;
    let hdr_fmt = d.gfx.create_text_format(12.5, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
    let val_fmt =
        d.gfx.create_aligned_text_format(12.5, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING)?;
    draw_single_line(
        d.ctx,
        i18n::weather_pollutants(d.lang),
        &hdr_fmt,
        D2D_RECT_F { left: pad + 14.0, top: y + 12.0, right: pad + card_w - 14.0, bottom: y + 32.0 },
        tp,
    );

    let fmt_opt = |v: Option<f32>| match v {
        Some(n) => format!("{n:.1}"),
        None => "--".to_string(),
    };
    let rows = [
        ("PM2.5  (Fine particles)", fmt_opt(aq.and_then(|a| a.pm2_5))),
        ("PM10   (Coarse particles)", fmt_opt(aq.and_then(|a| a.pm10))),
        ("NO₂    (Nitrogen dioxide)", fmt_opt(aq.and_then(|a| a.no2))),
        ("O₃     (Ozone)", fmt_opt(aq.and_then(|a| a.o3))),
        ("CO     (Carbon monoxide)", fmt_opt(aq.and_then(|a| a.co))),
    ];
    let mut ry = y + 42.0;
    for (name, val) in rows {
        draw_single_line(
            d.ctx,
            name,
            &lbl_fmt,
            D2D_RECT_F { left: pad + 14.0, top: ry, right: pad + card_w - 90.0, bottom: ry + 24.0 },
            tm,
        );
        draw_single_line(
            d.ctx,
            &val,
            &val_fmt,
            D2D_RECT_F { left: pad + card_w - 94.0, top: ry, right: pad + card_w - 14.0, bottom: ry + 24.0 },
            tp,
        );
        ry += 28.0;
    }
    y += pol_h + 12.0;
    Ok(y - y0)
}

#[allow(clippy::too_many_arguments)]
fn render_humidity_detail(
    d: &mut DetailRenderCtx<'_>,
    weather: &WeatherData,
    pad: f32,
    y0: f32,
    card_w: f32,
    tp: &ID2D1SolidColorBrush,
    ts: &ID2D1SolidColorBrush,
    tm: &ID2D1SolidColorBrush,
) -> Result<f32> {
    let mut y = y0 + 2.0;
    let hero_h = 88.0;
    let hero_r = D2D_RECT_F { left: pad, top: y, right: pad + card_w, bottom: y + hero_h };
    draw_glass_card_frosted(d.ctx, d.cache, hero_r, false, false, 16.0, d.is_dark)?;

    let big_fmt = d.gfx.create_text_format(36.0, DWRITE_FONT_WEIGHT_LIGHT)?;
    let sub_fmt = d.gfx.create_text_format(12.0, DWRITE_FONT_WEIGHT_NORMAL)?;
    draw_single_line(
        d.ctx,
        &format!("{}%", weather.humidity_percent),
        &big_fmt,
        D2D_RECT_F { left: pad + 16.0, top: y + 10.0, right: pad + 140.0, bottom: y + 54.0 },
        tp,
    );
    let comfort = match d.lang {
        Language::En => match weather.humidity_percent {
            0..=29 => "Dry air — consider staying hydrated.",
            30..=60 => "Comfortable humidity level.",
            61..=75 => "Slightly humid conditions.",
            _ => "High humidity — feels heavier outside.",
        },
        Language::Tr => match weather.humidity_percent {
            0..=29 => "Kuru hava — bol su içmeniz önerilir.",
            30..=60 => "İdeal ve konforlu nem seviyesi.",
            61..=75 => "Hafif nemli hava koşulları.",
            _ => "Yüksek nem — dışarısı daha bunaltıcı hissedilebilir.",
        },
    };
    draw_single_line(
        d.ctx,
        &format!("{}: {}°  ·  {comfort}", i18n::weather_dew_point(d.lang), weather.dew_point.round() as i32),
        &sub_fmt,
        D2D_RECT_F { left: pad + 16.0, top: y + 56.0, right: pad + card_w - 14.0, bottom: y + 76.0 },
        ts,
    );
    y += hero_h + 12.0;

    let chart_h = 200.0;
    let chart_r = D2D_RECT_F { left: pad, top: y, right: pad + card_w, bottom: y + chart_h };
    draw_glass_card_frosted(d.ctx, d.cache, chart_r, false, false, 16.0, d.is_dark)?;
    let hdr_fmt = d.gfx.create_text_format(12.5, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
    draw_single_line(
        d.ctx,
        i18n::pick(d.lang, "Hourly relative humidity (%)", "Saatlik bağıl nem (%)"),
        &hdr_fmt,
        D2D_RECT_F { left: pad + 14.0, top: y + 10.0, right: pad + card_w - 14.0, bottom: y + 30.0 },
        tp,
    );
    let upcoming = weather.upcoming_hourly(12);
    let vals: Vec<f32> = upcoming.iter().map(|h| h.humidity as f32).collect();
    let labels: Vec<String> = upcoming.iter().map(|h| format_hhmm(&h.time)).collect();
    draw_smooth_metric_chart(
        d.gfx,
        d.ctx,
        d.cache,
        D2D_RECT_F { left: pad + 8.0, top: y + 34.0, right: pad + card_w - 8.0, bottom: y + chart_h - 10.0 },
        &vals,
        &labels,
        if d.is_dark { rgba(0.45, 0.85, 0.96, 0.94) } else { rgba(0.02, 0.48, 0.78, 0.94) },
        "%",
        Some((0.0, 100.0)),
        d.is_dark,
    )?;
    y += chart_h + 12.0;

    let _ = tm;
    Ok(y - y0)
}

#[allow(clippy::too_many_arguments)]
fn render_sunrise_detail(
    d: &mut DetailRenderCtx<'_>,
    weather: &WeatherData,
    pad: f32,
    y0: f32,
    card_w: f32,
    tp: &ID2D1SolidColorBrush,
    ts: &ID2D1SolidColorBrush,
    tm: &ID2D1SolidColorBrush,
) -> Result<f32> {
    let mut y = y0 + 2.0;
    let today = weather.daily.first();
    let sr = today.and_then(|d| d.sunrise.as_deref());
    let ss = today.and_then(|d| d.sunset.as_deref());
    let progress = compute_solar_progress(&weather.current_time, sr, ss);

    let arc_h = 196.0;
    let arc_r = D2D_RECT_F { left: pad, top: y, right: pad + card_w, bottom: y + arc_h };
    draw_glass_card_frosted(d.ctx, d.cache, arc_r, false, false, 16.0, d.is_dark)?;
    draw_solar_arc(
        d.ctx,
        Some(d.cache),
        D2D_RECT_F { left: pad + 20.0, top: y + 18.0, right: pad + card_w - 20.0, bottom: y + 148.0 },
        progress,
        false,
        d.is_dark,
    )?;

    let lbl_fmt = d.gfx.create_text_format(11.0, DWRITE_FONT_WEIGHT_NORMAL)?;
    let val_fmt = d.gfx.create_text_format(14.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
    let rt_fmt =
        d.gfx.create_aligned_text_format(11.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_TRAILING)?;
    let rv_fmt =
        d.gfx.create_aligned_text_format(14.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_TRAILING)?;

    draw_single_line(
        d.ctx,
        i18n::weather_sunrise(d.lang),
        &lbl_fmt,
        D2D_RECT_F { left: pad + 18.0, top: y + 148.0, right: pad + 140.0, bottom: y + 164.0 },
        tm,
    );
    draw_single_line(
        d.ctx,
        &sr.map(format_hhmm).unwrap_or_else(|| "--:--".into()),
        &val_fmt,
        D2D_RECT_F { left: pad + 18.0, top: y + 164.0, right: pad + 140.0, bottom: y + 186.0 },
        tp,
    );
    draw_single_line(
        d.ctx,
        i18n::weather_sunset(d.lang),
        &rt_fmt,
        D2D_RECT_F { left: pad + card_w - 140.0, top: y + 148.0, right: pad + card_w - 18.0, bottom: y + 164.0 },
        tm,
    );
    draw_single_line(
        d.ctx,
        &ss.map(format_hhmm).unwrap_or_else(|| "--:--".into()),
        &rv_fmt,
        D2D_RECT_F { left: pad + card_w - 140.0, top: y + 164.0, right: pad + card_w - 18.0, bottom: y + 186.0 },
        tp,
    );
    y += arc_h + 12.0;

    let info_h = 112.0;
    let info_r = D2D_RECT_F { left: pad, top: y, right: pad + card_w, bottom: y + info_h };
    draw_glass_card_frosted(d.ctx, d.cache, info_r, false, false, 16.0, d.is_dark)?;
    let daylight = format_daylight_duration(sr, ss);
    let rows = [
        (i18n::weather_daylight_dur(d.lang), daylight),
        (
            i18n::weather_solar_progress(d.lang),
            format!("{}%", (progress * 100.0).round() as i32),
        ),
        (
            i18n::weather_golden_hour(d.lang),
            if let Some(sunset_s) = ss {
                match d.lang {
                    Language::En => format!("~1 hr before {}", format_hhmm(sunset_s)),
                    Language::Tr => format!("{} öncesi ~1 sa", format_hhmm(sunset_s)),
                }
            } else {
                "--".into()
            },
        ),
    ];
    let mut ry = y + 16.0;
    for (k, v) in rows {
        draw_single_line(
            d.ctx,
            k,
            &lbl_fmt,
            D2D_RECT_F { left: pad + 16.0, top: ry, right: pad + 170.0, bottom: ry + 24.0 },
            tm,
        );
        draw_single_line(
            d.ctx,
            &v,
            &val_fmt,
            D2D_RECT_F { left: pad + 160.0, top: ry, right: pad + card_w - 16.0, bottom: ry + 24.0 },
            ts,
        );
        ry += 28.0;
    }
    y += info_h + 12.0;
    Ok(y - y0)
}

#[allow(clippy::too_many_arguments)]
fn render_uv_detail(
    d: &mut DetailRenderCtx<'_>,
    weather: &WeatherData,
    pad: f32,
    y0: f32,
    card_w: f32,
    tp: &ID2D1SolidColorBrush,
    ts: &ID2D1SolidColorBrush,
    tm: &ID2D1SolidColorBrush,
) -> Result<f32> {
    let mut y = y0 + 2.0;
    let hero_h = 122.0;
    let hero_r = D2D_RECT_F { left: pad, top: y, right: pad + card_w, bottom: y + hero_h };
    draw_glass_card_frosted(d.ctx, d.cache, hero_r, false, false, 16.0, d.is_dark)?;

    let big_fmt = d.gfx.create_text_format(36.0, DWRITE_FONT_WEIGHT_LIGHT)?;
    let risk_fmt = d.gfx.create_text_format(15.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
    let sub_fmt = d.gfx.create_text_format(11.5, DWRITE_FONT_WEIGHT_NORMAL)?;

    let uv = weather.uv_index;
    draw_single_line(
        d.ctx,
        &format!("{uv:.1}"),
        &big_fmt,
        D2D_RECT_F { left: pad + 16.0, top: y + 12.0, right: pad + 104.0, bottom: y + 54.0 },
        tp,
    );
    draw_single_line(
        d.ctx,
        uv_risk_label_loc(uv, d.lang),
        &risk_fmt,
        D2D_RECT_F { left: pad + 106.0, top: y + 20.0, right: pad + card_w - 14.0, bottom: y + 46.0 },
        tp,
    );
    draw_segmented_scale_bar(
        d.ctx,
        Some(d.cache),
        D2D_RECT_F { left: pad + 16.0, top: y + 66.0, right: pad + card_w - 16.0, bottom: y + 74.0 },
        &[
            rgba(0.28, 0.84, 0.44, 0.94),
            rgba(0.96, 0.84, 0.24, 0.94),
            rgba(0.98, 0.56, 0.20, 0.94),
            rgba(0.92, 0.28, 0.30, 0.94),
            rgba(0.68, 0.32, 0.84, 0.94),
        ],
        (uv / 12.0).clamp(0.0, 1.0),
    )?;
    let peak = weather.daily.first().map(|d| d.uv_max).unwrap_or(uv);
    let peak_line = match d.lang {
        Language::En => format!("Today's peak UV: {peak:.1} ({})", uv_risk_label_loc(peak, d.lang)),
        Language::Tr => format!("Bugün zirve UV: {peak:.1} ({})", uv_risk_label_loc(peak, d.lang)),
    };
    draw_single_line(
        d.ctx,
        &peak_line,
        &sub_fmt,
        D2D_RECT_F { left: pad + 16.0, top: y + 88.0, right: pad + card_w - 16.0, bottom: y + 108.0 },
        ts,
    );
    y += hero_h + 12.0;

    let chart_h = 200.0;
    let chart_r = D2D_RECT_F { left: pad, top: y, right: pad + card_w, bottom: y + chart_h };
    draw_glass_card_frosted(d.ctx, d.cache, chart_r, false, false, 16.0, d.is_dark)?;
    let hdr_fmt = d.gfx.create_text_format(12.5, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
    draw_single_line(
        d.ctx,
        i18n::pick(d.lang, "Hourly UV index", "Saatlik UV indeksi"),
        &hdr_fmt,
        D2D_RECT_F { left: pad + 14.0, top: y + 10.0, right: pad + card_w - 14.0, bottom: y + 30.0 },
        tp,
    );
    let upcoming = weather.upcoming_hourly(12);
    let vals: Vec<f32> = upcoming.iter().map(|h| h.uv_index).collect();
    let labels: Vec<String> = upcoming.iter().map(|h| format_hhmm(&h.time)).collect();
    draw_smooth_metric_chart(
        d.gfx,
        d.ctx,
        d.cache,
        D2D_RECT_F { left: pad + 8.0, top: y + 34.0, right: pad + card_w - 8.0, bottom: y + chart_h - 10.0 },
        &vals,
        &labels,
        if d.is_dark { rgba(1.0, 0.78, 0.28, 0.96) } else { rgba(0.88, 0.46, 0.02, 0.96) },
        "",
        Some((0.0, vals.iter().copied().fold(6.0f32, f32::max).max(6.0))),
        d.is_dark,
    )?;
    y += chart_h + 12.0;
    let _ = tm;
    Ok(y - y0)
}

#[allow(clippy::too_many_arguments)]
fn render_pressure_detail(
    d: &mut DetailRenderCtx<'_>,
    weather: &WeatherData,
    pad: f32,
    y0: f32,
    card_w: f32,
    tp: &ID2D1SolidColorBrush,
    ts: &ID2D1SolidColorBrush,
    tm: &ID2D1SolidColorBrush,
) -> Result<f32> {
    let mut y = y0 + 2.0;
    let hero_h = 88.0;
    let hero_r = D2D_RECT_F { left: pad, top: y, right: pad + card_w, bottom: y + hero_h };
    draw_glass_card_frosted(d.ctx, d.cache, hero_r, false, false, 16.0, d.is_dark)?;

    let big_fmt = d.gfx.create_text_format(34.0, DWRITE_FONT_WEIGHT_LIGHT)?;
    let sub_fmt = d.gfx.create_text_format(12.0, DWRITE_FONT_WEIGHT_NORMAL)?;
    let trend = pressure_trend_loc(weather, d.lang);
    draw_single_line(
        d.ctx,
        &format!("{:.0} hPa", weather.pressure_hpa),
        &big_fmt,
        D2D_RECT_F { left: pad + 16.0, top: y + 10.0, right: pad + card_w - 16.0, bottom: y + 52.0 },
        tp,
    );
    let psub = match d.lang {
        Language::En => format!("Trend: {trend}  ·  Sea-level standard is 1013 hPa"),
        Language::Tr => format!("Eğilim: {trend}  ·  Deniz seviyesi standardı 1013 hPa"),
    };
    draw_single_line(
        d.ctx,
        &psub,
        &sub_fmt,
        D2D_RECT_F { left: pad + 16.0, top: y + 56.0, right: pad + card_w - 16.0, bottom: y + 76.0 },
        ts,
    );
    y += hero_h + 12.0;

    let chart_h = 200.0;
    let chart_r = D2D_RECT_F { left: pad, top: y, right: pad + card_w, bottom: y + chart_h };
    draw_glass_card_frosted(d.ctx, d.cache, chart_r, false, false, 16.0, d.is_dark)?;
    let hdr_fmt = d.gfx.create_text_format(12.5, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
    draw_single_line(
        d.ctx,
        i18n::pick(d.lang, "Hourly pressure trend (hPa)", "Saatlik basınç eğilimi (hPa)"),
        &hdr_fmt,
        D2D_RECT_F { left: pad + 14.0, top: y + 10.0, right: pad + card_w - 14.0, bottom: y + 30.0 },
        tp,
    );
    let upcoming = weather.upcoming_hourly(12);
    let vals: Vec<f32> = upcoming.iter().map(|h| h.pressure_hpa).collect();
    let labels: Vec<String> = upcoming.iter().map(|h| format_hhmm(&h.time)).collect();
    draw_smooth_metric_chart(
        d.gfx,
        d.ctx,
        d.cache,
        D2D_RECT_F { left: pad + 8.0, top: y + 34.0, right: pad + card_w - 8.0, bottom: y + chart_h - 10.0 },
        &vals,
        &labels,
        if d.is_dark { rgba(0.68, 0.80, 1.0, 0.94) } else { rgba(0.16, 0.36, 0.78, 0.94) },
        "",
        None,
        d.is_dark,
    )?;
    y += chart_h + 12.0;
    let _ = tm;
    Ok(y - y0)
}
