use crate::ui::renderer::D2DCache;
use crate::weather::types::WeatherCondition;
use anyhow::Result;
use std::cell::RefCell;
use std::mem::ManuallyDrop;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_BORDER_MODE_HARD, D2D1_COLOR_F,
    D2D1_COMPOSITE_MODE_SOURCE_OVER, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_POINT_2F,
    D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    CLSID_D2D1GaussianBlur, ID2D1Bitmap1, ID2D1BitmapBrush1, ID2D1DeviceContext, ID2D1Effect,
    ID2D1Image, ID2D1RenderTarget, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_BITMAP_BRUSH_PROPERTIES1, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_BRUSH_PROPERTIES, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_GAUSSIANBLUR_PROP_BORDER_MODE, D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION,
    D2D1_INTERPOLATION_MODE_LINEAR, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES1,
    D2D1_CAP_STYLE_ROUND, D2D1_LINE_JOIN_ROUND,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnLoad,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CLSCTX_INPROC_SERVER,
};

const BG_CLEAR_DAY: &[u8] = include_bytes!("../../assets/weather/clear_day.jpg");
const BG_CLEAR_NIGHT: &[u8] = include_bytes!("../../assets/weather/clear_night.jpg");
const BG_PARTLY_CLOUDY_DAY: &[u8] = include_bytes!("../../assets/weather/partly_cloudy_day.jpg");
const BG_PARTLY_CLOUDY_NIGHT: &[u8] =
    include_bytes!("../../assets/weather/partly_cloudy_night.jpg");
const BG_CLOUDY: &[u8] = include_bytes!("../../assets/weather/cloudy.jpg");
const BG_FOG: &[u8] = include_bytes!("../../assets/weather/fog.jpg");
const BG_RAIN: &[u8] = include_bytes!("../../assets/weather/rain.jpg");
const BG_SNOW: &[u8] = include_bytes!("../../assets/weather/snow.jpg");
const BG_THUNDERSTORM: &[u8] = include_bytes!("../../assets/weather/thunderstorm.jpg");

const CARD_BLUR_SIGMA: f32 = 18.0;

fn jpg_for_condition(condition: WeatherCondition) -> &'static [u8] {
    match condition {
        WeatherCondition::ClearDay => BG_CLEAR_DAY,
        WeatherCondition::ClearNight => BG_CLEAR_NIGHT,
        WeatherCondition::PartlyCloudyDay => BG_PARTLY_CLOUDY_DAY,
        WeatherCondition::PartlyCloudyNight => BG_PARTLY_CLOUDY_NIGHT,
        WeatherCondition::Cloudy => BG_CLOUDY,
        WeatherCondition::Fog => BG_FOG,
        WeatherCondition::Drizzle | WeatherCondition::Rain => BG_RAIN,
        WeatherCondition::Snow => BG_SNOW,
        WeatherCondition::Thunderstorm => BG_THUNDERSTORM,
    }
}

struct WeatherBackdropState {
    ctx_key: usize,
    cached_photo_condition: Option<WeatherCondition>,
    cached_photo_bmp: Option<ID2D1Bitmap1>,
    width_px: u32,
    height_px: u32,
    dpi: u32,
    scene_bmp: Option<ID2D1Bitmap1>,
    blur_bmp: Option<ID2D1Bitmap1>,
    scene_brush: Option<ID2D1BitmapBrush1>,
    blur_brush: Option<ID2D1BitmapBrush1>,
    blur_effect: Option<ID2D1Effect>,
}

impl WeatherBackdropState {
    fn new(ctx_key: usize) -> Self {
        Self {
            ctx_key,
            cached_photo_condition: None,
            cached_photo_bmp: None,
            width_px: 0,
            height_px: 0,
            dpi: 0,
            scene_bmp: None,
            blur_bmp: None,
            scene_brush: None,
            blur_brush: None,
            blur_effect: None,
        }
    }
}

struct ActiveWeatherGlass {
    blur_brush: ID2D1BitmapBrush1,
    condition: WeatherCondition,
    anim_secs: f32,
    bleed_dip: f32,
}

thread_local! {
    static ENGINE: RefCell<Option<WeatherBackdropState>> = const { RefCell::new(None) };
    static ACTIVE_GLASS: RefCell<Option<ActiveWeatherGlass>> = const { RefCell::new(None) };
}

pub struct PreparedWeatherBackdrop {
    pub scene_brush: ID2D1BitmapBrush1,
    blur_brush: ID2D1BitmapBrush1,
    condition: WeatherCondition,
    anim_secs: f32,
    bleed_dip: f32,
}

impl PreparedWeatherBackdrop {
    pub fn activate(&self) -> ActiveGlassGuard {
        ACTIVE_GLASS.with(|cell| {
            *cell.borrow_mut() = Some(ActiveWeatherGlass {
                blur_brush: self.blur_brush.clone(),
                condition: self.condition,
                anim_secs: self.anim_secs,
                bleed_dip: self.bleed_dip,
            });
        });
        ActiveGlassGuard
    }
}

pub struct ActiveGlassGuard;

impl Drop for ActiveGlassGuard {
    fn drop(&mut self) {
        ACTIVE_GLASS.with(|cell| {
            *cell.borrow_mut() = None;
        });
    }
}

#[inline]
fn ctx_identity(ctx: &ID2D1DeviceContext) -> usize {
    use windows::core::Interface;
    ctx.as_raw() as usize
}

fn decode_jpg_to_d2d_bitmap(ctx: &ID2D1DeviceContext, bytes: &[u8]) -> Result<ID2D1Bitmap1> {
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let decoder =
            factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)?;
        let frame = decoder.GetFrame(0)?;
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let bmp = ctx.CreateBitmapFromWicBitmap(&converter, None)?;
        Ok(bmp)
    }
}

fn create_target_bitmap(
    ctx: &ID2D1DeviceContext,
    w_px: u32,
    h_px: u32,
    dpi: u32,
) -> Result<ID2D1Bitmap1> {
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: dpi as f32,
        dpiY: dpi as f32,
        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
        colorContext: ManuallyDrop::new(None),
    };
    let size = windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
        width: w_px.max(1),
        height: h_px.max(1),
    };
    let bmp = unsafe { ctx.CreateBitmap(size, None, 0, &props)? };
    drop(ManuallyDrop::into_inner(props.colorContext));
    Ok(bmp)
}

fn create_clamped_bitmap_brush(
    ctx: &ID2D1DeviceContext,
    bmp: &ID2D1Bitmap1,
) -> Result<ID2D1BitmapBrush1> {
    let bprops = D2D1_BITMAP_BRUSH_PROPERTIES1 {
        extendModeX: D2D1_EXTEND_MODE_CLAMP,
        extendModeY: D2D1_EXTEND_MODE_CLAMP,
        interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR,
    };
    let brush_props = D2D1_BRUSH_PROPERTIES {
        opacity: 1.0,
        transform: Matrix3x2::identity(),
    };
    let brush = unsafe { ctx.CreateBitmapBrush(bmp, Some(&bprops), Some(&brush_props))? };
    Ok(brush)
}

/// Renders the live atmospheric sky photo + particles into an offscreen `scene_bmp`,
/// then runs a GPU `CLSID_D2D1GaussianBlur` pass into `blur_bmp` so foreground cards
/// can sample real-time frosted glass behind them with zero `PushLayer` overhead.
#[allow(clippy::too_many_arguments)]
pub fn prepare_frame(
    ctx: &ID2D1DeviceContext,
    cache: &RefCell<D2DCache>,
    width_px: u32,
    height_px: u32,
    dpi: u32,
    w_dip: f32,
    h_dip: f32,
    bleed_dip: f32,
    condition: WeatherCondition,
    anim_secs: f32,
    is_dark: bool,
    base_fill: D2D1_COLOR_F,
) -> Result<Option<PreparedWeatherBackdrop>> {
    let key = ctx_identity(ctx);

    let result = ENGINE.with(|cell| -> Result<Option<PreparedWeatherBackdrop>> {
        let mut opt = cell.borrow_mut();
        if opt.as_ref().map(|s| s.ctx_key) != Some(key) {
            *opt = Some(WeatherBackdropState::new(key));
        }
        let st = opt.as_mut().unwrap();

        if st.cached_photo_condition != Some(condition) || st.cached_photo_bmp.is_none() {
            match decode_jpg_to_d2d_bitmap(ctx, jpg_for_condition(condition)) {
                Ok(bmp) => {
                    st.cached_photo_condition = Some(condition);
                    st.cached_photo_bmp = Some(bmp);
                }
                Err(e) => {
                    tracing::warn!("Weather sky JPEG decode failed ({condition:?}): {e:#}");
                    st.cached_photo_condition = Some(condition);
                    st.cached_photo_bmp = None;
                }
            }
        }

        if st.width_px != width_px
            || st.height_px != height_px
            || st.dpi != dpi
            || st.scene_bmp.is_none()
            || st.blur_bmp.is_none()
            || st.scene_brush.is_none()
            || st.blur_brush.is_none()
        {
            let scene_bmp = create_target_bitmap(ctx, width_px, height_px, dpi)?;
            let blur_bmp = create_target_bitmap(ctx, width_px, height_px, dpi)?;
            let scene_brush = create_clamped_bitmap_brush(ctx, &scene_bmp)?;
            let blur_brush = create_clamped_bitmap_brush(ctx, &blur_bmp)?;
            st.width_px = width_px;
            st.height_px = height_px;
            st.dpi = dpi;
            st.scene_bmp = Some(scene_bmp);
            st.blur_bmp = Some(blur_bmp);
            st.scene_brush = Some(scene_brush);
            st.blur_brush = Some(blur_brush);
        }

        if st.blur_effect.is_none() {
            let eff = unsafe { ctx.CreateEffect(&CLSID_D2D1GaussianBlur)? };
            unsafe {
                eff.SetValue(
                    D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32,
                    windows::Win32::Graphics::Direct2D::D2D1_PROPERTY_TYPE_FLOAT,
                    &CARD_BLUR_SIGMA.to_ne_bytes(),
                )?;
                eff.SetValue(
                    D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0 as u32,
                    windows::Win32::Graphics::Direct2D::D2D1_PROPERTY_TYPE_ENUM,
                    &(D2D1_BORDER_MODE_HARD.0 as u32).to_ne_bytes(),
                )?;
            }
            st.blur_effect = Some(eff);
        }

        let scene_bmp = st.scene_bmp.as_ref().unwrap().clone();
        let blur_bmp = st.blur_bmp.as_ref().unwrap().clone();
        let scene_brush = st.scene_brush.as_ref().unwrap().clone();
        let blur_brush = st.blur_brush.as_ref().unwrap().clone();
        let blur_effect = st.blur_effect.as_ref().unwrap().clone();
        let photo_opt = st.cached_photo_bmp.clone();

        let orig_target: Option<ID2D1Image> = unsafe { ctx.GetTarget().ok() };
        let rect = D2D_RECT_F {
            left: 0.0,
            top: 0.0,
            right: w_dip,
            bottom: h_dip,
        };

        // Pass 1: Draw atmospheric sky photo + readability scrim + live weather particles into scene_bmp.
        unsafe {
            ctx.SetTarget(&scene_bmp);
            ctx.BeginDraw();
            ctx.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            ctx.SetTransform(&Matrix3x2::translation(bleed_dip, bleed_dip));
            ctx.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
        }

        // Base tint (keeps Mica harmony + solid fallback consistent)
        if base_fill.a > 0.002 {
            if let Ok(b) = cache.borrow_mut().dynamic_solid(ctx, base_fill) {
                unsafe { ctx.FillRectangle(&rect, &b) };
            }
        }

        // Cover-fit generated atmospheric sky photo with very subtle gentle horizontal drift
        if let Some(photo) = photo_opt.as_ref() {
            let psize = unsafe { photo.GetSize() };
            let pw = psize.width.max(1.0);
            let ph = psize.height.max(1.0);
            let scale = (w_dip / pw).max(h_dip / ph) * 1.06;
            let dw = pw * scale;
            let dh = ph * scale;
            let drift_x = (anim_secs * 0.14).sin() * ((dw - w_dip) * 0.35).min(10.0);
            let drift_y = (anim_secs * 0.09).cos() * ((dh - h_dip) * 0.25).min(6.0);
            let dest = D2D_RECT_F {
                left: (w_dip - dw) * 0.5 + drift_x,
                top: (h_dip - dh) * 0.5 + drift_y,
                right: (w_dip + dw) * 0.5 + drift_x,
                bottom: (h_dip + dh) * 0.5 + drift_y,
            };
            let photo_alpha = if is_dark { 0.88 } else { 0.82 };
            unsafe {
                ctx.DrawBitmap(
                    photo,
                    Some(&dest),
                    photo_alpha,
                    D2D1_INTERPOLATION_MODE_LINEAR,
                    None,
                    None,
                );
            }
        }

        // Subtle atmospheric readability scrim gradient (heavier top/bottom for crisp white text)
        draw_readability_scrim(ctx, rect, condition, is_dark);

        // Live GPU Direct2D weather particle physics
        draw_weather_particles(ctx, cache, rect, condition, anim_secs, is_dark);

        let end1 = unsafe { ctx.EndDraw(None, None) };
        if let Err(e) = end1 {
            if let Some(orig) = orig_target.as_ref() {
                unsafe { ctx.SetTarget(orig) };
            }
            return Err(e.into());
        }

        // Pass 2: Real GPU Gaussian Blur of the entire live sky + moving particles into blur_bmp.
        unsafe {
            blur_effect.SetInput(0, &scene_bmp, true);
            ctx.SetTarget(&blur_bmp);
            ctx.BeginDraw();
            ctx.SetTransform(&Matrix3x2::identity());
            ctx.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
            if let Ok(out_img) = blur_effect.GetOutput() {
                ctx.DrawImage(
                    &out_img,
                    None,
                    None,
                    D2D1_INTERPOLATION_MODE_LINEAR,
                    D2D1_COMPOSITE_MODE_SOURCE_OVER,
                );
            }
            let _ = ctx.EndDraw(None, None);
            if let Some(orig) = orig_target.as_ref() {
                ctx.SetTarget(orig);
            } else {
                ctx.SetTarget(None);
            }
        }

        Ok(Some(PreparedWeatherBackdrop {
            scene_brush,
            blur_brush,
            condition,
            anim_secs,
            bleed_dip,
        }))
    });

    result
}

fn draw_readability_scrim(
    ctx: &ID2D1DeviceContext,
    rect: D2D_RECT_F,
    condition: WeatherCondition,
    is_dark: bool,
) {
    let top_a = match condition {
        WeatherCondition::ClearDay => 0.16,
        WeatherCondition::PartlyCloudyDay | WeatherCondition::Snow => 0.20,
        WeatherCondition::Fog | WeatherCondition::Cloudy => 0.22,
        _ => if is_dark { 0.24 } else { 0.16 },
    };
    let bot_a = if is_dark { 0.34 } else { 0.22 };
    let stops = [
        D2D1_GRADIENT_STOP {
            position: 0.0,
            color: D2D1_COLOR_F { r: 0.02, g: 0.04, b: 0.08, a: top_a },
        },
        D2D1_GRADIENT_STOP {
            position: 0.36,
            color: D2D1_COLOR_F { r: 0.02, g: 0.04, b: 0.08, a: 0.06 },
        },
        D2D1_GRADIENT_STOP {
            position: 1.0,
            color: D2D1_COLOR_F { r: 0.02, g: 0.04, b: 0.08, a: bot_a },
        },
    ];
    let Ok(stop_coll) = (unsafe {
        ID2D1RenderTarget::CreateGradientStopCollection(
            ctx,
            &stops,
            windows::Win32::Graphics::Direct2D::D2D1_GAMMA_2_2,
            D2D1_EXTEND_MODE_CLAMP,
        )
    }) else {
        return;
    };
    let lprops = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
        startPoint: D2D_POINT_2F { x: 0.0, y: rect.top },
        endPoint: D2D_POINT_2F { x: 0.0, y: rect.bottom },
    };
    if let Ok(lg) = unsafe { ctx.CreateLinearGradientBrush(&lprops, None, &stop_coll) } {
        unsafe { ctx.FillRectangle(&rect, &lg) };
    }
}

fn fx_hash(i: u32, salt: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    (x & 0x00FF_FFFF) as f32 / 16_777_215.0
}

fn draw_radial_glow(
    ctx: &ID2D1DeviceContext,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    inner: D2D1_COLOR_F,
    outer: D2D1_COLOR_F,
) {
    let stops = [
        D2D1_GRADIENT_STOP { position: 0.0, color: inner },
        D2D1_GRADIENT_STOP { position: 1.0, color: outer },
    ];
    let Ok(sc) = (unsafe {
        ID2D1RenderTarget::CreateGradientStopCollection(
            ctx,
            &stops,
            windows::Win32::Graphics::Direct2D::D2D1_GAMMA_2_2,
            D2D1_EXTEND_MODE_CLAMP,
        )
    }) else {
        return;
    };
    let rprops = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
        center: D2D_POINT_2F { x: cx, y: cy },
        gradientOriginOffset: D2D_POINT_2F { x: 0.0, y: 0.0 },
        radiusX: rx,
        radiusY: ry,
    };
    if let Ok(rb) = unsafe { ctx.CreateRadialGradientBrush(&rprops, None, &sc) } {
        unsafe {
            ctx.FillEllipse(
                &D2D1_ELLIPSE {
                    point: D2D_POINT_2F { x: cx, y: cy },
                    radiusX: rx,
                    radiusY: ry,
                },
                &rb,
            );
        }
    }
}

fn draw_weather_particles(
    ctx: &ID2D1DeviceContext,
    cache: &RefCell<D2DCache>,
    rect: D2D_RECT_F,
    condition: WeatherCondition,
    t: f32,
    is_dark: bool,
) {
    let w = (rect.right - rect.left).max(1.0);
    let h = (rect.bottom - rect.top).max(1.0);
    let k = if is_dark { 1.0 } else { 0.85 };

    match condition {
        WeatherCondition::ClearDay => {
            let cx = w - 58.0;
            let cy = 54.0;
            let pulse = 0.94 + 0.06 * (t * 0.75).sin();
            draw_radial_glow(
                ctx,
                cx,
                cy,
                210.0 * pulse,
                210.0 * pulse,
                D2D1_COLOR_F { r: 1.0, g: 0.90, b: 0.56, a: 0.28 * k },
                D2D1_COLOR_F { r: 1.0, g: 0.78, b: 0.30, a: 0.0 },
            );
            // Soft warm volumetric drifting sunbeams
            let beam_col = D2D1_COLOR_F { r: 1.0, g: 0.92, b: 0.68, a: 0.08 * k };
            if let Ok(bb) = cache.borrow_mut().dynamic_solid(ctx, beam_col) {
                for i in 0..5 {
                    let ang = 2.0 + (i as f32) * 0.19 + (t * 0.22 + i as f32).sin() * 0.04;
                    let r0 = 36.0;
                    let r1 = 270.0 + (t * 0.5 + i as f32).cos() * 24.0;
                    unsafe {
                        ctx.DrawLine(
                            D2D_POINT_2F { x: cx + ang.cos() * r0, y: cy + ang.sin() * r0 },
                            D2D_POINT_2F { x: cx + ang.cos() * r1, y: cy + ang.sin() * r1 },
                            &bb,
                            18.0 + (i % 2) as f32 * 8.0,
                            None,
                        );
                    }
                }
            }
        }
        WeatherCondition::ClearNight | WeatherCondition::PartlyCloudyNight => {
            let count = if condition == WeatherCondition::ClearNight { 34 } else { 20 };
            for i in 0..count {
                let sx = fx_hash(i, 101) * w;
                let sy = fx_hash(i, 102) * (h * 0.68);
                let speed = 0.9 + fx_hash(i, 103) * 2.0;
                let phase = fx_hash(i, 104) * std::f32::consts::TAU;
                let tw = 0.22 + 0.78 * ((t * speed + phase).sin() * 0.5 + 0.5);
                let r = 0.7 + fx_hash(i, 105) * 1.1;
                if i % 5 == 0 {
                    draw_radial_glow(
                        ctx,
                        sx,
                        sy,
                        r * 4.2,
                        r * 4.2,
                        D2D1_COLOR_F { r: 0.85, g: 0.92, b: 1.0, a: 0.45 * tw * k },
                        D2D1_COLOR_F { r: 0.70, g: 0.82, b: 1.0, a: 0.0 },
                    );
                }
                if let Ok(sb) = cache.borrow_mut().dynamic_solid(
                    ctx,
                    D2D1_COLOR_F { r: 0.94, g: 0.97, b: 1.0, a: 0.72 * tw * k },
                ) {
                    unsafe {
                        ctx.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: D2D_POINT_2F { x: sx, y: sy },
                                radiusX: r,
                                radiusY: r,
                            },
                            &sb,
                        );
                    }
                }
            }
            // Subtle shooting star every ~9.5 seconds
            if condition == WeatherCondition::ClearNight {
                let cyc = t % 9.5;
                if (0.0..0.65).contains(&cyc) {
                    let p = cyc / 0.65;
                    let fade = (p * std::f32::consts::PI).sin();
                    let sx = w * 0.82 - p * 180.0;
                    let sy = 42.0 + p * 86.0;
                    if let Ok(b) = cache.borrow_mut().dynamic_solid(
                        ctx,
                        D2D1_COLOR_F { r: 0.95, g: 0.97, b: 1.0, a: 0.65 * fade * k },
                    ) {
                        unsafe {
                            ctx.DrawLine(
                                D2D_POINT_2F { x: sx, y: sy },
                                D2D_POINT_2F { x: sx + 42.0, y: sy - 20.0 },
                                &b,
                                1.4,
                                None,
                            );
                        }
                    }
                }
            }
        }
        WeatherCondition::PartlyCloudyDay | WeatherCondition::Cloudy => {
            let count = if condition == WeatherCondition::Cloudy { 5 } else { 3 };
            for i in 0..count {
                let speed = 5.0 + fx_hash(i, 201) * 6.0;
                let rx = 140.0 + fx_hash(i, 202) * 80.0;
                let ry = 46.0 + fx_hash(i, 203) * 26.0;
                let span = w + rx * 2.2;
                let cx = ((fx_hash(i, 204) * span + t * speed) % span) - rx * 1.1;
                let cy = 48.0 + fx_hash(i, 205) * (h * 0.36);
                let a = if condition == WeatherCondition::Cloudy { 0.14 } else { 0.16 };
                draw_radial_glow(
                    ctx,
                    cx,
                    cy,
                    rx,
                    ry,
                    D2D1_COLOR_F { r: 0.94, g: 0.97, b: 1.0, a: a * k },
                    D2D1_COLOR_F { r: 0.80, g: 0.87, b: 0.96, a: 0.0 },
                );
            }
        }
        WeatherCondition::Fog => {
            for i in 0..5 {
                let drift = (t * (0.24 + i as f32 * 0.06) + i as f32 * 1.5).sin() * 48.0;
                let cy = 80.0 + i as f32 * (h * 0.18) + (t * 0.3 + i as f32).cos() * 10.0;
                draw_radial_glow(
                    ctx,
                    w * 0.5 + drift,
                    cy,
                    w * 0.85,
                    58.0 + (i % 2) as f32 * 22.0,
                    D2D1_COLOR_F { r: 0.86, g: 0.90, b: 0.95, a: 0.15 * k },
                    D2D1_COLOR_F { r: 0.72, g: 0.78, b: 0.86, a: 0.0 },
                );
            }
        }
        WeatherCondition::Drizzle | WeatherCondition::Rain => {
            let heavy = condition == WeatherCondition::Rain;
            // 2 parallax layers of crisp slanted iOS-Weather raindrops
            for layer in 0..2 {
                let is_front = layer == 1;
                let count = match (heavy, is_front) {
                    (true, true) => 28,
                    (true, false) => 30,
                    (false, true) => 16,
                    (false, false) => 18,
                };
                let alpha = match (heavy, is_front) {
                    (true, true) => 0.42,
                    (true, false) => 0.22,
                    (false, true) => 0.30,
                    (false, false) => 0.16,
                };
                let stroke = if is_front { 1.35 } else { 0.9 };
                let col = D2D1_COLOR_F {
                    r: 0.78,
                    g: 0.89,
                    b: 1.0,
                    a: alpha * k,
                };
                if let Ok(b) = cache.borrow_mut().dynamic_solid(ctx, col) {
                    for i in 0..count {
                        let id = i + layer * 64;
                        let speed = (if is_front { 420.0 } else { 270.0 }) + fx_hash(id, 301) * 110.0;
                        let py = (fx_hash(id, 302) * (h + 90.0) + t * speed) % (h + 90.0) - 45.0;
                        let base_x = fx_hash(id, 303) * (w + 90.0) - 45.0;
                        let slope = if heavy { 0.18 } else { 0.12 };
                        let px = base_x - py * slope;
                        let len = (if is_front { 24.0 } else { 15.0 }) + fx_hash(id, 304) * 12.0;
                        unsafe {
                            ctx.DrawLine(
                                D2D_POINT_2F { x: px, y: py },
                                D2D_POINT_2F { x: px - len * slope, y: py + len },
                                &b,
                                stroke,
                                None,
                            );
                        }
                    }
                }
            }
        }
        WeatherCondition::Snow => {
            // Soft bokeh + crisp falling snowflakes with gentle sinusoidal drift
            for i in 0..44 {
                let is_bokeh = i % 4 == 0;
                let is_front = i % 2 == 0;
                let speed = (if is_front { 46.0 } else { 26.0 }) + fx_hash(i, 401) * 18.0;
                let py = (fx_hash(i, 402) * (h + 40.0) + t * speed) % (h + 40.0) - 20.0;
                let sway = (t * (0.8 + fx_hash(i, 403) * 1.1) + fx_hash(i, 404) * 6.28).sin() * 18.0;
                let px = fx_hash(i, 405) * w + sway;
                if is_bokeh {
                    let r = 6.5 + fx_hash(i, 406) * 5.0;
                    draw_radial_glow(
                        ctx,
                        px,
                        py,
                        r,
                        r,
                        D2D1_COLOR_F { r: 0.96, g: 0.98, b: 1.0, a: 0.24 * k },
                        D2D1_COLOR_F { r: 0.90, g: 0.96, b: 1.0, a: 0.0 },
                    );
                } else {
                    let r = (if is_front { 2.2 } else { 1.3 }) + fx_hash(i, 406) * 0.8;
                    if let Ok(b) = cache.borrow_mut().dynamic_solid(
                        ctx,
                        D2D1_COLOR_F {
                            r: 0.96,
                            g: 0.99,
                            b: 1.0,
                            a: (if is_front { 0.72 } else { 0.42 }) * k,
                        },
                    ) {
                        unsafe {
                            ctx.FillEllipse(
                                &D2D1_ELLIPSE {
                                    point: D2D_POINT_2F { x: px, y: py },
                                    radiusX: r,
                                    radiusY: r,
                                },
                                &b,
                            );
                        }
                    }
                }
            }
        }
        WeatherCondition::Thunderstorm => {
            // Intense slanted rain
            let col = D2D1_COLOR_F { r: 0.78, g: 0.88, b: 1.0, a: 0.38 * k };
            if let Ok(b) = cache.borrow_mut().dynamic_solid(ctx, col) {
                for i in 0..56 {
                    let speed = 430.0 + fx_hash(i, 501) * 140.0;
                    let py = (fx_hash(i, 502) * (h + 90.0) + t * speed) % (h + 90.0) - 45.0;
                    let px = fx_hash(i, 503) * (w + 100.0) - 50.0 - py * 0.24;
                    let len = 22.0 + fx_hash(i, 504) * 14.0;
                    unsafe {
                        ctx.DrawLine(
                            D2D_POINT_2F { x: px, y: py },
                            D2D_POINT_2F { x: px - len * 0.24, y: py + len },
                            &b,
                            1.3,
                            None,
                        );
                    }
                }
            }
            // Periodic double-flicker volumetric lightning flash + branched bolt
            let cycle = t % 5.5;
            let flash = if (0.0..0.09).contains(&cycle) {
                1.0 - (cycle / 0.09)
            } else if (0.15..0.28).contains(&cycle) {
                0.78 * (1.0 - (cycle - 0.15) / 0.13)
            } else {
                0.0
            };
            if flash > 0.01 {
                draw_radial_glow(
                    ctx,
                    w * 0.72,
                    58.0,
                    w * 0.9,
                    220.0,
                    D2D1_COLOR_F { r: 0.86, g: 0.90, b: 1.0, a: 0.42 * flash * k },
                    D2D1_COLOR_F { r: 0.50, g: 0.60, b: 1.0, a: 0.0 },
                );
                let glow_col = D2D1_COLOR_F { r: 0.75, g: 0.86, b: 1.0, a: 0.50 * flash };
                let core_col = D2D1_COLOR_F { r: 1.0, g: 0.98, b: 0.88, a: 0.92 * flash };
                let bx = w - 88.0;
                let main_pts = [
                    D2D_POINT_2F { x: bx, y: 8.0 },
                    D2D_POINT_2F { x: bx - 14.0, y: 48.0 },
                    D2D_POINT_2F { x: bx + 2.0, y: 54.0 },
                    D2D_POINT_2F { x: bx - 18.0, y: 108.0 },
                    D2D_POINT_2F { x: bx - 6.0, y: 114.0 },
                    D2D_POINT_2F { x: bx - 24.0, y: 158.0 },
                ];
                let branch_pts = [
                    main_pts[2],
                    D2D_POINT_2F { x: bx + 18.0, y: 82.0 },
                    D2D_POINT_2F { x: bx + 10.0, y: 104.0 },
                ];
                if let Ok(gb) = cache.borrow_mut().dynamic_solid(ctx, glow_col) {
                    for pair in main_pts.windows(2) {
                        unsafe { ctx.DrawLine(pair[0], pair[1], &gb, 6.0, None) };
                    }
                    for pair in branch_pts.windows(2) {
                        unsafe { ctx.DrawLine(pair[0], pair[1], &gb, 3.6, None) };
                    }
                }
                if let Ok(cb) = cache.borrow_mut().dynamic_solid(ctx, core_col) {
                    for pair in main_pts.windows(2) {
                        unsafe { ctx.DrawLine(pair[0], pair[1], &cb, 1.8, None) };
                    }
                    for pair in branch_pts.windows(2) {
                        unsafe { ctx.DrawLine(pair[0], pair[1], &cb, 1.1, None) };
                    }
                }
            }
        }
    }
}

fn invert_matrix3x2(m: &Matrix3x2) -> Option<Matrix3x2> {
    let det = m.M11 * m.M22 - m.M12 * m.M21;
    if det.abs() < 1e-6 {
        return None;
    }
    let inv = 1.0 / det;
    Some(Matrix3x2 {
        M11: m.M22 * inv,
        M12: -m.M12 * inv,
        M21: -m.M21 * inv,
        M22: m.M11 * inv,
        M31: (m.M21 * m.M32 - m.M22 * m.M31) * inv,
        M32: (m.M12 * m.M31 - m.M11 * m.M32) * inv,
    })
}

/// Draws a true real-time GPU Gaussian-blurred frosted glass weather card by sampling
/// the blurred live sky + moving particles behind the card's exact screen coordinates.
/// Also adds card-edge raindrop splashes or a gentle snow rim on wider cards.
pub fn draw_frosted_weather_card_backdrop(
    ctx: &ID2D1DeviceContext,
    cache: &RefCell<D2DCache>,
    rect: D2D_RECT_F,
    hover_t: f32,
    radius: f32,
    is_dark: bool,
) -> bool {
    ACTIVE_GLASS.with(|cell| {
        let guard = cell.borrow();
        let Some(glass) = guard.as_ref() else {
            return false;
        };

        let rr = D2D1_ROUNDED_RECT {
            rect,
            radiusX: radius,
            radiusY: radius,
        };

        // 1. Sample exact screen-aligned GPU Gaussian-blurred backdrop behind this card.
        let mut cur_tf = Matrix3x2::identity();
        unsafe { ctx.GetTransform(&mut cur_tf) };
        if let Some(inv) = invert_matrix3x2(&cur_tf) {
            let brush_tf = Matrix3x2::translation(glass.bleed_dip, glass.bleed_dip) * inv;
            unsafe {
                glass.blur_brush.SetTransform(&brush_tf);
                ctx.FillRoundedRectangle(&rr, &glass.blur_brush);
            }
        }

        let ht = hover_t.clamp(0.0, 1.0);

        // 2. iOS Weather smoked-glass readability tint
        let tint = if is_dark {
            D2D1_COLOR_F {
                r: 0.05,
                g: 0.07,
                b: 0.11,
                a: 0.44 + 0.08 * ht,
            }
        } else {
            D2D1_COLOR_F {
                r: 0.96,
                g: 0.98,
                b: 1.0,
                a: 0.56 + 0.10 * ht,
            }
        };
        if let Ok(tb) = cache.borrow_mut().dynamic_solid(ctx, tint) {
            unsafe { ctx.FillRoundedRectangle(&rr, &tb) };
        }

        // 3. Subtle hairline glass border + crisp top specular rim
        let b_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: rect.left + 0.5,
                top: rect.top + 0.5,
                right: (rect.right - 0.5).max(rect.left + 1.5),
                bottom: (rect.bottom - 0.5).max(rect.top + 1.5),
            },
            radiusX: (radius - 0.5).max(1.0),
            radiusY: (radius - 0.5).max(1.0),
        };
        let border_col = if is_dark {
            D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.14 + 0.10 * ht }
        } else {
            D2D1_COLOR_F { r: 0.08, g: 0.12, b: 0.22, a: 0.12 + 0.06 * ht }
        };
        if let Ok(bb) = cache.borrow_mut().dynamic_solid(ctx, border_col) {
            unsafe { ctx.DrawRoundedRectangle(&b_rr, &bb, 1.0, None) };
        }

        let card_w = rect.right - rect.left;
        if card_w >= 120.0 {
            let rim_col = D2D1_COLOR_F {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: if is_dark { 0.20 + 0.08 * ht } else { 0.65 },
            };
            if let Ok(rb) = cache.borrow_mut().dynamic_solid(ctx, rim_col) {
                unsafe {
                    ctx.DrawLine(
                        D2D_POINT_2F { x: rect.left + radius, y: rect.top + 0.75 },
                        D2D_POINT_2F { x: rect.right - radius, y: rect.top + 0.75 },
                        &rb,
                        1.0,
                        None,
                    );
                }
            }

            // 4. Card-edge weather interaction: rain splashes or gentle snow cap on top edge
            draw_card_edge_interaction(ctx, cache, rect, radius, glass.condition, glass.anim_secs, is_dark);
        }

        true
    })
}

fn draw_card_edge_interaction(
    ctx: &ID2D1DeviceContext,
    cache: &RefCell<D2DCache>,
    rect: D2D_RECT_F,
    radius: f32,
    condition: WeatherCondition,
    t: f32,
    is_dark: bool,
) {
    let x0 = rect.left + radius + 4.0;
    let x1 = rect.right - radius - 4.0;
    if x1 <= x0 + 8.0 {
        return;
    }
    let span = x1 - x0;
    let seed = (rect.top.abs() as u32).wrapping_mul(17) ^ (rect.left.abs() as u32).wrapping_mul(31);

    match condition {
        WeatherCondition::Rain | WeatherCondition::Drizzle | WeatherCondition::Thunderstorm => {
            let splash_count = if condition == WeatherCondition::Drizzle { 3 } else { 6 };
            let k = if is_dark { 1.0 } else { 0.7 };
            for i in 0..splash_count {
                let period = 0.65 + fx_hash(i ^ seed, 601) * 0.85;
                let phase = fx_hash(i ^ seed, 602) * period;
                let local = (t + phase) % period;
                let life = local / 0.28;
                if life >= 1.0 {
                    continue;
                }
                let fade = (1.0 - life).powi(2);
                let sx = x0 + fx_hash(i ^ seed, 603) * span;
                let sy = rect.top + 0.5;
                let spread = 3.0 + life * 9.0;
                let lift = (life * std::f32::consts::PI).sin() * 5.5;
                let col = D2D1_COLOR_F {
                    r: 0.82,
                    g: 0.92,
                    b: 1.0,
                    a: 0.55 * fade * k,
                };
                if let Ok(sb) = cache.borrow_mut().dynamic_solid(ctx, col) {
                    unsafe {
                        // Two tiny bouncing water droplets + crisp surface ripple
                        ctx.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: D2D_POINT_2F { x: sx - spread * 0.55, y: sy - lift },
                                radiusX: 1.25,
                                radiusY: 1.25,
                            },
                            &sb,
                        );
                        ctx.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: D2D_POINT_2F { x: sx + spread * 0.55, y: sy - lift * 0.85 },
                                radiusX: 1.1,
                                radiusY: 1.1,
                            },
                            &sb,
                        );
                        ctx.DrawLine(
                            D2D_POINT_2F { x: sx - spread, y: sy },
                            D2D_POINT_2F { x: sx + spread, y: sy },
                            &sb,
                            1.1,
                            None,
                        );
                    }
                }
            }
        }
        WeatherCondition::Snow => {
            // Delicate frosted snow cap resting along the card's upper rim
            let _ = D2D1_STROKE_STYLE_PROPERTIES1 {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                lineJoin: D2D1_LINE_JOIN_ROUND,
                ..Default::default()
            };
            let snow_col = D2D1_COLOR_F {
                r: 0.96,
                g: 0.98,
                b: 1.0,
                a: if is_dark { 0.42 } else { 0.78 },
            };
            if let Ok(sb) = cache.borrow_mut().dynamic_solid(ctx, snow_col) {
                let bumps = ((span / 38.0).round() as u32).clamp(3, 10);
                for i in 0..bumps {
                    let frac = (i as f32 + 0.5) / bumps as f32;
                    let bx = x0 + frac * span;
                    let bw = (span / bumps as f32) * 0.78;
                    let bh = 2.6 + fx_hash(i ^ seed, 701) * 1.8;
                    unsafe {
                        ctx.FillEllipse(
                            &D2D1_ELLIPSE {
                                point: D2D_POINT_2F { x: bx, y: rect.top + 0.8 },
                                radiusX: bw * 0.5,
                                radiusY: bh * 0.5,
                            },
                            &sb,
                        );
                    }
                }
            }
        }
        _ => {}
    }
}
