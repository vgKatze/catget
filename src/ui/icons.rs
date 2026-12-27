use crate::platform::theme::ThemePalette;
use crate::ui::ios_glass::album_art_radius;
use crate::ui::renderer::D2DCache;
use crate::weather::types::WeatherCondition;
use std::cell::RefCell;
use windows::core::Interface;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW,
    D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, ID2D1PathGeometry, ID2D1SolidColorBrush, ID2D1StrokeStyle,
    D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL, D2D1_CAP_STYLE_ROUND,
    D2D1_ELLIPSE, D2D1_LINE_JOIN_ROUND, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
};

thread_local! {
    static CACHED_ROUND_STROKE: RefCell<Option<(usize, ID2D1StrokeStyle)>> = const { RefCell::new(None) };
    static CACHED_CLOUD_GEO: RefCell<Option<(usize, ID2D1PathGeometry)>> = const { RefCell::new(None) };
}

#[inline]
fn get_solid(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    color: &D2D1_COLOR_F,
) -> Option<ID2D1SolidColorBrush> {
    if let Some(c) = cache {
        c.borrow_mut().solid(ctx, *color).ok()
    } else {
        unsafe { ctx.CreateSolidColorBrush(color, None).ok() }
    }
}

/// Returns a cached unit-space (`[0, 1] x [0, 1]`) Fluent cloud silhouette geometry.
fn get_unit_cloud_geo(ctx: &ID2D1DeviceContext) -> Option<ID2D1PathGeometry> {
    let factory = unsafe { ctx.GetFactory().ok()? };
    let f_key = factory.as_raw() as usize;
    if let Some(hit) = CACHED_CLOUD_GEO.with(|cell| {
        cell.borrow()
            .as_ref()
            .filter(|(k, _)| *k == f_key)
            .map(|(_, g)| g.clone())
    }) {
        return Some(hit);
    }
    let path = unsafe { factory.CreatePathGeometry().ok()? };
    let sink = unsafe { path.Open().ok()? };
    unsafe {
        sink.BeginFigure(D2D_POINT_2F { x: 0.24, y: 0.74 }, D2D1_FIGURE_BEGIN_FILLED);
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: D2D_POINT_2F { x: 0.08, y: 0.74 },
            point2: D2D_POINT_2F { x: 0.07, y: 0.44 },
            point3: D2D_POINT_2F { x: 0.26, y: 0.43 },
        });
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: D2D_POINT_2F { x: 0.30, y: 0.22 },
            point2: D2D_POINT_2F { x: 0.60, y: 0.19 },
            point3: D2D_POINT_2F { x: 0.68, y: 0.39 },
        });
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: D2D_POINT_2F { x: 0.89, y: 0.40 },
            point2: D2D_POINT_2F { x: 0.93, y: 0.74 },
            point3: D2D_POINT_2F { x: 0.78, y: 0.74 },
        });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        let _ = sink.Close();
    }
    CACHED_CLOUD_GEO.with(|cell| {
        *cell.borrow_mut() = Some((f_key, path.clone()));
    });
    Some(path)
}

/// Fills the cached unit cloud geometry mapped to `[ox, oy, ox + s, oy + s]`.
fn fill_fluent_cloud(
    ctx: &ID2D1DeviceContext,
    ox: f32,
    oy: f32,
    s: f32,
    brush: &ID2D1SolidColorBrush,
) {
    let Some(cloud) = get_unit_cloud_geo(ctx) else {
        return;
    };
    let mut prev_tf = Matrix3x2::identity();
    let local = Matrix3x2 {
        M11: s,
        M12: 0.0,
        M21: 0.0,
        M22: s,
        M31: ox,
        M32: oy,
    };
    let combined = Matrix3x2 {
        M11: local.M11 * prev_tf.M11,
        M12: 0.0,
        M21: 0.0,
        M22: local.M22 * prev_tf.M22,
        M31: local.M31,
        M32: local.M32,
    };
    let _ = combined;
    unsafe {
        ctx.GetTransform(&mut prev_tf);
        let tf = Matrix3x2 {
            M11: local.M11 * prev_tf.M11 + local.M12 * prev_tf.M21,
            M12: local.M11 * prev_tf.M12 + local.M12 * prev_tf.M22,
            M21: local.M21 * prev_tf.M11 + local.M22 * prev_tf.M21,
            M22: local.M21 * prev_tf.M12 + local.M22 * prev_tf.M22,
            M31: local.M31 * prev_tf.M11 + local.M32 * prev_tf.M21 + prev_tf.M31,
            M32: local.M31 * prev_tf.M12 + local.M32 * prev_tf.M22 + prev_tf.M32,
        };
        ctx.SetTransform(&tf);
        ctx.FillGeometry(&cloud, brush, None);
        ctx.SetTransform(&prev_tf);
    }
}

/// Returns a cached Fluent-style stroke style with rounded caps and rounded joins
/// (created once per `ID2D1Factory` on the UI thread).
pub fn create_round_stroke_style(ctx: &ID2D1DeviceContext) -> Option<ID2D1StrokeStyle> {
    let factory = unsafe { ctx.GetFactory().ok()? };
    let f_key = factory.as_raw() as usize;
    if let Some(hit) = CACHED_ROUND_STROKE.with(|cell| {
        cell.borrow()
            .as_ref()
            .filter(|(k, _)| *k == f_key)
            .map(|(_, s)| s.clone())
    }) {
        return Some(hit);
    }
    let props = D2D1_STROKE_STYLE_PROPERTIES {
        startCap: D2D1_CAP_STYLE_ROUND,
        endCap: D2D1_CAP_STYLE_ROUND,
        dashCap: D2D1_CAP_STYLE_ROUND,
        lineJoin: D2D1_LINE_JOIN_ROUND,
        miterLimit: 2.0,
        ..Default::default()
    };
    let style = unsafe { factory.CreateStrokeStyle(&props, None).ok()? };
    CACHED_ROUND_STROKE.with(|cell| {
        *cell.borrow_mut() = Some((f_key, style.clone()));
    });
    Some(style)
}

/// Builds a unified, smooth Fluent-style cloud silhouette path inside `[ox, oy, s]`.
#[allow(dead_code)]
fn create_fluent_cloud_path(
    ctx: &ID2D1DeviceContext,
    ox: f32,
    oy: f32,
    s: f32,
) -> Option<ID2D1PathGeometry> {
    let factory = unsafe { ctx.GetFactory().ok()? };
    let path = unsafe { factory.CreatePathGeometry().ok()? };
    let sink = unsafe { path.Open().ok()? };
    let left_x = ox + s * 0.24;
    let right_x = ox + s * 0.78;
    let base_y = oy + s * 0.74;
    unsafe {
        sink.BeginFigure(
            D2D_POINT_2F { x: left_x, y: base_y },
            D2D1_FIGURE_BEGIN_FILLED,
        );
        // Left rounded lobe
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: D2D_POINT_2F { x: ox + s * 0.08, y: base_y },
            point2: D2D_POINT_2F { x: ox + s * 0.07, y: oy + s * 0.44 },
            point3: D2D_POINT_2F { x: ox + s * 0.26, y: oy + s * 0.43 },
        });
        // Upper main dome
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: D2D_POINT_2F { x: ox + s * 0.30, y: oy + s * 0.22 },
            point2: D2D_POINT_2F { x: ox + s * 0.60, y: oy + s * 0.19 },
            point3: D2D_POINT_2F { x: ox + s * 0.68, y: oy + s * 0.39 },
        });
        // Right rounded lobe down to base
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: D2D_POINT_2F { x: ox + s * 0.89, y: oy + s * 0.40 },
            point2: D2D_POINT_2F { x: ox + s * 0.93, y: base_y },
            point3: D2D_POINT_2F { x: right_x, y: base_y },
        });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        let _ = sink.Close();
    }
    Some(path)
}

/// Draws a true vector crescent moon using two opposing circular arcs (transparent-safe).
fn draw_crescent_moon(
    ctx: &ID2D1DeviceContext,
    cx: f32,
    cy: f32,
    r: f32,
    brush: &ID2D1SolidColorBrush,
    with_star: bool,
) {
    let Ok(factory) = (unsafe { ctx.GetFactory() }) else {
        return;
    };
    let Ok(path) = (unsafe { factory.CreatePathGeometry() }) else {
        return;
    };
    let Ok(sink) = (unsafe { path.Open() }) else {
        return;
    };

    // Crescent tips at top-right and bottom-right relative to center.
    let p_top = D2D_POINT_2F {
        x: cx + r * 0.16,
        y: cy - r * 0.96,
    };
    let p_bot = D2D_POINT_2F {
        x: cx + r * 0.92,
        y: cy + r * 0.34,
    };
    let inner_r = r * 0.82;

    unsafe {
        sink.BeginFigure(p_top, D2D1_FIGURE_BEGIN_FILLED);
        // Outer major arc (counter-clockwise around the left/bottom side).
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: p_bot,
            size: D2D_SIZE_F { width: r, height: r },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_LARGE,
        });
        // Inner cutout arc curving back up-left.
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: p_top,
            size: D2D_SIZE_F { width: inner_r, height: inner_r },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        let _ = sink.Close();
        ctx.FillGeometry(&path, brush, None);
    }

    if with_star {
        // Subtle crisp 4-point Fluent sparkle
        let sx = cx + r * 0.82;
        let sy = cy - r * 0.62;
        let sr = (r * 0.30).max(1.5);
        let waist = sr * 0.28;
        if let Ok(sp) = unsafe { factory.CreatePathGeometry() } {
            if let Ok(ss) = unsafe { sp.Open() } {
                unsafe {
                    ss.BeginFigure(D2D_POINT_2F { x: sx, y: sy - sr }, D2D1_FIGURE_BEGIN_FILLED);
                    ss.AddLine(D2D_POINT_2F { x: sx + waist, y: sy - waist });
                    ss.AddLine(D2D_POINT_2F { x: sx + sr, y: sy });
                    ss.AddLine(D2D_POINT_2F { x: sx + waist, y: sy + waist });
                    ss.AddLine(D2D_POINT_2F { x: sx, y: sy + sr });
                    ss.AddLine(D2D_POINT_2F { x: sx - waist, y: sy + waist });
                    ss.AddLine(D2D_POINT_2F { x: sx - sr, y: sy });
                    ss.AddLine(D2D_POINT_2F { x: sx - waist, y: sy - waist });
                    ss.EndFigure(D2D1_FIGURE_END_CLOSED);
                    let _ = ss.Close();
                    ctx.FillGeometry(&sp, brush, None);
                }
            }
        }
    }
}

fn draw_fluent_sun(
    ctx: &ID2D1DeviceContext,
    cx: f32,
    cy: f32,
    radius: f32,
    ray_outer: f32,
    brush: &ID2D1SolidColorBrush,
    style: Option<&ID2D1StrokeStyle>,
) {
    let disc = D2D1_ELLIPSE {
        point: D2D_POINT_2F { x: cx, y: cy },
        radiusX: radius,
        radiusY: radius,
    };
    unsafe { ctx.FillEllipse(&disc, brush) };

    let ray_inner = radius * 1.38;
    let stroke = (radius * 0.26).max(1.25);
    for i in 0..8 {
        let angle = (i as f32) * std::f32::consts::FRAC_PI_4;
        let (sin, cos) = angle.sin_cos();
        unsafe {
            ctx.DrawLine(
                D2D_POINT_2F { x: cx + cos * ray_inner, y: cy + sin * ray_inner },
                D2D_POINT_2F { x: cx + cos * ray_outer, y: cy + sin * ray_outer },
                brush,
                stroke,
                style,
            );
        }
    }
}

/// Draws a crisp Fluent UI System weather icon matching the given WMO-derived condition.
#[allow(dead_code)]
pub fn draw_weather_condition(
    ctx: &ID2D1DeviceContext,
    bounds: D2D_RECT_F,
    condition: WeatherCondition,
    palette: &ThemePalette,
) {
    draw_weather_condition_cached(ctx, None, bounds, condition, palette);
}

pub fn draw_weather_condition_cached(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    bounds: D2D_RECT_F,
    condition: WeatherCondition,
    palette: &ThemePalette,
) {
    let w = bounds.right - bounds.left;
    let h = bounds.bottom - bounds.top;
    let s = w.min(h);
    let ox = bounds.left + (w - s) * 0.5;
    let oy = bounds.top + (h - s) * 0.5;
    let style = create_round_stroke_style(ctx);

    let Some(sun_brush) = get_solid(ctx, cache, &palette.icon_sun) else {
        return;
    };
    let Some(cloud_brush) = get_solid(ctx, cache, &palette.icon_cloud) else {
        return;
    };
    let Some(cloud_back_brush) = get_solid(
        ctx,
        cache,
        &D2D1_COLOR_F {
            r: palette.icon_cloud.r,
            g: palette.icon_cloud.g,
            b: palette.icon_cloud.b,
            a: palette.icon_cloud.a * 0.52,
        },
    ) else {
        return;
    };
    let Some(rain_brush) = get_solid(
        ctx,
        cache,
        &D2D1_COLOR_F {
            r: 0.36,
            g: 0.74,
            b: 1.0,
            a: 0.96,
        },
    ) else {
        return;
    };
    let Some(moon_brush) = get_solid(
        ctx,
        cache,
        &D2D1_COLOR_F {
            r: 0.90,
            g: 0.93,
            b: 1.0,
            a: 0.96,
        },
    ) else {
        return;
    };

    match condition {
        WeatherCondition::ClearDay => {
            draw_fluent_sun(
                ctx,
                ox + s * 0.5,
                oy + s * 0.5,
                s * 0.23,
                s * 0.43,
                &sun_brush,
                style.as_ref(),
            );
        }
        WeatherCondition::ClearNight => {
            draw_crescent_moon(ctx, ox + s * 0.48, oy + s * 0.52, s * 0.31, &moon_brush, true);
        }
        WeatherCondition::PartlyCloudyDay => {
            draw_fluent_sun(
                ctx,
                ox + s * 0.65,
                oy + s * 0.33,
                s * 0.17,
                s * 0.31,
                &sun_brush,
                style.as_ref(),
            );
            fill_fluent_cloud(ctx, ox + s * 0.03, oy + s * 0.18, s * 0.80, &cloud_brush);
        }
        WeatherCondition::PartlyCloudyNight => {
            draw_crescent_moon(ctx, ox + s * 0.64, oy + s * 0.31, s * 0.20, &moon_brush, false);
            fill_fluent_cloud(ctx, ox + s * 0.03, oy + s * 0.20, s * 0.80, &cloud_brush);
        }
        WeatherCondition::Cloudy => {
            fill_fluent_cloud(ctx, ox + s * 0.22, oy + s * 0.02, s * 0.68, &cloud_back_brush);
            fill_fluent_cloud(ctx, ox + s * 0.02, oy + s * 0.14, s * 0.84, &cloud_brush);
        }
        WeatherCondition::Fog => {
            fill_fluent_cloud(ctx, ox + s * 0.06, oy - s * 0.04, s * 0.82, &cloud_brush);
            let bar_w = (s * 0.078).max(1.25);
            for (y_frac, x0, x1) in [(0.73, 0.16, 0.84), (0.87, 0.26, 0.74)] {
                unsafe {
                    ctx.DrawLine(
                        D2D_POINT_2F { x: ox + s * x0, y: oy + s * y_frac },
                        D2D_POINT_2F { x: ox + s * x1, y: oy + s * y_frac },
                        &cloud_back_brush,
                        bar_w,
                        style.as_ref(),
                    );
                }
            }
        }
        WeatherCondition::Drizzle => {
            fill_fluent_cloud(ctx, ox + s * 0.06, oy - s * 0.04, s * 0.82, &cloud_brush);
            let stroke = (s * 0.078).max(1.25);
            for (x_frac, y0) in [(0.31, 0.72), (0.50, 0.76), (0.69, 0.72)] {
                unsafe {
                    ctx.DrawLine(
                        D2D_POINT_2F { x: ox + s * (x_frac + 0.02), y: oy + s * y0 },
                        D2D_POINT_2F { x: ox + s * (x_frac - 0.02), y: oy + s * (y0 + 0.11) },
                        &rain_brush,
                        stroke,
                        style.as_ref(),
                    );
                }
            }
        }
        WeatherCondition::Rain => {
            fill_fluent_cloud(ctx, ox + s * 0.06, oy - s * 0.05, s * 0.82, &cloud_brush);
            let stroke = (s * 0.082).max(1.3);
            for (x_frac, y0) in [(0.30, 0.69), (0.50, 0.72), (0.70, 0.69)] {
                unsafe {
                    ctx.DrawLine(
                        D2D_POINT_2F { x: ox + s * (x_frac + 0.03), y: oy + s * y0 },
                        D2D_POINT_2F { x: ox + s * (x_frac - 0.05), y: oy + s * (y0 + 0.21) },
                        &rain_brush,
                        stroke,
                        style.as_ref(),
                    );
                }
            }
        }
        WeatherCondition::Snow => {
            fill_fluent_cloud(ctx, ox + s * 0.06, oy - s * 0.05, s * 0.82, &cloud_brush);
            let stroke = (s * 0.065).max(1.0);
            for (x_frac, y_frac) in [(0.30, 0.79), (0.50, 0.86), (0.70, 0.79)] {
                let fx = ox + s * x_frac;
                let fy = oy + s * y_frac;
                let fr = (s * 0.075).max(1.3);
                unsafe {
                    ctx.DrawLine(
                        D2D_POINT_2F { x: fx, y: fy - fr },
                        D2D_POINT_2F { x: fx, y: fy + fr },
                        &cloud_brush,
                        stroke,
                        style.as_ref(),
                    );
                    ctx.DrawLine(
                        D2D_POINT_2F { x: fx - fr * 0.86, y: fy - fr * 0.5 },
                        D2D_POINT_2F { x: fx + fr * 0.86, y: fy + fr * 0.5 },
                        &cloud_brush,
                        stroke,
                        style.as_ref(),
                    );
                    ctx.DrawLine(
                        D2D_POINT_2F { x: fx - fr * 0.86, y: fy + fr * 0.5 },
                        D2D_POINT_2F { x: fx + fr * 0.86, y: fy - fr * 0.5 },
                        &cloud_brush,
                        stroke,
                        style.as_ref(),
                    );
                }
            }
        }
        WeatherCondition::Thunderstorm => {
            fill_fluent_cloud(ctx, ox + s * 0.06, oy - s * 0.06, s * 0.82, &cloud_brush);
            // Crisp filled Fluent lightning bolt polygon
            if let Ok(factory) = unsafe { ctx.GetFactory() } {
                if let Ok(bolt) = unsafe { factory.CreatePathGeometry() } {
                    if let Ok(sink) = unsafe { bolt.Open() } {
                        unsafe {
                            sink.BeginFigure(
                                D2D_POINT_2F { x: ox + s * 0.50, y: oy + s * 0.58 },
                                D2D1_FIGURE_BEGIN_FILLED,
                            );
                            sink.AddLine(D2D_POINT_2F { x: ox + s * 0.63, y: oy + s * 0.58 });
                            sink.AddLine(D2D_POINT_2F { x: ox + s * 0.53, y: oy + s * 0.74 });
                            sink.AddLine(D2D_POINT_2F { x: ox + s * 0.64, y: oy + s * 0.74 });
                            sink.AddLine(D2D_POINT_2F { x: ox + s * 0.43, y: oy + s * 0.96 });
                            sink.AddLine(D2D_POINT_2F { x: ox + s * 0.48, y: oy + s * 0.79 });
                            sink.AddLine(D2D_POINT_2F { x: ox + s * 0.38, y: oy + s * 0.79 });
                            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                            let _ = sink.Close();
                            ctx.FillGeometry(&bolt, &sun_brush, None);
                        }
                    }
                }
            }
        }
    }
}

/// Draws a rounded album-art placeholder square with clean Fluent beamed eighth-notes.
#[allow(dead_code)]
pub fn draw_music_art_placeholder(
    ctx: &ID2D1DeviceContext,
    bounds: D2D_RECT_F,
    palette: &ThemePalette,
) {
    draw_music_art_placeholder_cached(ctx, None, bounds, palette);
}

pub fn draw_music_art_placeholder_cached(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    bounds: D2D_RECT_F,
    palette: &ThemePalette,
) {
    let w = bounds.right - bounds.left;
    let h = bounds.bottom - bounds.top;
    let s = w.min(h);
    let ox = bounds.left + (w - s) * 0.5;
    let oy = bounds.top + (h - s) * 0.5;
    let style = create_round_stroke_style(ctx);

    let Some(bg_brush) = get_solid(ctx, cache, &palette.art_bg) else {
        return;
    };
    let Some(border_brush) = get_solid(ctx, cache, &palette.art_border) else {
        return;
    };
    let Some(accent_brush) = get_solid(ctx, cache, &palette.art_accent) else {
        return;
    };

    let r_art = album_art_radius(s);
    let card = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: ox,
            top: oy,
            right: ox + s,
            bottom: oy + s,
        },
        radiusX: r_art,
        radiusY: r_art,
    };
    unsafe {
        ctx.FillRoundedRectangle(&card, &bg_brush);
        ctx.DrawRoundedRectangle(&card, &border_brush, 1.0, None);
    }

    let stroke = (s * 0.082).max(1.25);
    let stem1_x = ox + s * 0.40;
    let stem2_x = ox + s * 0.69;
    let top1_y = oy + s * 0.32;
    let top2_y = oy + s * 0.26;
    let head1_y = oy + s * 0.67;
    let head2_y = oy + s * 0.61;

    unsafe {
        ctx.DrawLine(
            D2D_POINT_2F { x: stem1_x, y: top1_y },
            D2D_POINT_2F { x: stem1_x, y: head1_y },
            &accent_brush,
            stroke,
            style.as_ref(),
        );
        ctx.DrawLine(
            D2D_POINT_2F { x: stem2_x, y: top2_y },
            D2D_POINT_2F { x: stem2_x, y: head2_y },
            &accent_brush,
            stroke,
            style.as_ref(),
        );
        ctx.DrawLine(
            D2D_POINT_2F { x: stem1_x, y: top1_y },
            D2D_POINT_2F { x: stem2_x, y: top2_y },
            &accent_brush,
            stroke * 1.25,
            style.as_ref(),
        );
        ctx.FillEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: stem1_x - s * 0.068, y: head1_y },
                radiusX: s * 0.095,
                radiusY: s * 0.074,
            },
            &accent_brush,
        );
        ctx.FillEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: stem2_x - s * 0.068, y: head2_y },
                radiusX: s * 0.095,
                radiusY: s * 0.074,
            },
            &accent_brush,
        );
    }
}

/// Draws a soft frosted scrim + pill-rounded pause bars over album art when Spotify is paused.
#[allow(dead_code)]
pub fn draw_paused_badge(ctx: &ID2D1DeviceContext, bounds: D2D_RECT_F) {
    draw_paused_badge_alpha_cached(ctx, None, bounds, 1.0);
}

#[allow(dead_code)]
pub fn draw_paused_badge_alpha(ctx: &ID2D1DeviceContext, bounds: D2D_RECT_F, alpha: f32) {
    draw_paused_badge_alpha_cached(ctx, None, bounds, alpha);
}

pub fn draw_paused_badge_alpha_cached(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    bounds: D2D_RECT_F,
    alpha: f32,
) {
    let a = alpha.clamp(0.0, 1.0);
    if a <= 0.01 {
        return;
    }
    let w = bounds.right - bounds.left;
    let h = bounds.bottom - bounds.top;
    let s = w.min(h);
    let cx = bounds.left + w * 0.5;
    let cy = bounds.top + h * 0.5;

    let Some(scrim) = get_solid(
        ctx,
        cache,
        &D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.48 * a },
    ) else {
        return;
    };
    let Some(fg) = get_solid(
        ctx,
        cache,
        &D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.96 * a },
    ) else {
        return;
    };

    let r_art = album_art_radius(s);
    let bg = D2D1_ROUNDED_RECT {
        rect: bounds,
        radiusX: r_art,
        radiusY: r_art,
    };
    unsafe { ctx.FillRoundedRectangle(&bg, &scrim) };

    let bar_w = (s * 0.12).max(1.8);
    let bar_h = s * 0.36;
    let gap = s * 0.10;
    let top = cy - bar_h * 0.5;
    let r = bar_w * 0.5;
    unsafe {
        ctx.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - gap * 0.5 - bar_w,
                    top,
                    right: cx - gap * 0.5,
                    bottom: top + bar_h,
                },
                radiusX: r,
                radiusY: r,
            },
            &fg,
        );
        ctx.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx + gap * 0.5,
                    top,
                    right: cx + gap * 0.5 + bar_w,
                    bottom: top + bar_h,
                },
                radiusX: r,
                radiusY: r,
            },
            &fg,
        );
    }
}

/// Draws a smooth rounded-corner Fluent play triangle.
#[allow(dead_code)]
pub fn draw_play_icon(ctx: &ID2D1DeviceContext, bounds: D2D_RECT_F, color: &D2D1_COLOR_F) {
    draw_play_icon_cached(ctx, None, bounds, color);
}

pub fn draw_play_icon_cached(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    bounds: D2D_RECT_F,
    color: &D2D1_COLOR_F,
) {
    let w = bounds.right - bounds.left;
    let h = bounds.bottom - bounds.top;
    let s = w.min(h);
    let cx = bounds.left + w * 0.5 + s * 0.04;
    let cy = bounds.top + h * 0.5;
    let style = create_round_stroke_style(ctx);
    let Some(brush) = get_solid(ctx, cache, color) else {
        return;
    };
    let Ok(factory) = (unsafe { ctx.GetFactory() }) else {
        return;
    };
    let Ok(path) = (unsafe { factory.CreatePathGeometry() }) else {
        return;
    };
    let Ok(sink) = (unsafe { path.Open() }) else {
        return;
    };
    unsafe {
        sink.BeginFigure(
            D2D_POINT_2F { x: cx - s * 0.22, y: cy - s * 0.28 },
            D2D1_FIGURE_BEGIN_FILLED,
        );
        sink.AddLine(D2D_POINT_2F { x: cx + s * 0.26, y: cy });
        sink.AddLine(D2D_POINT_2F { x: cx - s * 0.22, y: cy + s * 0.28 });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        let _ = sink.Close();
        ctx.FillGeometry(&path, &brush, None);
        ctx.DrawGeometry(&path, &brush, (s * 0.08).max(1.2), style.as_ref());
    }
}

/// Draws two crisp pill-rounded Fluent pause bars.
#[allow(dead_code)]
pub fn draw_pause_icon(ctx: &ID2D1DeviceContext, bounds: D2D_RECT_F, color: &D2D1_COLOR_F) {
    draw_pause_icon_cached(ctx, None, bounds, color);
}

pub fn draw_pause_icon_cached(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    bounds: D2D_RECT_F,
    color: &D2D1_COLOR_F,
) {
    let w = bounds.right - bounds.left;
    let h = bounds.bottom - bounds.top;
    let s = w.min(h);
    let cx = bounds.left + w * 0.5;
    let cy = bounds.top + h * 0.5;
    let Some(brush) = get_solid(ctx, cache, color) else {
        return;
    };
    let bar_w = (s * 0.16).max(2.4);
    let bar_h = s * 0.56;
    let gap = s * 0.16;
    let top = cy - bar_h * 0.5;
    let r = bar_w * 0.5;
    unsafe {
        ctx.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx - gap * 0.5 - bar_w,
                    top,
                    right: cx - gap * 0.5,
                    bottom: top + bar_h,
                },
                radiusX: r,
                radiusY: r,
            },
            &brush,
        );
        ctx.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: cx + gap * 0.5,
                    top,
                    right: cx + gap * 0.5 + bar_w,
                    bottom: top + bar_h,
                },
                radiusX: r,
                radiusY: r,
            },
            &brush,
        );
    }
}

#[allow(dead_code)]
pub fn draw_prev_icon(ctx: &ID2D1DeviceContext, bounds: D2D_RECT_F, color: &D2D1_COLOR_F) {
    draw_prev_icon_cached(ctx, None, bounds, color);
}

pub fn draw_prev_icon_cached(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    bounds: D2D_RECT_F,
    color: &D2D1_COLOR_F,
) {
    let w = bounds.right - bounds.left;
    let h = bounds.bottom - bounds.top;
    let s = w.min(h);
    let cx = bounds.left + w * 0.5;
    let cy = bounds.top + h * 0.5;
    let style = create_round_stroke_style(ctx);
    let Some(brush) = get_solid(ctx, cache, color) else {
        return;
    };
    let Ok(factory) = (unsafe { ctx.GetFactory() }) else {
        return;
    };
    let bar_w = (s * 0.11).max(1.8);
    let tri_h = s * 0.42;
    let bar_x = cx - s * 0.28;
    unsafe {
        ctx.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: bar_x,
                    top: cy - tri_h * 0.55,
                    right: bar_x + bar_w,
                    bottom: cy + tri_h * 0.55,
                },
                radiusX: bar_w * 0.5,
                radiusY: bar_w * 0.5,
            },
            &brush,
        );
        if let Ok(path) = factory.CreatePathGeometry() {
            if let Ok(sink) = path.Open() {
                sink.BeginFigure(
                    D2D_POINT_2F { x: bar_x + bar_w * 1.45, y: cy },
                    D2D1_FIGURE_BEGIN_FILLED,
                );
                sink.AddLine(D2D_POINT_2F { x: cx + s * 0.26, y: cy - tri_h * 0.48 });
                sink.AddLine(D2D_POINT_2F { x: cx + s * 0.26, y: cy + tri_h * 0.48 });
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                let _ = sink.Close();
                ctx.FillGeometry(&path, &brush, None);
                ctx.DrawGeometry(&path, &brush, (s * 0.08).max(1.1), style.as_ref());
            }
        }
    }
}

#[allow(dead_code)]
pub fn draw_next_icon(ctx: &ID2D1DeviceContext, bounds: D2D_RECT_F, color: &D2D1_COLOR_F) {
    draw_next_icon_cached(ctx, None, bounds, color);
}

pub fn draw_next_icon_cached(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    bounds: D2D_RECT_F,
    color: &D2D1_COLOR_F,
) {
    let w = bounds.right - bounds.left;
    let h = bounds.bottom - bounds.top;
    let s = w.min(h);
    let cx = bounds.left + w * 0.5;
    let cy = bounds.top + h * 0.5;
    let style = create_round_stroke_style(ctx);
    let Some(brush) = get_solid(ctx, cache, color) else {
        return;
    };
    let Ok(factory) = (unsafe { ctx.GetFactory() }) else {
        return;
    };
    let bar_w = (s * 0.11).max(1.8);
    let tri_h = s * 0.42;
    let bar_right = cx + s * 0.28;
    unsafe {
        ctx.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: bar_right - bar_w,
                    top: cy - tri_h * 0.55,
                    right: bar_right,
                    bottom: cy + tri_h * 0.55,
                },
                radiusX: bar_w * 0.5,
                radiusY: bar_w * 0.5,
            },
            &brush,
        );
        if let Ok(path) = factory.CreatePathGeometry() {
            if let Ok(sink) = path.Open() {
                sink.BeginFigure(
                    D2D_POINT_2F { x: bar_right - bar_w * 1.45, y: cy },
                    D2D1_FIGURE_BEGIN_FILLED,
                );
                sink.AddLine(D2D_POINT_2F { x: cx - s * 0.26, y: cy - tri_h * 0.48 });
                sink.AddLine(D2D_POINT_2F { x: cx - s * 0.26, y: cy + tri_h * 0.48 });
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                let _ = sink.Close();
                ctx.FillGeometry(&path, &brush, None);
                ctx.DrawGeometry(&path, &brush, (s * 0.08).max(1.1), style.as_ref());
            }
        }
    }
}

/// Clean 3-line Fluent caption/lyrics icon.
#[allow(dead_code)]
pub fn draw_lyrics_icon(ctx: &ID2D1DeviceContext, bounds: D2D_RECT_F, color: &D2D1_COLOR_F) {
    draw_lyrics_icon_cached(ctx, None, bounds, color);
}

pub fn draw_lyrics_icon_cached(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    bounds: D2D_RECT_F,
    color: &D2D1_COLOR_F,
) {
    let w = bounds.right - bounds.left;
    let h = bounds.bottom - bounds.top;
    let s = w.min(h);
    let ox = bounds.left + (w - s) * 0.5;
    let oy = bounds.top + (h - s) * 0.5;
    let stroke = (s * 0.12).max(1.25);
    let style = create_round_stroke_style(ctx);
    let Some(b) = get_solid(ctx, cache, color) else {
        return;
    };
    unsafe {
        ctx.DrawLine(
            D2D_POINT_2F { x: ox + s * 0.14, y: oy + s * 0.24 },
            D2D_POINT_2F { x: ox + s * 0.86, y: oy + s * 0.24 },
            &b,
            stroke,
            style.as_ref(),
        );
        ctx.DrawLine(
            D2D_POINT_2F { x: ox + s * 0.14, y: oy + s * 0.52 },
            D2D_POINT_2F { x: ox + s * 0.68, y: oy + s * 0.52 },
            &b,
            stroke,
            style.as_ref(),
        );
        ctx.DrawLine(
            D2D_POINT_2F { x: ox + s * 0.14, y: oy + s * 0.80 },
            D2D_POINT_2F { x: ox + s * 0.52, y: oy + s * 0.80 },
            &b,
            stroke,
            style.as_ref(),
        );
    }
}

#[allow(dead_code)]
pub fn draw_refresh_icon(ctx: &ID2D1DeviceContext, bounds: D2D_RECT_F, color: &D2D1_COLOR_F) {
    draw_refresh_icon_cached(ctx, None, bounds, color);
}

#[allow(dead_code)]
pub fn draw_refresh_icon_cached(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    bounds: D2D_RECT_F,
    color: &D2D1_COLOR_F,
) {
    let w = bounds.right - bounds.left;
    let h = bounds.bottom - bounds.top;
    let s = w.min(h);
    let cx = bounds.left + w * 0.5;
    let cy = bounds.top + h * 0.5;
    let r = s * 0.32;
    let stroke = (s * 0.105).max(1.35);
    let style = create_round_stroke_style(ctx);
    let Some(brush) = get_solid(ctx, cache, color) else {
        return;
    };
    let Ok(factory) = (unsafe { ctx.GetFactory() }) else {
        return;
    };
    let Ok(path) = (unsafe { factory.CreatePathGeometry() }) else {
        return;
    };
    let Ok(sink) = (unsafe { path.Open() }) else {
        return;
    };
    unsafe {
        let start = D2D_POINT_2F { x: cx + r * 0.72, y: cy - r * 0.68 };
        let end = D2D_POINT_2F { x: cx + r * 0.06, y: cy - r };
        sink.BeginFigure(start, D2D1_FIGURE_BEGIN_HOLLOW);
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: end,
            size: D2D_SIZE_F { width: r, height: r },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_LARGE,
        });
        sink.EndFigure(D2D1_FIGURE_END_OPEN);
        let _ = sink.Close();
        ctx.DrawGeometry(&path, &brush, stroke, style.as_ref());

        let tip = D2D_POINT_2F { x: start.x + s * 0.02, y: start.y + s * 0.03 };
        ctx.DrawLine(
            D2D_POINT_2F { x: tip.x - s * 0.20, y: tip.y - s * 0.01 },
            tip,
            &brush,
            stroke,
            style.as_ref(),
        );
        ctx.DrawLine(
            D2D_POINT_2F { x: tip.x + s * 0.01, y: tip.y - s * 0.20 },
            tip,
            &brush,
            stroke,
            style.as_ref(),
        );
    }
}

#[allow(dead_code)]
pub fn draw_search_icon(ctx: &ID2D1DeviceContext, bounds: D2D_RECT_F, color: &D2D1_COLOR_F) {
    draw_search_icon_cached(ctx, None, bounds, color);
}

pub fn draw_search_icon_cached(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    bounds: D2D_RECT_F,
    color: &D2D1_COLOR_F,
) {
    let w = bounds.right - bounds.left;
    let h = bounds.bottom - bounds.top;
    let s = w.min(h);
    let cx = bounds.left + w * 0.44;
    let cy = bounds.top + h * 0.44;
    let r = s * 0.25;
    let stroke = (s * 0.105).max(1.35);
    let style = create_round_stroke_style(ctx);
    let Some(brush) = get_solid(ctx, cache, color) else {
        return;
    };
    unsafe {
        ctx.DrawEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: r,
                radiusY: r,
            },
            &brush,
            stroke,
            style.as_ref(),
        );
        let cos45 = std::f32::consts::FRAC_1_SQRT_2;
        ctx.DrawLine(
            D2D_POINT_2F { x: cx + r * cos45, y: cy + r * cos45 },
            D2D_POINT_2F { x: cx + (r + s * 0.25) * cos45, y: cy + (r + s * 0.25) * cos45 },
            &brush,
            stroke,
            style.as_ref(),
        );
    }
}

/// Clean hollow-stroke Fluent location pin (transparent-safe — zero fake inner cutout).
#[allow(dead_code)]
pub fn draw_location_pin_icon(ctx: &ID2D1DeviceContext, bounds: D2D_RECT_F, color: &D2D1_COLOR_F) {
    draw_location_pin_icon_cached(ctx, None, bounds, color);
}

pub fn draw_location_pin_icon_cached(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    bounds: D2D_RECT_F,
    color: &D2D1_COLOR_F,
) {
    let w = bounds.right - bounds.left;
    let h = bounds.bottom - bounds.top;
    let s = w.min(h);
    let cx = bounds.left + w * 0.5;
    let head_cy = bounds.top + h * 0.37;
    let r = s * 0.28;
    let tip_y = bounds.top + h * 0.89;
    let stroke = (s * 0.10).max(1.3);
    let style = create_round_stroke_style(ctx);

    let Some(brush) = get_solid(ctx, cache, color) else {
        return;
    };
    let Ok(factory) = (unsafe { ctx.GetFactory() }) else {
        return;
    };
    let Ok(path) = (unsafe { factory.CreatePathGeometry() }) else {
        return;
    };
    let Ok(sink) = (unsafe { path.Open() }) else {
        return;
    };

    unsafe {
        sink.BeginFigure(D2D_POINT_2F { x: cx, y: tip_y }, D2D1_FIGURE_BEGIN_HOLLOW);
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: D2D_POINT_2F { x: cx - r * 0.55, y: head_cy + r * 1.48 },
            point2: D2D_POINT_2F { x: cx - r * 1.08, y: head_cy + r * 0.52 },
            point3: D2D_POINT_2F { x: cx - r, y: head_cy },
        });
        sink.AddArc(&D2D1_ARC_SEGMENT {
            point: D2D_POINT_2F { x: cx + r, y: head_cy },
            size: D2D_SIZE_F { width: r, height: r },
            rotationAngle: 0.0,
            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
            arcSize: D2D1_ARC_SIZE_SMALL,
        });
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: D2D_POINT_2F { x: cx + r * 1.08, y: head_cy + r * 0.52 },
            point2: D2D_POINT_2F { x: cx + r * 0.55, y: head_cy + r * 1.48 },
            point3: D2D_POINT_2F { x: cx, y: tip_y },
        });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        let _ = sink.Close();
        ctx.DrawGeometry(&path, &brush, stroke, style.as_ref());
        ctx.DrawEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: head_cy },
                radiusX: r * 0.40,
                radiusY: r * 0.40,
            },
            &brush,
            stroke * 0.9,
            style.as_ref(),
        );
    }
}

/// Draws a crisp mini raindrop/water-droplet silhouette scaled to `bounds`.
#[allow(dead_code)]
pub fn draw_droplet_icon(ctx: &ID2D1DeviceContext, bounds: D2D_RECT_F, color: &D2D1_COLOR_F) {
    draw_droplet_icon_cached(ctx, None, bounds, color);
}

pub fn draw_droplet_icon_cached(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    bounds: D2D_RECT_F,
    color: &D2D1_COLOR_F,
) {
    let w = bounds.right - bounds.left;
    let h = bounds.bottom - bounds.top;
    let cx = bounds.left + w * 0.5;
    let top_y = bounds.top + h * 0.08;
    let bot_y = bounds.bottom - h * 0.10;
    let half_w = w * 0.40;
    let belly_y = bounds.top + h * 0.65;

    let Some(brush) = get_solid(ctx, cache, color) else {
        return;
    };
    let Ok(factory) = (unsafe { ctx.GetFactory() }) else {
        return;
    };
    let Ok(path) = (unsafe { factory.CreatePathGeometry() }) else {
        return;
    };
    let Ok(sink) = (unsafe { path.Open() }) else {
        return;
    };

    unsafe {
        sink.BeginFigure(D2D_POINT_2F { x: cx, y: top_y }, D2D1_FIGURE_BEGIN_FILLED);
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: D2D_POINT_2F { x: cx + half_w * 0.55, y: bounds.top + h * 0.34 },
            point2: D2D_POINT_2F { x: cx + half_w * 1.12, y: belly_y - h * 0.12 },
            point3: D2D_POINT_2F { x: cx + half_w, y: belly_y },
        });
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: D2D_POINT_2F { x: cx + half_w * 0.90, y: bot_y + h * 0.04 },
            point2: D2D_POINT_2F { x: cx + half_w * 0.42, y: bot_y + h * 0.02 },
            point3: D2D_POINT_2F { x: cx, y: bot_y + h * 0.02 },
        });
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: D2D_POINT_2F { x: cx - half_w * 0.42, y: bot_y + h * 0.02 },
            point2: D2D_POINT_2F { x: cx - half_w * 0.90, y: bot_y + h * 0.04 },
            point3: D2D_POINT_2F { x: cx - half_w, y: belly_y },
        });
        sink.AddBezier(&D2D1_BEZIER_SEGMENT {
            point1: D2D_POINT_2F { x: cx - half_w * 1.12, y: belly_y - h * 0.12 },
            point2: D2D_POINT_2F { x: cx - half_w * 0.55, y: bounds.top + h * 0.34 },
            point3: D2D_POINT_2F { x: cx, y: top_y },
        });
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        let _ = sink.Close();
        ctx.FillGeometry(&path, &brush, None);
    }
}

/// Crisp round-capped Fluent left chevron `<`.
#[allow(dead_code)]
pub fn draw_chevron_left(ctx: &ID2D1DeviceContext, cx: f32, cy: f32, color: &D2D1_COLOR_F) {
    draw_chevron_left_cached(ctx, None, cx, cy, color);
}

pub fn draw_chevron_left_cached(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    cx: f32,
    cy: f32,
    color: &D2D1_COLOR_F,
) {
    let style = create_round_stroke_style(ctx);
    let Some(b) = get_solid(ctx, cache, color) else {
        return;
    };
    unsafe {
        ctx.DrawLine(
            D2D_POINT_2F { x: cx + 2.0, y: cy - 4.0 },
            D2D_POINT_2F { x: cx - 2.0, y: cy },
            &b,
            1.5,
            style.as_ref(),
        );
        ctx.DrawLine(
            D2D_POINT_2F { x: cx - 2.0, y: cy },
            D2D_POINT_2F { x: cx + 2.0, y: cy + 4.0 },
            &b,
            1.5,
            style.as_ref(),
        );
    }
}

/// Crisp round-capped Fluent right chevron `>`.
#[allow(dead_code)]
pub fn draw_chevron_right(ctx: &ID2D1DeviceContext, cx: f32, cy: f32, color: &D2D1_COLOR_F) {
    draw_chevron_right_cached(ctx, None, cx, cy, color);
}

pub fn draw_chevron_right_cached(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    cx: f32,
    cy: f32,
    color: &D2D1_COLOR_F,
) {
    let style = create_round_stroke_style(ctx);
    let Some(b) = get_solid(ctx, cache, color) else {
        return;
    };
    unsafe {
        ctx.DrawLine(
            D2D_POINT_2F { x: cx - 2.0, y: cy - 4.0 },
            D2D_POINT_2F { x: cx + 2.0, y: cy },
            &b,
            1.5,
            style.as_ref(),
        );
        ctx.DrawLine(
            D2D_POINT_2F { x: cx + 2.0, y: cy },
            D2D_POINT_2F { x: cx - 2.0, y: cy + 4.0 },
            &b,
            1.5,
            style.as_ref(),
        );
    }
}

/// Crisp round-capped Fluent back arrow `←`.
#[allow(dead_code)]
pub fn draw_back_arrow(ctx: &ID2D1DeviceContext, cx: f32, cy: f32, color: &D2D1_COLOR_F) {
    draw_back_arrow_cached(ctx, None, cx, cy, color);
}

pub fn draw_back_arrow_cached(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    cx: f32,
    cy: f32,
    color: &D2D1_COLOR_F,
) {
    let style = create_round_stroke_style(ctx);
    let Some(b) = get_solid(ctx, cache, color) else {
        return;
    };
    unsafe {
        ctx.DrawLine(
            D2D_POINT_2F { x: cx - 5.0, y: cy },
            D2D_POINT_2F { x: cx + 5.0, y: cy },
            &b,
            1.55,
            style.as_ref(),
        );
        ctx.DrawLine(
            D2D_POINT_2F { x: cx - 5.0, y: cy },
            D2D_POINT_2F { x: cx - 0.5, y: cy - 4.2 },
            &b,
            1.55,
            style.as_ref(),
        );
        ctx.DrawLine(
            D2D_POINT_2F { x: cx - 5.0, y: cy },
            D2D_POINT_2F { x: cx - 0.5, y: cy + 4.2 },
            &b,
            1.55,
            style.as_ref(),
        );
    }
}

/// Clean Fluent shield + checkmark icon for Privacy & Location Security UI.
#[allow(dead_code)]
pub fn draw_fluent_shield_icon(
    ctx: &ID2D1DeviceContext,
    bounds: D2D_RECT_F,
    color: &D2D1_COLOR_F,
) {
    draw_fluent_shield_icon_cached(ctx, None, bounds, color);
}

pub fn draw_fluent_shield_icon_cached(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    bounds: D2D_RECT_F,
    color: &D2D1_COLOR_F,
) {
    let w = bounds.right - bounds.left;
    let h = bounds.bottom - bounds.top;
    let s = w.min(h);
    let cx = bounds.left + w * 0.5;
    let cy = bounds.top + h * 0.5;
    let stroke = (s * 0.09).max(1.3);
    let style = create_round_stroke_style(ctx);

    let Some(b) = get_solid(ctx, cache, color) else {
        return;
    };
    let Ok(factory) = (unsafe { ctx.GetFactory() }) else {
        return;
    };
    if let Ok(path) = unsafe { factory.CreatePathGeometry() } {
        if let Ok(sink) = unsafe { path.Open() } {
            unsafe {
                sink.BeginFigure(
                    D2D_POINT_2F { x: cx, y: cy - s * 0.44 },
                    D2D1_FIGURE_BEGIN_HOLLOW,
                );
                sink.AddLine(D2D_POINT_2F { x: cx + s * 0.36, y: cy - s * 0.28 });
                sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: D2D_POINT_2F { x: cx + s * 0.36, y: cy + s * 0.14 },
                    point2: D2D_POINT_2F { x: cx + s * 0.20, y: cy + s * 0.35 },
                    point3: D2D_POINT_2F { x: cx, y: cy + s * 0.45 },
                });
                sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: D2D_POINT_2F { x: cx - s * 0.20, y: cy + s * 0.35 },
                    point2: D2D_POINT_2F { x: cx - s * 0.36, y: cy + s * 0.14 },
                    point3: D2D_POINT_2F { x: cx - s * 0.36, y: cy - s * 0.28 },
                });
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                let _ = sink.Close();
                ctx.DrawGeometry(&path, &b, stroke, style.as_ref());
            }
        }
    }
    // Inner checkmark
    unsafe {
        ctx.DrawLine(
            D2D_POINT_2F { x: cx - s * 0.16, y: cy + s * 0.01 },
            D2D_POINT_2F { x: cx - s * 0.03, y: cy + s * 0.14 },
            &b,
            stroke,
            style.as_ref(),
        );
        ctx.DrawLine(
            D2D_POINT_2F { x: cx - s * 0.03, y: cy + s * 0.14 },
            D2D_POINT_2F { x: cx + s * 0.19, y: cy - s * 0.11 },
            &b,
            stroke,
            style.as_ref(),
        );
    }
}

/// Clean Fluent GPS / My Location crosshair target icon.
#[allow(dead_code)]
pub fn draw_fluent_locate_icon(
    ctx: &ID2D1DeviceContext,
    bounds: D2D_RECT_F,
    color: &D2D1_COLOR_F,
) {
    draw_fluent_locate_icon_cached(ctx, None, bounds, color);
}

pub fn draw_fluent_locate_icon_cached(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    bounds: D2D_RECT_F,
    color: &D2D1_COLOR_F,
) {
    let w = bounds.right - bounds.left;
    let h = bounds.bottom - bounds.top;
    let s = w.min(h);
    let cx = bounds.left + w * 0.5;
    let cy = bounds.top + h * 0.5;
    let r = s * 0.28;
    let tick_out = s * 0.44;
    let stroke = (s * 0.095).max(1.25);
    let style = create_round_stroke_style(ctx);
    let Some(b) = get_solid(ctx, cache, color) else {
        return;
    };
    unsafe {
        ctx.DrawEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: r,
                radiusY: r,
            },
            &b,
            stroke,
            style.as_ref(),
        );
        ctx.FillEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: (r * 0.38).max(1.4),
                radiusY: (r * 0.38).max(1.4),
            },
            &b,
        );
        for (dx, dy) in [(0.0, -1.0), (0.0, 1.0), (-1.0, 0.0), (1.0, 0.0)] {
            ctx.DrawLine(
                D2D_POINT_2F { x: cx + dx * r, y: cy + dy * r },
                D2D_POINT_2F { x: cx + dx * tick_out, y: cy + dy * tick_out },
                &b,
                stroke,
                style.as_ref(),
            );
        }
    }
}

// --- Minimal Monochrome Fluent Weather Metric Icons (12-14px) ---

#[allow(dead_code)]
pub fn draw_wind_icon(ctx: &ID2D1DeviceContext, bounds: D2D_RECT_F, color: &D2D1_COLOR_F) {
    draw_wind_icon_cached(ctx, None, bounds, color);
}

pub fn draw_wind_icon_cached(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    bounds: D2D_RECT_F,
    color: &D2D1_COLOR_F,
) {
    let w = bounds.right - bounds.left;
    let h = bounds.bottom - bounds.top;
    let s = w.min(h);
    let ox = bounds.left + (w - s) * 0.5;
    let oy = bounds.top + (h - s) * 0.5;
    let stroke = (s * 0.11).max(1.1);
    let style = create_round_stroke_style(ctx);
    let Some(b) = get_solid(ctx, cache, color) else {
        return;
    };
    unsafe {
        ctx.DrawLine(
            D2D_POINT_2F { x: ox + s * 0.10, y: oy + s * 0.34 },
            D2D_POINT_2F { x: ox + s * 0.72, y: oy + s * 0.34 },
            &b,
            stroke,
            style.as_ref(),
        );
        ctx.DrawLine(
            D2D_POINT_2F { x: ox + s * 0.10, y: oy + s * 0.56 },
            D2D_POINT_2F { x: ox + s * 0.90, y: oy + s * 0.56 },
            &b,
            stroke,
            style.as_ref(),
        );
        ctx.DrawLine(
            D2D_POINT_2F { x: ox + s * 0.22, y: oy + s * 0.78 },
            D2D_POINT_2F { x: ox + s * 0.64, y: oy + s * 0.78 },
            &b,
            stroke,
            style.as_ref(),
        );
    }
}

#[allow(dead_code)]
pub fn draw_aqi_icon(ctx: &ID2D1DeviceContext, bounds: D2D_RECT_F, color: &D2D1_COLOR_F) {
    draw_aqi_icon_cached(ctx, None, bounds, color);
}

pub fn draw_aqi_icon_cached(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    bounds: D2D_RECT_F,
    color: &D2D1_COLOR_F,
) {
    let w = bounds.right - bounds.left;
    let h = bounds.bottom - bounds.top;
    let s = w.min(h);
    let ox = bounds.left + (w - s) * 0.5;
    let oy = bounds.top + (h - s) * 0.5;
    let stroke = (s * 0.105).max(1.1);
    let style = create_round_stroke_style(ctx);
    let Some(b) = get_solid(ctx, cache, color) else {
        return;
    };
    if let Ok(factory) = unsafe { ctx.GetFactory() } {
        if let Ok(path) = unsafe { factory.CreatePathGeometry() } {
            if let Ok(sink) = unsafe { path.Open() } {
                unsafe {
                    // Minimal Fluent leaf silhouette
                    sink.BeginFigure(
                        D2D_POINT_2F { x: ox + s * 0.18, y: oy + s * 0.82 },
                        D2D1_FIGURE_BEGIN_HOLLOW,
                    );
                    sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: D2D_POINT_2F { x: ox + s * 0.14, y: oy + s * 0.30 },
                        point2: D2D_POINT_2F { x: ox + s * 0.45, y: oy + s * 0.12 },
                        point3: D2D_POINT_2F { x: ox + s * 0.84, y: oy + s * 0.16 },
                    });
                    sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1: D2D_POINT_2F { x: ox + s * 0.88, y: oy + s * 0.55 },
                        point2: D2D_POINT_2F { x: ox + s * 0.68, y: oy + s * 0.86 },
                        point3: D2D_POINT_2F { x: ox + s * 0.18, y: oy + s * 0.82 },
                    });
                    sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                    let _ = sink.Close();
                    ctx.DrawGeometry(&path, &b, stroke, style.as_ref());
                    ctx.DrawLine(
                        D2D_POINT_2F { x: ox + s * 0.18, y: oy + s * 0.82 },
                        D2D_POINT_2F { x: ox + s * 0.58, y: oy + s * 0.42 },
                        &b,
                        stroke * 0.9,
                        style.as_ref(),
                    );
                }
            }
        }
    }
}

#[allow(dead_code)]
pub fn draw_sun_horizon_icon(ctx: &ID2D1DeviceContext, bounds: D2D_RECT_F, color: &D2D1_COLOR_F) {
    draw_sun_horizon_icon_cached(ctx, None, bounds, color);
}

pub fn draw_sun_horizon_icon_cached(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    bounds: D2D_RECT_F,
    color: &D2D1_COLOR_F,
) {
    let w = bounds.right - bounds.left;
    let h = bounds.bottom - bounds.top;
    let s = w.min(h);
    let cx = bounds.left + w * 0.5;
    let hy = bounds.top + h * 0.72;
    let r = s * 0.25;
    let stroke = (s * 0.11).max(1.1);
    let style = create_round_stroke_style(ctx);
    let Some(b) = get_solid(ctx, cache, color) else {
        return;
    };
    unsafe {
        ctx.DrawLine(
            D2D_POINT_2F { x: cx - s * 0.42, y: hy },
            D2D_POINT_2F { x: cx + s * 0.42, y: hy },
            &b,
            stroke,
            style.as_ref(),
        );
        if let Ok(factory) = ctx.GetFactory() {
            if let Ok(path) = factory.CreatePathGeometry() {
                if let Ok(sink) = path.Open() {
                    sink.BeginFigure(
                        D2D_POINT_2F { x: cx - r, y: hy },
                        D2D1_FIGURE_BEGIN_HOLLOW,
                    );
                    sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: D2D_POINT_2F { x: cx + r, y: hy },
                        size: D2D_SIZE_F { width: r, height: r },
                        rotationAngle: 0.0,
                        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                        arcSize: D2D1_ARC_SIZE_SMALL,
                    });
                    sink.EndFigure(D2D1_FIGURE_END_OPEN);
                    let _ = sink.Close();
                    ctx.DrawGeometry(&path, &b, stroke, style.as_ref());
                }
            }
        }
        ctx.DrawLine(
            D2D_POINT_2F { x: cx, y: hy - r - s * 0.18 },
            D2D_POINT_2F { x: cx, y: hy - r - s * 0.08 },
            &b,
            stroke,
            style.as_ref(),
        );
    }
}

#[allow(dead_code)]
pub fn draw_uv_icon(ctx: &ID2D1DeviceContext, bounds: D2D_RECT_F, color: &D2D1_COLOR_F) {
    draw_uv_icon_cached(ctx, None, bounds, color);
}

pub fn draw_uv_icon_cached(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    bounds: D2D_RECT_F,
    color: &D2D1_COLOR_F,
) {
    let w = bounds.right - bounds.left;
    let h = bounds.bottom - bounds.top;
    let s = w.min(h);
    let cx = bounds.left + w * 0.5;
    let cy = bounds.top + h * 0.5;
    let r = s * 0.22;
    let stroke = (s * 0.105).max(1.1);
    let style = create_round_stroke_style(ctx);
    let Some(b) = get_solid(ctx, cache, color) else {
        return;
    };
    unsafe {
        ctx.DrawEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: r,
                radiusY: r,
            },
            &b,
            stroke,
            style.as_ref(),
        );
        for i in 0..8 {
            let a = i as f32 * std::f32::consts::FRAC_PI_4;
            let (sin, cos) = a.sin_cos();
            ctx.DrawLine(
                D2D_POINT_2F { x: cx + cos * (s * 0.34), y: cy + sin * (s * 0.34) },
                D2D_POINT_2F { x: cx + cos * (s * 0.44), y: cy + sin * (s * 0.44) },
                &b,
                stroke,
                style.as_ref(),
            );
        }
    }
}

#[allow(dead_code)]
pub fn draw_pressure_icon(ctx: &ID2D1DeviceContext, bounds: D2D_RECT_F, color: &D2D1_COLOR_F) {
    draw_pressure_icon_cached(ctx, None, bounds, color);
}

pub fn draw_pressure_icon_cached(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    bounds: D2D_RECT_F,
    color: &D2D1_COLOR_F,
) {
    let w = bounds.right - bounds.left;
    let h = bounds.bottom - bounds.top;
    let s = w.min(h);
    let cx = bounds.left + w * 0.5;
    let cy = bounds.top + h * 0.54;
    let r = s * 0.36;
    let stroke = (s * 0.105).max(1.1);
    let style = create_round_stroke_style(ctx);
    let Some(b) = get_solid(ctx, cache, color) else {
        return;
    };
    unsafe {
        ctx.DrawEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: r,
                radiusY: r,
            },
            &b,
            stroke,
            style.as_ref(),
        );
        ctx.DrawLine(
            D2D_POINT_2F { x: cx, y: cy },
            D2D_POINT_2F { x: cx + r * 0.52, y: cy - r * 0.48 },
            &b,
            stroke,
            style.as_ref(),
        );
        ctx.FillEllipse(
            &D2D1_ELLIPSE {
                point: D2D_POINT_2F { x: cx, y: cy },
                radiusX: (s * 0.08).max(1.0),
                radiusY: (s * 0.08).max(1.0),
            },
            &b,
        );
    }
}
