use crate::ui::animation::{solve_spring_step, SpringConfig};
use anyhow::{Context, Result};
use std::mem::size_of;
use windows::core::{implement, Interface, GUID, HSTRING, PCWSTR};
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Foundation::{IPropertyValue, PropertyValue, TimeSpan};
use windows::Graphics::Effects::{
    IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectSource_Impl, IGraphicsEffect_Impl,
};
use windows::System::DispatcherQueueController;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    AnimationIterationBehavior, CompositionBrush, CompositionEffectSourceParameter,
    CompositionRoundedRectangleGeometry, Compositor, ContainerVisual, SpriteVisual,
};
use windows::Win32::Foundation::{E_NOTIMPL, HWND};
use windows::Win32::Graphics::Direct2D::{CLSID_D2D1GaussianBlur, CLSID_D2D1Saturation};
use windows::Win32::Graphics::Dxgi::IDXGISwapChain1;
use windows::Win32::System::WinRT::Composition::{ICompositorDesktopInterop, ICompositorInterop};
use windows::Win32::System::WinRT::Graphics::Direct2D::{
    IGraphicsEffectD2D1Interop, IGraphicsEffectD2D1Interop_Impl, GRAPHICS_EFFECT_PROPERTY_MAPPING,
};
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
};

const FROST_BLUR_SIGMA: f32 = 24.0;
const FROST_SATURATION: f32 = 1.32;
const SPRING_KEYFRAMES: usize = 24;

#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct GaussianBlurDesc {
    name: &'static str,
    blur_sigma: f32,
    source: IGraphicsEffectSource,
}

impl GaussianBlurDesc {
    fn new(blur_sigma: f32, source: IGraphicsEffectSource) -> Self {
        Self {
            name: "FrostGaussianBlur",
            blur_sigma,
            source,
        }
    }
}

impl IGraphicsEffectSource_Impl for GaussianBlurDesc_Impl {}

impl IGraphicsEffect_Impl for GaussianBlurDesc_Impl {
    fn Name(&self) -> windows::core::Result<HSTRING> {
        Ok(HSTRING::from(self.name))
    }

    fn SetName(&self, _name: &HSTRING) -> windows::core::Result<()> {
        Ok(())
    }
}

impl IGraphicsEffectD2D1Interop_Impl for GaussianBlurDesc_Impl {
    fn GetEffectId(&self) -> windows::core::Result<GUID> {
        Ok(CLSID_D2D1GaussianBlur)
    }

    fn GetNamedPropertyMapping(
        &self,
        _name: &PCWSTR,
        _index: *mut u32,
        _mapping: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING,
    ) -> windows::core::Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn GetPropertyCount(&self) -> windows::core::Result<u32> {
        Ok(3)
    }

    fn GetProperty(&self, index: u32) -> windows::core::Result<IPropertyValue> {
        match index {
            0 => PropertyValue::CreateSingle(self.blur_sigma)?.cast(),
            // D2D1_GAUSSIANBLUR_OPTIMIZATION_BALANCED (1)
            1 => PropertyValue::CreateUInt32(1)?.cast(),
            // D2D1_BORDER_MODE_HARD (1) — prevents transparent edge bleed on rounded corners
            2 => PropertyValue::CreateUInt32(1)?.cast(),
            _ => Err(E_NOTIMPL.into()),
        }
    }

    fn GetSource(&self, index: u32) -> windows::core::Result<IGraphicsEffectSource> {
        if index == 0 {
            Ok(self.source.clone())
        } else {
            Err(E_NOTIMPL.into())
        }
    }

    fn GetSourceCount(&self) -> windows::core::Result<u32> {
        Ok(1)
    }
}

#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct SaturationDesc {
    name: &'static str,
    saturation: f32,
    source: IGraphicsEffectSource,
}

impl SaturationDesc {
    fn new(saturation: f32, source: IGraphicsEffectSource) -> Self {
        Self {
            name: "FrostSaturation",
            saturation,
            source,
        }
    }
}

impl IGraphicsEffectSource_Impl for SaturationDesc_Impl {}

impl IGraphicsEffect_Impl for SaturationDesc_Impl {
    fn Name(&self) -> windows::core::Result<HSTRING> {
        Ok(HSTRING::from(self.name))
    }

    fn SetName(&self, _name: &HSTRING) -> windows::core::Result<()> {
        Ok(())
    }
}

impl IGraphicsEffectD2D1Interop_Impl for SaturationDesc_Impl {
    fn GetEffectId(&self) -> windows::core::Result<GUID> {
        Ok(CLSID_D2D1Saturation)
    }

    fn GetNamedPropertyMapping(
        &self,
        _name: &PCWSTR,
        _index: *mut u32,
        _mapping: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING,
    ) -> windows::core::Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn GetPropertyCount(&self) -> windows::core::Result<u32> {
        Ok(1)
    }

    fn GetProperty(&self, index: u32) -> windows::core::Result<IPropertyValue> {
        match index {
            0 => PropertyValue::CreateSingle(self.saturation)?.cast(),
            _ => Err(E_NOTIMPL.into()),
        }
    }

    fn GetSource(&self, index: u32) -> windows::core::Result<IGraphicsEffectSource> {
        if index == 0 {
            Ok(self.source.clone())
        } else {
            Err(E_NOTIMPL.into())
        }
    }

    fn GetSourceCount(&self) -> windows::core::Result<u32> {
        Ok(1)
    }
}

/// Shared WinRT `Compositor` + real live iOS 26 frosted glass brush
/// (`HostBackdropBrush` -> `GaussianBlur(24)` -> `Saturation(1.32)`).
pub struct FrostCompositor {
    _dispatcher_queue: DispatcherQueueController,
    pub compositor: Compositor,
    frost_brush: CompositionBrush,
}

impl FrostCompositor {
    pub fn new() -> Result<Self> {
        let dq_opts = DispatcherQueueOptions {
            dwSize: size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        };
        let dispatcher_queue = unsafe { CreateDispatcherQueueController(dq_opts) }
            .context("CreateDispatcherQueueController failed")?;

        let compositor = Compositor::new().context("WinRT Compositor::new failed")?;

        let param = CompositionEffectSourceParameter::Create(&HSTRING::from("backdrop"))
            .context("CompositionEffectSourceParameter::Create failed")?;
        let blur: IGraphicsEffectSource = GaussianBlurDesc::new(
            FROST_BLUR_SIGMA,
            param.cast().context("Cast param to IGraphicsEffectSource failed")?,
        )
        .into();
        let sat: IGraphicsEffect = SaturationDesc::new(FROST_SATURATION, blur).into();

        let factory = compositor
            .CreateEffectFactory(&sat)
            .context("Compositor::CreateEffectFactory failed")?;
        let effect_brush = factory
            .CreateBrush()
            .context("CompositionEffectFactory::CreateBrush failed")?;
        let host_backdrop = compositor
            .CreateHostBackdropBrush()
            .context("Compositor::CreateHostBackdropBrush failed")?;
        effect_brush
            .SetSourceParameter(&HSTRING::from("backdrop"), &host_backdrop)
            .context("SetSourceParameter(backdrop) failed")?;
        let frost_brush: CompositionBrush = effect_brush
            .cast()
            .context("Cast effect brush to CompositionBrush failed")?;

        Ok(Self {
            _dispatcher_queue: dispatcher_queue,
            compositor,
            frost_brush,
        })
    }
}

/// Per-flyout WinRT composition tree: rounded live `HostBackdropBrush` layer underneath the
/// DXGI swap-chain UI layer, both animated together inside `dwm.exe` at native monitor Hz.
pub struct FrostedFlyoutVisuals {
    _target: DesktopWindowTarget,
    compositor: Compositor,
    root: ContainerVisual,
    backdrop_visual: SpriteVisual,
    backdrop_geo: CompositionRoundedRectangleGeometry,
    content_visual: SpriteVisual,
}

impl FrostedFlyoutVisuals {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        fc: &FrostCompositor,
        hwnd: HWND,
        swap_chain: &IDXGISwapChain1,
        width_px: u32,
        height_px: u32,
        dpi: u32,
        bleed_dip: f32,
        corner_radius_dip: f32,
    ) -> Result<Self> {
        let desktop_interop: ICompositorDesktopInterop = fc
            .compositor
            .cast()
            .context("Cast Compositor to ICompositorDesktopInterop failed")?;
        let target = unsafe { desktop_interop.CreateDesktopWindowTarget(hwnd, true) }
            .context("CreateDesktopWindowTarget failed")?;

        let root = fc
            .compositor
            .CreateContainerVisual()
            .context("CreateContainerVisual failed")?;
        let backdrop_visual = fc
            .compositor
            .CreateSpriteVisual()
            .context("CreateSpriteVisual(backdrop) failed")?;
        backdrop_visual
            .SetBrush(&fc.frost_brush)
            .context("SetBrush(frost_brush) failed")?;

        let backdrop_geo = fc
            .compositor
            .CreateRoundedRectangleGeometry()
            .context("CreateRoundedRectangleGeometry failed")?;
        let clip = fc
            .compositor
            .CreateGeometricClipWithGeometry(&backdrop_geo)
            .context("CreateGeometricClipWithGeometry failed")?;
        backdrop_visual
            .SetClip(&clip)
            .context("backdrop_visual.SetClip failed")?;

        let comp_interop: ICompositorInterop = fc
            .compositor
            .cast()
            .context("Cast Compositor to ICompositorInterop failed")?;
        let comp_surface =
            unsafe { comp_interop.CreateCompositionSurfaceForSwapChain(swap_chain) }
                .context("CreateCompositionSurfaceForSwapChain failed")?;
        let surface_brush = fc
            .compositor
            .CreateSurfaceBrushWithSurface(&comp_surface)
            .context("CreateSurfaceBrushWithSurface failed")?;
        let content_visual = fc
            .compositor
            .CreateSpriteVisual()
            .context("CreateSpriteVisual(content) failed")?;
        content_visual
            .SetBrush(&surface_brush)
            .context("SetBrush(surface_brush) failed")?;

        let children = root.Children().context("root.Children failed")?;
        children
            .InsertAtBottom(&backdrop_visual)
            .context("InsertAtBottom(backdrop) failed")?;
        children
            .InsertAtTop(&content_visual)
            .context("InsertAtTop(content) failed")?;
        target.SetRoot(&root).context("target.SetRoot failed")?;

        let visuals = Self {
            _target: target,
            compositor: fc.compositor.clone(),
            root,
            backdrop_visual,
            backdrop_geo,
            content_visual,
        };
        visuals.update_layout(width_px, height_px, dpi, bleed_dip, corner_radius_dip)?;
        Ok(visuals)
    }

    pub fn update_layout(
        &self,
        width_px: u32,
        height_px: u32,
        dpi: u32,
        bleed_dip: f32,
        corner_radius_dip: f32,
    ) -> Result<()> {
        let scale = dpi.max(96) as f32 / 96.0;
        let bleed_px = (bleed_dip * scale).round();
        let w_f = width_px.max(1) as f32;
        let h_f = height_px.max(1) as f32;
        let card_w = (w_f - 2.0 * bleed_px).max(1.0);
        let card_h = (h_f - 2.0 * bleed_px).max(1.0);
        let r_px = corner_radius_dip * scale;

        self.backdrop_visual.SetSize(Vector2 { X: card_w, Y: card_h })?;
        self.backdrop_visual.SetOffset(Vector3 {
            X: bleed_px,
            Y: bleed_px,
            Z: 0.0,
        })?;
        self.backdrop_geo.SetSize(Vector2 { X: card_w, Y: card_h })?;
        self.backdrop_geo.SetCornerRadius(Vector2 { X: r_px, Y: r_px })?;
        self.content_visual.SetSize(Vector2 { X: w_f, Y: h_f })?;
        self.root.SetSize(Vector2 { X: w_f, Y: h_f })?;
        Ok(())
    }

    pub fn set_transform(
        &self,
        opacity: f32,
        scale: f32,
        pivot_x_px: f32,
        pivot_y_px: f32,
        translate_y_px: f32,
    ) -> Result<()> {
        let s = scale.clamp(0.5, 1.5);
        let _ = self.root.StopAnimation(&HSTRING::from("Opacity"));
        let _ = self.root.StopAnimation(&HSTRING::from("Scale"));
        let _ = self.root.StopAnimation(&HSTRING::from("Offset"));
        self.root.SetCenterPoint(Vector3 {
            X: pivot_x_px,
            Y: pivot_y_px,
            Z: 0.0,
        })?;
        self.root.SetScale(Vector3 { X: s, Y: s, Z: 1.0 })?;
        self.root.SetOffset(Vector3 {
            X: 0.0,
            Y: translate_y_px,
            Z: 0.0,
        })?;
        self.root.SetOpacity(opacity.clamp(0.0, 1.0))?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn animate_popup(
        &self,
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
        let dur_100ns = (duration_secs.max(0.01) as f64 * 10_000_000.0).round() as i64;
        let span = TimeSpan { Duration: dur_100ns };
        let easing = if ease_out {
            self.compositor.CreateCubicBezierEasingFunction(
                Vector2 { X: 0.22, Y: 1.0 },
                Vector2 { X: 0.36, Y: 1.0 },
            )?
        } else {
            self.compositor.CreateCubicBezierEasingFunction(
                Vector2 { X: 0.40, Y: 0.0 },
                Vector2 { X: 1.0, Y: 1.0 },
            )?
        };

        self.root.SetCenterPoint(Vector3 {
            X: pivot_x_px,
            Y: pivot_y_px,
            Z: 0.0,
        })?;

        let op_anim = self.compositor.CreateScalarKeyFrameAnimation()?;
        op_anim.SetDuration(span)?;
        op_anim.SetIterationBehavior(AnimationIterationBehavior::Count)?;
        op_anim.InsertKeyFrameWithEasingFunction(0.0, start_opacity.clamp(0.0, 1.0), &easing)?;
        op_anim.InsertKeyFrameWithEasingFunction(1.0, end_opacity.clamp(0.0, 1.0), &easing)?;

        let s0 = start_scale.clamp(0.5, 1.5);
        let s1 = end_scale.clamp(0.5, 1.5);
        let sc_anim = self.compositor.CreateVector3KeyFrameAnimation()?;
        sc_anim.SetDuration(span)?;
        sc_anim.InsertKeyFrameWithEasingFunction(0.0, Vector3 { X: s0, Y: s0, Z: 1.0 }, &easing)?;
        sc_anim.InsertKeyFrameWithEasingFunction(1.0, Vector3 { X: s1, Y: s1, Z: 1.0 }, &easing)?;

        let off_anim = self.compositor.CreateVector3KeyFrameAnimation()?;
        off_anim.SetDuration(span)?;
        off_anim.InsertKeyFrameWithEasingFunction(
            0.0,
            Vector3 {
                X: 0.0,
                Y: start_dy_px,
                Z: 0.0,
            },
            &easing,
        )?;
        off_anim.InsertKeyFrameWithEasingFunction(
            1.0,
            Vector3 {
                X: 0.0,
                Y: end_dy_px,
                Z: 0.0,
            },
            &easing,
        )?;

        self.root.StartAnimation(&HSTRING::from("Opacity"), &op_anim)?;
        self.root.StartAnimation(&HSTRING::from("Scale"), &sc_anim)?;
        self.root.StartAnimation(&HSTRING::from("Offset"), &off_anim)?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn animate_spring(
        &self,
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
        self.animate_morph(
            start_opacity,
            end_opacity,
            start_scale,
            end_scale,
            start_scale,
            end_scale,
            pivot_x_px,
            pivot_y_px,
            0.0,
            0.0,
            start_dy_px,
            end_dy_px,
            spring,
            0.14,
            0.50,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn animate_morph(
        &self,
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
        let total = total_secs.max(0.08);
        let op_dur = opacity_secs.max(0.04);
        let total_span = TimeSpan {
            Duration: (total as f64 * 10_000_000.0).round() as i64,
        };
        let op_span = TimeSpan {
            Duration: (op_dur as f64 * 10_000_000.0).round() as i64,
        };
        let linear = self.compositor.CreateLinearEasingFunction()?;
        let op_easing = if end_opacity >= start_opacity {
            self.compositor.CreateCubicBezierEasingFunction(
                Vector2 { X: 0.22, Y: 1.0 },
                Vector2 { X: 0.36, Y: 1.0 },
            )?
        } else {
            self.compositor.CreateCubicBezierEasingFunction(
                Vector2 { X: 0.40, Y: 0.0 },
                Vector2 { X: 1.0, Y: 1.0 },
            )?
        };

        self.root.SetCenterPoint(Vector3 {
            X: pivot_x_px,
            Y: pivot_y_px,
            Z: 0.0,
        })?;

        let op_anim = self.compositor.CreateScalarKeyFrameAnimation()?;
        op_anim.SetDuration(op_span)?;
        op_anim.InsertKeyFrameWithEasingFunction(0.0, start_opacity.clamp(0.0, 1.0), &op_easing)?;
        op_anim.InsertKeyFrameWithEasingFunction(1.0, end_opacity.clamp(0.0, 1.0), &op_easing)?;

        let sc_anim = self.compositor.CreateVector3KeyFrameAnimation()?;
        sc_anim.SetDuration(total_span)?;
        let off_anim = self.compositor.CreateVector3KeyFrameAnimation()?;
        off_anim.SetDuration(total_span)?;

        let sx0 = start_sx.clamp(0.5, 1.5);
        let sx1 = end_sx.clamp(0.5, 1.5);
        let sy0 = start_sy.clamp(0.5, 1.5);
        let sy1 = end_sy.clamp(0.5, 1.5);

        for i in 0..SPRING_KEYFRAMES {
            let k = i as f32 / SPRING_KEYFRAMES as f32;
            let tk = k * total;
            let (sx, _) = solve_spring_step(sx0, 0.0, sx1, spring, tk);
            let (sy, _) = solve_spring_step(sy0, 0.0, sy1, spring, tk);
            let (dx, _) = solve_spring_step(start_dx_px, 0.0, end_dx_px, spring, tk);
            let (dy, _) = solve_spring_step(start_dy_px, 0.0, end_dy_px, spring, tk);
            sc_anim.InsertKeyFrameWithEasingFunction(k, Vector3 { X: sx, Y: sy, Z: 1.0 }, &linear)?;
            off_anim.InsertKeyFrameWithEasingFunction(k, Vector3 { X: dx, Y: dy, Z: 0.0 }, &linear)?;
        }
        sc_anim.InsertKeyFrameWithEasingFunction(1.0, Vector3 { X: sx1, Y: sy1, Z: 1.0 }, &linear)?;
        off_anim.InsertKeyFrameWithEasingFunction(
            1.0,
            Vector3 {
                X: end_dx_px,
                Y: end_dy_px,
                Z: 0.0,
            },
            &linear,
        )?;

        self.root.StartAnimation(&HSTRING::from("Opacity"), &op_anim)?;
        self.root.StartAnimation(&HSTRING::from("Scale"), &sc_anim)?;
        self.root.StartAnimation(&HSTRING::from("Offset"), &off_anim)?;
        Ok(())
    }
}
