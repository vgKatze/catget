use crate::media::artwork::decode_image_to_pbgra;
use crate::ui::ios_glass::inset_rect;
use crate::ui::renderer::{D2DCache, GraphicsContext};
use crate::weather::types::WeatherCondition;
use anyhow::Result;
use std::cell::RefCell;
use std::collections::VecDeque;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_COMPOSITE_MODE_SOURCE_OVER,
    D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    CLSID_D2D1GaussianBlur, ID2D1Bitmap1, ID2D1BitmapBrush1, ID2D1DeviceContext, ID2D1Effect,
    D2D1_BITMAP_BRUSH_PROPERTIES1, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_BRUSH_PROPERTIES, D2D1_EXTEND_MODE_CLAMP, D2D1_GAUSSIANBLUR_OPTIMIZATION_SPEED,
    D2D1_GAUSSIANBLUR_PROP_BORDER_MODE, D2D1_GAUSSIANBLUR_PROP_OPTIMIZATION,
    D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
    D2D1_INTERPOLATION_MODE_LINEAR, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

#[allow(dead_code)]
const SHARP_MAX_DIM: u32 = 1120;
#[allow(dead_code)]
const BLUR_MAX_DIM: u32 = 310;
#[allow(dead_code)]
const BLUR_RADIUS: usize = 9;
#[allow(dead_code)]
const CROSSFADE_SECS: f32 = 0.55;

/// Returns the embedded compressed JPEG bytes for a given weather condition.
#[allow(dead_code)]
pub fn embedded_scene_bytes(condition: WeatherCondition) -> &'static [u8] {
    match condition {
        WeatherCondition::ClearDay => include_bytes!("../../assets/weather/clear_day.jpg"),
        WeatherCondition::ClearNight => include_bytes!("../../assets/weather/clear_night.jpg"),
        WeatherCondition::PartlyCloudyDay => {
            include_bytes!("../../assets/weather/partly_cloudy_day.jpg")
        }
        WeatherCondition::PartlyCloudyNight => {
            include_bytes!("../../assets/weather/partly_cloudy_night.jpg")
        }
        WeatherCondition::Cloudy => include_bytes!("../../assets/weather/cloudy.jpg"),
        WeatherCondition::Fog => include_bytes!("../../assets/weather/fog.jpg"),
        WeatherCondition::Drizzle => include_bytes!("../../assets/weather/drizzle.jpg"),
        WeatherCondition::Rain => include_bytes!("../../assets/weather/rain.jpg"),
        WeatherCondition::Snow => include_bytes!("../../assets/weather/snow.jpg"),
        WeatherCondition::Thunderstorm => include_bytes!("../../assets/weather/thunderstorm.jpg"),
    }
}

/// Fast 3-pass separable sliding-window box blur on premultiplied BGRA32 bytes.
/// Runs once per condition load on a downscaled copy (~220x310) to produce smooth frosted glass.
#[allow(dead_code)]
pub fn box_blur_pbgra(src: &[u8], w: u32, h: u32, radius: usize) -> Vec<u8> {
    let width = w as usize;
    let height = h as usize;
    let expected = width.saturating_mul(height).saturating_mul(4);
    if width == 0 || height == 0 || radius == 0 || src.len() < expected {
        return src.to_vec();
    }

    let mut cur = src[..expected].to_vec();
    let mut tmp = vec![0u8; expected];

    for _ in 0..3 {
        box_blur_horizontal(&cur, &mut tmp, width, height, radius);
        box_blur_vertical(&tmp, &mut cur, width, height, radius);
    }
    cur
}

#[allow(dead_code)]
fn box_blur_horizontal(src: &[u8], dst: &mut [u8], w: usize, h: usize, radius: usize) {
    let r = radius.min(w.saturating_sub(1));
    let win = (r * 2 + 1) as u32;
    for y in 0..h {
        let row = y * w;
        let mut sum_b = 0u32;
        let mut sum_g = 0u32;
        let mut sum_r = 0u32;
        let mut sum_a = 0u32;

        // Prime sliding window with clamped left edge.
        for dx in 0..=r {
            let x_l = 0;
            let x_r = dx.min(w - 1);
            let idx_l = (row + x_l) * 4;
            if dx == 0 {
                sum_b += src[idx_l] as u32 * (r as u32 + 1);
                sum_g += src[idx_l + 1] as u32 * (r as u32 + 1);
                sum_r += src[idx_l + 2] as u32 * (r as u32 + 1);
                sum_a += src[idx_l + 3] as u32 * (r as u32 + 1);
            } else {
                let idx_r = (row + x_r) * 4;
                sum_b += src[idx_r] as u32;
                sum_g += src[idx_r + 1] as u32;
                sum_r += src[idx_r + 2] as u32;
                sum_a += src[idx_r + 3] as u32;
            }
        }

        for x in 0..w {
            let out_idx = (row + x) * 4;
            dst[out_idx] = (sum_b / win) as u8;
            dst[out_idx + 1] = (sum_g / win) as u8;
            dst[out_idx + 2] = (sum_r / win) as u8;
            dst[out_idx + 3] = (sum_a / win) as u8;

            let sub_x = x.saturating_sub(r);
            let add_x = (x + r + 1).min(w - 1);
            let sub_idx = (row + sub_x) * 4;
            let add_idx = (row + add_x) * 4;

            sum_b = sum_b + src[add_idx] as u32 - src[sub_idx] as u32;
            sum_g = sum_g + src[add_idx + 1] as u32 - src[sub_idx + 1] as u32;
            sum_r = sum_r + src[add_idx + 2] as u32 - src[sub_idx + 2] as u32;
            sum_a = sum_a + src[add_idx + 3] as u32 - src[sub_idx + 3] as u32;
        }
    }
}

#[allow(dead_code)]
fn box_blur_vertical(src: &[u8], dst: &mut [u8], w: usize, h: usize, radius: usize) {
    let r = radius.min(h.saturating_sub(1));
    let win = (r * 2 + 1) as u32;
    for x in 0..w {
        let mut sum_b = 0u32;
        let mut sum_g = 0u32;
        let mut sum_r = 0u32;
        let mut sum_a = 0u32;

        for dy in 0..=r {
            let idx_t = x * 4;
            if dy == 0 {
                sum_b += src[idx_t] as u32 * (r as u32 + 1);
                sum_g += src[idx_t + 1] as u32 * (r as u32 + 1);
                sum_r += src[idx_t + 2] as u32 * (r as u32 + 1);
                sum_a += src[idx_t + 3] as u32 * (r as u32 + 1);
            } else {
                let y_b = dy.min(h - 1);
                let idx_b = (y_b * w + x) * 4;
                sum_b += src[idx_b] as u32;
                sum_g += src[idx_b + 1] as u32;
                sum_r += src[idx_b + 2] as u32;
                sum_a += src[idx_b + 3] as u32;
            }
        }

        for y in 0..h {
            let out_idx = (y * w + x) * 4;
            dst[out_idx] = (sum_b / win) as u8;
            dst[out_idx + 1] = (sum_g / win) as u8;
            dst[out_idx + 2] = (sum_r / win) as u8;
            dst[out_idx + 3] = (sum_a / win) as u8;

            let sub_y = y.saturating_sub(r);
            let add_y = (y + r + 1).min(h - 1);
            let sub_idx = (sub_y * w + x) * 4;
            let add_idx = (add_y * w + x) * 4;

            sum_b = sum_b + src[add_idx] as u32 - src[sub_idx] as u32;
            sum_g = sum_g + src[add_idx + 1] as u32 - src[sub_idx + 1] as u32;
            sum_r = sum_r + src[add_idx + 2] as u32 - src[sub_idx + 2] as u32;
            sum_a = sum_a + src[add_idx + 3] as u32 - src[sub_idx + 3] as u32;
        }
    }
}

/// Computes an overscanned cover transform combining gentle Ken Burns breathing,
/// atmospheric horizontal/vertical drift, and vertical scroll parallax — strictly
/// clamped so empty edges are never exposed inside `[0..view_w, 0..view_h]`.
#[allow(dead_code)]
pub fn compute_cover_transform(
    bmp_w: f32,
    bmp_h: f32,
    view_w: f32,
    view_h: f32,
    anim_time_secs: f32,
    scroll_y: f32,
    max_scroll: f32,
) -> Matrix3x2 {
    let bw = bmp_w.max(1.0);
    let bh = bmp_h.max(1.0);
    let vw = view_w.max(1.0);
    let vh = view_h.max(1.0);

    let base_scale = (vw / bw).max(vh / bh);
    let breath = 1.0 + 0.02 * (anim_time_secs * 0.19).sin();
    let overscan = 1.12 * breath;
    let scale = base_scale * overscan;

    let scaled_w = bw * scale;
    let scaled_h = bh * scale;
    let slack_x = (scaled_w - vw).max(0.0);
    let slack_y = (scaled_h - vh).max(0.0);

    // Subtle atmospheric drift well inside the overscan budget.
    let drift_x = (anim_time_secs * 0.14).sin() * (9.0f32).min(slack_x * 0.45);
    let drift_y = (anim_time_secs * 0.11 + 0.8).cos() * (5.0f32).min(slack_y * 0.25);

    // Subtle vertical scroll parallax shifting the horizon upward as cards scroll in.
    let parallax_budget = (slack_y * 0.6).min(38.0);
    let scroll_bias = if max_scroll > 1.0 {
        (scroll_y * 0.14).clamp(0.0, parallax_budget)
    } else {
        0.0
    };

    let tx = (vw - scaled_w) * 0.5 + drift_x;
    let ty = (vh - scaled_h) * 0.5 + drift_y - scroll_bias;

    let min_tx = vw - scaled_w;
    let min_ty = vh - scaled_h;
    let clamped_tx = tx.clamp(min_tx, 0.0);
    let clamped_ty = ty.clamp(min_ty, 0.0);

    Matrix3x2 {
        M11: scale,
        M12: 0.0,
        M21: 0.0,
        M22: scale,
        M31: clamped_tx,
        M32: clamped_ty,
    }
}

#[allow(dead_code)]
#[derive(Clone)]
pub struct GlassBackdrop<'a> {
    pub blurred_brush: &'a ID2D1BitmapBrush1,
    pub blurred_scale_x: f32,
    pub blurred_scale_y: f32,
    pub bg_transform: Matrix3x2,
    pub cursor_window_dip: Option<(f32, f32)>,
    pub cache: &'a RefCell<D2DCache>,
}

#[allow(dead_code)]
const MAX_CACHED_SCENES: usize = 3;

/// CPU-decoded scenic backdrop pair ready for instant GPU upload on the UI thread.
pub struct DecodedWeatherScene {
    pub condition: WeatherCondition,
    pub sharp_w: u32,
    pub sharp_h: u32,
    pub sharp_pbgra: Vec<u8>,
    pub blurred_w: u32,
    pub blurred_h: u32,
    pub blurred_pbgra: Vec<u8>,
}

/// Pure CPU WIC decode + 3-pass box blur for a weather backdrop JPEG.
/// Always call this off the UI thread (e.g. via `tokio::task::spawn_blocking`).
pub fn decode_weather_scene_cpu(condition: WeatherCondition) -> Result<DecodedWeatherScene> {
    let bytes = embedded_scene_bytes(condition);
    let (sw, sh, sharp_pbgra) = decode_image_to_pbgra(bytes, SHARP_MAX_DIM)?;
    let (bw, bh, small_pbgra) = decode_image_to_pbgra(bytes, BLUR_MAX_DIM)?;
    let blurred_pbgra = box_blur_pbgra(&small_pbgra, bw, bh, BLUR_RADIUS);
    Ok(DecodedWeatherScene {
        condition,
        sharp_w: sw,
        sharp_h: sh,
        sharp_pbgra,
        blurred_w: bw,
        blurred_h: bh,
        blurred_pbgra,
    })
}

struct LoadedWeatherScene {
    condition: WeatherCondition,
    sharp_brush: ID2D1BitmapBrush1,
    blurred_brush: ID2D1BitmapBrush1,
    sharp_w: f32,
    sharp_h: f32,
    blurred_w: f32,
    blurred_h: f32,
}

struct LiveBackdropCache {
    phys_w: u32,
    phys_h: u32,
    dpi_bits: u32,
    sharp_bmp: ID2D1Bitmap1,
    blur_bmp: ID2D1Bitmap1,
    sharp_brush: ID2D1BitmapBrush1,
    blur_brush: ID2D1BitmapBrush1,
    blur_effect: ID2D1Effect,
}

#[derive(Default)]
pub struct WeatherSceneCache {
    current: Option<LoadedWeatherScene>,
    previous: Option<(LoadedWeatherScene, f32)>,
    /// Bounded 3-slot LRU of previously uploaded GPU scenes so reverting conditions never re-decodes.
    lru: VecDeque<LoadedWeatherScene>,
    /// GPU-resident live back-layer render target + half-res Gaussian-blurred frosted copy.
    live_backdrop: Option<LiveBackdropCache>,
}

impl WeatherSceneCache {
    /// Renders the live weather back-layer (sky gradient + volumetric orbs + rain/snow particles)
    /// into a full-res GPU bitmap, generates a half-res Gaussian-blurred frosted copy, and returns
    /// `(sharp_brush, blur_brush, blur_scale_x, blur_scale_y)`.
    /// MUST be called BEFORE the swapchain's `ctx.BeginDraw()`.
    pub fn render_live_backdrop<F>(
        &mut self,
        ctx: &ID2D1DeviceContext,
        w_dip: f32,
        h_dip: f32,
        dpi: f32,
        draw_back_layer: F,
    ) -> Result<Option<(ID2D1BitmapBrush1, ID2D1BitmapBrush1, f32, f32)>>
    where
        F: FnOnce(&ID2D1DeviceContext),
    {
        let dpi_clamped = dpi.max(72.0);
        let scale = dpi_clamped / 96.0;
        let phys_w = (w_dip * scale).round().max(1.0) as u32;
        let phys_h = (h_dip * scale).round().max(1.0) as u32;
        let dpi_bits = dpi_clamped.to_bits();

        let needs_rebuild = match self.live_backdrop.as_ref() {
            Some(lb) => lb.phys_w != phys_w || lb.phys_h != phys_h || lb.dpi_bits != dpi_bits,
            None => true,
        };
        if needs_rebuild {
            let blur_w = (phys_w / 2).max(1);
            let blur_h = (phys_h / 2).max(1);
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi_clamped,
                dpiY: dpi_clamped,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                ..Default::default()
            };
            let brush_props = D2D1_BITMAP_BRUSH_PROPERTIES1 {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR,
            };
            let sharp_bmp = unsafe {
                ctx.CreateBitmap(D2D_SIZE_U { width: phys_w, height: phys_h }, None, 0, &props)?
            };
            let blur_bmp = unsafe {
                ctx.CreateBitmap(D2D_SIZE_U { width: blur_w, height: blur_h }, None, 0, &props)?
            };
            let sharp_brush = unsafe {
                ctx.CreateBitmapBrush(&sharp_bmp, Some(&brush_props), None)?
            };
            let blur_brush = unsafe {
                ctx.CreateBitmapBrush(&blur_bmp, Some(&brush_props), None)?
            };
            let blur_effect = unsafe { ctx.CreateEffect(&CLSID_D2D1GaussianBlur)? };
            unsafe {
                let _ = blur_effect.SetValue(
                    D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32,
                    windows::Win32::Graphics::Direct2D::D2D1_PROPERTY_TYPE_FLOAT,
                    &7.5f32.to_le_bytes(),
                );
                let _ = blur_effect.SetValue(
                    D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0 as u32,
                    windows::Win32::Graphics::Direct2D::D2D1_PROPERTY_TYPE_ENUM,
                    &1u32.to_le_bytes(), // D2D1_BORDER_MODE_HARD = 1
                );
                let _ = blur_effect.SetValue(
                    D2D1_GAUSSIANBLUR_PROP_OPTIMIZATION.0 as u32,
                    windows::Win32::Graphics::Direct2D::D2D1_PROPERTY_TYPE_ENUM,
                    &(D2D1_GAUSSIANBLUR_OPTIMIZATION_SPEED.0 as u32).to_le_bytes(),
                );
            }
            self.live_backdrop = Some(LiveBackdropCache {
                phys_w,
                phys_h,
                dpi_bits,
                sharp_bmp,
                blur_bmp,
                sharp_brush,
                blur_brush,
                blur_effect,
            });
        }

        let Some(lb) = self.live_backdrop.as_ref() else {
            return Ok(None);
        };
        let prev_target = unsafe { ctx.GetTarget().ok() };

        // 1. Render sharp animated back-layer (sky + orbs + raindrops/snow)
        unsafe {
            ctx.SetTarget(&lb.sharp_bmp);
            ctx.BeginDraw();
            ctx.SetTransform(&Matrix3x2::identity());
            ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
        }
        draw_back_layer(ctx);
        let end1 = unsafe { ctx.EndDraw(None, None) };

        // 2. Half-res GPU Gaussian blur pass for authentic frosted glass behind cards
        let blur_w = (lb.phys_w / 2).max(1) as f32;
        let blur_h = (lb.phys_h / 2).max(1) as f32;
        let inv_sx = blur_w / lb.phys_w as f32;
        let inv_sy = blur_h / lb.phys_h as f32;
        let end2 = if end1.is_ok() {
            unsafe {
                lb.blur_effect.SetInput(0, &lb.sharp_bmp, false);
                ctx.SetTarget(&lb.blur_bmp);
                ctx.BeginDraw();
                ctx.SetTransform(&Matrix3x2 {
                    M11: inv_sx,
                    M12: 0.0,
                    M21: 0.0,
                    M22: inv_sy,
                    M31: 0.0,
                    M32: 0.0,
                });
                ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
                if let Ok(blur_out) = lb.blur_effect.GetOutput() {
                    ctx.DrawImage(
                        &blur_out,
                        None,
                        None,
                        D2D1_INTERPOLATION_MODE_LINEAR,
                        D2D1_COMPOSITE_MODE_SOURCE_OVER,
                    );
                }
                let r = ctx.EndDraw(None, None);
                lb.blur_effect.SetInput(0, None, false);
                r
            }
        } else {
            end1
        };

        // Always restore original swapchain target
        unsafe {
            ctx.SetTarget(prev_target.as_ref());
            ctx.SetTransform(&Matrix3x2::identity());
        }

        if end2.is_err() {
            return Ok(None);
        }
        let scale_x = lb.phys_w as f32 / blur_w;
        let scale_y = lb.phys_h as f32 / blur_h;
        Ok(Some((
            lb.sharp_brush.clone(),
            lb.blur_brush.clone(),
            scale_x,
            scale_y,
        )))
    }
}

#[allow(dead_code)]
impl WeatherSceneCache {
    /// Returns `true` if `condition` is already uploaded on the GPU.
    pub fn has_scene(&self, condition: WeatherCondition) -> bool {
        self.current
            .as_ref()
            .map(|s| s.condition == condition)
            .unwrap_or(false)
            || self.lru.iter().any(|s| s.condition == condition)
    }

    /// Switches immediately to `condition` if it is already in the GPU LRU.
    /// Returns `true` if the scene is active, `false` if an async decode is still needed.
    /// Never blocks the UI thread with JPEG decoding or box blur.
    pub fn activate_if_cached(&mut self, condition: WeatherCondition) -> bool {
        if self
            .current
            .as_ref()
            .map(|s| s.condition == condition)
            .unwrap_or(false)
        {
            return true;
        }
        if let Some(pos) = self.lru.iter().position(|s| s.condition == condition) {
            if let Some(scene) = self.lru.remove(pos) {
                if let Some(old) = self.current.replace(scene) {
                    self.previous = Some((old, 1.0));
                }
                return true;
            }
        }
        false
    }

    /// Uploads a CPU-decoded scene pair onto the GPU and crossfades smoothly from any prior scene.
    pub fn install_decoded(
        &mut self,
        gfx: &GraphicsContext,
        ctx: &ID2D1DeviceContext,
        decoded: DecodedWeatherScene,
    ) -> Result<()> {
        let loaded = upload_scene_bitmaps(gfx, ctx, decoded)?;
        if self
            .current
            .as_ref()
            .map(|s| s.condition == loaded.condition)
            .unwrap_or(false)
        {
            return Ok(());
        }
        if let Some(pos) = self.lru.iter().position(|s| s.condition == loaded.condition) {
            self.lru.remove(pos);
        }
        if let Some(old) = self.current.replace(loaded) {
            self.previous = Some((old, 1.0));
        }
        Ok(())
    }

    /// Synchronous decode+upload strictly for headless `--smoke-test` verification.
    pub fn ensure_scene_sync(
        &mut self,
        gfx: &GraphicsContext,
        ctx: &ID2D1DeviceContext,
        condition: WeatherCondition,
    ) -> Result<()> {
        if self.activate_if_cached(condition) {
            return Ok(());
        }
        let decoded = decode_weather_scene_cpu(condition)?;
        self.install_decoded(gfx, ctx, decoded)
    }

    /// Non-blocking scene check & cross-fade stepper.
    /// Returns `(still_fading, needs_async_decode)`.
    pub fn step_scene(&mut self, condition: WeatherCondition, dt_secs: f32) -> (bool, bool) {
        let ready = self.activate_if_cached(condition);
        let fading = self.advance_crossfade(dt_secs);
        (fading, !ready)
    }

    pub fn advance_crossfade(&mut self, dt_secs: f32) -> bool {
        if let Some((_, alpha)) = self.previous.as_mut() {
            *alpha -= dt_secs.clamp(0.001, 0.05) / CROSSFADE_SECS;
            if *alpha <= 0.001 {
                if let Some((done, _)) = self.previous.take() {
                    self.lru.retain(|s| s.condition != done.condition);
                    self.lru.push_back(done);
                    while self.lru.len() > MAX_CACHED_SCENES {
                        self.lru.pop_front();
                    }
                }
                return false;
            }
            return true;
        }
        false
    }

    /// Draws the animated scenic landscape background (with optional cross-fade, subtle Mica
    /// integration when supported, and protective atmospheric scrim) and returns the matching
    /// `GlassBackdrop` for borderless Fluent Reveal frosted-glass cards drawn above it.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_background<'a>(
        &'a self,
        ctx: &ID2D1DeviceContext,
        cache: &'a RefCell<D2DCache>,
        w: f32,
        h: f32,
        anim_time_secs: f32,
        scroll_y: f32,
        max_scroll: f32,
        backdrop_supported: bool,
        cursor_window_dip: Option<(f32, f32)>,
    ) -> Result<Option<GlassBackdrop<'a>>> {
        let Some(cur) = self.current.as_ref() else {
            return Ok(None);
        };

        let frame_rect = D2D_RECT_F {
            left: 0.0,
            top: 0.0,
            right: w,
            bottom: h,
        };

        let bg_tx = compute_cover_transform(
            cur.sharp_w,
            cur.sharp_h,
            w,
            h,
            anim_time_secs,
            scroll_y,
            max_scroll,
        );

        // Allow subtle Windows 11 Mica tint beneath the vivid scenic photography.
        let scene_opacity = if backdrop_supported { 0.87 } else { 1.0 };

        // Active sharp scene layer (cached brush, updated transform & opacity in-place).
        unsafe {
            cur.sharp_brush.SetTransform(&bg_tx);
            cur.sharp_brush.SetOpacity(scene_opacity);
            ctx.FillRectangle(&frame_rect, &cur.sharp_brush);
        }

        // Cross-fading previous scene layer (if transitioning conditions).
        if let Some((prev, prev_alpha)) = self.previous.as_ref() {
            let prev_tx = compute_cover_transform(
                prev.sharp_w,
                prev.sharp_h,
                w,
                h,
                anim_time_secs,
                scroll_y,
                max_scroll,
            );
            unsafe {
                prev.sharp_brush.SetTransform(&prev_tx);
                prev.sharp_brush
                    .SetOpacity(prev_alpha.clamp(0.0, 1.0) * scene_opacity);
                ctx.FillRectangle(&frame_rect, &prev.sharp_brush);
            }
        }

        // Protective vertical atmospheric scrim using cached linear gradient brush.
        let scrim_stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: D2D1_COLOR_F { r: 0.04, g: 0.09, b: 0.18, a: 0.28 },
            },
            D2D1_GRADIENT_STOP {
                position: 0.26,
                color: D2D1_COLOR_F { r: 0.04, g: 0.09, b: 0.18, a: 0.08 },
            },
            D2D1_GRADIENT_STOP {
                position: 0.48,
                color: D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 },
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: D2D1_COLOR_F { r: 0.02, g: 0.06, b: 0.12, a: 0.30 },
            },
        ];
        if let Ok(sbrush) = cache.borrow_mut().linear_gradient(
            ctx,
            &scrim_stops,
            D2D_POINT_2F { x: 0.0, y: 0.0 },
            D2D_POINT_2F { x: 0.0, y: h },
            1.0,
        ) {
            unsafe { ctx.FillRectangle(&frame_rect, &sbrush) };
        }

        // Gentle progressive depth darkening as the user scrolls deeper into the cards.
        let scroll_dim = ((scroll_y / 220.0).clamp(0.0, 1.0)) * 0.20;
        if scroll_dim > 0.005 {
            if let Ok(db) = cache
                .borrow_mut()
                .dynamic_solid(ctx, D2D1_COLOR_F { r: 0.03, g: 0.06, b: 0.12, a: scroll_dim })
            {
                unsafe { ctx.FillRectangle(&frame_rect, &db) };
            }
        }

        Ok(Some(GlassBackdrop {
            blurred_brush: &cur.blurred_brush,
            blurred_scale_x: cur.sharp_w / cur.blurred_w.max(1.0),
            blurred_scale_y: cur.sharp_h / cur.blurred_h.max(1.0),
            bg_transform: bg_tx,
            cursor_window_dip,
            cache,
        }))
    }
}

fn upload_scene_bitmaps(
    gfx: &GraphicsContext,
    ctx: &ID2D1DeviceContext,
    decoded: DecodedWeatherScene,
) -> Result<LoadedWeatherScene> {
    let sharp = gfx.create_bitmap_from_pbgra(
        ctx,
        decoded.sharp_w,
        decoded.sharp_h,
        &decoded.sharp_pbgra,
    )?;
    let blurred = gfx.create_bitmap_from_pbgra(
        ctx,
        decoded.blurred_w,
        decoded.blurred_h,
        &decoded.blurred_pbgra,
    )?;

    let sharp_props = D2D1_BITMAP_BRUSH_PROPERTIES1 {
        extendModeX: D2D1_EXTEND_MODE_CLAMP,
        extendModeY: D2D1_EXTEND_MODE_CLAMP,
        interpolationMode: D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
    };
    let blur_props = D2D1_BITMAP_BRUSH_PROPERTIES1 {
        extendModeX: D2D1_EXTEND_MODE_CLAMP,
        extendModeY: D2D1_EXTEND_MODE_CLAMP,
        // Already 3-pass box-blurred: linear interpolation is visually identical and ~5x faster!
        interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR,
    };
    let default_bp = D2D1_BRUSH_PROPERTIES {
        opacity: 1.0,
        transform: Matrix3x2::identity(),
    };
    let sharp_brush =
        unsafe { ctx.CreateBitmapBrush(&sharp, Some(&sharp_props), Some(&default_bp))? };
    let blurred_brush =
        unsafe { ctx.CreateBitmapBrush(&blurred, Some(&blur_props), Some(&default_bp))? };

    Ok(LoadedWeatherScene {
        condition: decoded.condition,
        sharp_brush,
        blurred_brush,
        sharp_w: decoded.sharp_w as f32,
        sharp_h: decoded.sharp_h as f32,
        blurred_w: decoded.blurred_w as f32,
        blurred_h: decoded.blurred_h as f32,
    })
}

#[allow(dead_code)]
fn point_to_rect_distance(px: f32, py: f32, r: D2D_RECT_F) -> f32 {
    let dx = if px < r.left {
        r.left - px
    } else if px > r.right {
        px - r.right
    } else {
        0.0
    };
    let dy = if py < r.top {
        r.top - py
    } else if py > r.bottom {
        py - r.bottom
    } else {
        0.0
    };
    dx.hypot(dy)
}

#[allow(dead_code)]
fn draw_reveal_radial(
    ctx: &ID2D1DeviceContext,
    cache: &RefCell<D2DCache>,
    cx: f32,
    cy: f32,
    radius: f32,
    inner_alpha: f32,
    _mid_alpha: f32,
    fill_rr: &D2D1_ROUNDED_RECT,
) {
    if inner_alpha <= 0.002 || radius <= 1.0 {
        return;
    }
    // Normalized fixed stop alphas -> 1 cached radial brush regardless of cursor distance!
    let stops = [
        D2D1_GRADIENT_STOP {
            position: 0.0,
            color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
        },
        D2D1_GRADIENT_STOP {
            position: 0.55,
            color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.30 },
        },
        D2D1_GRADIENT_STOP {
            position: 1.0,
            color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.0 },
        },
    ];
    if let Ok(rb) = cache.borrow_mut().radial_gradient(
        ctx,
        &stops,
        D2D_POINT_2F { x: cx, y: cy },
        radius,
        radius,
        inner_alpha.clamp(0.0, 1.0),
    ) {
        unsafe { ctx.FillRoundedRectangle(fill_rr, &rb) };
    }
}

#[allow(dead_code)]
fn draw_reveal_border(
    ctx: &ID2D1DeviceContext,
    cache: &RefCell<D2DCache>,
    cx: f32,
    cy: f32,
    radius: f32,
    inner_alpha: f32,
    _mid_alpha: f32,
    border_rr: &D2D1_ROUNDED_RECT,
) {
    if inner_alpha <= 0.004 || radius <= 1.0 {
        return;
    }
    // Normalized fixed stop alphas -> 1 cached radial brush regardless of cursor distance!
    let stops = [
        D2D1_GRADIENT_STOP {
            position: 0.0,
            color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
        },
        D2D1_GRADIENT_STOP {
            position: 0.50,
            color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.33 },
        },
        D2D1_GRADIENT_STOP {
            position: 1.0,
            color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.0 },
        },
    ];
    if let Ok(rb) = cache.borrow_mut().radial_gradient(
        ctx,
        &stops,
        D2D_POINT_2F { x: cx, y: cy },
        radius,
        radius,
        inner_alpha.clamp(0.0, 1.0),
    ) {
        unsafe { ctx.DrawRoundedRectangle(border_rr, &rb, 1.25, None) };
    }
}

/// Draws a **borderless** frosted-glass rounded card with subtle, strictly card-bounded
/// Fluent Reveal Highlight using cached per-context bitmap & gradient brushes.
#[allow(dead_code)]
pub fn draw_frosted_glass_card(
    ctx: &ID2D1DeviceContext,
    rect: D2D_RECT_F,
    hovered: bool,
    interactive: bool,
    radius: f32,
    backdrop: Option<&GlassBackdrop<'_>>,
) -> Result<()> {
    let rr = D2D1_ROUNDED_RECT {
        rect,
        radiusX: radius,
        radiusY: radius,
    };

    let mut cur_tx = Matrix3x2::identity();
    unsafe {
        ctx.GetTransform(&mut cur_tx);
    }
    let local_cursor = backdrop
        .and_then(|b| b.cursor_window_dip)
        .map(|(x, y)| (x - cur_tx.M31, y - cur_tx.M32));

    // 1. Cached blurred frosted glass backdrop fill (zero CreateBitmapBrush per frame!).
    if let Some(bd) = backdrop {
        let brush_tx = Matrix3x2 {
            M11: bd.bg_transform.M11 * bd.blurred_scale_x,
            M12: 0.0,
            M21: 0.0,
            M22: bd.bg_transform.M22 * bd.blurred_scale_y,
            M31: bd.bg_transform.M31 - cur_tx.M31,
            M32: bd.bg_transform.M32 - cur_tx.M32,
        };
        unsafe {
            bd.blurred_brush.SetTransform(&brush_tx);
            bd.blurred_brush.SetOpacity(1.0);
            ctx.FillRoundedRectangle(&rr, bd.blurred_brush);
        }
    }

    // 2. Calm iOS 26 Liquid Glass translucent tinted wash + subtle top-down sheen.
    let tint = if backdrop.is_some() {
        D2D1_COLOR_F { r: 0.05, g: 0.10, b: 0.18, a: 0.24 }
    } else {
        D2D1_COLOR_F { r: 0.04, g: 0.08, b: 0.16, a: 0.30 }
    };
    let tint_brush = if let Some(bd) = backdrop {
        bd.cache.borrow_mut().solid(ctx, tint)?
    } else {
        unsafe { ctx.CreateSolidColorBrush(&tint, None)? }
    };
    unsafe { ctx.FillRoundedRectangle(&rr, &tint_brush) };

    if let Some(bd) = backdrop {
        // Subtle top-down inner glass sheen (unit opacity stops -> 1 cached brush)
        let sheen_stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
            },
            D2D1_GRADIENT_STOP {
                position: 0.42,
                color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.16 },
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.24 },
            },
        ];
        if let Ok(gb) = bd.cache.borrow_mut().linear_gradient(
            ctx,
            &sheen_stops,
            D2D_POINT_2F { x: rect.left, y: rect.top },
            D2D_POINT_2F { x: rect.left, y: rect.bottom },
            if hovered { 0.16 } else { 0.10 },
        ) {
            unsafe { ctx.FillRoundedRectangle(&rr, &gb) };
        }

        // Crisp iOS 26 specular rim stroke (unit opacity stops -> 1 cached brush)
        let base_rim_rect = inset_rect(rect, 0.5);
        let base_rim_rr = D2D1_ROUNDED_RECT {
            rect: base_rim_rect,
            radiusX: (radius - 0.5).max(1.0),
            radiusY: (radius - 0.5).max(1.0),
        };
        let rim_stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
            },
            D2D1_GRADIENT_STOP {
                position: 0.45,
                color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.27 },
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.48 },
            },
        ];
        if let Ok(gb) = bd.cache.borrow_mut().linear_gradient(
            ctx,
            &rim_stops,
            D2D_POINT_2F { x: base_rim_rect.left, y: base_rim_rect.top },
            D2D_POINT_2F { x: base_rim_rect.left, y: base_rim_rect.bottom },
            if hovered { 0.36 } else { 0.26 },
        ) {
            unsafe { ctx.DrawRoundedRectangle(&base_rim_rr, &gb, 0.9, None) };
        }

        // 3. Strictly card-bounded interior spotlight + edge-spread boundary reveal.
        if interactive {
            if let Some((cx, cy)) = local_cursor {
                let dist = point_to_rect_distance(cx, cy, rect);
                if hovered {
                    if let Ok(lift_b) = bd.cache.borrow_mut().solid(
                        ctx,
                        D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.025 },
                    ) {
                        unsafe { ctx.FillRoundedRectangle(&rr, &lift_b) };
                    }
                    draw_reveal_radial(ctx, bd.cache, cx, cy, 56.0, 0.095, 0.028, &rr);
                }
                if hovered || dist < 36.0 {
                    let factor = if hovered {
                        1.0
                    } else {
                        let p = (1.0 - dist / 36.0).clamp(0.0, 1.0);
                        p * p
                    };
                    let inset = 0.6;
                    let border_rr = D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F {
                            left: rect.left + inset,
                            top: rect.top + inset,
                            right: (rect.right - inset).max(rect.left + inset + 1.0),
                            bottom: (rect.bottom - inset).max(rect.top + inset + 1.0),
                        },
                        radiusX: (radius - inset).max(1.0),
                        radiusY: (radius - inset).max(1.0),
                    };
                    draw_reveal_border(ctx, bd.cache, cx, cy, 60.0, 0.36 * factor, 0.12 * factor, &border_rr);
                }
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_scenes_are_non_empty_jpegs() {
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
        for cond in all {
            let bytes = embedded_scene_bytes(cond);
            assert!(bytes.len() > 4_000, "scene {cond:?} unexpectedly small");
            assert_eq!(&bytes[0..2], &[0xFF, 0xD8], "scene {cond:?} missing JPEG SOI");
        }
    }

    #[test]
    fn box_blur_preserves_size_and_smooths_impulse() {
        let w = 16u32;
        let h = 16u32;
        let mut src = vec![0u8; (w * h * 4) as usize];
        // Bright white pixel in the center.
        let center = ((8 * w + 8) * 4) as usize;
        src[center] = 255;
        src[center + 1] = 255;
        src[center + 2] = 255;
        src[center + 3] = 255;

        let out = box_blur_pbgra(&src, w, h, 3);
        assert_eq!(out.len(), src.len());
        assert!(out[center] < 255, "center peak must diffuse after blur");
        assert!(out[center] > 0, "center must retain energy");
        let neighbor = ((8 * w + 9) * 4) as usize;
        assert!(out[neighbor] > 0, "neighbor must receive blurred energy");
    }

    #[test]
    fn cover_transform_never_exposes_edges_across_time_and_scroll() {
        let bw = 792.0;
        let bh = 1120.0;
        let vw = 396.0;
        let vh = 560.0;
        for t in [0.0f32, 3.7, 11.2, 27.5, 61.8] {
            for scroll in [0.0f32, 80.0, 220.0, 500.0] {
                let m = compute_cover_transform(bw, bh, vw, vh, t, scroll, 420.0);
                let left = m.M31;
                let top = m.M32;
                let right = left + bw * m.M11;
                let bottom = top + bh * m.M22;
                assert!(left <= 0.001, "left gap {left} at t={t} scroll={scroll}");
                assert!(top <= 0.001, "top gap {top} at t={t} scroll={scroll}");
                assert!(right >= vw - 0.001, "right gap {right} at t={t} scroll={scroll}");
                assert!(bottom >= vh - 0.001, "bottom gap {bottom} at t={t} scroll={scroll}");
            }
        }
    }
}
