use crate::ui::renderer::D2DCache;
use std::cell::RefCell;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{ID2D1DeviceContext, D2D1_ROUNDED_RECT};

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

/// Computes a crisp Windows 11 Fluent 2 taskbar widget radius (`4..6` DIP).
#[inline]
pub fn taskbar_pill_radius(h: f32) -> f32 {
    (h * 0.22).clamp(4.0, 6.0)
}

/// Fluent 2 rounded corner radius for album art thumbnails across taskbar and flyout (`4..8` DIP).
#[inline]
pub fn album_art_radius(size_dip: f32) -> f32 {
    (size_dip * 0.14).clamp(4.0, 8.0)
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

/// Draws a clean **Fluent 2** translucent surface with a subtle hover lift and `1px` hairline border.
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
    _cursor_local: Option<(f32, f32)>,
    is_dark: bool,
) {
    let h_t = hover_t.clamp(0.0, 1.0);
    let rr = D2D1_ROUNDED_RECT {
        rect,
        radiusX: radius,
        radiusY: radius,
    };

    if let Some(fill) = base_fill {
        let boosted_a = if is_dark {
            (fill.a + 0.03 * h_t).clamp(0.0, 1.0)
        } else {
            (fill.a + 0.04 * h_t).clamp(0.0, 1.0)
        };
        let col = D2D1_COLOR_F { a: boosted_a, ..fill };
        if col.a > 0.002 {
            let brush = if let Some(c) = cache {
                c.borrow_mut().dynamic_solid(ctx, col).ok()
            } else {
                unsafe { ctx.CreateSolidColorBrush(&col, None).ok() }
            };
            if let Some(b) = brush {
                unsafe { ctx.FillRoundedRectangle(&rr, &b) };
            }
        }
    }

    if draw_border {
        let b_rect = inset_rect(rect, 0.5);
        let b_rr = D2D1_ROUNDED_RECT {
            rect: b_rect,
            radiusX: (radius - 0.5).max(1.0),
            radiusY: (radius - 0.5).max(1.0),
        };
        let base_border = border_tint.unwrap_or(if is_dark {
            D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.075 }
        } else {
            D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.065 }
        });
        let border_col = D2D1_COLOR_F {
            a: (base_border.a + 0.04 * h_t).clamp(0.0, 1.0),
            ..base_border
        };
        let brush = if let Some(c) = cache {
            c.borrow_mut().dynamic_solid(ctx, border_col).ok()
        } else {
            unsafe { ctx.CreateSolidColorBrush(&border_col, None).ok() }
        };
        if let Some(b) = brush {
            unsafe { ctx.DrawRoundedRectangle(&b_rr, &b, 1.0, None) };
        }
    }
}

/// Draws a Windows 11 Fluent 2 taskbar widget tile with optional adjacent coupling:
/// outer edges use `taskbar_pill_radius` (`4..6` DIP), inner facing edge uses `3.0` DIP,
/// with a crisp `1px` hairline border.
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
    _neighbor_energy: f32,
    active_energy: f32,
    coupling: CapsuleCoupling,
    is_dark: bool,
) {
    let h = (rect.bottom - rect.top).max(2.0);
    let outer_r = taskbar_pill_radius(h + 2.0);
    let a_e = active_energy.clamp(0.0, 1.0);
    let h_t = hover_t.clamp(0.0, 1.0);

    let effective_border = if a_e > 0.1 {
        accent_tint.map(|ac| D2D1_COLOR_F {
            a: (0.45 + 0.35 * a_e).clamp(0.0, 1.0),
            ..ac
        }).or(border_tint)
    } else {
        border_tint
    };

    if coupling == CapsuleCoupling::Standalone {
        draw_liquid_glass_rect_cached(
            ctx,
            Some(cache),
            rect,
            outer_r,
            base_fill,
            effective_border,
            draw_border || a_e > 0.1,
            h_t.max(a_e * 0.5),
            None,
            is_dark,
        );
        return;
    }

    let inner_r = 3.0_f32.min(outer_r);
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
            effective_border,
            draw_border || a_e > 0.1,
            h_t.max(a_e * 0.5),
            None,
            is_dark,
        );
        return;
    };

    if let Some(fill) = base_fill {
        let col = D2D1_COLOR_F {
            a: (fill.a + 0.03 * h_t).clamp(0.0, 1.0),
            ..fill
        };
        if col.a > 0.002 {
            if let Ok(b) = cache.borrow_mut().dynamic_solid(ctx, col) {
                unsafe { ctx.FillGeometry(&path, &b, None) };
            }
        }
    }

    if draw_border || a_e > 0.1 {
        let b_rect = inset_rect(rect, 0.5);
        let b_rl = (r_left - 0.5).max(1.0);
        let b_rr = (r_right - 0.5).max(1.0);
        let b_path_opt = cache.borrow_mut().asymmetric_pill_geo(ctx, b_rect, b_rl, b_rr).ok();
        if let Some(b_path) = b_path_opt {
            let base_border = effective_border.unwrap_or(if is_dark {
                D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.08 }
            } else {
                D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.07 }
            });
            let border_col = D2D1_COLOR_F {
                a: (base_border.a + 0.04 * h_t).clamp(0.0, 1.0),
                ..base_border
            };
            if let Ok(b) = cache.borrow_mut().dynamic_solid(ctx, border_col) {
                unsafe { ctx.DrawGeometry(&b_path, &b, 1.0, None) };
            }
        }
    }
}

/// Draws a crisp **Fluent 2 button** (`4px` radius for standard buttons, `6px` for large square media controls).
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
    let radius = if (w - h).abs() < 2.0 && h >= 34.0 {
        6.0
    } else {
        4.0
    };
    let hover_t = if hovered { 1.0 } else { 0.0 };

    let fill = if let Some(ac) = accent {
        let factor = if pressed {
            0.86
        } else if hovered {
            1.08
        } else {
            1.0
        };
        D2D1_COLOR_F {
            r: (ac.r * factor).clamp(0.0, 1.0),
            g: (ac.g * factor).clamp(0.0, 1.0),
            b: (ac.b * factor).clamp(0.0, 1.0),
            a: ac.a,
        }
    } else if is_dark {
        let a = if pressed {
            0.042
        } else if hovered {
            0.084
        } else {
            0.061
        };
        D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a }
    } else {
        let a = if pressed {
            0.065
        } else if hovered {
            0.045
        } else {
            0.70
        };
        if pressed || hovered {
            D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a }
        } else {
            D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a }
        }
    };

    let btn_border = if accent.is_some() {
        Some(D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.12 })
    } else if is_dark {
        Some(D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.09 })
    } else {
        Some(D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.08 })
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

/// Draws a subtle expanding Fluent press highlight ring around `rect` (`progress: 0..1`).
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
    let alpha = 0.12 * inv * inv;
    if alpha <= 0.004 {
        return;
    }
    let base = tint.unwrap_or(D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 });
    let col = D2D1_COLOR_F { a: alpha, ..base };
    let w = (rect.right - rect.left).max(1.0);
    let h = (rect.bottom - rect.top).max(1.0);
    let r = corner_radius.clamp(1.0, capsule_radius(w, h));
    let ring = D2D1_ROUNDED_RECT { rect, radiusX: r, radiusY: r };
    if let Ok(b) = cache.borrow_mut().dynamic_solid(ctx, col) {
        unsafe { ctx.DrawRoundedRectangle(&ring, &b, 1.0, None) };
    }
}

/// Draws a subtle in-card press flash strictly inside `rect`.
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
    let base = tint.unwrap_or(D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 });
    let fill_col = D2D1_COLOR_F { a: 0.07 * fade, ..base };
    let rr = D2D1_ROUNDED_RECT { rect, radiusX: r, radiusY: r };
    if let Ok(b) = cache.borrow_mut().dynamic_solid(ctx, fill_col) {
        unsafe { ctx.FillRoundedRectangle(&rr, &b) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fluent_radii_helpers_clamp_cleanly() {
        assert!((capsule_radius(32.0, 32.0) - 16.0).abs() < 1e-4);
        assert!((capsule_radius(96.0, 28.0) - 14.0).abs() < 1e-4);
        assert!((taskbar_pill_radius(40.0) - 6.0).abs() < 1e-4);
        assert!((taskbar_pill_radius(10.0) - 4.0).abs() < 1e-4);
        assert!((album_art_radius(26.0) - 4.0).abs() < 1e-3);
        assert!((album_art_radius(48.0) - 6.72).abs() < 1e-3);
        assert_eq!(album_art_radius(100.0), 8.0);
        assert_eq!(album_art_radius(10.0), 4.0);
    }

    #[test]
    fn inset_rect_keeps_positive_dimensions() {
        let r = D2D_RECT_F { left: 10.0, top: 10.0, right: 20.0, bottom: 14.0 };
        let inner = inset_rect(r, 1.0);
        assert_eq!(inner.left, 11.0);
        assert_eq!(inner.top, 11.0);
        assert_eq!(inner.right, 19.0);
        assert_eq!(inner.bottom, 13.0);

        let tiny = inset_rect(r, 100.0);
        assert!(tiny.right > tiny.left);
        assert!(tiny.bottom > tiny.top);
    }
}
