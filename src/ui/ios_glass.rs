use crate::ui::renderer::D2DCache;
use std::cell::RefCell;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, ID2D1RenderTarget, D2D1_BRUSH_PROPERTIES, D2D1_EXTEND_MODE_CLAMP,
    D2D1_GAMMA_2_2, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
    D2D1_ROUNDED_RECT,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CapsuleCoupling {
    #[default]
    Standalone,
    CoupledRight,
    CoupledLeft,
}

/// Computes a clamped pill/capsule corner radius for a rectangle of size `(w, h)`.
#[inline]
pub fn capsule_radius(w: f32, h: f32) -> f32 {
    (w.min(h) * 0.5).max(1.0)
}

/// Computes an iOS 26 floating taskbar capsule radius (soft full pill, capped cleanly).
#[inline]
pub fn taskbar_pill_radius(h: f32) -> f32 {
    ((h - 2.0) * 0.48).clamp(8.0, 18.0)
}

/// Unified Apple-style squircle radius ratio for album art across taskbar, flyout, and preview.
#[inline]
pub fn album_art_radius(size_dip: f32) -> f32 {
    (size_dip * 0.24).clamp(4.0, 18.0)
}

/// Insets a rect by `inset` DIPs on every side while keeping positive width/height.
#[inline]
pub fn inset_rect(r: D2D_RECT_F, inset: f32) -> D2D_RECT_F {
    let half_w = ((r.right - r.left) * 0.5 - 0.5).max(0.0);
    let half_h = ((r.bottom - r.top) * 0.5 - 0.5).max(0.0);
    let d = inset.min(half_w).min(half_h);
    D2D_RECT_F {
        left: r.left + d,
        top: r.top + d,
        right: (r.right - d).max(r.left + d + 1.0),
        bottom: (r.bottom - d).max(r.top + d + 1.0),
    }
}

/// Draws an **iOS 26 Liquid Glass** rounded surface using per-context cached brushes when available.
#[allow(clippy::too_many_arguments)]
pub fn draw_liquid_glass_rect_cached(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    rect: D2D_RECT_F,
    radius: f32,
    base_fill: Option<D2D1_COLOR_F>,
    border_tint: Option<D2D1_COLOR_F>,
    draw_border: bool,
    hover_t: f32,
    cursor_local: Option<(f32, f32)>,
    is_dark: bool,
) {
    let h_t = hover_t.clamp(0.0, 1.0);
    let rr = D2D1_ROUNDED_RECT {
        rect,
        radiusX: radius,
        radiusY: radius,
    };

    // 1. Base translucent fill (dynamic_solid avoids filling LRU with interpolated hover/fade colors)
    if let Some(fill) = base_fill {
        if fill.a > 0.002 {
            let brush = if let Some(c) = cache {
                c.borrow_mut().dynamic_solid(ctx, fill).ok()
            } else {
                unsafe { ctx.CreateSolidColorBrush(&fill, None).ok() }
            };
            if let Some(b) = brush {
                unsafe { ctx.FillRoundedRectangle(&rr, &b) };
            }
        }
    }

    // 2. Top-down inner glass sheen (normalized stop alphas -> 1 cached brush regardless of hover_t!)
    if base_fill.is_some() {
        let top_a = if is_dark {
            0.12 + 0.05 * h_t
        } else {
            0.22 + 0.06 * h_t
        };
        let (mid_ratio, bot_ratio) = if is_dark {
            (0.16, 0.30)
        } else {
            (0.22, 0.18)
        };
        let sheen_stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
            },
            D2D1_GRADIENT_STOP {
                position: 0.40,
                color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: mid_ratio },
            },
            D2D1_GRADIENT_STOP {
                position: 0.72,
                color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.0 },
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: bot_ratio },
            },
        ];
        let start = D2D_POINT_2F { x: rect.left, y: rect.top };
        let end = D2D_POINT_2F { x: rect.left, y: rect.bottom };
        let gb_opt = if let Some(c) = cache {
            c.borrow_mut().linear_gradient(ctx, &sheen_stops, start, end, top_a).ok()
        } else {
            unsafe {
                ID2D1RenderTarget::CreateGradientStopCollection(
                    ctx,
                    &sheen_stops,
                    D2D1_GAMMA_2_2,
                    D2D1_EXTEND_MODE_CLAMP,
                )
                .ok()
                .and_then(|sc| {
                    ctx.CreateLinearGradientBrush(
                        &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                            startPoint: start,
                            endPoint: end,
                        },
                        Some(&D2D1_BRUSH_PROPERTIES {
                            opacity: top_a.clamp(0.0, 1.0),
                            transform: Matrix3x2::identity(),
                        }),
                        &sc,
                    )
                    .ok()
                })
            }
        };
        if let Some(gb) = gb_opt {
            unsafe { ctx.FillRoundedRectangle(&rr, &gb) };
        }

        // Ultra-fine top inner frosted specular lip (iOS 26 glass edge catch-light)
        let lip_w = (rect.right - rect.left) - radius * 1.4;
        if lip_w > 12.0 {
            let lip_y = rect.top + 1.0;
            let lip_x0 = rect.left + radius * 0.7;
            let lip_x1 = rect.right - radius * 0.7;
            let lip_stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.0 },
                },
                D2D1_GRADIENT_STOP {
                    position: 0.5,
                    color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.0 },
                },
            ];
            let lip_a = if is_dark {
                0.18 + 0.10 * h_t
            } else {
                0.34 + 0.08 * h_t
            };
            let lp0 = D2D_POINT_2F { x: lip_x0, y: lip_y };
            let lp1 = D2D_POINT_2F { x: lip_x1, y: lip_y };
            let lip_opt = if let Some(c) = cache {
                c.borrow_mut().linear_gradient(ctx, &lip_stops, lp0, lp1, lip_a).ok()
            } else {
                unsafe {
                    ID2D1RenderTarget::CreateGradientStopCollection(
                        ctx,
                        &lip_stops,
                        D2D1_GAMMA_2_2,
                        D2D1_EXTEND_MODE_CLAMP,
                    )
                    .ok()
                    .and_then(|sc| {
                        ctx.CreateLinearGradientBrush(
                            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                                startPoint: lp0,
                                endPoint: lp1,
                            },
                            Some(&D2D1_BRUSH_PROPERTIES {
                                opacity: lip_a.clamp(0.0, 1.0),
                                transform: Matrix3x2::identity(),
                            }),
                            &sc,
                        )
                        .ok()
                    })
                }
            };
            if let Some(lb) = lip_opt {
                unsafe { ctx.DrawLine(lp0, lp1, &lb, 0.75, None) };
            }
        }
    }

    // 3. Crisp specular rim highlight (normalized stop alphas -> 0 cache misses during hover!)
    if draw_border {
        let b_rect = inset_rect(rect, 0.5);
        let b_rr = D2D1_ROUNDED_RECT {
            rect: b_rect,
            radiusX: (radius - 0.5).max(1.0),
            radiusY: (radius - 0.5).max(1.0),
        };
        let (tr, tg, tb) = if is_dark {
            match border_tint {
                Some(tint) => (
                    (tint.r * 0.45 + 0.55).clamp(0.0, 1.0),
                    (tint.g * 0.45 + 0.55).clamp(0.0, 1.0),
                    (tint.b * 0.45 + 0.55).clamp(0.0, 1.0),
                ),
                None => (1.0, 1.0, 1.0),
            }
        } else {
            // Light mode: crisp dark-slate hairline rim instead of washed-out white-on-white.
            match border_tint {
                Some(tint) => (
                    (tint.r * 0.65 + 0.08 * 0.35).clamp(0.0, 1.0),
                    (tint.g * 0.65 + 0.12 * 0.35).clamp(0.0, 1.0),
                    (tint.b * 0.65 + 0.22 * 0.35).clamp(0.0, 1.0),
                ),
                None => (0.08, 0.12, 0.22),
            }
        };
        let top_rim = (if is_dark {
            0.34 + 0.14 * h_t
        } else {
            0.22 + 0.10 * h_t
        })
        .min(1.0);
        let rim_stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: D2D1_COLOR_F { r: tr, g: tg, b: tb, a: 1.0 },
            },
            D2D1_GRADIENT_STOP {
                position: 0.45,
                color: D2D1_COLOR_F { r: tr, g: tg, b: tb, a: 0.31 },
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: D2D1_COLOR_F { r: tr, g: tg, b: tb, a: 0.50 },
            },
        ];
        let start = D2D_POINT_2F { x: b_rect.left, y: b_rect.top };
        let end = D2D_POINT_2F { x: b_rect.left, y: b_rect.bottom };
        let gb_opt = if let Some(c) = cache {
            c.borrow_mut().linear_gradient(ctx, &rim_stops, start, end, top_rim).ok()
        } else {
            unsafe {
                ID2D1RenderTarget::CreateGradientStopCollection(
                    ctx,
                    &rim_stops,
                    D2D1_GAMMA_2_2,
                    D2D1_EXTEND_MODE_CLAMP,
                )
                .ok()
                .and_then(|sc| {
                    ctx.CreateLinearGradientBrush(
                        &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                            startPoint: start,
                            endPoint: end,
                        },
                        Some(&D2D1_BRUSH_PROPERTIES {
                            opacity: top_rim,
                            transform: Matrix3x2::identity(),
                        }),
                        &sc,
                    )
                    .ok()
                })
            }
        };
        if let Some(gb) = gb_opt {
            unsafe { ctx.DrawRoundedRectangle(&b_rr, &gb, 1.0, None) };
        }

        // Optional pointer-tracked specular rim catch-light
        if let Some((cx, cy)) = cursor_local {
            let rad = 54.0;
            let glow_stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.0 },
                },
            ];
            let glow_a = if is_dark { 0.42 } else { 0.65 };
            let rb_opt = if let Some(c) = cache {
                c.borrow_mut()
                    .radial_gradient(ctx, &glow_stops, D2D_POINT_2F { x: cx, y: cy }, rad, rad, glow_a)
                    .ok()
            } else {
                unsafe {
                    ID2D1RenderTarget::CreateGradientStopCollection(
                        ctx,
                        &glow_stops,
                        D2D1_GAMMA_2_2,
                        D2D1_EXTEND_MODE_CLAMP,
                    )
                    .ok()
                    .and_then(|sc| {
                        ctx.CreateRadialGradientBrush(
                            &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                                center: D2D_POINT_2F { x: cx, y: cy },
                                gradientOriginOffset: D2D_POINT_2F { x: 0.0, y: 0.0 },
                                radiusX: rad,
                                radiusY: rad,
                            },
                            Some(&D2D1_BRUSH_PROPERTIES {
                                opacity: glow_a,
                                transform: Matrix3x2::identity(),
                            }),
                            &sc,
                        )
                        .ok()
                    })
                }
            };
            if let Some(rb) = rb_opt {
                unsafe { ctx.DrawRoundedRectangle(&b_rr, &rb, 1.25, None) };
            }
        }
    }
}

/// Backward-compatible wrapper calling the cached renderer with no cache.
#[allow(clippy::too_many_arguments)]
#[allow(dead_code)]
pub fn draw_liquid_glass_rect(
    ctx: &ID2D1DeviceContext,
    rect: D2D_RECT_F,
    radius: f32,
    base_fill: Option<D2D1_COLOR_F>,
    draw_border: bool,
    hover_t: f32,
    cursor_local: Option<(f32, f32)>,
    is_dark: bool,
) {
    draw_liquid_glass_rect_cached(
        ctx,
        None,
        rect,
        radius,
        base_fill,
        None,
        draw_border,
        hover_t,
        cursor_local,
        is_dark,
    );
}

/// Draws a taskbar Liquid Glass pill with optional Dynamic Island neighbor coupling:
/// outer edge keeps the full pill radius, inner facing edge softens to `5.5` DIP,
/// and a luminous specular energy bridge glows along the junction when hovered or active.
#[allow(clippy::too_many_arguments)]
pub fn draw_coupled_glass_pill(
    ctx: &ID2D1DeviceContext,
    cache: &RefCell<D2DCache>,
    rect: D2D_RECT_F,
    base_fill: Option<D2D1_COLOR_F>,
    border_tint: Option<D2D1_COLOR_F>,
    accent_tint: Option<D2D1_COLOR_F>,
    draw_border: bool,
    hover_t: f32,
    neighbor_energy: f32,
    active_energy: f32,
    coupling: CapsuleCoupling,
    is_dark: bool,
) {
    let h = (rect.bottom - rect.top).max(2.0);
    let outer_r = taskbar_pill_radius(h + 2.0);
    if coupling == CapsuleCoupling::Standalone {
        draw_liquid_glass_rect_cached(
            ctx,
            Some(cache),
            rect,
            outer_r,
            base_fill,
            border_tint,
            draw_border,
            hover_t.max(active_energy * 0.65),
            None,
            is_dark,
        );
        return;
    }

    let inner_r = 5.5_f32.min(outer_r);
    let (r_left, r_right) = match coupling {
        CapsuleCoupling::CoupledRight => (outer_r, inner_r),
        CapsuleCoupling::CoupledLeft => (inner_r, outer_r),
        CapsuleCoupling::Standalone => (outer_r, outer_r),
    };
    let Ok(path) = cache.borrow_mut().asymmetric_pill_geo(ctx, rect, r_left, r_right) else {
        draw_liquid_glass_rect_cached(
            ctx,
            Some(cache),
            rect,
            outer_r,
            base_fill,
            border_tint,
            draw_border,
            hover_t,
            None,
            is_dark,
        );
        return;
    };

    let h_t = hover_t.max(active_energy * 0.7).clamp(0.0, 1.0);
    let n_e = neighbor_energy.clamp(0.0, 1.0);

    // 1. Base translucent fill (dynamic_solid avoids filling LRU with interpolated colors)
    if let Some(fill) = base_fill {
        if fill.a > 0.002 {
            if let Ok(b) = cache.borrow_mut().dynamic_solid(ctx, fill) {
                unsafe { ctx.FillGeometry(&path, &b, None) };
            }
        }
    }

    // 2. Top-down inner glass sheen (normalized stop alphas -> 1 cached brush)
    if base_fill.is_some() {
        let top_a = if is_dark { 0.12 + 0.06 * h_t } else { 0.22 + 0.06 * h_t };
        let (mid_ratio, bot_ratio) = if is_dark { (0.16, 0.32) } else { (0.18, 0.12) };
        let sheen_stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
            },
            D2D1_GRADIENT_STOP {
                position: 0.42,
                color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: mid_ratio },
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: bot_ratio },
            },
        ];
        if let Ok(gb) = cache.borrow_mut().linear_gradient(
            ctx,
            &sheen_stops,
            D2D_POINT_2F { x: rect.left, y: rect.top },
            D2D_POINT_2F { x: rect.left, y: rect.bottom },
            top_a,
        ) {
            unsafe { ctx.FillGeometry(&path, &gb, None) };
        }
    }

    // 3. Coupled specular light flowing across the junction edge
    let bridge_energy = (n_e * 0.95).max(h_t * 0.55).max(active_energy * 0.85);
    if bridge_energy > 0.02 {
        let edge_x = match coupling {
            CapsuleCoupling::CoupledRight => rect.right,
            CapsuleCoupling::CoupledLeft => rect.left,
            CapsuleCoupling::Standalone => (rect.left + rect.right) * 0.5,
        };
        let cy = (rect.top + rect.bottom) * 0.5;
        let ac = accent_tint.unwrap_or(D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 });
        let glow_stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: D2D1_COLOR_F {
                    r: (ac.r * 0.45 + 0.55).clamp(0.0, 1.0),
                    g: (ac.g * 0.45 + 0.55).clamp(0.0, 1.0),
                    b: (ac.b * 0.45 + 0.55).clamp(0.0, 1.0),
                    a: 1.0,
                },
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.0 },
            },
        ];
        let glow_op = bridge_energy * if is_dark { 0.28 } else { 0.36 };
        if let Ok(rb) = cache.borrow_mut().radial_gradient(
            ctx,
            &glow_stops,
            D2D_POINT_2F { x: edge_x, y: cy },
            34.0,
            h * 0.9,
            glow_op,
        ) {
            unsafe { ctx.FillGeometry(&path, &rb, None) };
        }
    }

    // 4. Specular rim border with brighter inner facing seam when coupled (cached geometry + stops)
    if draw_border {
        let b_rect = inset_rect(rect, 0.5);
        let b_rl = (r_left - 0.5).max(1.0);
        let b_rr = (r_right - 0.5).max(1.0);
        let b_path_opt = cache.borrow_mut().asymmetric_pill_geo(ctx, b_rect, b_rl, b_rr).ok();
        if let Some(b_path) = b_path_opt {
            let (tr, tg, tb) = if is_dark {
                match border_tint {
                    Some(tint) => (
                        (tint.r * 0.45 + 0.55).clamp(0.0, 1.0),
                        (tint.g * 0.45 + 0.55).clamp(0.0, 1.0),
                        (tint.b * 0.45 + 0.55).clamp(0.0, 1.0),
                    ),
                    None => (1.0, 1.0, 1.0),
                }
            } else {
                match border_tint {
                    Some(tint) => (
                        (tint.r * 0.65 + 0.08 * 0.35).clamp(0.0, 1.0),
                        (tint.g * 0.65 + 0.12 * 0.35).clamp(0.0, 1.0),
                        (tint.b * 0.65 + 0.22 * 0.35).clamp(0.0, 1.0),
                    ),
                    None => (0.08, 0.12, 0.22),
                }
            };
            let top_rim = (if is_dark { 0.34 + 0.14 * h_t } else { 0.22 + 0.10 * h_t }).min(1.0);
            let rim_stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: D2D1_COLOR_F { r: tr, g: tg, b: tb, a: 1.0 },
                },
                D2D1_GRADIENT_STOP {
                    position: 0.45,
                    color: D2D1_COLOR_F { r: tr, g: tg, b: tb, a: 0.31 },
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: D2D1_COLOR_F { r: tr, g: tg, b: tb, a: 0.50 },
                },
            ];
            let gb_opt = cache
                .borrow_mut()
                .linear_gradient(
                    ctx,
                    &rim_stops,
                    D2D_POINT_2F { x: b_rect.left, y: b_rect.top },
                    D2D_POINT_2F { x: b_rect.left, y: b_rect.bottom },
                    top_rim,
                )
                .ok();
            if let Some(gb) = gb_opt {
                unsafe { ctx.DrawGeometry(&b_path, &gb, 1.0, None) };
            }
            if bridge_energy > 0.03 {
                let edge_x = match coupling {
                    CapsuleCoupling::CoupledRight => b_rect.right,
                    CapsuleCoupling::CoupledLeft => b_rect.left,
                    CapsuleCoupling::Standalone => (b_rect.left + b_rect.right) * 0.5,
                };
                let cy = (b_rect.top + b_rect.bottom) * 0.5;
                let seam_stops = [
                    D2D1_GRADIENT_STOP {
                        position: 0.0,
                        color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.0,
                        color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.0 },
                    },
                ];
                let seam_op = bridge_energy * if is_dark { 0.52 } else { 0.85 };
                let rb_opt = cache
                    .borrow_mut()
                    .radial_gradient(
                        ctx,
                        &seam_stops,
                        D2D_POINT_2F { x: edge_x, y: cy },
                        26.0,
                        h * 0.72,
                        seam_op,
                    )
                    .ok();
                if let Some(rb) = rb_opt {
                    unsafe { ctx.DrawGeometry(&b_path, &rb, 1.25, None) };
                }
            }
        }
    }
}

/// Draws a crisp circular or capsule **iOS Liquid Glass button** with specular rim.
pub fn draw_ios_capsule_button_cached(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    rect: D2D_RECT_F,
    hovered: bool,
    pressed: bool,
    accent: Option<D2D1_COLOR_F>,
    is_dark: bool,
) {
    let w = (rect.right - rect.left).max(1.0);
    let h = (rect.bottom - rect.top).max(1.0);
    let radius = capsule_radius(w, h);
    let hover_t = if hovered { 1.0 } else { 0.0 };

    let fill = if let Some(ac) = accent {
        let boost = if pressed {
            0.84
        } else if hovered {
            1.08
        } else {
            1.0
        };
        D2D1_COLOR_F {
            r: (ac.r * boost).clamp(0.0, 1.0),
            g: (ac.g * boost).clamp(0.0, 1.0),
            b: (ac.b * boost).clamp(0.0, 1.0),
            a: ac.a,
        }
    } else if is_dark {
        let a = if pressed {
            0.26
        } else if hovered {
            0.20
        } else {
            0.12
        };
        D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a }
    } else {
        let a = if pressed {
            0.19
        } else if hovered {
            0.13
        } else {
            0.07
        };
        D2D1_COLOR_F { r: 0.08, g: 0.12, b: 0.22, a }
    };

    let btn_border = if accent.is_some() || is_dark {
        None
    } else {
        Some(D2D1_COLOR_F { r: 0.08, g: 0.12, b: 0.22, a: 0.20 })
    };

    draw_liquid_glass_rect_cached(
        ctx,
        cache,
        rect,
        radius,
        Some(fill),
        btn_border,
        true,
        hover_t,
        None,
        is_dark,
    );
}

#[allow(dead_code)]
pub fn draw_ios_capsule_button(
    ctx: &ID2D1DeviceContext,
    rect: D2D_RECT_F,
    hovered: bool,
    pressed: bool,
    accent: Option<D2D1_COLOR_F>,
    is_dark: bool,
) {
    draw_ios_capsule_button_cached(ctx, None, rect, hovered, pressed, accent, is_dark);
}

/// Draws a soft layered Apple-style ambient drop shadow around `card_rect` inside the
/// transparent bleed margin using cached solid brushes (zero blur pass, zero per-frame alloc).
pub fn draw_flyout_drop_shadow_cached(
    ctx: &ID2D1DeviceContext,
    cache: &RefCell<D2DCache>,
    card_rect: D2D_RECT_F,
    radius: f32,
    is_dark: bool,
) {
    const SPREADS: [f32; 5] = [17.0, 11.5, 7.0, 3.5, 1.5];
    const Y_OFFSETS: [f32; 5] = [7.5, 5.0, 3.0, 1.5, 0.5];
    let alphas: [f32; 5] = if is_dark {
        [0.032, 0.052, 0.078, 0.105, 0.135]
    } else {
        [0.018, 0.032, 0.048, 0.070, 0.095]
    };

    for i in 0..5 {
        let s = SPREADS[i];
        let dy = Y_OFFSETS[i];
        let col = D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: alphas[i],
        };
        if let Ok(b) = cache.borrow_mut().solid(ctx, col) {
            let r = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: card_rect.left - s,
                    top: card_rect.top - s + dy,
                    right: card_rect.right + s,
                    bottom: card_rect.bottom + s + dy,
                },
                radiusX: radius + s * 0.72,
                radiusY: radius + s * 0.72,
            };
            unsafe { ctx.FillRoundedRectangle(&r, &b) };
        }
    }
}

/// Draws a crisp expanding specular glass ripple ring around `rect` on button click (`progress: 0..1`).
/// `corner_radius` must match the target control's real corner radius (clamped to capsule half-height).
pub fn draw_click_ripple_cached(
    ctx: &ID2D1DeviceContext,
    cache: &RefCell<D2DCache>,
    rect: D2D_RECT_F,
    corner_radius: f32,
    progress: f32,
    tint: Option<D2D1_COLOR_F>,
) {
    let p = progress.clamp(0.0, 1.0);
    if p >= 0.999 {
        return;
    }
    let inv = 1.0 - p;
    let ease_out = 1.0 - inv * inv * inv;
    let expand = 4.5 * ease_out;
    let alpha = 0.40 * inv * inv;
    if alpha <= 0.004 {
        return;
    }
    let stroke = (1.35 - 0.55 * p).max(0.6);
    let base = tint.unwrap_or(D2D1_COLOR_F {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    });
    let col = D2D1_COLOR_F {
        r: base.r,
        g: base.g,
        b: base.b,
        a: alpha,
    };
    let w = (rect.right - rect.left).max(1.0);
    let h = (rect.bottom - rect.top).max(1.0);
    let r_base = corner_radius.clamp(1.0, capsule_radius(w, h));
    let ring = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: rect.left - expand,
            top: rect.top - expand,
            right: rect.right + expand,
            bottom: rect.bottom + expand,
        },
        radiusX: r_base + expand,
        radiusY: r_base + expand,
    };
    if let Ok(b) = cache.borrow_mut().dynamic_solid(ctx, col) {
        unsafe { ctx.DrawRoundedRectangle(&ring, &b, stroke, None) };
    }
}

/// Draws an in-card tactile specular press flash strictly INSIDE `rect` with exact `corner_radius`.
/// Zero bleed outside card borders — designed for rectangular cards and list rows.
pub fn draw_card_press_flash_cached(
    ctx: &ID2D1DeviceContext,
    cache: &RefCell<D2DCache>,
    rect: D2D_RECT_F,
    corner_radius: f32,
    progress: f32,
    tint: Option<D2D1_COLOR_F>,
) {
    let p = progress.clamp(0.0, 1.0);
    if p >= 0.999 {
        return;
    }
    let inv = 1.0 - p;
    let fade = inv * inv;
    let w = (rect.right - rect.left).max(1.0);
    let h = (rect.bottom - rect.top).max(1.0);
    let r = corner_radius.clamp(1.0, capsule_radius(w, h));
    let base = tint.unwrap_or(D2D1_COLOR_F {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    });
    let fill_col = D2D1_COLOR_F {
        r: base.r,
        g: base.g,
        b: base.b,
        a: 0.14 * fade,
    };
    let rim_col = D2D1_COLOR_F {
        r: base.r,
        g: base.g,
        b: base.b,
        a: 0.32 * fade,
    };
    let inner = inset_rect(rect, 0.5);
    let rr = D2D1_ROUNDED_RECT {
        rect: inner,
        radiusX: (r - 0.5).max(1.0),
        radiusY: (r - 0.5).max(1.0),
    };
    if let Ok(fb) = cache.borrow_mut().dynamic_solid(ctx, fill_col) {
        unsafe { ctx.FillRoundedRectangle(&rr, &fb) };
    }
    if let Ok(rb) = cache.borrow_mut().dynamic_solid(ctx, rim_col) {
        unsafe { ctx.DrawRoundedRectangle(&rr, &rb, 1.0, None) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_geometry_helpers_clamp_cleanly() {
        assert!((capsule_radius(32.0, 32.0) - 16.0).abs() < 1e-4);
        assert!((capsule_radius(96.0, 28.0) - 14.0).abs() < 1e-4);
        assert!(taskbar_pill_radius(40.0) >= 14.0);
        assert!(taskbar_pill_radius(40.0) <= 18.0);
        assert!(taskbar_pill_radius(10.0) >= 8.0);
        assert!((album_art_radius(26.0) - 6.24).abs() < 1e-3);
        assert!((album_art_radius(72.0) - 17.28).abs() < 1e-3);
        assert_eq!(album_art_radius(100.0), 18.0);
        assert_eq!(album_art_radius(10.0), 4.0);

        let r = D2D_RECT_F { left: 0.0, top: 0.0, right: 100.0, bottom: 40.0 };
        let inner = inset_rect(r, 0.5);
        assert!((inner.left - 0.5).abs() < 1e-4);
        assert!((inner.right - 99.5).abs() < 1e-4);

        let tiny = D2D_RECT_F { left: 0.0, top: 0.0, right: 2.0, bottom: 2.0 };
        let inner_tiny = inset_rect(tiny, 10.0);
        assert!(inner_tiny.right > inner_tiny.left);
        assert!(inner_tiny.bottom > inner_tiny.top);
    }
}
