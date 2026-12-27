use crate::ui::animation::{
    build_dcomp_spring_segments, cubic_ease_in_coeffs, cubic_ease_out_coeffs, SpringConfig,
};
use crate::ui::frost_backdrop::{FrostCompositor, FrostedFlyoutVisuals};
use anyhow::{Context, Result};
use std::cell::RefCell;
use std::collections::HashMap;
use windows::core::{w, Interface, PCWSTR};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED,
    D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap1, ID2D1BitmapBrush1, ID2D1Device, ID2D1DeviceContext,
    ID2D1Factory, ID2D1Factory1, ID2D1GradientStopCollection, ID2D1LinearGradientBrush,
    ID2D1PathGeometry, ID2D1RadialGradientBrush, ID2D1RenderTarget,
    ID2D1RoundedRectangleGeometry, ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_ARC_SEGMENT,
    D2D1_ARC_SIZE_SMALL, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_BRUSH_PROPERTIES1, D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
    D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_BRUSH_PROPERTIES, D2D1_CAP_STYLE_ROUND, D2D1_DEVICE_CONTEXT_OPTIONS_NONE,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_GAMMA_2_2, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_INTERPOLATION_MODE_LINEAR,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_LINE_JOIN_ROUND,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1_SWEEP_DIRECTION_CLOCKWISE,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionAnimation, IDCompositionDevice,
    IDCompositionEffectGroup, IDCompositionScaleTransform, IDCompositionTarget,
    IDCompositionTransform, IDCompositionTranslateTransform, IDCompositionVisual,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_METRICS, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIFactory2, IDXGISurface, IDXGISwapChain1, DXGI_PRESENT,
    DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG,
    DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct TextFormatKey {
    size_tenths: u32,
    weight: i32,
    alignment: i32,
    trim_ellipsis: bool,
    wrap: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct AsymPillKey {
    left10: i32,
    top10: i32,
    right10: i32,
    bottom10: i32,
    rl10: i32,
    rr10: i32,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct D2DCacheStats {
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
}

/// Per-`ID2D1DeviceContext` reusable brush, bitmap-brush, and geometry cache with true bounded
/// single-entry LRU eviction. Eliminates per-frame COM allocations and wholesale `.clear()` spikes.
/// NEVER share a `D2DCache` across different `ID2D1DeviceContext` instances.
#[derive(Default)]
pub struct D2DCache {
    tick: u64,
    stats: D2DCacheStats,
    solids: HashMap<u32, (u64, ID2D1SolidColorBrush)>,
    dynamic_solid: Option<ID2D1SolidColorBrush>,
    stop_collections: HashMap<u64, (u64, ID2D1GradientStopCollection)>,
    linear_brushes: HashMap<u64, (u64, ID2D1LinearGradientBrush)>,
    radial_brushes: HashMap<u64, (u64, ID2D1RadialGradientBrush)>,
    asym_pills: HashMap<AsymPillKey, (u64, ID2D1PathGeometry)>,
    // Stores (bmp_clone, high_quality, brush) keyed by (bmp raw ptr, high_quality) to prevent ABA reuse.
    bitmap_brushes: HashMap<(usize, bool), (u64, ID2D1Bitmap1, ID2D1BitmapBrush1)>,
    clip_geo: Option<(u32, u32, u32, ID2D1RoundedRectangleGeometry)>,
}

const MAX_SOLIDS: usize = 128;
const MAX_STOPS: usize = 128;
const MAX_LINEAR: usize = 128;
const MAX_RADIAL: usize = 128;
const MAX_ASYM_PILLS: usize = 16;
const MAX_BITMAP_BRUSHES: usize = 8;

#[inline]
fn evict_one_lru<K: Copy + Eq + std::hash::Hash, V>(
    map: &mut HashMap<K, (u64, V)>,
    stats: &mut D2DCacheStats,
) {
    if let Some((&oldest_key, _)) = map.iter().min_by_key(|(_, (t, _))| *t) {
        map.remove(&oldest_key);
        stats.evictions += 1;
    }
}

#[inline]
fn evict_one_bitmap_lru(
    map: &mut HashMap<(usize, bool), (u64, ID2D1Bitmap1, ID2D1BitmapBrush1)>,
    stats: &mut D2DCacheStats,
) {
    if let Some((&oldest_key, _)) = map.iter().min_by_key(|(_, (t, _, _))| *t) {
        map.remove(&oldest_key);
        stats.evictions += 1;
    }
}

#[inline]
fn quantize_color_key(c: &D2D1_COLOR_F) -> u32 {
    let r = (c.r.clamp(0.0, 1.0) * 255.0).round() as u32;
    let g = (c.g.clamp(0.0, 1.0) * 255.0).round() as u32;
    let b = (c.b.clamp(0.0, 1.0) * 255.0).round() as u32;
    let a = (c.a.clamp(0.0, 1.0) * 255.0).round() as u32;
    (r << 24) | (g << 16) | (b << 8) | a
}

#[inline]
fn hash_gradient_stops(stops: &[D2D1_GRADIENT_STOP]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for s in stops {
        let p = (s.position.clamp(0.0, 1.0) * 1000.0).round() as u64;
        let c = quantize_color_key(&s.color) as u64;
        h ^= p;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
        h ^= c;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

impl D2DCache {
    #[inline]
    fn next_tick(&mut self) -> u64 {
        self.tick = self.tick.wrapping_add(1);
        self.tick
    }

    pub fn stats(&self) -> D2DCacheStats {
        self.stats
    }

    pub fn reset_stats(&mut self) {
        self.stats = D2DCacheStats::default();
    }

    /// Returns a cached `ID2D1SolidColorBrush` quantized to RGBA8.
    /// Safe to hold multiple returned brushes simultaneously within a single frame.
    pub fn solid(
        &mut self,
        ctx: &ID2D1DeviceContext,
        color: D2D1_COLOR_F,
    ) -> Result<ID2D1SolidColorBrush> {
        let key = quantize_color_key(&color);
        let t = self.next_tick();
        if let Some((last_used, b)) = self.solids.get_mut(&key) {
            *last_used = t;
            self.stats.hits += 1;
            unsafe {
                b.SetOpacity(1.0);
            }
            return Ok(b.clone());
        }
        self.stats.misses += 1;
        if self.solids.len() >= MAX_SOLIDS {
            evict_one_lru(&mut self.solids, &mut self.stats);
        }
        let b = unsafe { ctx.CreateSolidColorBrush(&color, None)? };
        self.solids.insert(key, (t, b.clone()));
        Ok(b)
    }

    /// Returns a single scratch `ID2D1SolidColorBrush` mutated in-place (ideal for particles,
    /// dynamic interpolated tints, or colors drawn immediately without keeping them alive).
    pub fn dynamic_solid(
        &mut self,
        ctx: &ID2D1DeviceContext,
        color: D2D1_COLOR_F,
    ) -> Result<ID2D1SolidColorBrush> {
        if let Some(b) = self.dynamic_solid.as_ref() {
            self.stats.hits += 1;
            unsafe {
                b.SetColor(&color);
                b.SetOpacity(1.0);
            }
            return Ok(b.clone());
        }
        self.stats.misses += 1;
        let b = unsafe { ctx.CreateSolidColorBrush(&color, None)? };
        self.dynamic_solid = Some(b.clone());
        Ok(b)
    }

    fn get_or_create_stops(
        &mut self,
        ctx: &ID2D1DeviceContext,
        stops: &[D2D1_GRADIENT_STOP],
    ) -> Result<(u64, ID2D1GradientStopCollection)> {
        let key = hash_gradient_stops(stops);
        let t = self.next_tick();
        if let Some((last_used, sc)) = self.stop_collections.get_mut(&key) {
            *last_used = t;
            return Ok((key, sc.clone()));
        }
        if self.stop_collections.len() >= MAX_STOPS {
            evict_one_lru(&mut self.stop_collections, &mut self.stats);
        }
        let sc = unsafe {
            ID2D1RenderTarget::CreateGradientStopCollection(
                ctx,
                stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?
        };
        self.stop_collections.insert(key, (t, sc.clone()));
        Ok((key, sc))
    }

    /// Returns a cached `ID2D1LinearGradientBrush` updated in-place for the given endpoints.
    pub fn linear_gradient(
        &mut self,
        ctx: &ID2D1DeviceContext,
        stops: &[D2D1_GRADIENT_STOP],
        start: D2D_POINT_2F,
        end: D2D_POINT_2F,
        opacity: f32,
    ) -> Result<ID2D1LinearGradientBrush> {
        let key = hash_gradient_stops(stops);
        let t = self.next_tick();
        if let Some((last_used, gb)) = self.linear_brushes.get_mut(&key) {
            *last_used = t;
            self.stats.hits += 1;
            unsafe {
                gb.SetStartPoint(start);
                gb.SetEndPoint(end);
                gb.SetOpacity(opacity.clamp(0.0, 1.0));
                gb.SetTransform(&Matrix3x2::identity());
            }
            return Ok(gb.clone());
        }
        self.stats.misses += 1;
        let (_, sc) = self.get_or_create_stops(ctx, stops)?;
        if self.linear_brushes.len() >= MAX_LINEAR {
            evict_one_lru(&mut self.linear_brushes, &mut self.stats);
        }
        let gb = unsafe {
            ctx.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: start,
                    endPoint: end,
                },
                Some(&D2D1_BRUSH_PROPERTIES {
                    opacity: opacity.clamp(0.0, 1.0),
                    transform: Matrix3x2::identity(),
                }),
                &sc,
            )?
        };
        self.linear_brushes.insert(key, (t, gb.clone()));
        Ok(gb)
    }

    /// Returns a cached `ID2D1RadialGradientBrush` updated in-place for the given center/radii.
    pub fn radial_gradient(
        &mut self,
        ctx: &ID2D1DeviceContext,
        stops: &[D2D1_GRADIENT_STOP],
        center: D2D_POINT_2F,
        radius_x: f32,
        radius_y: f32,
        opacity: f32,
    ) -> Result<ID2D1RadialGradientBrush> {
        let key = hash_gradient_stops(stops);
        let rx = radius_x.max(0.5);
        let ry = radius_y.max(0.5);
        let t = self.next_tick();
        if let Some((last_used, rb)) = self.radial_brushes.get_mut(&key) {
            *last_used = t;
            self.stats.hits += 1;
            unsafe {
                rb.SetCenter(center);
                rb.SetGradientOriginOffset(D2D_POINT_2F { x: 0.0, y: 0.0 });
                rb.SetRadiusX(rx);
                rb.SetRadiusY(ry);
                rb.SetOpacity(opacity.clamp(0.0, 1.0));
                rb.SetTransform(&Matrix3x2::identity());
            }
            return Ok(rb.clone());
        }
        self.stats.misses += 1;
        let (_, sc) = self.get_or_create_stops(ctx, stops)?;
        if self.radial_brushes.len() >= MAX_RADIAL {
            evict_one_lru(&mut self.radial_brushes, &mut self.stats);
        }
        let rb = unsafe {
            ctx.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center,
                    gradientOriginOffset: D2D_POINT_2F { x: 0.0, y: 0.0 },
                    radiusX: rx,
                    radiusY: ry,
                },
                Some(&D2D1_BRUSH_PROPERTIES {
                    opacity: opacity.clamp(0.0, 1.0),
                    transform: Matrix3x2::identity(),
                }),
                &sc,
            )?
        };
        self.radial_brushes.insert(key, (t, rb.clone()));
        Ok(rb)
    }

    /// Returns a cached asymmetric rounded-pill `ID2D1PathGeometry` for coupled Dynamic Island pills.
    pub fn asymmetric_pill_geo(
        &mut self,
        ctx: &ID2D1DeviceContext,
        rect: D2D_RECT_F,
        r_left: f32,
        r_right: f32,
    ) -> Result<ID2D1PathGeometry> {
        let key = AsymPillKey {
            left10: (rect.left * 10.0).round() as i32,
            top10: (rect.top * 10.0).round() as i32,
            right10: (rect.right * 10.0).round() as i32,
            bottom10: (rect.bottom * 10.0).round() as i32,
            rl10: (r_left * 10.0).round() as i32,
            rr10: (r_right * 10.0).round() as i32,
        };
        let t = self.next_tick();
        if let Some((last_used, geo)) = self.asym_pills.get_mut(&key) {
            *last_used = t;
            self.stats.hits += 1;
            return Ok(geo.clone());
        }
        self.stats.misses += 1;
        if self.asym_pills.len() >= MAX_ASYM_PILLS {
            evict_one_lru(&mut self.asym_pills, &mut self.stats);
        }

        let w = (rect.right - rect.left).max(2.0);
        let h = (rect.bottom - rect.top).max(2.0);
        let max_r = (w * 0.5).min(h * 0.5);
        let rl = r_left.clamp(1.0, max_r);
        let rr = r_right.clamp(1.0, max_r);

        let factory = unsafe { ctx.GetFactory()? };
        let path = unsafe { factory.CreatePathGeometry()? };
        let sink = unsafe { path.Open()? };
        unsafe {
            sink.BeginFigure(
                D2D_POINT_2F { x: rect.left + rl, y: rect.top },
                D2D1_FIGURE_BEGIN_FILLED,
            );
            sink.AddLine(D2D_POINT_2F { x: rect.right - rr, y: rect.top });
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: rect.right, y: rect.top + rr },
                size: D2D_SIZE_F { width: rr, height: rr },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.AddLine(D2D_POINT_2F { x: rect.right, y: rect.bottom - rr });
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: rect.right - rr, y: rect.bottom },
                size: D2D_SIZE_F { width: rr, height: rr },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.AddLine(D2D_POINT_2F { x: rect.left + rl, y: rect.bottom });
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: rect.left, y: rect.bottom - rl },
                size: D2D_SIZE_F { width: rl, height: rl },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.AddLine(D2D_POINT_2F { x: rect.left, y: rect.top + rl });
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: D2D_POINT_2F { x: rect.left + rl, y: rect.top },
                size: D2D_SIZE_F { width: rl, height: rl },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
        }
        self.asym_pills.insert(key, (t, path.clone()));
        Ok(path)
    }

    /// Returns a cached ABA-safe `ID2D1BitmapBrush1` for `bmp`. Keeps a strong clone of
    /// `ID2D1Bitmap1` so a freed bitmap address can never collide with a new bitmap.
    pub fn bitmap_brush(
        &mut self,
        ctx: &ID2D1DeviceContext,
        bmp: &ID2D1Bitmap1,
        high_quality: bool,
    ) -> Result<ID2D1BitmapBrush1> {
        let key = (bmp.as_raw() as usize, high_quality);
        let t = self.next_tick();
        if let Some((last_used, cached_bmp, brush)) = self.bitmap_brushes.get_mut(&key) {
            if cached_bmp.as_raw() == bmp.as_raw() {
                *last_used = t;
                self.stats.hits += 1;
                return Ok(brush.clone());
            }
        }
        self.stats.misses += 1;
        if self.bitmap_brushes.len() >= MAX_BITMAP_BRUSHES {
            evict_one_bitmap_lru(&mut self.bitmap_brushes, &mut self.stats);
        }
        let bmp_props = D2D1_BITMAP_BRUSH_PROPERTIES1 {
            extendModeX: D2D1_EXTEND_MODE_CLAMP,
            extendModeY: D2D1_EXTEND_MODE_CLAMP,
            interpolationMode: if high_quality {
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC
            } else {
                D2D1_INTERPOLATION_MODE_LINEAR
            },
        };
        let brush_props = D2D1_BRUSH_PROPERTIES {
            opacity: 1.0,
            transform: Matrix3x2::identity(),
        };
        let brush = unsafe { ctx.CreateBitmapBrush(bmp, Some(&bmp_props), Some(&brush_props))? };
        self.bitmap_brushes
            .insert(key, (t, bmp.clone(), brush.clone()));
        Ok(brush)
    }

    /// Returns a cached rounded-rectangle geometry for window clipping (Windows 10 fallback).
    pub fn rounded_clip_geo(
        &mut self,
        ctx: &ID2D1DeviceContext,
        w: f32,
        h: f32,
        radius: f32,
    ) -> Result<ID2D1RoundedRectangleGeometry> {
        let kw = (w.max(1.0) * 10.0).round() as u32;
        let kh = (h.max(1.0) * 10.0).round() as u32;
        let kr = (radius.max(0.0) * 10.0).round() as u32;
        if let Some((cw, ch, cr, ref geo)) = self.clip_geo {
            if cw == kw && ch == kh && cr == kr {
                self.stats.hits += 1;
                return Ok(geo.clone());
            }
        }
        self.stats.misses += 1;
        let factory = unsafe { ctx.GetFactory()? };
        let rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: w.max(1.0),
                bottom: h.max(1.0),
            },
            radiusX: radius,
            radiusY: radius,
        };
        let geo = unsafe { factory.CreateRoundedRectangleGeometry(&rr)? };
        self.clip_geo = Some((kw, kh, kr, geo.clone()));
        Ok(geo)
    }
}

type TextLayoutKey = (String, u32, i32, i32, i32, i32);
type MeasuredLayoutKey = (String, u32, i32, bool, i32);

const MAX_TEXT_LAYOUTS: usize = 160;
const MAX_MEASURED_LAYOUTS: usize = 128;

#[derive(Default)]
struct TextLayoutCache {
    tick: u64,
    entries: HashMap<TextLayoutKey, (u64, IDWriteTextLayout)>,
}

#[derive(Default)]
struct MeasuredLayoutCache {
    tick: u64,
    entries: HashMap<MeasuredLayoutKey, (u64, IDWriteTextLayout, f32)>,
}

pub struct GraphicsContext {
    pub d3d_device: ID3D11Device,
    pub dxgi_factory: IDXGIFactory2,
    pub d2d_device: ID2D1Device,
    pub dwrite_factory: IDWriteFactory,
    pub dcomp_device: IDCompositionDevice,
    pub frost: Option<FrostCompositor>,
    #[allow(dead_code)]
    pub d2d_factory: ID2D1Factory1,
    #[allow(dead_code)]
    pub round_stroke_style: Option<ID2D1StrokeStyle>,
    text_format_cache: RefCell<HashMap<TextFormatKey, IDWriteTextFormat>>,
    text_layout_cache: RefCell<TextLayoutCache>,
    measured_layout_cache: RefCell<MeasuredLayoutCache>,
}

/// Draws a rounded-corner bitmap using a cached `ID2D1BitmapBrush1` + `FillRoundedRectangle`.
/// Avoids per-frame `CreateBitmapBrush` allocations and `PushLayer` offscreen targets.
pub fn draw_rounded_bitmap_cached(
    ctx: &ID2D1DeviceContext,
    cache: &RefCell<D2DCache>,
    bmp: &ID2D1Bitmap1,
    rect: D2D_RECT_F,
    radius: f32,
    opacity: f32,
    high_quality: bool,
) -> Result<()> {
    let bmp_size = unsafe { bmp.GetSize() };
    let dst_w = (rect.right - rect.left).max(1.0);
    let dst_h = (rect.bottom - rect.top).max(1.0);
    let bmp_w = bmp_size.width.max(1.0);
    let bmp_h = bmp_size.height.max(1.0);

    let transform = Matrix3x2 {
        M11: dst_w / bmp_w,
        M12: 0.0,
        M21: 0.0,
        M22: dst_h / bmp_h,
        M31: rect.left,
        M32: rect.top,
    };
    let brush = cache.borrow_mut().bitmap_brush(ctx, bmp, high_quality)?;
    unsafe {
        brush.SetTransform(&transform);
        brush.SetOpacity(opacity.clamp(0.0, 1.0));
        ctx.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect,
                radiusX: radius,
                radiusY: radius,
            },
            &brush,
        );
    }
    Ok(())
}

/// Draws a rounded-corner bitmap using `ID2D1BitmapBrush1` + `FillRoundedRectangle`.
#[allow(dead_code)]
pub fn draw_rounded_bitmap(
    ctx: &ID2D1DeviceContext,
    bmp: &ID2D1Bitmap1,
    rect: D2D_RECT_F,
    radius: f32,
    opacity: f32,
) -> Result<()> {
    draw_rounded_bitmap_fast(ctx, bmp, rect, radius, opacity, true)
}

pub fn draw_rounded_bitmap_fast(
    ctx: &ID2D1DeviceContext,
    bmp: &ID2D1Bitmap1,
    rect: D2D_RECT_F,
    radius: f32,
    opacity: f32,
    high_quality: bool,
) -> Result<()> {
    let bmp_size = unsafe { bmp.GetSize() };
    let dst_w = (rect.right - rect.left).max(1.0);
    let dst_h = (rect.bottom - rect.top).max(1.0);
    let bmp_w = bmp_size.width.max(1.0);
    let bmp_h = bmp_size.height.max(1.0);

    let transform = Matrix3x2 {
        M11: dst_w / bmp_w,
        M12: 0.0,
        M21: 0.0,
        M22: dst_h / bmp_h,
        M31: rect.left,
        M32: rect.top,
    };
    let bmp_props = D2D1_BITMAP_BRUSH_PROPERTIES1 {
        extendModeX: D2D1_EXTEND_MODE_CLAMP,
        extendModeY: D2D1_EXTEND_MODE_CLAMP,
        interpolationMode: if high_quality {
            D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC
        } else {
            D2D1_INTERPOLATION_MODE_LINEAR
        },
    };
    let brush_props = D2D1_BRUSH_PROPERTIES {
        opacity: opacity.clamp(0.0, 1.0),
        transform,
    };
    let brush = unsafe { ctx.CreateBitmapBrush(bmp, Some(&bmp_props), Some(&brush_props))? };
    let rounded = D2D1_ROUNDED_RECT {
        rect,
        radiusX: radius,
        radiusY: radius,
    };
    unsafe {
        ctx.FillRoundedRectangle(&rounded, &brush);
    }
    Ok(())
}

impl GraphicsContext {
    pub fn new() -> Result<Self> {
        let d3d_device = create_d3d_device().context("Failed to create D3D11 device")?;
        let dxgi_device: IDXGIDevice = d3d_device.cast().context("Cast to IDXGIDevice failed")?;
        let adapter = unsafe { dxgi_device.GetAdapter()? };
        let dxgi_factory: IDXGIFactory2 =
            unsafe { adapter.GetParent().context("Failed to get IDXGIFactory2")? };

        let d2d_factory: ID2D1Factory1 =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let d2d_device = unsafe { d2d_factory.CreateDevice(&dxgi_device)? };

        let dwrite_factory: IDWriteFactory =
            unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };

        let dcomp_device: IDCompositionDevice = unsafe { DCompositionCreateDevice(&dxgi_device)? };

        let frost = match FrostCompositor::new() {
            Ok(fc) => {
                tracing::info!("Initialized live WinRT HostBackdropBrush frosted glass compositor");
                Some(fc)
            }
            Err(e) => {
                tracing::warn!("Live frosted glass compositor unavailable, using translucent glass fallback: {e:#}");
                None
            }
        };

        let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 2.0,
            ..Default::default()
        };
        let round_stroke_style =
            unsafe { ID2D1Factory::CreateStrokeStyle(&d2d_factory, &stroke_props, None).ok() };

        Ok(Self {
            d3d_device,
            dxgi_factory,
            d2d_device,
            dwrite_factory,
            dcomp_device,
            frost,
            d2d_factory,
            round_stroke_style,
            text_format_cache: RefCell::new(HashMap::new()),
            text_layout_cache: RefCell::new(TextLayoutCache::default()),
            measured_layout_cache: RefCell::new(MeasuredLayoutCache::default()),
        })
    }

    /// Uploads pre-decoded PBGRA32 pixels straight to a GPU Direct2D bitmap (no WIC on UI thread).
    pub fn create_bitmap_from_pbgra(
        &self,
        d2d_context: &ID2D1DeviceContext,
        width: u32,
        height: u32,
        pbgra: &[u8],
    ) -> Result<ID2D1Bitmap1> {
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
            ..Default::default()
        };
        let bmp = unsafe {
            d2d_context.CreateBitmap(
                D2D_SIZE_U { width, height },
                Some(pbgra.as_ptr() as *const _),
                width * 4,
                &props,
            )?
        };
        Ok(bmp)
    }

    /// Flushes a single batched DirectComposition commit across multiple surfaces.
    pub fn commit_dcomp(&self) -> Result<()> {
        unsafe { self.dcomp_device.Commit()? };
        Ok(())
    }

    pub fn create_text_format(&self, size_dip: f32, weight: DWRITE_FONT_WEIGHT) -> Result<IDWriteTextFormat> {
        self.create_text_format_with_trim(size_dip, weight, true)
    }

    pub fn create_text_format_with_trim(
        &self,
        size_dip: f32,
        weight: DWRITE_FONT_WEIGHT,
        trim_ellipsis: bool,
    ) -> Result<IDWriteTextFormat> {
        self.get_or_create_text_format(size_dip, weight, None, trim_ellipsis, false)
    }

    fn get_or_create_text_format(
        &self,
        size_dip: f32,
        weight: DWRITE_FONT_WEIGHT,
        alignment: Option<DWRITE_TEXT_ALIGNMENT>,
        trim_ellipsis: bool,
        wrap: bool,
    ) -> Result<IDWriteTextFormat> {
        let key = TextFormatKey {
            size_tenths: (size_dip.max(1.0) * 10.0).round() as u32,
            weight: weight.0,
            alignment: alignment.map(|a| a.0).unwrap_or(-1),
            trim_ellipsis,
            wrap,
        };
        if let Some(cached) = self.text_format_cache.borrow().get(&key) {
            return Ok(cached.clone());
        }

        let families = if size_dip >= 26.0 {
            [
                w!("SF Pro Display"),
                w!("Segoe UI Variable Display"),
                w!("Segoe UI Variable Text"),
                w!("Segoe UI"),
            ]
        } else {
            [
                w!("SF Pro Text"),
                w!("Segoe UI Variable Text"),
                w!("Segoe UI"),
                w!("Segoe UI"),
            ]
        };
        let mut last_err = None;
        for family in families {
            match unsafe {
                self.dwrite_factory.CreateTextFormat(
                    family,
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size_dip,
                    w!("en-us"),
                )
            } {
                Ok(fmt) => {
                    unsafe {
                        let _ = fmt.SetWordWrapping(if wrap {
                            DWRITE_WORD_WRAPPING_WRAP
                        } else {
                            DWRITE_WORD_WRAPPING_NO_WRAP
                        });
                        let _ = fmt.SetParagraphAlignment(if wrap {
                            DWRITE_PARAGRAPH_ALIGNMENT_NEAR
                        } else {
                            DWRITE_PARAGRAPH_ALIGNMENT_CENTER
                        });
                        if let Some(align) = alignment {
                            let _ = fmt.SetTextAlignment(align);
                        }
                        if trim_ellipsis {
                            if let Ok(ellipsis) = self.dwrite_factory.CreateEllipsisTrimmingSign(&fmt) {
                                let trimming = DWRITE_TRIMMING {
                                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                                    delimiter: 0,
                                    delimiterCount: 0,
                                };
                                let _ = fmt.SetTrimming(&trimming, &ellipsis);
                            }
                        }
                    }
                    self.text_format_cache.borrow_mut().insert(key, fmt.clone());
                    return Ok(fmt);
                }
                Err(e) => last_err = Some(e),
            }
        }
        Err(last_err.unwrap().into())
    }

    pub fn measure_text_layout(
        &self,
        text: &str,
        format: &IDWriteTextFormat,
        max_height: f32,
    ) -> Result<(IDWriteTextLayout, f32)> {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let layout = unsafe {
            self.dwrite_factory
                .CreateTextLayout(&utf16, format, 10_000.0, max_height.max(1.0))?
        };
        let mut metrics = DWRITE_TEXT_METRICS::default();
        unsafe {
            layout.GetMetrics(&mut metrics)?;
        }
        Ok((layout, metrics.widthIncludingTrailingWhitespace))
    }

    pub fn measure_text_layout_cached(
        &self,
        text: &str,
        size_dip: f32,
        weight: DWRITE_FONT_WEIGHT,
        trim_ellipsis: bool,
        max_height: f32,
    ) -> Result<(IDWriteTextLayout, f32)> {
        let size_tenths = (size_dip.max(1.0) * 10.0).round() as u32;
        let max_h_px = max_height.max(1.0).round() as i32;
        let key: MeasuredLayoutKey = (
            text.to_string(),
            size_tenths,
            weight.0,
            trim_ellipsis,
            max_h_px,
        );
        {
            let mut cache = self.measured_layout_cache.borrow_mut();
            cache.tick = cache.tick.wrapping_add(1);
            let tick = cache.tick;
            if let Some((last_used, layout, width)) = cache.entries.get_mut(&key) {
                *last_used = tick;
                return Ok((layout.clone(), *width));
            }
        }

        let fmt = self.create_text_format_with_trim(size_dip, weight, trim_ellipsis)?;
        let (layout, width) = self.measure_text_layout(text, &fmt, max_height)?;
        let mut cache = self.measured_layout_cache.borrow_mut();
        cache.tick = cache.tick.wrapping_add(1);
        let tick = cache.tick;
        if cache.entries.len() >= MAX_MEASURED_LAYOUTS {
            if let Some(oldest_key) = cache
                .entries
                .iter()
                .min_by_key(|(_, (t, _, _))| *t)
                .map(|(k, _)| k.clone())
            {
                cache.entries.remove(&oldest_key);
            }
        }
        cache.entries.insert(key, (tick, layout.clone(), width));
        Ok((layout, width))
    }

    pub fn create_aligned_text_format(
        &self,
        size_dip: f32,
        weight: DWRITE_FONT_WEIGHT,
        alignment: DWRITE_TEXT_ALIGNMENT,
    ) -> Result<IDWriteTextFormat> {
        self.get_or_create_text_format(size_dip, weight, Some(alignment), true, false)
    }

    pub fn create_wrapped_text_format(
        &self,
        size_dip: f32,
        weight: DWRITE_FONT_WEIGHT,
        alignment: DWRITE_TEXT_ALIGNMENT,
    ) -> Result<IDWriteTextFormat> {
        self.get_or_create_text_format(size_dip, weight, Some(alignment), false, true)
    }

    pub fn measure_wrapped_text_layout(
        &self,
        text: &str,
        format: &IDWriteTextFormat,
        max_width: f32,
    ) -> Result<(IDWriteTextLayout, f32)> {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let layout = unsafe {
            self.dwrite_factory
                .CreateTextLayout(&utf16, format, max_width.max(1.0), 4_000.0)?
        };
        let mut metrics = DWRITE_TEXT_METRICS::default();
        unsafe {
            layout.GetMetrics(&mut metrics)?;
        }
        Ok((layout, metrics.height))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_cached_text(
        &self,
        ctx: &ID2D1DeviceContext,
        text: &str,
        size_dip: f32,
        weight: DWRITE_FONT_WEIGHT,
        alignment: Option<DWRITE_TEXT_ALIGNMENT>,
        rect: D2D_RECT_F,
        brush: &ID2D1SolidColorBrush,
    ) {
        if text.is_empty() {
            return;
        }
        let w = (rect.right - rect.left).max(1.0);
        let h = (rect.bottom - rect.top).max(1.0);
        let size_tenths = (size_dip.max(1.0) * 10.0).round() as u32;
        let align_key = alignment.map(|a| a.0).unwrap_or(-1);
        let key: TextLayoutKey = (
            text.to_string(),
            size_tenths,
            weight.0,
            align_key,
            w.round() as i32,
            h.round() as i32,
        );

        let cached_layout = {
            let mut cache = self.text_layout_cache.borrow_mut();
            cache.tick = cache.tick.wrapping_add(1);
            let tick = cache.tick;
            cache.entries.get_mut(&key).map(|(last_used, layout)| {
                *last_used = tick;
                layout.clone()
            })
        };

        let layout = if let Some(hit) = cached_layout {
            hit
        } else {
            let Ok(fmt) = self.get_or_create_text_format(size_dip, weight, alignment, true, false) else {
                return;
            };
            let utf16: Vec<u16> = text.encode_utf16().collect();
            let Ok(created) = (unsafe {
                self.dwrite_factory.CreateTextLayout(&utf16, &fmt, w, h)
            }) else {
                return;
            };
            let mut cache = self.text_layout_cache.borrow_mut();
            cache.tick = cache.tick.wrapping_add(1);
            let tick = cache.tick;
            if cache.entries.len() >= MAX_TEXT_LAYOUTS {
                if let Some(oldest_key) = cache
                    .entries
                    .iter()
                    .min_by_key(|(_, (t, _))| *t)
                    .map(|(k, _)| k.clone())
                {
                    cache.entries.remove(&oldest_key);
                }
            }
            cache.entries.insert(key, (tick, created.clone()));
            created
        };

        unsafe {
            ctx.PushAxisAlignedClip(&rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            ctx.DrawTextLayout(
                D2D_POINT_2F {
                    x: rect.left,
                    y: rect.top,
                },
                &layout,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
            ctx.PopAxisAlignedClip();
        }
    }
}

fn create_d3d_device() -> Result<ID3D11Device> {
    let mut device: Option<ID3D11Device> = None;
    let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;

    let hr_hw = unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            None,
            flags,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )
    };

    if hr_hw.is_ok() {
        if let Some(dev) = device {
            return Ok(dev);
        }
    }

    device = None;
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_WARP,
            None,
            flags,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )?;
    }

    device.context("D3D11CreateDevice returned null device")
}

pub struct WidgetSurface {
    pub d2d_context: ID2D1DeviceContext,
    pub cache: RefCell<D2DCache>,
    pub swap_chain: IDXGISwapChain1,
    pub _target: Option<IDCompositionTarget>,
    pub visual: Option<IDCompositionVisual>,
    effect_group: Option<IDCompositionEffectGroup>,
    frost_visuals: Option<FrostedFlyoutVisuals>,
    bleed_dip: f32,
    corner_radius_dip: f32,
    target_bitmap: Option<ID2D1Bitmap1>,
    width_px: u32,
    height_px: u32,
    dpi: u32,
}

impl WidgetSurface {
    pub fn new(ctx: &GraphicsContext, hwnd: HWND, width_px: u32, height_px: u32, dpi: u32) -> Result<Self> {
        let w = width_px.max(1);
        let h = height_px.max(1);
        let d = dpi.max(96);

        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: w,
            Height: h,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: false.into(),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            Flags: 0,
        };

        let swap_chain = unsafe {
            ctx.dxgi_factory
                .CreateSwapChainForComposition(&ctx.d3d_device, &desc, None)
                .context("CreateSwapChainForComposition failed")?
        };

        let target = unsafe {
            ctx.dcomp_device
                .CreateTargetForHwnd(hwnd, true)
                .context("CreateTargetForHwnd failed")?
        };
        let visual = unsafe {
            ctx.dcomp_device
                .CreateVisual()
                .context("CreateVisual failed")?
        };
        let effect_group = unsafe {
            ctx.dcomp_device
                .CreateEffectGroup()
                .context("CreateEffectGroup failed")?
        };
        unsafe {
            effect_group.SetOpacity2(1.0)?;
            visual.SetEffect(&effect_group)?;
            visual.SetContent(&swap_chain)?;
            target.SetRoot(&visual)?;
            ctx.dcomp_device.Commit()?;
        }

        let d2d_context = unsafe {
            ctx.d2d_device
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
                .context("CreateDeviceContext failed")?
        };

        let mut surface = Self {
            d2d_context,
            cache: RefCell::new(D2DCache::default()),
            swap_chain,
            _target: Some(target),
            visual: Some(visual),
            effect_group: Some(effect_group),
            frost_visuals: None,
            bleed_dip: 0.0,
            corner_radius_dip: 0.0,
            target_bitmap: None,
            width_px: w,
            height_px: h,
            dpi: d,
        };
        surface.bind_backbuffer()?;
        Ok(surface)
    }

    /// Creates a flyout surface backed by a live WinRT `HostBackdropBrush` rounded frosted glass
    /// visual underneath the DXGI swap-chain UI layer. Falls back cleanly to standard
    /// DirectComposition if WinRT composition interop is unavailable.
    pub fn new_frosted(
        ctx: &GraphicsContext,
        hwnd: HWND,
        width_px: u32,
        height_px: u32,
        dpi: u32,
        bleed_dip: f32,
        corner_radius_dip: f32,
    ) -> Result<Self> {
        let w = width_px.max(1);
        let h = height_px.max(1);
        let d = dpi.max(96);

        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: w,
            Height: h,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: false.into(),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            Flags: 0,
        };

        let swap_chain = unsafe {
            ctx.dxgi_factory
                .CreateSwapChainForComposition(&ctx.d3d_device, &desc, None)
                .context("CreateSwapChainForComposition failed")?
        };

        let d2d_context = unsafe {
            ctx.d2d_device
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
                .context("CreateDeviceContext failed")?
        };

        // Note: A single HWND cannot bind both DesktopWindowTarget and IDCompositionTarget!
        let (frost_visuals, target, visual, effect_group) = if let Some(fc) = ctx.frost.as_ref() {
            match FrostedFlyoutVisuals::new(
                fc,
                hwnd,
                &swap_chain,
                w,
                h,
                d,
                bleed_dip,
                corner_radius_dip,
            ) {
                Ok(fv) => (Some(fv), None, None, None),
                Err(e) => {
                    tracing::warn!(
                        "FrostedFlyoutVisuals::new failed ({e:#}); falling back to IDCompositionTarget"
                    );
                    let target = unsafe { ctx.dcomp_device.CreateTargetForHwnd(hwnd, true)? };
                    let visual = unsafe { ctx.dcomp_device.CreateVisual()? };
                    let effect_group = unsafe { ctx.dcomp_device.CreateEffectGroup()? };
                    unsafe {
                        effect_group.SetOpacity2(1.0)?;
                        visual.SetEffect(&effect_group)?;
                        visual.SetContent(&swap_chain)?;
                        target.SetRoot(&visual)?;
                        ctx.dcomp_device.Commit()?;
                    }
                    (None, Some(target), Some(visual), Some(effect_group))
                }
            }
        } else {
            let target = unsafe { ctx.dcomp_device.CreateTargetForHwnd(hwnd, true)? };
            let visual = unsafe { ctx.dcomp_device.CreateVisual()? };
            let effect_group = unsafe { ctx.dcomp_device.CreateEffectGroup()? };
            unsafe {
                effect_group.SetOpacity2(1.0)?;
                visual.SetEffect(&effect_group)?;
                visual.SetContent(&swap_chain)?;
                target.SetRoot(&visual)?;
                ctx.dcomp_device.Commit()?;
            }
            (None, Some(target), Some(visual), Some(effect_group))
        };

        let mut surface = Self {
            d2d_context,
            cache: RefCell::new(D2DCache::default()),
            swap_chain,
            _target: target,
            visual,
            effect_group,
            frost_visuals,
            bleed_dip,
            corner_radius_dip,
            target_bitmap: None,
            width_px: w,
            height_px: h,
            dpi: d,
        };
        surface.bind_backbuffer()?;
        Ok(surface)
    }

    pub fn has_live_frost(&self) -> bool {
        self.frost_visuals.is_some()
    }

    pub fn resize(&mut self, width_px: u32, height_px: u32, dpi: u32) -> Result<()> {
        let w = width_px.max(1);
        let h = height_px.max(1);
        let d = dpi.max(96);

        if w == self.width_px && h == self.height_px && d == self.dpi && self.target_bitmap.is_some() {
            return Ok(());
        }

        let needs_buffer_resize = w != self.width_px || h != self.height_px;
        self.width_px = w;
        self.height_px = h;
        self.dpi = d;

        if needs_buffer_resize {
            unsafe {
                self.d2d_context.SetTarget(None);
            }
            self.target_bitmap = None;
            unsafe {
                self.swap_chain
                    .ResizeBuffers(2, w, h, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SWAP_CHAIN_FLAG(0))
                    .context("SwapChain::ResizeBuffers failed")?;
            }
            self.bind_backbuffer()?;
        } else {
            unsafe {
                self.d2d_context.SetDpi(d as f32, d as f32);
            }
        }
        if let Some(fv) = self.frost_visuals.as_ref() {
            let _ = fv.update_layout(w, h, d, self.bleed_dip, self.corner_radius_dip);
        }
        Ok(())
    }

    pub fn size_dip(&self) -> (f32, f32) {
        let scale = self.dpi as f32 / 96.0;
        (self.width_px as f32 / scale, self.height_px as f32 / scale)
    }

    pub fn size_px(&self) -> (u32, u32) {
        (self.width_px, self.height_px)
    }

    /// Applies a hardware-accelerated DirectComposition opacity, scale & vertical slide
    /// transform around a pivot — zero `SetWindowPos` calls during animation!
    pub fn set_compositor_transform(
        &self,
        dcomp_device: &IDCompositionDevice,
        opacity: f32,
        scale: f32,
        pivot_x_px: f32,
        pivot_y_px: f32,
        translate_y_px: f32,
    ) -> Result<()> {
        if let Some(fv) = self.frost_visuals.as_ref() {
            return fv.set_transform(opacity, scale, pivot_x_px, pivot_y_px, translate_y_px);
        }
        let s = scale.clamp(0.5, 1.5);
        let matrix = Matrix3x2 {
            M11: s,
            M12: 0.0,
            M21: 0.0,
            M22: s,
            M31: pivot_x_px * (1.0 - s),
            M32: pivot_y_px * (1.0 - s) + translate_y_px,
        };
        if let (Some(eg), Some(vis)) = (self.effect_group.as_ref(), self.visual.as_ref()) {
            unsafe {
                eg.SetOpacity2(opacity.clamp(0.0, 1.0))?;
                vis.SetTransform2(&matrix)?;
                dcomp_device.Commit()?;
            }
        }
        Ok(())
    }

    /// Schedules a hardware-accelerated `IDCompositionAnimation` popup transition directly inside
    /// `dwm.exe`, running locked at the monitor's native refresh rate (60/120/144/240Hz) with zero
    /// `WM_TIMER` jitter and zero CPU wakeups.
    #[allow(clippy::too_many_arguments)]
    pub fn animate_compositor_popup(
        &self,
        dcomp_device: &IDCompositionDevice,
        start_opacity: f32,
        end_opacity: f32,
        start_scale: f32,
        end_scale: f32,
        pivot_x_px: f32,
        pivot_y_px: f32,
        start_dy_px: f32,
        end_dy_px: f32,
        duration_secs: f32,
        ease_out: bool,
    ) -> Result<()> {
        if let Some(fv) = self.frost_visuals.as_ref() {
            return fv.animate_popup(
                start_opacity,
                end_opacity,
                start_scale,
                end_scale,
                pivot_x_px,
                pivot_y_px,
                start_dy_px,
                end_dy_px,
                duration_secs,
                ease_out,
            );
        }
        let dur = duration_secs.max(0.01);
        let build_anim = |start: f32, end: f32| -> Result<IDCompositionAnimation> {
            let (c0, c1, c2, c3) = if ease_out {
                cubic_ease_out_coeffs(start, end, dur)
            } else {
                cubic_ease_in_coeffs(start, end, dur)
            };
            let anim = unsafe { dcomp_device.CreateAnimation()? };
            unsafe {
                anim.AddCubic(0.0, c0, c1, c2, c3)?;
                anim.End(dur as f64, end)?;
            }
            Ok(anim)
        };

        let opacity_anim = build_anim(start_opacity.clamp(0.0, 1.0), end_opacity.clamp(0.0, 1.0))?;
        let scale_anim = build_anim(start_scale.clamp(0.5, 1.5), end_scale.clamp(0.5, 1.5))?;
        let dy_anim = build_anim(start_dy_px, end_dy_px)?;

        let scale_tf: IDCompositionScaleTransform =
            unsafe { dcomp_device.CreateScaleTransform()? };
        let trans_tf: IDCompositionTranslateTransform =
            unsafe { dcomp_device.CreateTranslateTransform()? };
        let (Some(vis), Some(eg)) = (self.visual.as_ref(), self.effect_group.as_ref()) else {
            return Ok(());
        };
        unsafe {
            scale_tf.SetCenterX2(pivot_x_px)?;
            scale_tf.SetCenterY2(pivot_y_px)?;
            scale_tf.SetScaleX(&scale_anim)?;
            scale_tf.SetScaleY(&scale_anim)?;

            trans_tf.SetOffsetX2(0.0)?;
            trans_tf.SetOffsetY(&dy_anim)?;

            let group: IDCompositionTransform = dcomp_device
                .CreateTransformGroup(&[Some(scale_tf.cast()?), Some(trans_tf.cast()?)])?;
            vis.SetTransform(&group)?;
            eg.SetOpacity(&opacity_anim)?;
            dcomp_device.Commit()?;
        }
        Ok(())
    }

    /// Schedules a hardware-accelerated spring `IDCompositionAnimation` directly inside `dwm.exe`
    /// using C1-continuous Hermite cubic segments matching `motiondivision/motion` spring physics.
    #[allow(clippy::too_many_arguments, dead_code)]
    pub fn animate_compositor_spring(
        &self,
        dcomp_device: &IDCompositionDevice,
        start_opacity: f32,
        end_opacity: f32,
        start_scale: f32,
        end_scale: f32,
        pivot_x_px: f32,
        pivot_y_px: f32,
        start_dy_px: f32,
        end_dy_px: f32,
        spring: SpringConfig,
    ) -> Result<()> {
        self.animate_compositor_spring_opt(
            dcomp_device,
            start_opacity,
            end_opacity,
            start_scale,
            end_scale,
            pivot_x_px,
            pivot_y_px,
            start_dy_px,
            end_dy_px,
            spring,
            true,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn animate_compositor_spring_opt(
        &self,
        dcomp_device: &IDCompositionDevice,
        start_opacity: f32,
        end_opacity: f32,
        start_scale: f32,
        end_scale: f32,
        pivot_x_px: f32,
        pivot_y_px: f32,
        start_dy_px: f32,
        end_dy_px: f32,
        spring: SpringConfig,
        commit: bool,
    ) -> Result<()> {
        if let Some(fv) = self.frost_visuals.as_ref() {
            return fv.animate_spring(
                start_opacity,
                end_opacity,
                start_scale,
                end_scale,
                pivot_x_px,
                pivot_y_px,
                start_dy_px,
                end_dy_px,
                spring,
            );
        }
        const TOTAL_SECS: f32 = 0.54;
        const SEGMENTS: usize = 16;
        const OPACITY_SECS: f32 = 0.14;

        let build_spring_anim = |start: f32, end: f32| -> Result<IDCompositionAnimation> {
            let segs = build_dcomp_spring_segments(start, end, spring, TOTAL_SECS, SEGMENTS);
            let anim = unsafe { dcomp_device.CreateAnimation()? };
            unsafe {
                for (begin_offset, c0, c1, c2, c3) in segs {
                    anim.AddCubic(begin_offset, c0, c1, c2, c3)?;
                }
                anim.End(TOTAL_SECS as f64, end)?;
            }
            Ok(anim)
        };

        let (oc0, oc1, oc2, oc3) = cubic_ease_out_coeffs(
            start_opacity.clamp(0.0, 1.0),
            end_opacity.clamp(0.0, 1.0),
            OPACITY_SECS,
        );
        let opacity_anim = unsafe { dcomp_device.CreateAnimation()? };
        unsafe {
            opacity_anim.AddCubic(0.0, oc0, oc1, oc2, oc3)?;
            opacity_anim.End(OPACITY_SECS as f64, end_opacity.clamp(0.0, 1.0))?;
        }

        let scale_anim =
            build_spring_anim(start_scale.clamp(0.5, 1.5), end_scale.clamp(0.5, 1.5))?;
        let dy_anim = build_spring_anim(start_dy_px, end_dy_px)?;

        let scale_tf: IDCompositionScaleTransform =
            unsafe { dcomp_device.CreateScaleTransform()? };
        let trans_tf: IDCompositionTranslateTransform =
            unsafe { dcomp_device.CreateTranslateTransform()? };
        let (Some(vis), Some(eg)) = (self.visual.as_ref(), self.effect_group.as_ref()) else {
            return Ok(());
        };
        unsafe {
            scale_tf.SetCenterX2(pivot_x_px)?;
            scale_tf.SetCenterY2(pivot_y_px)?;
            scale_tf.SetScaleX(&scale_anim)?;
            scale_tf.SetScaleY(&scale_anim)?;

            trans_tf.SetOffsetX2(0.0)?;
            trans_tf.SetOffsetY(&dy_anim)?;

            let group: IDCompositionTransform = dcomp_device
                .CreateTransformGroup(&[Some(scale_tf.cast()?), Some(trans_tf.cast()?)])?;
            vis.SetTransform(&group)?;
            eg.SetOpacity(&opacity_anim)?;
            if commit {
                dcomp_device.Commit()?;
            }
        }
        Ok(())
    }

    /// Schedules a hardware-accelerated Dynamic Island cross-morph animation directly inside
    /// `dwm.exe` with independent X/Y spring scale, horizontal/vertical slide, and opacity curve.
    #[allow(clippy::too_many_arguments, dead_code)]
    pub fn animate_compositor_morph(
        &self,
        dcomp_device: &IDCompositionDevice,
        start_opacity: f32,
        end_opacity: f32,
        start_sx: f32,
        end_sx: f32,
        start_sy: f32,
        end_sy: f32,
        pivot_x_px: f32,
        pivot_y_px: f32,
        start_dx_px: f32,
        end_dx_px: f32,
        start_dy_px: f32,
        end_dy_px: f32,
        spring: SpringConfig,
        opacity_secs: f32,
        total_secs: f32,
    ) -> Result<()> {
        self.animate_compositor_morph_opt(
            dcomp_device,
            start_opacity,
            end_opacity,
            start_sx,
            end_sx,
            start_sy,
            end_sy,
            pivot_x_px,
            pivot_y_px,
            start_dx_px,
            end_dx_px,
            start_dy_px,
            end_dy_px,
            spring,
            opacity_secs,
            total_secs,
            true,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn animate_compositor_morph_opt(
        &self,
        dcomp_device: &IDCompositionDevice,
        start_opacity: f32,
        end_opacity: f32,
        start_sx: f32,
        end_sx: f32,
        start_sy: f32,
        end_sy: f32,
        pivot_x_px: f32,
        pivot_y_px: f32,
        start_dx_px: f32,
        end_dx_px: f32,
        start_dy_px: f32,
        end_dy_px: f32,
        spring: SpringConfig,
        opacity_secs: f32,
        total_secs: f32,
        commit: bool,
    ) -> Result<()> {
        if let Some(fv) = self.frost_visuals.as_ref() {
            return fv.animate_morph(
                start_opacity,
                end_opacity,
                start_sx,
                end_sx,
                start_sy,
                end_sy,
                pivot_x_px,
                pivot_y_px,
                start_dx_px,
                end_dx_px,
                start_dy_px,
                end_dy_px,
                spring,
                opacity_secs,
                total_secs,
            );
        }
        const SEGMENTS: usize = 16;
        let total = total_secs.max(0.08);
        let op_dur = opacity_secs.max(0.04);

        let build_spring_anim = |start: f32, end: f32| -> Result<IDCompositionAnimation> {
            let segs = build_dcomp_spring_segments(start, end, spring, total, SEGMENTS);
            let anim = unsafe { dcomp_device.CreateAnimation()? };
            unsafe {
                for (begin_offset, c0, c1, c2, c3) in segs {
                    anim.AddCubic(begin_offset, c0, c1, c2, c3)?;
                }
                anim.End(total as f64, end)?;
            }
            Ok(anim)
        };

        let opacity_anim = unsafe { dcomp_device.CreateAnimation()? };
        let (oc0, oc1, oc2, oc3) = if end_opacity >= start_opacity {
            cubic_ease_out_coeffs(
                start_opacity.clamp(0.0, 1.0),
                end_opacity.clamp(0.0, 1.0),
                op_dur,
            )
        } else {
            cubic_ease_in_coeffs(
                start_opacity.clamp(0.0, 1.0),
                end_opacity.clamp(0.0, 1.0),
                op_dur,
            )
        };
        unsafe {
            opacity_anim.AddCubic(0.0, oc0, oc1, oc2, oc3)?;
            opacity_anim.End(op_dur as f64, end_opacity.clamp(0.0, 1.0))?;
        }

        let sx_anim = build_spring_anim(start_sx.clamp(0.5, 1.5), end_sx.clamp(0.5, 1.5))?;
        let sy_anim = build_spring_anim(start_sy.clamp(0.5, 1.5), end_sy.clamp(0.5, 1.5))?;
        let dx_anim = build_spring_anim(start_dx_px, end_dx_px)?;
        let dy_anim = build_spring_anim(start_dy_px, end_dy_px)?;

        let scale_tf: IDCompositionScaleTransform =
            unsafe { dcomp_device.CreateScaleTransform()? };
        let trans_tf: IDCompositionTranslateTransform =
            unsafe { dcomp_device.CreateTranslateTransform()? };
        let (Some(vis), Some(eg)) = (self.visual.as_ref(), self.effect_group.as_ref()) else {
            return Ok(());
        };
        unsafe {
            scale_tf.SetCenterX2(pivot_x_px)?;
            scale_tf.SetCenterY2(pivot_y_px)?;
            scale_tf.SetScaleX(&sx_anim)?;
            scale_tf.SetScaleY(&sy_anim)?;

            trans_tf.SetOffsetX(&dx_anim)?;
            trans_tf.SetOffsetY(&dy_anim)?;

            let group: IDCompositionTransform = dcomp_device
                .CreateTransformGroup(&[Some(scale_tf.cast()?), Some(trans_tf.cast()?)])?;
            vis.SetTransform(&group)?;
            eg.SetOpacity(&opacity_anim)?;
            if commit {
                dcomp_device.Commit()?;
            }
        }
        Ok(())
    }

    pub fn present_without_commit(&self) -> Result<()> {
        unsafe {
            self.swap_chain.Present(0, DXGI_PRESENT(0)).ok()?;
        }
        Ok(())
    }

    pub fn present(&self, dcomp_device: &IDCompositionDevice) -> Result<()> {
        // SyncInterval=0 avoids blocking the UI thread waiting for VSync;
        // WinRT Compositor auto-commits frosted surfaces, DComp commits standard widgets.
        unsafe {
            self.swap_chain.Present(0, DXGI_PRESENT(0)).ok()?;
            if self.frost_visuals.is_none() {
                dcomp_device.Commit()?;
            }
        }
        Ok(())
    }

    fn bind_backbuffer(&mut self) -> Result<()> {
        let surface: IDXGISurface = unsafe { self.swap_chain.GetBuffer(0)? };
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: self.dpi as f32,
            dpiY: self.dpi as f32,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };
        let bitmap = unsafe {
            self.d2d_context
                .CreateBitmapFromDxgiSurface(&surface, Some(&props))
                .context("CreateBitmapFromDxgiSurface failed")?
        };
        unsafe {
            self.d2d_context.SetTarget(&bitmap);
            self.d2d_context.SetDpi(self.dpi as f32, self.dpi as f32);
        }
        self.target_bitmap = Some(bitmap);
        Ok(())
    }
}

#[allow(dead_code)]
pub fn wide_str(s: &str) -> PCWSTR {
    let _ = s;
    PCWSTR::null()
}
