use crate::platform::taskbar::Rect;
use std::time::{Duration, Instant};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F};

pub fn ease_out_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

#[allow(dead_code)]
pub fn ease_in_cubic(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t.powi(3)
}

/// Smooth Hermite interpolation (`manim` smooth rate function): zero derivative at 0 and 1.
#[allow(dead_code)]
pub fn smooth_step(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Symmetric pulse (`0 -> 1 -> 0`) modeled on `manim` `there_and_back` for micro-glow pulses.
#[allow(dead_code)]
pub fn there_and_back(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    if x < 0.5 {
        smooth_step(x * 2.0)
    } else {
        smooth_step((1.0 - x) * 2.0)
    }
}

/// Linearly interpolates two D2D colors, clamping `t` and every output channel to `[0.0, 1.0]`.
pub fn lerp_color(a: D2D1_COLOR_F, b: D2D1_COLOR_F, t: f32) -> D2D1_COLOR_F {
    let t = t.clamp(0.0, 1.0);
    D2D1_COLOR_F {
        r: (a.r + (b.r - a.r) * t).clamp(0.0, 1.0),
        g: (a.g + (b.g - a.g) * t).clamp(0.0, 1.0),
        b: (a.b + (b.b - a.b) * t).clamp(0.0, 1.0),
        a: (a.a + (b.a - a.a) * t).clamp(0.0, 1.0),
    }
}

/// Returns a row-vector `Matrix3x2` that scales uniformly around `(cx, cy)` and translates by `(dx, dy)`.
pub fn scale_around_matrix(cx: f32, cy: f32, scale: f32, dx: f32, dy: f32) -> Matrix3x2 {
    Matrix3x2 {
        M11: scale,
        M12: 0.0,
        M21: 0.0,
        M22: scale,
        M31: cx * (1.0 - scale) + dx,
        M32: cy * (1.0 - scale) + dy,
    }
}

/// Multiplies two row-vector `Matrix3x2` matrices (Direct2D order: apply `a` first, then `b`).
pub fn mul_matrix3x2(a: Matrix3x2, b: Matrix3x2) -> Matrix3x2 {
    Matrix3x2 {
        M11: a.M11 * b.M11 + a.M12 * b.M21,
        M12: a.M11 * b.M12 + a.M12 * b.M22,
        M21: a.M21 * b.M11 + a.M22 * b.M21,
        M22: a.M21 * b.M12 + a.M22 * b.M22,
        M31: a.M31 * b.M11 + a.M32 * b.M21 + b.M31,
        M32: a.M31 * b.M12 + a.M32 * b.M22 + b.M32,
    }
}

/// Analytical spring configuration modeled on `motiondivision/motion` (`visualDuration` + `bounce`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringConfig {
    pub stiffness: f32,
    pub damping: f32,
    pub mass: f32,
    pub rest_delta: f32,
    pub rest_speed: f32,
}

impl SpringConfig {
    /// Converts intuitive `visual_duration` (seconds) and `bounce` (`-0.95..=0.95`)
    /// into damped harmonic oscillator parameters.
    /// - `bounce > 0`: underdamped (macOS/iOS lively overshoot)
    /// - `bounce == 0`: critically damped (smooth settle, zero overshoot)
    /// - `bounce < 0`: overdamped (calm glide)
    pub fn from_visual_duration(visual_duration: f32, bounce: f32) -> Self {
        let p = visual_duration.clamp(0.05, 4.0);
        let b = bounce.clamp(-0.95, 0.95);
        let mass = 1.0;
        let omega = std::f32::consts::TAU / p;
        let stiffness = omega * omega;
        let zeta = if b >= 0.0 {
            1.0 - b
        } else {
            1.0 / (1.0 + b)
        };
        let damping = 2.0 * zeta * omega;
        Self {
            stiffness,
            damping,
            mass,
            rest_delta: 0.001,
            rest_speed: 0.005,
        }
    }

    pub const fn with_rest(mut self, rest_delta: f32, rest_speed: f32) -> Self {
        self.rest_delta = rest_delta;
        self.rest_speed = rest_speed;
        self
    }

    /// Popup open spring (iOS 26 Liquid Glass flyouts — crisp lively bounce ~6.5% overshoot).
    pub fn popup_open() -> Self {
        Self::from_visual_duration(0.36, 0.34)
    }

    /// Crisp critically-damped popup close.
    #[allow(dead_code)]
    pub fn popup_close() -> Self {
        Self::from_visual_duration(0.15, 0.0)
    }

    /// Snappy spring for `layoutId` pills (nav pill, segmented control, daily pill).
    pub fn snappy() -> Self {
        Self::from_visual_duration(0.25, 0.18)
    }

    /// Lively spring for toggle switch knobs & pill stretch.
    pub fn toggle() -> Self {
        Self::from_visual_duration(0.24, 0.22)
    }

    /// Gentle spring for tab transitions, weather screen slides, accordions & stagger cards.
    pub fn gentle() -> Self {
        Self::from_visual_duration(0.34, 0.14)
    }

    /// Fast micro-interaction spring for hover/tap scales, progress bar & slider thumb.
    pub fn micro() -> Self {
        Self::from_visual_duration(0.16, 0.16)
    }

    /// Critically-damped smooth scroll spring (pixel space, never oscillates).
    pub fn scroll() -> Self {
        Self::from_visual_duration(0.28, 0.0).with_rest(0.35, 1.5)
    }
}

/// Exact closed-form step for a damped harmonic oscillator.
/// Preserves momentum seamlessly when a target changes mid-flight.
pub fn solve_spring_step(x0: f32, v0: f32, target: f32, cfg: SpringConfig, dt: f32) -> (f32, f32) {
    if dt <= 0.0 {
        return (x0, v0);
    }
    let dx = x0 - target;
    let m = cfg.mass.max(0.001);
    let k = cfg.stiffness.max(0.001);
    let c = cfg.damping.max(0.0);
    let w0 = (k / m).sqrt();
    let zeta = c / (2.0 * (k * m).sqrt());

    if zeta < 1.0 - 1e-4 {
        // Underdamped
        let wd = w0 * (1.0 - zeta * zeta).sqrt();
        let decay = (-zeta * w0 * dt).exp();
        let a = dx;
        let b = (v0 + zeta * w0 * dx) / wd;
        let cos_t = (wd * dt).cos();
        let sin_t = (wd * dt).sin();
        let x = target + decay * (a * cos_t + b * sin_t);
        let v = decay * ((b * wd - a * zeta * w0) * cos_t - (a * wd + b * zeta * w0) * sin_t);
        (x, v)
    } else if (zeta - 1.0).abs() <= 1e-4 {
        // Critically damped
        let decay = (-w0 * dt).exp();
        let a = dx;
        let b = v0 + w0 * dx;
        let x = target + decay * (a + b * dt);
        let v = decay * (b - w0 * (a + b * dt));
        (x, v)
    } else {
        // Overdamped
        let s = w0 * (zeta * zeta - 1.0).sqrt();
        let r1 = -zeta * w0 + s;
        let r2 = -zeta * w0 - s;
        let c1 = (v0 - r2 * dx) / (r1 - r2);
        let c2 = dx - c1;
        let e1 = (r1 * dt).exp();
        let e2 = (r2 * dt).exp();
        let x = target + c1 * e1 + c2 * e2;
        let v = c1 * r1 * e1 + c2 * r2 * e2;
        (x, v)
    }
}

/// Piecewise C1-continuous Hermite cubic segment for `IDCompositionAnimation::AddCubic`.
pub type DCompCubicSegment = (f64, f32, f32, f32, f32);

/// Samples an analytical spring from `start` to `end` over `total_secs` into `segments`
/// C1-continuous Hermite cubic segments ready for `IDCompositionAnimation::AddCubic`.
pub fn build_dcomp_spring_segments(
    start: f32,
    end: f32,
    cfg: SpringConfig,
    total_secs: f32,
    segments: usize,
) -> Vec<DCompCubicSegment> {
    let seg_count = segments.max(1);
    let dur = total_secs.max(0.01);
    let h = dur / seg_count as f32;
    let h2 = h * h;

    let mut samples = Vec::with_capacity(seg_count + 1);
    samples.push((start, 0.0f32));
    for k in 1..=seg_count {
        let tk = k as f32 * h;
        samples.push(solve_spring_step(start, 0.0, end, cfg, tk));
    }

    let mut out = Vec::with_capacity(seg_count);
    for k in 0..seg_count {
        let (p0, v0) = samples[k];
        let (p1, v1) = samples[k + 1];
        let c0 = p0;
        let c1 = v0;
        let c2 = (3.0 * (p1 - p0) / h - 2.0 * v0 - v1) / h;
        let c3 = (2.0 * (p0 - p1) / h + v0 + v1) / h2;
        out.push(((k as f32 * h) as f64, c0, c1, c2, c3));
    }
    out
}

/// Interruption-safe 1D spring value with automatic rest snapping for 0% idle CPU.
#[derive(Debug, Clone, Copy)]
pub struct SpringValue {
    pub value: f32,
    pub target: f32,
    pub velocity: f32,
    pub config: SpringConfig,
    initialized: bool,
}

impl SpringValue {
    pub fn new(initial: f32, config: SpringConfig) -> Self {
        Self {
            value: initial,
            target: initial,
            velocity: 0.0,
            config,
            initialized: true,
        }
    }

    pub fn uninitialized(config: SpringConfig) -> Self {
        Self {
            value: 0.0,
            target: 0.0,
            velocity: 0.0,
            config,
            initialized: false,
        }
    }

    pub fn is_initialized(&self) -> bool {
        self.initialized
    }

    pub fn snap(&mut self, v: f32) {
        self.value = v;
        self.target = v;
        self.velocity = 0.0;
        self.initialized = true;
    }

    /// Updates the spring target while preserving current velocity (seamless interruption).
    pub fn set_target(&mut self, target: f32) {
        if !self.initialized {
            self.snap(target);
            return;
        }
        self.target = target;
    }

    /// Velocity-preserving retarget with an optional tactile impulse (`ola`-style fluid handoff).
    #[allow(dead_code)]
    pub fn retarget_with_impulse(&mut self, target: f32, impulse: f32) {
        self.set_target(target);
        self.velocity += impulse;
    }

    pub fn impulse(&mut self, dv: f32) {
        self.velocity += dv;
    }

    pub fn is_animating(&self) -> bool {
        if !self.initialized {
            return false;
        }
        (self.value - self.target).abs() > self.config.rest_delta
            || self.velocity.abs() > self.config.rest_speed
    }

    /// Advances the spring by `dt_secs` (clamped to `[0.0, 0.05]`).
    /// Returns `true` if still animating after the step.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        if !self.initialized {
            return false;
        }
        if dt_secs <= 0.0 {
            return self.is_animating();
        }
        if !self.is_animating() {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        let dt = dt_secs.clamp(0.0, 0.05);
        let (x, v) = solve_spring_step(self.value, self.velocity, self.target, self.config, dt);
        self.value = x;
        self.velocity = v;
        if (self.value - self.target).abs() <= self.config.rest_delta
            && self.velocity.abs() <= self.config.rest_speed
        {
            self.value = self.target;
            self.velocity = 0.0;
            false
        } else {
            true
        }
    }
}

/// Shared-element `layoutId`-style gliding rectangle backed by 4 pixel-space springs.
#[derive(Debug, Clone, Copy)]
pub struct SpringRect {
    left: SpringValue,
    top: SpringValue,
    right: SpringValue,
    bottom: SpringValue,
}

impl SpringRect {
    pub fn new(config: SpringConfig) -> Self {
        let px_cfg = config.with_rest(0.25, 1.5);
        Self {
            left: SpringValue::uninitialized(px_cfg),
            top: SpringValue::uninitialized(px_cfg),
            right: SpringValue::uninitialized(px_cfg),
            bottom: SpringValue::uninitialized(px_cfg),
        }
    }

    pub fn is_initialized(&self) -> bool {
        self.left.is_initialized()
    }

    pub fn snap(&mut self, r: D2D_RECT_F) {
        self.left.snap(r.left);
        self.top.snap(r.top);
        self.right.snap(r.right);
        self.bottom.snap(r.bottom);
    }

    pub fn set_target(&mut self, r: D2D_RECT_F) {
        if !self.is_initialized() {
            self.snap(r);
            return;
        }
        self.left.set_target(r.left);
        self.top.set_target(r.top);
        self.right.set_target(r.right);
        self.bottom.set_target(r.bottom);
    }

    pub fn step(&mut self, dt_secs: f32) -> bool {
        let a = self.left.step(dt_secs);
        let b = self.top.step(dt_secs);
        let c = self.right.step(dt_secs);
        let d = self.bottom.step(dt_secs);
        a || b || c || d
    }

    pub fn current(&self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.left.value,
            top: self.top.value,
            right: self.right.value,
            bottom: self.bottom.value,
        }
    }

    pub fn is_animating(&self) -> bool {
        self.left.is_animating()
            || self.top.is_animating()
            || self.right.is_animating()
            || self.bottom.is_animating()
    }
}

/// Touch/drag momentum scroller with macOS-style rubber-band overscroll.
#[derive(Debug, Clone)]
pub struct InertiaScroll {
    pub position: f32,
    pub velocity: f32,
    pub min: f32,
    pub max: f32,
    pub dragging: bool,
    drag_start_x: f32,
    drag_start_pos: f32,
    last_x: f32,
    last_time: Option<Instant>,
    target_snap: Option<SpringValue>,
}

impl Default for InertiaScroll {
    fn default() -> Self {
        Self {
            position: 0.0,
            velocity: 0.0,
            min: 0.0,
            max: 0.0,
            dragging: false,
            drag_start_x: 0.0,
            drag_start_pos: 0.0,
            last_x: 0.0,
            last_time: None,
            target_snap: None,
        }
    }
}

impl InertiaScroll {
    pub fn set_bounds(&mut self, min: f32, max: f32) {
        self.min = min;
        self.max = max.max(min);
        if !self.dragging && self.target_snap.is_none() && self.velocity.abs() < 1.0 {
            self.position = self.position.clamp(self.min, self.max);
        }
        if let Some(snap) = self.target_snap.as_mut() {
            snap.target = snap.target.clamp(self.min, self.max);
        }
    }

    pub fn reset(&mut self) {
        self.position = self.min;
        self.velocity = 0.0;
        self.dragging = false;
        self.last_time = None;
        self.target_snap = None;
    }

    pub fn begin_drag(&mut self, x: f32, now: Instant) {
        self.dragging = true;
        self.velocity = 0.0;
        self.target_snap = None;
        self.drag_start_x = x;
        self.drag_start_pos = self.position;
        self.last_x = x;
        self.last_time = Some(now);
    }

    pub fn drag_move(&mut self, x: f32, now: Instant) {
        if !self.dragging {
            return;
        }
        let raw = self.drag_start_pos - (x - self.drag_start_x);
        // Rubber-band resistance beyond bounds
        self.position = if raw < self.min {
            self.min - (self.min - raw) * 0.32
        } else if raw > self.max {
            self.max + (raw - self.max) * 0.32
        } else {
            raw
        };

        if let Some(prev_t) = self.last_time {
            let dt = now.saturating_duration_since(prev_t).as_secs_f32();
            if dt > 0.001 {
                let inst_v = (-(x - self.last_x) / dt).clamp(-2400.0, 2400.0);
                // Smooth instantaneous drag velocity to reject jitter
                self.velocity = self.velocity * 0.35 + inst_v * 0.65;
            }
        }
        self.last_x = x;
        self.last_time = Some(now);
    }

    pub fn end_drag(&mut self) {
        if !self.dragging {
            return;
        }
        self.dragging = false;
        self.last_time = None;
        let in_bounds = self.position >= self.min && self.position <= self.max;
        if in_bounds && self.velocity.abs() < 20.0 {
            self.velocity = 0.0;
        }
    }

    /// Smoothly nudges scroll target (used by arrow buttons & mouse wheel).
    pub fn nudge(&mut self, delta: f32) {
        self.dragging = false;
        self.velocity = 0.0;
        let base = self
            .target_snap
            .as_ref()
            .map(|s| s.target)
            .unwrap_or(self.position);
        let next = (base + delta).clamp(self.min, self.max);
        match self.target_snap.as_mut() {
            Some(snap) => snap.set_target(next),
            None => {
                let mut snap = SpringValue::new(self.position, SpringConfig::scroll());
                snap.set_target(next);
                self.target_snap = Some(snap);
            }
        }
    }

    pub fn step(&mut self, dt_secs: f32) -> bool {
        if self.dragging {
            return false;
        }
        let dt = dt_secs.clamp(0.0, 0.05);
        if let Some(snap) = self.target_snap.as_mut() {
            let alive = snap.step(dt);
            self.position = snap.value;
            self.velocity = snap.velocity;
            if !alive {
                self.position = snap.target.clamp(self.min, self.max);
                self.velocity = 0.0;
                self.target_snap = None;
            }
            return self.target_snap.is_some();
        }

        // Rubber-band spring back when outside bounds
        if self.position < self.min || self.position > self.max {
            let bound = if self.position < self.min {
                self.min
            } else {
                self.max
            };
            let rb_cfg = SpringConfig {
                stiffness: 360.0,
                damping: 34.0,
                mass: 1.0,
                rest_delta: 0.35,
                rest_speed: 2.0,
            };
            let (nx, nv) = solve_spring_step(self.position, self.velocity, bound, rb_cfg, dt);
            self.position = nx;
            self.velocity = nv;
            if (self.position - bound).abs() <= 0.35 && self.velocity.abs() <= 2.0 {
                self.position = bound;
                self.velocity = 0.0;
                return false;
            }
            return true;
        }

        if self.velocity.abs() <= 2.0 {
            self.velocity = 0.0;
            return false;
        }

        self.position += self.velocity * dt;
        self.velocity *= (-5.5 * dt).exp();
        if self.velocity.abs() <= 2.0 && self.position >= self.min && self.position <= self.max {
            self.velocity = 0.0;
            return false;
        }
        true
    }

    pub fn is_animating(&self) -> bool {
        if self.dragging {
            return false;
        }
        if self.target_snap.as_ref().map(|s| s.is_animating()).unwrap_or(false) {
            return true;
        }
        self.position < self.min - 0.35
            || self.position > self.max + 0.35
            || self.velocity.abs() > 2.0
    }
}

/// Cascading spring entrance wave modeled on Motion `staggerChildren`.
#[derive(Debug, Clone, Copy)]
pub struct StaggerWave {
    started_at: Option<Instant>,
    pub stagger_secs: f32,
    pub spring: SpringConfig,
    pub settle_secs: f32,
}

impl StaggerWave {
    pub fn new(stagger_secs: f32, spring: SpringConfig) -> Self {
        Self {
            started_at: None,
            stagger_secs: stagger_secs.max(0.0),
            spring,
            settle_secs: 0.60,
        }
    }

    #[allow(dead_code)]
    pub fn trigger(&mut self, now: Instant) {
        self.started_at = Some(now);
    }

    #[allow(dead_code)]
    pub fn clear(&mut self) {
        self.started_at = None;
    }

    /// Returns `(progress_with_bounce, opacity_clamped_0_to_1)` for item `index`.
    pub fn sample(&self, index: usize, now: Instant) -> (f32, f32) {
        let Some(start) = self.started_at else {
            return (1.0, 1.0);
        };
        let elapsed = now.saturating_duration_since(start).as_secs_f32();
        let item_elapsed = elapsed - index as f32 * self.stagger_secs;
        if item_elapsed <= 0.0 {
            return (0.0, 0.0);
        }
        if item_elapsed >= self.settle_secs {
            return (1.0, 1.0);
        }
        let (p, _) = solve_spring_step(0.0, 0.0, 1.0, self.spring, item_elapsed);
        let alpha = ease_out_cubic((item_elapsed / 0.22).clamp(0.0, 1.0));
        (p, alpha)
    }

    pub fn is_animating(&self, item_count: usize, now: Instant) -> bool {
        let Some(start) = self.started_at else {
            return false;
        };
        if item_count == 0 {
            return false;
        }
        let total = (item_count.saturating_sub(1) as f32) * self.stagger_secs + self.settle_secs;
        now.saturating_duration_since(start).as_secs_f32() < total
    }
}

/// Returns cubic polynomial coefficients `(c0, c1, c2, c3)` for
/// `f(t) = c0 + c1*t + c2*t^2 + c3*t^3` matching `ease_out_cubic` from `start` to `end`
/// over `duration_secs` (for `IDCompositionAnimation::AddCubic`).
pub fn cubic_ease_out_coeffs(start: f32, end: f32, duration_secs: f32) -> (f32, f32, f32, f32) {
    let d = end - start;
    let dur = duration_secs.max(0.001);
    let dur2 = dur * dur;
    let dur3 = dur2 * dur;
    (start, 3.0 * d / dur, -3.0 * d / dur2, d / dur3)
}

/// Returns cubic polynomial coefficients `(c0, c1, c2, c3)` for
/// `f(t) = c0 + c1*t + c2*t^2 + c3*t^3` matching `ease_in_cubic` from `start` to `end`
/// over `duration_secs` (for `IDCompositionAnimation::AddCubic`).
pub fn cubic_ease_in_coeffs(start: f32, end: f32, duration_secs: f32) -> (f32, f32, f32, f32) {
    let d = end - start;
    let dur = duration_secs.max(0.001);
    let dur3 = dur * dur * dur;
    (start, 0.0, 0.0, d / dur3)
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlyoutAnimPhase {
    Hidden,
    Opening,
    Open,
    Closing,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub struct FlyoutAnimSample {
    pub opacity: f32,
    pub scale: f32,
    pub slide_y_px: f32,
    pub finished_closing: bool,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct FlyoutAnimation {
    pub phase: FlyoutAnimPhase,
    pub target_rect: Rect,
    pub opens_above: bool,
    started_at: Option<Instant>,
    open_duration: Duration,
    close_duration: Duration,
}

impl Default for FlyoutAnimation {
    fn default() -> Self {
        Self {
            phase: FlyoutAnimPhase::Hidden,
            target_rect: Rect::default(),
            opens_above: true,
            started_at: None,
            open_duration: Duration::from_millis(210),
            close_duration: Duration::from_millis(140),
        }
    }
}

#[allow(dead_code)]
impl FlyoutAnimation {
    pub fn start_open(&mut self, target_rect: Rect, opens_above: bool, now: Instant) {
        self.target_rect = target_rect;
        self.opens_above = opens_above;
        self.phase = FlyoutAnimPhase::Opening;
        self.started_at = Some(now);
    }

    pub fn start_close(&mut self, now: Instant) {
        if matches!(self.phase, FlyoutAnimPhase::Hidden | FlyoutAnimPhase::Closing) {
            return;
        }
        self.phase = FlyoutAnimPhase::Closing;
        self.started_at = Some(now);
    }

    pub fn snap_hidden(&mut self) {
        self.phase = FlyoutAnimPhase::Hidden;
        self.started_at = None;
    }

    pub fn is_animating(&self) -> bool {
        matches!(self.phase, FlyoutAnimPhase::Opening | FlyoutAnimPhase::Closing)
    }

    pub fn sample(&mut self, now: Instant, scale_dpi: f32) -> FlyoutAnimSample {
        // Above bottom taskbar: slide up from +14px -> 0 on open.
        // Below top taskbar: slide down from -14px -> 0 on open.
        let dir = if self.opens_above { 1.0 } else { -1.0 };

        match self.phase {
            FlyoutAnimPhase::Hidden => FlyoutAnimSample {
                opacity: 0.0,
                scale: 0.95,
                slide_y_px: 14.0 * scale_dpi * dir,
                finished_closing: false,
            },
            FlyoutAnimPhase::Open => FlyoutAnimSample {
                opacity: 1.0,
                scale: 1.0,
                slide_y_px: 0.0,
                finished_closing: false,
            },
            FlyoutAnimPhase::Opening => {
                let elapsed = self
                    .started_at
                    .map(|s| now.saturating_duration_since(s))
                    .unwrap_or(self.open_duration);
                let total = self.open_duration.as_secs_f32().max(0.001);
                let raw_t = (elapsed.as_secs_f32() / total).clamp(0.0, 1.0);
                let e = ease_out_cubic(raw_t);
                if raw_t >= 1.0 {
                    self.phase = FlyoutAnimPhase::Open;
                    self.started_at = None;
                }
                FlyoutAnimSample {
                    opacity: e,
                    scale: 0.95 + 0.05 * e,
                    slide_y_px: (1.0 - e) * 14.0 * scale_dpi * dir,
                    finished_closing: false,
                }
            }
            FlyoutAnimPhase::Closing => {
                let elapsed = self
                    .started_at
                    .map(|s| now.saturating_duration_since(s))
                    .unwrap_or(self.close_duration);
                let total = self.close_duration.as_secs_f32().max(0.001);
                let raw_t = (elapsed.as_secs_f32() / total).clamp(0.0, 1.0);
                let e = ease_in_cubic(raw_t);
                let finished = raw_t >= 1.0;
                if finished {
                    self.phase = FlyoutAnimPhase::Hidden;
                    self.started_at = None;
                }
                FlyoutAnimSample {
                    opacity: 1.0 - e,
                    scale: 1.0 - 0.04 * e,
                    slide_y_px: e * 10.0 * scale_dpi * dir,
                    finished_closing: finished,
                }
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct LyricTransitionFrame {
    pub outgoing: Option<(String, f32, f32)>,
    pub incoming_alpha: f32,
    pub incoming_dy_dip: f32,
    pub incoming_scale: f32,
    pub animating: bool,
}

#[derive(Debug, Clone)]
pub struct LyricLineTransition {
    track_key: String,
    current_idx: Option<usize>,
    current_text: String,
    outgoing_text: Option<String>,
    started_at: Option<Instant>,
    duration: Duration,
    spring: SpringConfig,
}

impl Default for LyricLineTransition {
    fn default() -> Self {
        Self {
            track_key: String::new(),
            current_idx: None,
            current_text: String::new(),
            outgoing_text: None,
            started_at: None,
            duration: Duration::from_millis(380),
            spring: SpringConfig::from_visual_duration(0.28, 0.18),
        }
    }
}

impl LyricLineTransition {
    /// Updates transition state for the active track & line. Returns `true` if a new transition started.
    pub fn update(
        &mut self,
        track_key: &str,
        active_idx: Option<usize>,
        active_text: Option<&str>,
        now: Instant,
    ) -> bool {
        if self.track_key != track_key {
            self.track_key = track_key.to_string();
            self.current_idx = active_idx;
            self.current_text = active_text.unwrap_or("").to_string();
            self.outgoing_text = None;
            self.started_at = None;
            return false;
        }

        let next_text = active_text.unwrap_or("");
        if active_idx == self.current_idx && next_text == self.current_text {
            return false;
        }

        // Cross-fade & slide outgoing line upward while incoming line glides in from below.
        if !self.current_text.trim().is_empty() {
            self.outgoing_text = Some(self.current_text.clone());
        } else {
            self.outgoing_text = None;
        }
        self.current_idx = active_idx;
        self.current_text = next_text.to_string();
        self.started_at = Some(now);
        true
    }

    pub fn is_animating(&self, now: Instant) -> bool {
        self.started_at
            .map(|s| now.saturating_duration_since(s) < self.duration)
            .unwrap_or(false)
    }

    pub fn sample(&mut self, now: Instant) -> LyricTransitionFrame {
        let Some(start) = self.started_at else {
            return LyricTransitionFrame {
                outgoing: None,
                incoming_alpha: 1.0,
                incoming_dy_dip: 0.0,
                incoming_scale: 1.0,
                animating: false,
            };
        };

        let elapsed = now.saturating_duration_since(start).as_secs_f32();
        let total = self.duration.as_secs_f32().max(0.001);
        if elapsed >= total {
            self.outgoing_text = None;
            self.started_at = None;
            return LyricTransitionFrame {
                outgoing: None,
                incoming_alpha: 1.0,
                incoming_dy_dip: 0.0,
                incoming_scale: 1.0,
                animating: false,
            };
        }

        let (sp, _) = solve_spring_step(0.0, 0.0, 1.0, self.spring, elapsed);
        let out_e = ease_out_cubic((elapsed / 0.24).clamp(0.0, 1.0));
        let in_alpha = ease_out_cubic((elapsed / 0.22).clamp(0.0, 1.0));
        let outgoing = if out_e < 1.0 {
            self.outgoing_text
                .as_ref()
                .map(|txt| (txt.clone(), 1.0 - out_e, -out_e * 8.0))
        } else {
            None
        };

        LyricTransitionFrame {
            outgoing,
            incoming_alpha: in_alpha,
            incoming_dy_dip: (1.0 - sp) * 10.0,
            incoming_scale: 0.97 + 0.03 * sp,
            animating: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flyout_animation_eases_open_and_close() {
        let rect = Rect { left: 100, top: 500, right: 460, bottom: 940 };
        let t0 = Instant::now();
        let mut anim = FlyoutAnimation::default();

        anim.start_open(rect, true, t0);
        let s0 = anim.sample(t0, 1.0);
        assert_eq!(s0.opacity, 0.0);
        assert!((s0.scale - 0.95).abs() < 1e-4);
        assert!(s0.slide_y_px > 13.0);

        let mid = anim.sample(t0 + Duration::from_millis(105), 1.0);
        assert!(mid.opacity > 0.5 && mid.opacity < 1.0);
        assert!(mid.scale > 0.97 && mid.scale < 1.0);

        let done_open = anim.sample(t0 + Duration::from_millis(250), 1.0);
        assert_eq!(done_open.opacity, 1.0);
        assert_eq!(done_open.scale, 1.0);
        assert_eq!(done_open.slide_y_px, 0.0);
        assert!(!anim.is_animating());

        // Close animation
        let tc = t0 + Duration::from_millis(500);
        anim.start_close(tc);
        let cmid = anim.sample(tc + Duration::from_millis(70), 1.0);
        assert!(cmid.opacity > 0.0 && cmid.opacity < 1.0);
        assert!(!cmid.finished_closing);

        let cdone = anim.sample(tc + Duration::from_millis(200), 1.0);
        assert!(cdone.finished_closing);
        assert_eq!(anim.phase, FlyoutAnimPhase::Hidden);
    }

    #[test]
    fn lyric_transition_slides_outgoing_up_and_resets_on_track_change() {
        let t0 = Instant::now();
        let mut tr = LyricLineTransition::default();

        assert!(!tr.update("song_a", Some(0), Some("First line"), t0));
        assert!(tr.update("song_a", Some(1), Some("Second line"), t0 + Duration::from_secs(2)));

        let mid = tr.sample(t0 + Duration::from_millis(2130));
        assert!(mid.animating);
        let (out_txt, out_a, out_dy) = mid.outgoing.expect("outgoing line");
        assert_eq!(out_txt, "First line");
        assert!(out_a > 0.0 && out_a < 1.0);
        assert!(out_dy < 0.0); // slides gently upward
        assert!(mid.incoming_dy_dip > 0.0); // glides in from below

        let settled = tr.sample(t0 + Duration::from_millis(2400));
        assert!(!settled.animating);
        assert!(settled.outgoing.is_none());
        assert_eq!(settled.incoming_alpha, 1.0);

        // Changing track resets immediately with no cross-fade
        assert!(!tr.update("song_b", Some(0), Some("New track line"), t0 + Duration::from_secs(4)));
        assert!(tr.sample(t0 + Duration::from_secs(4)).outgoing.is_none());
    }

    #[test]
    fn cubic_polynomial_coeffs_match_ease_curves() {
        let eval = |(c0, c1, c2, c3): (f32, f32, f32, f32), t: f32| {
            c0 + c1 * t + c2 * t * t + c3 * t * t * t
        };
        let dur = 0.20f32;
        let out_c = cubic_ease_out_coeffs(0.95, 1.0, dur);
        assert!((eval(out_c, 0.0) - 0.95).abs() < 1e-5);
        assert!((eval(out_c, dur) - 1.0).abs() < 1e-5);
        let expected_mid_out = 0.95 + 0.05 * ease_out_cubic(0.5);
        assert!((eval(out_c, dur * 0.5) - expected_mid_out).abs() < 1e-5);

        let in_c = cubic_ease_in_coeffs(1.0, 0.0, dur);
        assert!((eval(in_c, 0.0) - 1.0).abs() < 1e-5);
        assert!((eval(in_c, dur) - 0.0).abs() < 1e-5);
        let expected_mid_in = 1.0 - ease_in_cubic(0.5);
        assert!((eval(in_c, dur * 0.5) - expected_mid_in).abs() < 1e-5);
    }

    #[test]
    fn spring_config_bounce_modes_behave_physically() {
        // Positive bounce: underdamped overshoot > 1.0
        let bouncy = SpringConfig::from_visual_duration(0.28, 0.30);
        let mut max_x = 0.0f32;
        for i in 1..=60 {
            let (x, _) = solve_spring_step(0.0, 0.0, 1.0, bouncy, i as f32 * 0.01);
            if x > max_x {
                max_x = x;
            }
        }
        assert!(max_x > 1.03, "expected overshoot > 1.03, got {max_x}");

        // Zero bounce: critically damped, no meaningful overshoot
        let crit = SpringConfig::from_visual_duration(0.28, 0.0);
        let mut max_crit = 0.0f32;
        for i in 1..=60 {
            let (x, _) = solve_spring_step(0.0, 0.0, 1.0, crit, i as f32 * 0.01);
            if x > max_crit {
                max_crit = x;
            }
        }
        assert!(max_crit <= 1.001, "expected no overshoot, got {max_crit}");

        // Negative bounce: overdamped, slower smooth approach, no overshoot
        let over = SpringConfig::from_visual_duration(0.28, -0.45);
        let (x_over, _) = solve_spring_step(0.0, 0.0, 1.0, over, 0.28);
        assert!(x_over > 0.5 && x_over < 1.001);
    }

    #[test]
    fn spring_value_preserves_momentum_on_interruption_and_settles() {
        let mut sv = SpringValue::new(0.0, SpringConfig::snappy());
        sv.set_target(1.0);
        for _ in 0..4 {
            sv.step(1.0 / 60.0);
        }
        let v_before = sv.velocity;
        assert!(v_before > 0.1);

        // Interrupt mid-flight to a new target
        sv.set_target(0.2);
        assert_eq!(sv.velocity, v_before, "velocity must be preserved on retarget");

        for _ in 0..120 {
            sv.step(1.0 / 60.0);
        }
        assert!(!sv.is_animating());
        assert_eq!(sv.value, 0.2);
        assert_eq!(sv.velocity, 0.0);
    }

    #[test]
    fn spring_rect_glides_and_settles() {
        let mut sr = SpringRect::new(SpringConfig::snappy());
        let a = D2D_RECT_F { left: 10.0, top: 20.0, right: 90.0, bottom: 52.0 };
        let b = D2D_RECT_F { left: 110.0, top: 20.0, right: 200.0, bottom: 52.0 };
        sr.set_target(a);
        assert_eq!(sr.current().left, 10.0);
        assert!(!sr.is_animating());

        sr.set_target(b);
        assert!(sr.is_animating());
        sr.step(0.05);
        assert!(sr.current().left > 10.0);
        for _ in 0..120 {
            sr.step(1.0 / 60.0);
        }
        assert!(!sr.is_animating());
        assert_eq!(sr.current().left, 110.0);
        assert_eq!(sr.current().right, 200.0);
    }

    #[test]
    fn inertia_scroll_flings_and_rubber_bands() {
        let mut sc = InertiaScroll::default();
        sc.set_bounds(0.0, 200.0);
        let t0 = Instant::now();

        // Flick right (scrolling forward)
        sc.begin_drag(100.0, t0);
        sc.drag_move(70.0, t0 + Duration::from_millis(16));
        sc.end_drag();
        assert!(sc.velocity > 100.0);
        let pos_release = sc.position;
        for _ in 0..10 {
            sc.step(1.0 / 60.0);
        }
        assert!(sc.position > pos_release);

        // Drag past left bound -> rubber-band resistance and return to 0.0
        let t1 = t0 + Duration::from_secs(1);
        sc.position = 0.0;
        sc.begin_drag(100.0, t1);
        sc.drag_move(200.0, t1 + Duration::from_millis(16));
        assert!(sc.position < 0.0 && sc.position > -100.0);
        sc.end_drag();
        for _ in 0..120 {
            sc.step(1.0 / 60.0);
        }
        assert!(!sc.is_animating());
        assert!((sc.position - 0.0).abs() < 0.4);
    }

    #[test]
    fn stagger_wave_delays_items_and_finishes() {
        let mut wave = StaggerWave::new(0.04, SpringConfig::gentle());
        let t0 = Instant::now();
        wave.trigger(t0);
        assert!(wave.is_animating(4, t0));

        let (p0, a0) = wave.sample(0, t0 + Duration::from_millis(30));
        let (p2, a2) = wave.sample(2, t0 + Duration::from_millis(30));
        assert!(p0 > 0.0 && a0 > 0.0);
        assert_eq!(p2, 0.0);
        assert_eq!(a2, 0.0);

        let later = t0 + Duration::from_millis(1200);
        assert!(!wave.is_animating(4, later));
        assert_eq!(wave.sample(3, later), (1.0, 1.0));
    }

    #[test]
    fn dcomp_spring_segments_match_endpoints_and_c1_continuity() {
        let cfg = SpringConfig::popup_open();
        let dur = 0.54f32;
        let seg_n = 16;
        let segs = build_dcomp_spring_segments(0.86, 1.0, cfg, dur, seg_n);
        assert_eq!(segs.len(), seg_n);
        let h = dur / seg_n as f32;
        let eval_p = |c0: f32, c1: f32, c2: f32, c3: f32, t: f32| {
            c0 + c1 * t + c2 * t * t + c3 * t * t * t
        };
        let eval_v = |c1: f32, c2: f32, c3: f32, t: f32| c1 + 2.0 * c2 * t + 3.0 * c3 * t * t;

        assert!((segs[0].1 - 0.86).abs() < 1e-5);
        for i in 0..segs.len() - 1 {
            let (_, c0, c1, c2, c3) = segs[i];
            let (_, n0, n1, _, _) = segs[i + 1];
            assert!((eval_p(c0, c1, c2, c3, h) - n0).abs() < 1e-4);
            assert!((eval_v(c1, c2, c3, h) - n1).abs() < 1e-3);
        }
        let (_, lc0, lc1, lc2, lc3) = *segs.last().unwrap();
        let (expected_end, _) = solve_spring_step(0.86, 0.0, 1.0, cfg, dur);
        assert!((eval_p(lc0, lc1, lc2, lc3, h) - expected_end).abs() < 1e-4);
    }

    #[test]
    fn popup_open_spring_has_controlled_lively_overshoot() {
        let cfg = SpringConfig::popup_open();
        let mut peak = 0.0f32;
        for i in 1..=54 {
            let (x, _) = solve_spring_step(0.0, 0.0, 1.0, cfg, i as f32 * 0.01);
            if x > peak {
                peak = x;
            }
        }
        assert!(
            (1.04..=1.12).contains(&peak),
            "expected controlled popup overshoot in 1.04..=1.12, got {peak}"
        );
        let (end_x, _) = solve_spring_step(0.0, 0.0, 1.0, cfg, 0.54);
        assert!(
            (end_x - 1.0).abs() < 0.015,
            "expected popup spring settled near 1.0 at 0.54s, got {end_x}"
        );
    }

    #[test]
    fn manim_rate_functions_and_ola_retarget_behave_smoothly() {
        assert_eq!(smooth_step(-0.5), 0.0);
        assert_eq!(smooth_step(0.0), 0.0);
        assert!((smooth_step(0.5) - 0.5).abs() < 1e-5);
        assert_eq!(smooth_step(1.0), 1.0);
        assert_eq!(smooth_step(1.5), 1.0);

        assert_eq!(there_and_back(0.0), 0.0);
        assert!((there_and_back(0.5) - 1.0).abs() < 1e-5);
        assert_eq!(there_and_back(1.0), 0.0);

        let mut sp = SpringValue::new(0.0, SpringConfig::snappy());
        sp.retarget_with_impulse(1.0, 2.0);
        assert_eq!(sp.target, 1.0);
        assert!((sp.velocity - 2.0).abs() < 1e-5);
        sp.step(0.016);
        assert!(sp.value > 0.0);
    }
}
