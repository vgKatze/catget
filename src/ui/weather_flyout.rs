use crate::app::AppState;
use crate::config::{Language, WeatherProvider};
use crate::i18n;
use crate::platform::flyout::{FLYOUT_CORNER_RADIUS, FLYOUT_SHADOW_PAD_DIP};
use crate::platform::theme::{
    ResolvedTheme, ThemePalette, FLUENT_CARD_RADIUS, FLUENT_CONTROL_RADIUS,
};
use crate::ui::animation::{
    mul_matrix3x2, scale_around_matrix, InertiaScroll, SpringConfig, SpringRect, SpringValue,
    StaggerWave,
};
use crate::ui::icons::{
    draw_aqi_icon_cached, draw_chevron_left_cached, draw_chevron_right_cached,
    draw_droplet_icon_cached, draw_fluent_locate_icon_cached, draw_fluent_shield_icon_cached,
    draw_location_pin_icon_cached, draw_pressure_icon_cached, draw_search_icon_cached,
    draw_sun_horizon_icon_cached, draw_uv_icon_cached, draw_weather_condition_cached,
    draw_wind_icon_cached,
};
use crate::ui::fluent_surface::{
    capsule_radius, draw_card_press_flash_cached, draw_click_ripple_cached,
    draw_liquid_glass_rect_cached,
};
use crate::ui::renderer::{D2DCache, GraphicsContext, WidgetSurface};
use crate::ui::weather_backdrop;
use crate::ui::weather_details::{
    draw_chevron_right, draw_segmented_scale_bar, draw_solar_arc, render_detail_screen,
    DetailRenderCtx,
};
use crate::weather::types::{
    aqi_category_loc, compute_solar_progress, format_hhmm, format_short_day_label_loc,
    pressure_trend_loc, uv_risk_label_loc, wind_compass_label_loc, wmo_description_loc,
    wmo_to_condition, CitySuggestion, WeatherCondition,
};
#[cfg(test)]
use crate::weather::types::WeatherData;
use anyhow::Result;
use std::cell::RefCell;
use std::collections::HashMap;
use std::mem::ManuallyDrop;
use std::time::Instant;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_BEZIER_SEGMENT, D2D1_COLOR_F, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN,
    D2D1_GRADIENT_STOP, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1DeviceContext, ID2D1PathGeometry, ID2D1RenderTarget, ID2D1SolidColorBrush,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE,
    D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_WEIGHT_LIGHT, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum WeatherScreen {
    #[default]
    Overview,
    DailyForecast,
    Precipitation,
    Wind,
    AirQuality,
    Humidity,
    SunriseSunset,
    UvIndex,
    Pressure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WeatherFlyoutAction {
    ToggleCityEdit,
    FocusCityInput,
    SelectCitySuggestion(usize),
    RequestAutoLocation,
    DisableAutoLocation,
    ConfirmLocationConsent,
    DismissLocationConsent,
    ConsumeModalBody,
    OpenDetail(WeatherScreen),
    NavigateBack,
    SelectDailyDay(usize),
    HourlyScrollLeft,
    HourlyScrollRight,
}

#[derive(Debug, Clone, Copy)]
struct ClickFeedback {
    rect: D2D_RECT_F,
    radius: f32,
    progress: f32,
    inner_flash: bool,
    in_scroll_area: bool,
}

pub struct WeatherFlyoutState {
    pub opens_above: bool,
    pub hovered_action: Option<WeatherFlyoutAction>,
    pub pressed_action: Option<WeatherFlyoutAction>,
    pub cursor_pos: Option<(f32, f32)>,
    pub hit_targets: Vec<(D2D_RECT_F, WeatherFlyoutAction)>,
    pub editing_city: bool,
    pub city_input: String,
    pub city_suggestions: Vec<CitySuggestion>,
    pub city_search_loading: bool,
    pub selected_suggestion: Option<usize>,
    pub show_location_prompt: bool,
    pub locating: bool,
    pub location_error: Option<String>,
    pub screen: WeatherScreen,
    pub prev_screen: WeatherScreen,
    pub slide_forward: bool,
    /// `0.0 -> 1.0` spring progress during horizontal screen transitions (`1.0` = settled).
    pub slide_progress: f32,
    pub screen_slide: SpringValue,
    pub open_stagger: StaggerWave,
    pub selected_day: usize,
    pub overview_scroll_y: f32,
    pub overview_scroll_target: f32,
    pub overview_max_scroll: f32,
    overview_scroll_spring: SpringValue,
    pub detail_scroll_y: f32,
    pub detail_scroll_target: f32,
    pub detail_max_scroll: f32,
    detail_scroll_spring: SpringValue,
    pub hourly_scroll_x: f32,
    pub hourly_scroll_target: f32,
    pub hourly_max_scroll: f32,
    pub hourly_strip_rect: D2D_RECT_F,
    pub dragging_hourly: Option<(f32, f32)>, // legacy flag synced with hourly_inertia.dragging
    pub hourly_inertia: InertiaScroll,
    action_scales: HashMap<WeatherFlyoutAction, SpringValue>,
    daily_pill: SpringRect,
    city_dropdown_anim: SpringValue,
    location_prompt_anim: SpringValue,
    search_open_anim: SpringValue,
    click_ripple: Option<ClickFeedback>,
    cached_curve_key: (String, usize, i32),
    cached_curve_geo: Option<ID2D1PathGeometry>,
    cached_curve_pts: Vec<(f32, f32)>,
}

impl Default for WeatherFlyoutState {
    fn default() -> Self {
        Self {
            opens_above: true,
            hovered_action: None,
            pressed_action: None,
            cursor_pos: None,
            hit_targets: Vec::new(),
            editing_city: false,
            city_input: String::new(),
            city_suggestions: Vec::new(),
            city_search_loading: false,
            selected_suggestion: None,
            show_location_prompt: false,
            locating: false,
            location_error: None,
            screen: WeatherScreen::Overview,
            prev_screen: WeatherScreen::Overview,
            slide_forward: true,
            slide_progress: 1.0,
            screen_slide: SpringValue::new(1.0, SpringConfig::from_visual_duration(0.34, 0.14)),
            open_stagger: StaggerWave::new(0.028, SpringConfig::gentle()),
            selected_day: 0,
            overview_scroll_y: 0.0,
            overview_scroll_target: 0.0,
            overview_max_scroll: 0.0,
            overview_scroll_spring: SpringValue::new(0.0, SpringConfig::scroll()),
            detail_scroll_y: 0.0,
            detail_scroll_target: 0.0,
            detail_max_scroll: 0.0,
            detail_scroll_spring: SpringValue::new(0.0, SpringConfig::scroll()),
            hourly_scroll_x: 0.0,
            hourly_scroll_target: 0.0,
            hourly_max_scroll: 0.0,
            hourly_strip_rect: D2D_RECT_F::default(),
            dragging_hourly: None,
            hourly_inertia: InertiaScroll::default(),
            action_scales: HashMap::new(),
            daily_pill: SpringRect::new(SpringConfig::snappy()),
            city_dropdown_anim: SpringValue::new(0.0, SpringConfig::popup_open()),
            location_prompt_anim: SpringValue::new(0.0, SpringConfig::popup_open()),
            search_open_anim: SpringValue::new(0.0, SpringConfig::snappy()),
            click_ripple: None,
            cached_curve_key: (String::new(), 0, 0),
            cached_curve_geo: None,
            cached_curve_pts: Vec::new(),
        }
    }
}

impl WeatherFlyoutState {
    pub fn on_pointer_move(&mut self, _x_dip: f32, _y_dip: f32, _w: f32) {}

    pub fn on_pointer_down(&mut self, _x_dip: f32, _y_dip: f32) {}

    pub fn on_pointer_up(&mut self) {}

    pub fn is_animating(&self, now: Instant) -> bool {
        self.screen_slide.is_animating()
            || self.open_stagger.is_animating(7, now)
            || self.hourly_inertia.is_animating()
            || self.overview_scroll_spring.is_animating()
            || self.detail_scroll_spring.is_animating()
            || self.daily_pill.is_animating()
            || self.city_dropdown_anim.is_animating()
            || self.location_prompt_anim.is_animating()
            || self.search_open_anim.is_animating()
            || self.click_ripple.is_some()
            || self.action_scales.values().any(|s| s.is_animating())
    }

    pub fn trigger_click(&mut self, action: WeatherFlyoutAction) {
        let sp = self
            .action_scales
            .entry(action)
            .or_insert_with(|| SpringValue::new(1.0, SpringConfig::micro()));
        sp.impulse(2.2);

        // Navigation actions immediately slide screens — static ripples look detached mid-transition.
        if matches!(
            action,
            WeatherFlyoutAction::OpenDetail(_) | WeatherFlyoutAction::NavigateBack
                | WeatherFlyoutAction::ConsumeModalBody
                | WeatherFlyoutAction::FocusCityInput
        ) {
            self.click_ripple = None;
            return;
        }

        if let Some((rect, _)) = self.hit_targets.iter().rev().find(|(_, a)| *a == action) {
            let w = (rect.right - rect.left).max(1.0);
            let h = (rect.bottom - rect.top).max(1.0);
            let (radius, inner_flash, in_scroll_area) = match action {
                WeatherFlyoutAction::SelectDailyDay(_) => (8.0, true, true),
                WeatherFlyoutAction::SelectCitySuggestion(_) => (10.0, true, false),
                _ => (capsule_radius(w, h), false, false),
            };
            self.click_ripple = Some(ClickFeedback {
                rect: *rect,
                radius,
                progress: 0.0,
                inner_flash,
                in_scroll_area,
            });
        }
    }

    pub fn action_scale(&self, action: WeatherFlyoutAction) -> f32 {
        self.action_scales
            .get(&action)
            .map(|s| s.value)
            .unwrap_or(1.0)
    }

    fn step_action_scale(
        &mut self,
        action: WeatherFlyoutAction,
        hover_scale: f32,
        tap_scale: f32,
        dt: f32,
    ) -> f32 {
        let target = if self.pressed_action == Some(action) {
            tap_scale
        } else if self.hovered_action == Some(action) {
            hover_scale
        } else {
            1.0
        };
        // Zero-allocation steady state: avoid inserting entries for untouched actions at rest.
        if (target - 1.0).abs() < 1e-4 && !self.action_scales.contains_key(&action) {
            return 1.0;
        }
        let sp = self
            .action_scales
            .entry(action)
            .or_insert_with(|| SpringValue::new(1.0, SpringConfig::micro()));
        sp.set_target(target);
        sp.step(dt);
        sp.value.clamp(0.82, 1.18)
    }

    pub fn begin_hourly_drag(&mut self, x_dip: f32, now: Instant) {
        self.hourly_inertia.set_bounds(0.0, self.hourly_max_scroll);
        self.hourly_inertia.begin_drag(x_dip, now);
        self.dragging_hourly = Some((x_dip, self.hourly_inertia.position));
    }

    pub fn move_hourly_drag(&mut self, x_dip: f32, now: Instant) {
        self.hourly_inertia.drag_move(x_dip, now);
        self.hourly_scroll_x = self.hourly_inertia.position;
        self.hourly_scroll_target = self.hourly_inertia.position;
    }

    pub fn end_hourly_drag(&mut self) -> bool {
        let was_dragging = self.hourly_inertia.dragging || self.dragging_hourly.is_some();
        self.hourly_inertia.end_drag();
        self.dragging_hourly = None;
        was_dragging
    }

    pub fn hit_test(&self, x_dip: f32, y_dip: f32) -> Option<WeatherFlyoutAction> {
        // Reverse iteration ensures sticky header controls take priority over scrolled cards.
        for (rect, action) in self.hit_targets.iter().rev() {
            if x_dip >= rect.left && x_dip <= rect.right && y_dip >= rect.top && y_dip <= rect.bottom
            {
                return Some(*action);
            }
        }
        None
    }

    pub fn push_screen(&mut self, target: WeatherScreen) {
        if target == self.screen || target == WeatherScreen::Overview {
            return;
        }
        self.cancel_edit();
        self.hovered_action = None;
        self.pressed_action = None;
        self.click_ripple = None;
        self.prev_screen = self.screen;
        self.screen = target;
        self.slide_forward = true;
        self.slide_progress = 0.0;
        self.screen_slide.snap(0.0);
        self.screen_slide.set_target(1.0);
        self.detail_scroll_y = 0.0;
        self.detail_scroll_target = 0.0;
        self.detail_scroll_spring.snap(0.0);
        self.detail_max_scroll = 0.0;
    }

    pub fn pop_screen(&mut self) -> bool {
        if self.screen == WeatherScreen::Overview {
            return false;
        }
        self.hovered_action = None;
        self.pressed_action = None;
        self.click_ripple = None;
        self.prev_screen = self.screen;
        self.screen = WeatherScreen::Overview;
        self.slide_forward = false;
        self.slide_progress = 0.0;
        self.screen_slide.snap(0.0);
        self.screen_slide.set_target(1.0);
        true
    }

    pub fn reset_to_overview(&mut self) {
        self.hovered_action = None;
        self.pressed_action = None;
        self.cursor_pos = None;
        self.dragging_hourly = None;
        self.hourly_inertia.reset();
        self.show_location_prompt = false;
        self.location_prompt_anim.snap(0.0);
        self.city_dropdown_anim.snap(0.0);
        self.search_open_anim.snap(0.0);
        self.click_ripple = None;
        self.cancel_edit();
        self.screen = WeatherScreen::Overview;
        self.prev_screen = WeatherScreen::Overview;
        self.slide_progress = 1.0;
        self.screen_slide.snap(1.0);
        self.overview_scroll_y = 0.0;
        self.overview_scroll_target = 0.0;
        self.overview_scroll_spring.snap(0.0);
        self.detail_scroll_y = 0.0;
        self.detail_scroll_target = 0.0;
        self.detail_scroll_spring.snap(0.0);
        self.hourly_scroll_x = 0.0;
        self.hourly_scroll_target = 0.0;
    }

    pub fn scroll_hourly_by(&mut self, delta_px: f32) {
        self.hourly_inertia.set_bounds(0.0, self.hourly_max_scroll);
        self.hourly_inertia.nudge(delta_px);
        self.hourly_scroll_target = (self.hourly_scroll_target + delta_px).clamp(0.0, self.hourly_max_scroll);
    }

    pub fn is_point_in_hourly_strip(&self, x_dip: f32, y_dip: f32) -> bool {
        let r = self.hourly_strip_rect;
        r.right > r.left && x_dip >= r.left && x_dip <= r.right && y_dip >= r.top && y_dip <= r.bottom
    }

    pub fn is_transitioning(&self) -> bool {
        self.screen_slide.is_animating() || self.slide_progress < 0.999
    }

    pub fn on_mouse_wheel(&mut self, delta: i16) {
        let step = -(delta as f32 / 120.0) * 56.0;
        if self.screen == WeatherScreen::Overview {
            self.overview_scroll_target =
                (self.overview_scroll_target + step).clamp(0.0, self.overview_max_scroll);
            self.overview_scroll_spring
                .set_target(self.overview_scroll_target);
        } else {
            self.detail_scroll_target =
                (self.detail_scroll_target + step).clamp(0.0, self.detail_max_scroll);
            self.detail_scroll_spring
                .set_target(self.detail_scroll_target);
        }
    }

    pub fn start_city_edit(&mut self, current_city: &str) {
        self.editing_city = true;
        self.city_input = current_city.to_string();
        self.selected_suggestion = None;
    }

    pub fn cancel_edit(&mut self) {
        self.editing_city = false;
        self.city_input.clear();
        self.city_suggestions.clear();
        self.city_search_loading = false;
        self.selected_suggestion = None;
        self.location_error = None;
    }

    pub fn push_char(&mut self, ch: char) {
        if self.editing_city && !ch.is_control() && self.city_input.chars().count() < 48 {
            self.city_input.push(ch);
            self.selected_suggestion = None;
        }
    }

    pub fn backspace(&mut self) {
        if self.editing_city {
            self.city_input.pop();
            self.selected_suggestion = None;
        }
    }

    pub fn move_suggestion(&mut self, delta: i32) {
        let len = self.city_suggestions.len();
        if len == 0 {
            self.selected_suggestion = None;
            return;
        }
        let next = match self.selected_suggestion {
            None => {
                if delta >= 0 { 0 } else { len - 1 }
            }
            Some(i) => ((i as i32 + delta).rem_euclid(len as i32)) as usize,
        };
        self.selected_suggestion = Some(next);
    }

    pub fn take_submitted_city(&mut self) -> Option<String> {
        if !self.editing_city {
            return None;
        }
        let trimmed = self.city_input.trim().to_string();
        self.cancel_edit();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    }
}

/// Returns a rich Apple Weather iOS 26 3-stop atmospheric sky gradient (`[top, mid, bottom]`)
/// for a given weather condition and time of day.
#[allow(dead_code)]
#[cfg(test)]
pub fn sky_gradient_for_condition(
    condition: WeatherCondition,
    backdrop_supported: bool,
) -> [D2D1_COLOR_F; 3] {
    let a = if backdrop_supported {
        match condition {
            WeatherCondition::ClearDay | WeatherCondition::PartlyCloudyDay => 0.56,
            WeatherCondition::Cloudy
            | WeatherCondition::Fog
            | WeatherCondition::Drizzle
            | WeatherCondition::Rain
            | WeatherCondition::Snow => 0.60,
            WeatherCondition::ClearNight
            | WeatherCondition::PartlyCloudyNight
            | WeatherCondition::Thunderstorm => 0.64,
        }
    } else {
        1.0
    };
    let c = |r: f32, g: f32, b: f32| D2D1_COLOR_F { r, g, b, a };
    match condition {
        WeatherCondition::ClearDay => [
            c(0.08, 0.34, 0.72),
            c(0.18, 0.50, 0.84),
            c(0.35, 0.66, 0.92),
        ],
        WeatherCondition::ClearNight => [
            c(0.03, 0.06, 0.16),
            c(0.06, 0.11, 0.27),
            c(0.12, 0.19, 0.39),
        ],
        WeatherCondition::PartlyCloudyDay => [
            c(0.15, 0.38, 0.66),
            c(0.26, 0.50, 0.76),
            c(0.42, 0.63, 0.82),
        ],
        WeatherCondition::PartlyCloudyNight => [
            c(0.05, 0.09, 0.21),
            c(0.10, 0.16, 0.31),
            c(0.18, 0.26, 0.42),
        ],
        WeatherCondition::Cloudy => [
            c(0.20, 0.27, 0.38),
            c(0.29, 0.37, 0.49),
            c(0.39, 0.48, 0.59),
        ],
        WeatherCondition::Fog => [
            c(0.23, 0.30, 0.37),
            c(0.34, 0.42, 0.49),
            c(0.46, 0.53, 0.59),
        ],
        WeatherCondition::Drizzle => [
            c(0.14, 0.23, 0.36),
            c(0.22, 0.33, 0.48),
            c(0.32, 0.44, 0.58),
        ],
        WeatherCondition::Rain => [
            c(0.08, 0.15, 0.28),
            c(0.14, 0.24, 0.40),
            c(0.21, 0.33, 0.50),
        ],
        WeatherCondition::Snow => [
            c(0.21, 0.32, 0.47),
            c(0.33, 0.46, 0.62),
            c(0.46, 0.59, 0.75),
        ],
        WeatherCondition::Thunderstorm => [
            c(0.06, 0.08, 0.18),
            c(0.11, 0.14, 0.28),
            c(0.18, 0.22, 0.38),
        ],
    }
}

/// Returns `(col_w, max_scroll_x)` for the horizontally scrollable 12-hour forecast strip.
/// Uses `5.5` visible columns so the 6th hour peeks in as a natural scroll cue.
pub fn compute_hourly_strip_metrics(item_count: usize, viewport_w: f32) -> (f32, f32) {
    let vp = viewport_w.max(1.0);
    if item_count == 0 {
        return (vp, 0.0);
    }
    let visible_cols = 5.5f32;
    let col_w = if item_count <= 5 {
        vp / item_count as f32
    } else {
        vp / visible_cols
    };
    let content_w = col_w * item_count as f32;
    (col_w, (content_w - vp).max(0.0))
}

/// Builds a concise 1-sentence daily summary from current weather + daily/hourly forecast.
#[cfg(test)]
pub fn build_weather_summary(weather: &WeatherData) -> String {
    build_weather_summary_loc(weather, Language::En)
}

#[cfg(test)]
pub fn build_weather_summary_loc(weather: &WeatherData, lang: Language) -> String {
    let max_precip = weather
        .upcoming_hourly(6)
        .into_iter()
        .filter_map(|h| h.precip_prob)
        .max()
        .unwrap_or(0);

    match lang {
        Language::En => {
            let lead = match weather.condition {
                WeatherCondition::ClearDay => "Clear skies expected today.",
                WeatherCondition::ClearNight => "Clear skies tonight.",
                WeatherCondition::PartlyCloudyDay => "Partly cloudy skies through the day.",
                WeatherCondition::PartlyCloudyNight => "Partly cloudy skies tonight.",
                WeatherCondition::Cloudy => "Mostly cloudy skies today.",
                WeatherCondition::Fog => "Misty and foggy conditions nearby.",
                WeatherCondition::Drizzle => "Light drizzle possible over the coming hours.",
                WeatherCondition::Rain => "Rain expected over the coming hours.",
                WeatherCondition::Snow => "Snowfall expected in the area.",
                WeatherCondition::Thunderstorm => "Thunderstorms possible — stay weather aware.",
            };
            let precip_note = if max_precip >= 40
                && !matches!(
                    weather.condition,
                    WeatherCondition::Rain | WeatherCondition::Snow | WeatherCondition::Thunderstorm
                )
            {
                format!(" Up to {max_precip}% rain chance.")
            } else if max_precip >= 60 {
                format!(" Precip chance up to {max_precip}%.")
            } else {
                String::new()
            };
            if let Some(today) = weather.daily.first() {
                format!(
                    "{lead}{precip_note} High of {}°, low of {}°.",
                    today.temp_max.round() as i32,
                    today.temp_min.round() as i32
                )
            } else {
                format!("{lead}{precip_note}")
            }
        }
        Language::Tr => {
            let lead = match weather.condition {
                WeatherCondition::ClearDay => "Bugün gökyüzünün açık olması bekleniyor.",
                WeatherCondition::ClearNight => "Bu gece açık bir gökyüzü bekleniyor.",
                WeatherCondition::PartlyCloudyDay => "Gün boyunca parçalı bulutlu bir hava hakim.",
                WeatherCondition::PartlyCloudyNight => "Bu gece parçalı bulutlu olacak.",
                WeatherCondition::Cloudy => "Bugün çoğunlukla bulutlu bir hava bekleniyor.",
                WeatherCondition::Fog => "Çevrede sisli ve puslu koşullar etkili.",
                WeatherCondition::Drizzle => "Önümüzdeki saatlerde hafif çisenti görülebilir.",
                WeatherCondition::Rain => "Önümüzdeki saatlerde yağış bekleniyor.",
                WeatherCondition::Snow => "Bölgede kar yağışı bekleniyor.",
                WeatherCondition::Thunderstorm => "Gök gürültülü sağanak ihtimali var.",
            };
            let precip_note = if max_precip >= 40
                && !matches!(
                    weather.condition,
                    WeatherCondition::Rain | WeatherCondition::Snow | WeatherCondition::Thunderstorm
                )
            {
                format!(" Yağış ihtimali %{max_precip}'e kadar çıkıyor.")
            } else if max_precip >= 60 {
                format!(" Yağış olasılığı %{max_precip}.")
            } else {
                String::new()
            };
            if let Some(today) = weather.daily.first() {
                format!(
                    "{lead}{precip_note} En yüksek {}°, en düşük {}°.",
                    today.temp_max.round() as i32,
                    today.temp_min.round() as i32
                )
            } else {
                format!("{lead}{precip_note}")
            }
        }
    }
}

/// Maps hourly temperatures to screen Y coordinates inside `[y_top, y_bottom]`.
/// Higher temperatures sit closer to `y_top`. Flat series center cleanly.
pub fn compute_curve_points(
    temps: &[f32],
    xs: &[f32],
    y_top: f32,
    y_bottom: f32,
) -> Vec<(f32, f32)> {
    let n = temps.len().min(xs.len());
    if n == 0 {
        return Vec::new();
    }
    let min_t = temps[..n].iter().copied().fold(f32::INFINITY, f32::min);
    let max_t = temps[..n].iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let span = max_t - min_t;
    let mid_y = (y_top + y_bottom) * 0.5;
    (0..n)
        .map(|i| {
            let y = if span.abs() < 0.01 {
                mid_y
            } else {
                let norm = ((temps[i] - min_t) / span).clamp(0.0, 1.0);
                y_bottom - norm * (y_bottom - y_top)
            };
            (xs[i], y)
        })
        .collect()
}

/// Theme-aware icon palette so weather icons stay vivid on both Dark and Light frosted glass.
fn weather_icon_palette(theme: ResolvedTheme, windows_accent: (f32, f32, f32)) -> ThemePalette {
    let mut p = ThemePalette::for_theme_with_accent(theme, windows_accent);
    match theme {
        ResolvedTheme::Dark => {
            p.icon_sun = D2D1_COLOR_F { r: 1.0, g: 0.85, b: 0.34, a: 1.0 };
            p.icon_cloud = D2D1_COLOR_F { r: 0.96, g: 0.98, b: 1.0, a: 0.96 };
        }
        ResolvedTheme::Light => {
            p.icon_sun = D2D1_COLOR_F { r: 0.95, g: 0.55, b: 0.0, a: 1.0 };
            p.icon_cloud = D2D1_COLOR_F { r: 0.32, g: 0.40, b: 0.52, a: 0.94 };
        }
    }
    p
}

#[allow(clippy::too_many_arguments)]
pub fn render_weather_flyout_opt(
    gfx: &GraphicsContext,
    surface: &WidgetSurface,
    state: &AppState,
    flyout: &mut WeatherFlyoutState,
    backdrop_supported: bool,
    anim_time_secs: f32,
    dt_secs: f32,
    commit: bool,
) -> Result<bool> {
    flyout.hit_targets.clear();

    // Advance horizontal spring slide, smooth scroll springs, inertia, & micro-interaction springs.
    let now = Instant::now();
    let dt = dt_secs.clamp(0.0, 0.05);
    let mut scroll_settling = false;
    if flyout.screen_slide.step(dt) {
        scroll_settling = true;
    } else {
        flyout.prev_screen = flyout.screen;
    }
    flyout.slide_progress = flyout.screen_slide.value;

    flyout
        .overview_scroll_spring
        .set_target(flyout.overview_scroll_target);
    if flyout.overview_scroll_spring.step(dt) {
        scroll_settling = true;
    }
    flyout.overview_scroll_y = flyout.overview_scroll_spring.value;

    flyout
        .detail_scroll_spring
        .set_target(flyout.detail_scroll_target);
    if flyout.detail_scroll_spring.step(dt) {
        scroll_settling = true;
    }
    flyout.detail_scroll_y = flyout.detail_scroll_spring.value;

    if flyout.hourly_inertia.step(dt) {
        scroll_settling = true;
    }
    flyout.hourly_scroll_x = flyout.hourly_inertia.position;

    if flyout.daily_pill.step(dt) {
        scroll_settling = true;
    }

    flyout
        .city_dropdown_anim
        .set_target(if flyout.editing_city { 1.0 } else { 0.0 });
    if flyout.city_dropdown_anim.step(dt) {
        scroll_settling = true;
    }
    flyout
        .location_prompt_anim
        .set_target(if flyout.show_location_prompt { 1.0 } else { 0.0 });
    if flyout.location_prompt_anim.step(dt) {
        scroll_settling = true;
    }
    flyout
        .search_open_anim
        .set_target(if flyout.editing_city { 1.0 } else { 0.0 });
    if flyout.search_open_anim.step(dt) {
        scroll_settling = true;
    }
    if dt > 0.0 {
        if let Some(ref mut fb) = flyout.click_ripple {
            let dur = if fb.inner_flash { 0.22 } else { 0.26 };
            fb.progress += dt / dur;
            if fb.progress >= 1.0 {
                flyout.click_ripple = None;
            } else {
                scroll_settling = true;
            }
        }
    } else if flyout.click_ripple.is_some() {
        scroll_settling = true;
    }

    // Step tactile `whileHover` / `whileTap` scales for buttons and cards
    let header_btns = [
        WeatherFlyoutAction::ToggleCityEdit,
        WeatherFlyoutAction::NavigateBack,
        WeatherFlyoutAction::HourlyScrollLeft,
        WeatherFlyoutAction::HourlyScrollRight,
        WeatherFlyoutAction::RequestAutoLocation,
        WeatherFlyoutAction::DisableAutoLocation,
        WeatherFlyoutAction::ConfirmLocationConsent,
        WeatherFlyoutAction::DismissLocationConsent,
    ];
    for act in header_btns {
        flyout.step_action_scale(act, 1.08, 0.90, dt);
    }
    let detail_cards = [
        WeatherFlyoutAction::OpenDetail(WeatherScreen::DailyForecast),
        WeatherFlyoutAction::OpenDetail(WeatherScreen::Precipitation),
        WeatherFlyoutAction::OpenDetail(WeatherScreen::Wind),
        WeatherFlyoutAction::OpenDetail(WeatherScreen::AirQuality),
        WeatherFlyoutAction::OpenDetail(WeatherScreen::Humidity),
        WeatherFlyoutAction::OpenDetail(WeatherScreen::SunriseSunset),
        WeatherFlyoutAction::OpenDetail(WeatherScreen::UvIndex),
        WeatherFlyoutAction::OpenDetail(WeatherScreen::Pressure),
    ];
    for act in detail_cards {
        flyout.step_action_scale(act, 1.022, 0.97, dt);
    }
    if flyout.action_scales.values().any(|s| s.is_animating())
        || flyout.open_stagger.is_animating(7, now)
    {
        scroll_settling = true;
    }

    let ctx = &surface.d2d_context;
    let bleed = FLYOUT_SHADOW_PAD_DIP;
    let (sw, sh) = surface.size_dip();
    let w = (sw - 2.0 * bleed).max(1.0);
    let h = (sh - 2.0 * bleed).max(1.0);
    let is_dark = state.theme == ResolvedTheme::Dark;
    let cur_rect = D2D_RECT_F {
        left: 0.0,
        top: 0.0,
        right: w,
        bottom: h,
    };
    let cur_radius = FLYOUT_CORNER_RADIUS;

    let palette = ThemePalette::for_theme_with_accent(state.theme, state.windows_accent);
    let icon_palette = weather_icon_palette(state.theme, state.windows_accent);
    let base_tf = Matrix3x2::translation(bleed, bleed);
    let frame_rect = cur_rect;
    let card_fill = if backdrop_supported {
        palette.flyout_bg_acrylic
    } else {
        palette.flyout_bg_solid
    };
    let condition = state
        .weather
        .as_ref()
        .map(|w_data| w_data.condition)
        .unwrap_or(WeatherCondition::PartlyCloudyDay);
    let (surf_w_px, surf_h_px) = surface.size_px();
    let surf_dpi = ((surf_w_px as f32 / sw.max(1.0)) * 96.0).round().max(96.0) as u32;
    let prepared_bg = weather_backdrop::prepare_frame(
        ctx,
        &surface.cache,
        surf_w_px,
        surf_h_px,
        surf_dpi,
        w,
        h,
        bleed,
        condition,
        anim_time_secs,
        is_dark,
        card_fill,
    )
    .ok()
    .flatten();

    unsafe {
        ctx.BeginDraw();
        ctx.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        ctx.SetTransform(&Matrix3x2::identity());
        ctx.Clear(Some(&D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        }));
    }

    unsafe { ctx.SetTransform(&base_tf) };

    let _active_glass = if let Some(ref bg) = prepared_bg {
        let rr = D2D1_ROUNDED_RECT {
            rect: cur_rect,
            radiusX: cur_radius,
            radiusY: cur_radius,
        };
        unsafe {
            bg.scene_brush
                .SetTransform(&Matrix3x2::translation(-bleed, -bleed));
            ctx.FillRoundedRectangle(&rr, &bg.scene_brush);
        }
        draw_liquid_glass_rect_cached(
            ctx,
            Some(&surface.cache),
            cur_rect,
            cur_radius,
            None,
            Some(palette.flyout_border),
            true,
            0.0,
            None,
            is_dark,
        );
        Some(bg.activate())
    } else {
        draw_liquid_glass_rect_cached(
            ctx,
            Some(&surface.cache),
            cur_rect,
            cur_radius,
            Some(card_fill),
            Some(palette.flyout_border),
            true,
            0.0,
            None,
            is_dark,
        );
        None
    };

    let sliding = flyout.is_transitioning() && flyout.prev_screen != flyout.screen;
    if sliding {
        let clip_geo = surface
            .cache
            .borrow_mut()
            .rounded_clip_geo(ctx, w, h, FLYOUT_CORNER_RADIUS)?;
        let layer_params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: frame_rect,
            geometricMask: ManuallyDrop::new(Some(clip_geo.into())),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: 1.0,
            opacityBrush: ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        unsafe {
            ctx.PushLayer(&layer_params, None);
            drop(ManuallyDrop::into_inner(layer_params.geometricMask));
            drop(ManuallyDrop::into_inner(layer_params.opacityBrush));
        }

        let p = flyout.screen_slide.value;
        let p_clamp = p.clamp(0.0, 1.0);
        let dir = if flyout.slide_forward { 1.0 } else { -1.0 };
        let outgoing_x = -dir * w * 0.25 * p;
        let incoming_x = dir * w * (1.0 - p);

        // Outgoing screen recedes and fades out cleanly before the incoming card settles (zero ghosting).
        let out_alpha = (1.0 - p_clamp / 0.72).clamp(0.0, 1.0);
        if out_alpha > 0.01 {
            let out_scale = (1.0 - 0.05 * p_clamp).clamp(0.92, 1.0);
            let out_tf = scale_around_matrix(w * 0.5, h * 0.5, out_scale, outgoing_x, 0.0);
            let out_layer = D2D1_LAYER_PARAMETERS1 {
                contentBounds: frame_rect,
                geometricMask: ManuallyDrop::new(None),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: out_alpha,
                opacityBrush: ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            unsafe {
                ctx.PushLayer(&out_layer, None);
                ctx.SetTransform(&mul_matrix3x2(out_tf, base_tf));
            }
            let _ = render_single_screen(
                flyout.prev_screen,
                gfx,
                ctx,
                &surface.cache,
                w,
                h,
                state,
                flyout,
                &icon_palette,
                false,
                now,
            )?;
            unsafe {
                ctx.SetTransform(&base_tf);
                ctx.PopLayer();
                drop(ManuallyDrop::into_inner(out_layer.geometricMask));
                drop(ManuallyDrop::into_inner(out_layer.opacityBrush));
            }
        }

        // Incoming screen glides in with subtle spring overshoot.
        unsafe {
            ctx.SetTransform(&mul_matrix3x2(
                Matrix3x2::translation(incoming_x, 0.0),
                base_tf,
            ))
        };
        let max_s = render_single_screen(
            flyout.screen,
            gfx,
            ctx,
            &surface.cache,
            w,
            h,
            state,
            flyout,
            &icon_palette,
            false,
            now,
        )?;
        if flyout.screen == WeatherScreen::Overview {
            flyout.overview_max_scroll = max_s;
            flyout.overview_scroll_target = flyout.overview_scroll_target.min(max_s);
            flyout.overview_scroll_y = flyout.overview_scroll_y.min(max_s);
        } else {
            flyout.detail_max_scroll = max_s;
            flyout.detail_scroll_target = flyout.detail_scroll_target.min(max_s);
            flyout.detail_scroll_y = flyout.detail_scroll_y.min(max_s);
        }
        unsafe {
            ctx.SetTransform(&base_tf);
            ctx.PopLayer();
        }
    } else {
        let max_s = render_single_screen(
            flyout.screen,
            gfx,
            ctx,
            &surface.cache,
            w,
            h,
            state,
            flyout,
            &icon_palette,
            true,
            now,
        )?;
        if flyout.screen == WeatherScreen::Overview {
            flyout.overview_max_scroll = max_s;
            flyout.overview_scroll_target = flyout.overview_scroll_target.min(max_s);
            flyout.overview_scroll_y = flyout.overview_scroll_y.min(max_s);
        } else {
            flyout.detail_max_scroll = max_s;
            flyout.detail_scroll_target = flyout.detail_scroll_target.min(max_s);
            flyout.detail_scroll_y = flyout.detail_scroll_y.min(max_s);
        }
    }

    unsafe {
        ctx.SetTransform(&base_tf);
    }

    // Expanding tactile specular feedback — strictly clipped inside the flyout frame & never shown mid-slide.
    if !sliding {
        if let Some(fb) = flyout.click_ripple {
            let clip_rect = if fb.in_scroll_area {
                D2D_RECT_F {
                    left: 0.0,
                    top: 52.0,
                    right: w,
                    bottom: h - 18.0,
                }
            } else {
                frame_rect
            };
            unsafe {
                ctx.PushAxisAlignedClip(&clip_rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
            let ripple_tint = if is_dark {
                None
            } else {
                Some(rgba(0.08, 0.12, 0.22, 0.65))
            };
            if fb.inner_flash {
                draw_card_press_flash_cached(ctx, &surface.cache, fb.rect, fb.radius, fb.progress, ripple_tint);
            } else {
                draw_click_ripple_cached(ctx, &surface.cache, fb.rect, fb.radius, fb.progress, ripple_tint);
            }
            unsafe {
                ctx.PopAxisAlignedClip();
            }
        }
    }

    // Crisp 1px outer hairline border (Fluent 2 flyout card).
    draw_liquid_glass_rect_cached(
        ctx,
        Some(&surface.cache),
        cur_rect,
        cur_radius,
        None,
        Some(palette.flyout_border),
        true,
        0.0,
        None,
        is_dark,
    );

    unsafe {
        ctx.SetTransform(&Matrix3x2::identity());
        ctx.EndDraw(None, None)?;
    }

    if commit {
        surface.present(&gfx.dcomp_device)?;
    } else {
        surface.present_without_commit()?;
    }
    Ok(flyout.is_transitioning() || scroll_settling || flyout.is_animating(now))
}

#[allow(clippy::too_many_arguments)]
fn render_single_screen(
    screen: WeatherScreen,
    gfx: &GraphicsContext,
    ctx: &ID2D1DeviceContext,
    cache: &RefCell<D2DCache>,
    w: f32,
    h: f32,
    state: &AppState,
    flyout: &mut WeatherFlyoutState,
    icon_palette: &ThemePalette,
    capture_hits: bool,
    now: Instant,
) -> Result<f32> {
    if screen == WeatherScreen::Overview {
        return render_overview_screen(
            gfx,
            ctx,
            cache,
            w,
            h,
            state,
            flyout,
            icon_palette,
            capture_hits,
            now,
        );
    }
    let Some(weather) = state.weather.as_ref() else {
        return Ok(0.0);
    };
    let back_scale = flyout.action_scale(WeatherFlyoutAction::NavigateBack);
    let mut d = DetailRenderCtx {
        gfx,
        ctx,
        cache,
        w,
        h,
        scroll_y: flyout.detail_scroll_y,
        icon_palette,
        hovered_action: flyout.hovered_action,
        hit_targets: &mut flyout.hit_targets,
        selected_day: flyout.selected_day,
        capture_hits,
        lang: state.config.general.language,
        daily_pill: &mut flyout.daily_pill,
        back_scale,
        is_dark: state.theme == ResolvedTheme::Dark,
        windows_accent: state.windows_accent,
    };
    let content_h = render_detail_screen(screen, weather, &mut d)?;
    let viewport_h = (h - 64.0).max(100.0);
    Ok((content_h - viewport_h).max(0.0))
}

#[allow(clippy::too_many_arguments)]
fn render_overview_screen(
    gfx: &GraphicsContext,
    ctx: &ID2D1DeviceContext,
    cache: &RefCell<D2DCache>,
    w: f32,
    h: f32,
    state: &AppState,
    flyout: &mut WeatherFlyoutState,
    icon_palette: &ThemePalette,
    capture_hits: bool,
    now: Instant,
) -> Result<f32> {
    let is_dark = state.theme == ResolvedTheme::Dark;
    let theme_pal = ThemePalette::for_theme_with_accent(state.theme, state.windows_accent);
    let white_100 = theme_pal.text_primary;
    let white_88 = theme_pal.text_secondary;
    let white_74 = theme_pal.text_muted;
    let white_55 = if is_dark {
        rgba(1.0, 1.0, 1.0, 0.44)
    } else {
        rgba(0.36, 0.41, 0.50, 0.50)
    };
    let cyan_precip = theme_pal.rain_accent;

    let text_primary = cache.borrow_mut().solid(ctx, white_100)?;
    let text_secondary = cache.borrow_mut().solid(ctx, white_88)?;
    let text_muted = cache.borrow_mut().solid(ctx, white_74)?;
    let _text_dim = cache.borrow_mut().solid(ctx, white_55)?;
    let precip_brush = cache.borrow_mut().solid(ctx, cyan_precip)?;
    let glass_btn = cache.borrow_mut().solid(ctx, theme_pal.button_bg)?;
    let glass_btn_hov = cache.borrow_mut().solid(ctx, theme_pal.button_hover_bg)?;
    let _divider_brush = cache.borrow_mut().solid(
        ctx,
        if is_dark {
            rgba(1.0, 1.0, 1.0, 0.15)
        } else {
            rgba(0.08, 0.12, 0.22, 0.12)
        },
    )?;

    let pad = 12.0;
    let lang = state.config.general.language;

    // 0. Sleek sticky frosted header backdrop fading in once scrolled — PushAxisAlignedClip + rounded rect (0 PushLayer!).
    if flyout.overview_scroll_y > 14.0 {
        let alpha = ((flyout.overview_scroll_y - 14.0) / 34.0).clamp(0.0, 1.0);
        let clip = D2D_RECT_F {
            left: 0.0,
            top: 0.0,
            right: w,
            bottom: 46.0,
        };
        let hdr_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: w,
                bottom: 72.0,
            },
            radiusX: FLYOUT_CORNER_RADIUS,
            radiusY: FLYOUT_CORNER_RADIUS,
        };
        let hb_opt = cache
            .borrow_mut()
            .dynamic_solid(
                ctx,
                if is_dark {
                    rgba(0.06, 0.08, 0.14, 0.30 * alpha)
                } else {
                    rgba(0.95, 0.97, 1.0, 0.72 * alpha)
                },
            )
            .ok();
        let line_opt = cache
            .borrow_mut()
            .dynamic_solid(
                ctx,
                if is_dark {
                    rgba(1.0, 1.0, 1.0, 0.16 * alpha)
                } else {
                    rgba(0.08, 0.12, 0.22, 0.12 * alpha)
                },
            )
            .ok();
        unsafe {
            ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            if let Some(hb) = hb_opt {
                ctx.FillRoundedRectangle(&hdr_rr, &hb);
            }
            if let Some(line_b) = line_opt {
                ctx.DrawLine(
                    D2D_POINT_2F { x: 0.0, y: 51.5 },
                    D2D_POINT_2F { x: w, y: 51.5 },
                    &line_b,
                    1.0,
                    None,
                );
            }
            ctx.PopAxisAlignedClip();
        }
    }

    // 1. Sticky Top Header Row: Centered location pin + city name OR expanding inline search input + single Search/Close button.
    let search_rect = D2D_RECT_F {
        left: w - pad - 30.0,
        top: 10.0,
        right: w - pad,
        bottom: 40.0,
    };
    let header_right = search_rect.left - 10.0;
    let search_t = flyout.search_open_anim.value;
    let search_t_clamp = search_t.clamp(0.0, 1.0);

    // Centered compact city + temp label fades in smoothly once scrolled past the hero.
    if search_t_clamp < 0.92 && flyout.overview_scroll_y > 18.0 {
        let scroll_fade = ((flyout.overview_scroll_y - 18.0) / 48.0).clamp(0.0, 1.0);
        let label_a = (1.0 - search_t_clamp * 1.4).clamp(0.0, 1.0) * scroll_fade;
        if label_a > 0.01 {
            let title_str = match state.weather.as_ref() {
                Some(wd) => format!("{}  {}°", wd.city_name, wd.temperature.round() as i32),
                None => state.config.weather.city.clone(),
            };
            let sym_left = pad + 30.0 + 10.0;
            let sym_right = header_right;
            let max_title_w = (sym_right - sym_left - 20.0).max(40.0);
            let title_fmt = gfx.create_aligned_text_format(
                14.5,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_TEXT_ALIGNMENT_CENTER,
            )?;
            let text_w = gfx
                .measure_text_layout(&title_str, &title_fmt, 28.0)
                .map(|(_, mw)| mw.min(max_title_w))
                .unwrap_or(100.0);
            let total_w = 15.0 + 5.0 + text_w;
            let start_x = ((w - total_w) * 0.5).max(sym_left);
            let pin_rect = D2D_RECT_F {
                left: start_x,
                top: 19.5,
                right: start_x + 14.0,
                bottom: 34.5,
            };
            draw_location_pin_icon_cached(
                ctx,
                Some(cache),
                pin_rect,
                &D2D1_COLOR_F { a: white_100.a * label_a, ..white_100 },
            );

            let tb_opt = cache
                .borrow_mut()
                .dynamic_solid(ctx, D2D1_COLOR_F { a: white_100.a * label_a, ..white_100 })
                .ok();
            if let Some(tb) = tb_opt {
                gfx.draw_cached_text(
                    ctx,
                    &title_str,
                    14.5,
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    Some(DWRITE_TEXT_ALIGNMENT_LEADING),
                    D2D_RECT_F {
                        left: pin_rect.right + 5.0,
                        top: 13.0,
                        right: (pin_rect.right + 5.0 + text_w + 4.0).min(header_right),
                        bottom: 41.0,
                    },
                    &tb,
                );
            }
        }
    }

    // Inline search input expands smoothly right-to-left anchored at `header_right`.
    if flyout.editing_city || search_t_clamp > 0.02 {
        let full_w = (header_right - pad).max(40.0);
        let cur_w = (full_w * search_t.clamp(0.08, 1.04)).clamp(30.0, full_w);
        let input_rect = D2D_RECT_F {
            left: (header_right - cur_w).max(pad),
            top: 12.0,
            right: header_right,
            bottom: 42.0,
        };
        let input_bg = cache.borrow_mut().dynamic_solid(
            ctx,
            if is_dark {
                rgba(0.05, 0.10, 0.20, 0.46 * search_t_clamp)
            } else {
                rgba(1.0, 1.0, 1.0, 0.76 * search_t_clamp)
            },
        )?;
        let input_border = cache.borrow_mut().dynamic_solid(
            ctx,
            if is_dark {
                rgba(1.0, 1.0, 1.0, 0.45 * search_t_clamp)
            } else {
                rgba(0.08, 0.12, 0.22, 0.24 * search_t_clamp)
            },
        )?;
        let input_rr = D2D1_ROUNDED_RECT {
            rect: input_rect,
            radiusX: FLUENT_CONTROL_RADIUS,
            radiusY: FLUENT_CONTROL_RADIUS,
        };
        unsafe {
            ctx.FillRoundedRectangle(&input_rr, &input_bg);
            ctx.DrawRoundedRectangle(&input_rr, &input_border, 1.0, None);
        }
        if search_t_clamp > 0.35 && cur_w > 60.0 {
            let txt_a = ((search_t_clamp - 0.35) / 0.65).clamp(0.0, 1.0);
            let input_fmt = gfx.create_text_format(12.5, DWRITE_FONT_WEIGHT_NORMAL)?;
            let display = if flyout.city_input.is_empty() {
                i18n::weather_search_placeholder(lang).to_string()
            } else {
                format!("{}|", flyout.city_input)
            };
            let brush_col = if flyout.city_input.is_empty() {
                D2D1_COLOR_F { a: white_74.a * txt_a, ..white_74 }
            } else {
                D2D1_COLOR_F { a: white_100.a * txt_a, ..white_100 }
            };
            if let Ok(tb) = cache.borrow_mut().dynamic_solid(ctx, brush_col) {
                draw_single_line(
                    ctx,
                    &display,
                    &input_fmt,
                    D2D_RECT_F {
                        left: input_rect.left + 11.0,
                        top: input_rect.top,
                        right: input_rect.right - 11.0,
                        bottom: input_rect.bottom,
                    },
                    &tb,
                );
            }
        }
        if capture_hits && flyout.editing_city {
            flyout.hit_targets.push((input_rect, WeatherFlyoutAction::FocusCityInput));
        }
    }

    let search_hov = flyout.hovered_action == Some(WeatherFlyoutAction::ToggleCityEdit);
    let search_s = flyout.action_scale(WeatherFlyoutAction::ToggleCityEdit);
    let btn_cache = Some(cache);
    with_wf_scale(ctx, search_rect, search_s, || {
        draw_glass_button(
            ctx,
            btn_cache,
            search_rect,
            if search_hov || flyout.editing_city { &glass_btn_hov } else { &glass_btn },
            is_dark,
        );
        let scx = (search_rect.left + search_rect.right) * 0.5;
        let scy = (search_rect.top + search_rect.bottom) * 0.5;
        // Morph magnifying glass <-> crisp × close icon (90° rotation + scale crossfade).
        if search_t_clamp < 0.96 {
            let inv = 1.0 - search_t_clamp;
            let gs = (0.55 + 0.45 * inv).clamp(0.4, 1.15);
            let rot = search_t_clamp * 90.0;
            let col = D2D1_COLOR_F { a: white_100.a * inv, ..white_100 };
            let mut old_tf = Matrix3x2::identity();
            unsafe {
                ctx.GetTransform(&mut old_tf);
                let local = mul_matrix3x2(
                    scale_around_matrix(scx, scy, gs, 0.0, 0.0),
                    Matrix3x2::rotation(rot, scx, scy),
                );
                ctx.SetTransform(&mul_matrix3x2(local, old_tf));
            }
            draw_search_icon_cached(ctx, btn_cache, inset_rect(search_rect, 7.0), &col);
            unsafe { ctx.SetTransform(&old_tf) };
        }
        if search_t_clamp > 0.04 {
            let xs = (0.55 + 0.45 * search_t_clamp).clamp(0.4, 1.15);
            let rot = (1.0 - search_t_clamp) * -90.0;
            let half = 5.0;
            if let Ok(xb) = cache
                .borrow_mut()
                .dynamic_solid(ctx, D2D1_COLOR_F { a: white_100.a * search_t_clamp, ..white_100 })
            {
                let mut old_tf = Matrix3x2::identity();
                unsafe {
                    ctx.GetTransform(&mut old_tf);
                    let local = mul_matrix3x2(
                        scale_around_matrix(scx, scy, xs, 0.0, 0.0),
                        Matrix3x2::rotation(rot, scx, scy),
                    );
                    ctx.SetTransform(&mul_matrix3x2(local, old_tf));
                    ctx.DrawLine(
                        D2D_POINT_2F { x: scx - half, y: scy - half },
                        D2D_POINT_2F { x: scx + half, y: scy + half },
                        &xb,
                        1.7,
                        None,
                    );
                    ctx.DrawLine(
                        D2D_POINT_2F { x: scx + half, y: scy - half },
                        D2D_POINT_2F { x: scx - half, y: scy + half },
                        &xb,
                        1.7,
                        None,
                    );
                    ctx.SetTransform(&old_tf);
                }
            }
        }
    });
    if capture_hits {
        flyout.hit_targets.push((search_rect, WeatherFlyoutAction::ToggleCityEdit));
    }

    let Some(weather) = state.weather.as_ref() else {
        let msg_rect = D2D_RECT_F {
            left: 14.0,
            top: 232.0,
            right: w - 14.0,
            bottom: h - 22.0,
        };
        draw_ios_weather_card(ctx, cache, msg_rect, false, false, 18.0, is_dark);
        gfx.draw_cached_text(
            ctx,
            i18n::weather_fetching(lang),
            13.5,
            DWRITE_FONT_WEIGHT_NORMAL,
            Some(DWRITE_TEXT_ALIGNMENT_CENTER),
            msg_rect,
            &text_secondary,
        );
        return Ok(0.0);
    };

    // 2. Scrollable content area below sticky header (y: 46 .. h) with smooth top/bottom alpha-fade mask!
    let scroll_top = 46.0;
    let scroll_h = (h - scroll_top).max(1.0);
    let top_a = if flyout.overview_scroll_y > 2.0 { 0.0 } else { 1.0 };
    let top_feather = (18.0 / scroll_h).clamp(0.01, 0.16);
    let bot_feather_start = (1.0 - 38.0 / scroll_h).clamp(0.70, 0.96);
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
            ctx,
            &fade_stops,
            D2D1_GAMMA_2_2,
            D2D1_EXTEND_MODE_CLAMP,
        )
        .ok()
        .and_then(|sc| {
            let lprops = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: D2D_POINT_2F { x: 0.0, y: scroll_top },
                endPoint: D2D_POINT_2F { x: 0.0, y: h },
            };
            ctx.CreateLinearGradientBrush(&lprops, None, &sc).ok()
        })
    };
    let scroll_bounds = D2D_RECT_F {
        left: 0.0,
        top: scroll_top,
        right: w,
        bottom: h,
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
        ctx.PushLayer(&scroll_layer, None);
        drop(ManuallyDrop::into_inner(scroll_layer.geometricMask));
        drop(ManuallyDrop::into_inner(scroll_layer.opacityBrush));
    }
    let mut prev_transform = Matrix3x2::identity();
    unsafe {
        ctx.GetTransform(&mut prev_transform);
        let tx = Matrix3x2::translation(0.0, -flyout.overview_scroll_y) * prev_transform;
        ctx.SetTransform(&tx);
    }

    let push_scroll_hit = |targets: &mut Vec<(D2D_RECT_F, WeatherFlyoutAction)>,
                           rect: D2D_RECT_F,
                           action: WeatherFlyoutAction,
                           sy: f32| {
        if capture_hits {
            let hr = D2D_RECT_F {
                left: rect.left.max(0.0),
                top: (rect.top - sy).max(scroll_top),
                right: rect.right.min(w),
                bottom: (rect.bottom - sy).min(h - 6.0),
            };
            if hr.bottom > hr.top + 1.0 && hr.right > hr.left + 1.0 {
                targets.push((hr, action));
            }
        }
    };

    // 2a. Spacious Editorial iOS Weather Hero (y: 50..210) — cleanly clear of scroll_top = 46!
    let (st_hero_p, st_hero_a) = flyout.open_stagger.sample(0, now);
    let hero_saved = push_wf_stagger(ctx, w, h + flyout.overview_scroll_y, st_hero_p, st_hero_a);

    let sh_color = if is_dark {
        rgba(0.02, 0.04, 0.08, 0.36)
    } else {
        rgba(1.0, 1.0, 1.0, 0.42)
    };
    let sh_b = cache.borrow_mut().solid(ctx, sh_color).ok();

    let kicker = if state.config.weather.auto_location {
        i18n::weather_my_location(lang).to_string()
    } else {
        weather.country.as_deref().unwrap_or("").to_uppercase()
    };
    if !kicker.is_empty() {
        gfx.draw_cached_text(
            ctx,
            &kicker,
            10.5,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            Some(DWRITE_TEXT_ALIGNMENT_CENTER),
            D2D_RECT_F { left: pad, top: 50.0, right: w - pad, bottom: 65.0 },
            &text_secondary,
        );
    }

    let hero_city_rect = D2D_RECT_F { left: pad, top: 64.0, right: w - pad, bottom: 94.0 };
    if let Some(ref sb) = sh_b {
        gfx.draw_cached_text(
            ctx,
            &weather.city_name,
            23.0,
            DWRITE_FONT_WEIGHT_NORMAL,
            Some(DWRITE_TEXT_ALIGNMENT_CENTER),
            D2D_RECT_F {
                left: hero_city_rect.left,
                top: hero_city_rect.top + 1.5,
                right: hero_city_rect.right,
                bottom: hero_city_rect.bottom + 1.5,
            },
            sb,
        );
    }
    gfx.draw_cached_text(
        ctx,
        &weather.city_name,
        23.0,
        DWRITE_FONT_WEIGHT_NORMAL,
        Some(DWRITE_TEXT_ALIGNMENT_CENTER),
        hero_city_rect,
        &text_primary,
    );

    let big_temp = format!("{}°", weather.temperature.round() as i32);
    let hero_temp_rect = D2D_RECT_F {
        left: pad + 14.0,
        top: 89.0,
        right: w - pad,
        bottom: 167.0,
    };
    if let Some(ref sb) = sh_b {
        gfx.draw_cached_text(
            ctx,
            &big_temp,
            70.0,
            DWRITE_FONT_WEIGHT_LIGHT,
            Some(DWRITE_TEXT_ALIGNMENT_CENTER),
            D2D_RECT_F {
                left: hero_temp_rect.left,
                top: hero_temp_rect.top + 2.0,
                right: hero_temp_rect.right,
                bottom: hero_temp_rect.bottom + 2.0,
            },
            sb,
        );
    }
    gfx.draw_cached_text(
        ctx,
        &big_temp,
        70.0,
        DWRITE_FONT_WEIGHT_LIGHT,
        Some(DWRITE_TEXT_ALIGNMENT_CENTER),
        hero_temp_rect,
        &text_primary,
    );

    gfx.draw_cached_text(
        ctx,
        wmo_description_loc(weather.weather_code, lang),
        15.5,
        DWRITE_FONT_WEIGHT_SEMI_BOLD,
        Some(DWRITE_TEXT_ALIGNMENT_CENTER),
        D2D_RECT_F { left: pad, top: 165.0, right: w - pad, bottom: 187.0 },
        &text_primary,
    );

    let pill_text = if let Some(today) = weather.daily.first() {
        if lang == Language::Tr {
            format!(
                "Y:{}°   D:{}°",
                today.temp_max.round() as i32,
                today.temp_min.round() as i32,
            )
        } else {
            format!(
                "H:{}°   L:{}°",
                today.temp_max.round() as i32,
                today.temp_min.round() as i32,
            )
        }
    } else {
        format!(
            "{} {}°  ·  {} {}%",
            i18n::weather_feels_like(lang),
            weather.apparent_temperature.round() as i32,
            i18n::weather_humidity(lang),
            weather.humidity_percent,
        )
    };
    gfx.draw_cached_text(
        ctx,
        &pill_text,
        13.5,
        DWRITE_FONT_WEIGHT_SEMI_BOLD,
        Some(DWRITE_TEXT_ALIGNMENT_CENTER),
        D2D_RECT_F { left: pad, top: 187.0, right: w - pad, bottom: 209.0 },
        &text_secondary,
    );
    pop_wf_stagger(ctx, hero_saved);

    // 2b. Compact Frosted 12-Hour Forecast Card (y: 220..392)
    let (st_hr_p, st_hr_a) = flyout.open_stagger.sample(1, now);
    let hr_saved = push_wf_stagger(ctx, w, h + flyout.overview_scroll_y, st_hr_p, st_hr_a);
    let c_left = 10.0;
    let c_right = w - 10.0;
    let card_w = (c_right - c_left).max(100.0);
    let hourly_card = D2D_RECT_F { left: c_left, top: 220.0, right: c_right, bottom: 392.0 };
    draw_ios_weather_card_smooth(ctx, cache, hourly_card, 0.0, false, 18.0, is_dark);

    let p_pad = 12.0;
    let p_left = c_left + p_pad;
    let p_right = c_right - p_pad;
    let p_inner_w = (p_right - p_left).max(10.0);

    let upcoming = weather.upcoming_hourly(12);
    let (col_w, hr_max_scroll) = compute_hourly_strip_metrics(upcoming.len(), p_inner_w);
    flyout.hourly_max_scroll = hr_max_scroll;
    flyout.hourly_inertia.set_bounds(0.0, hr_max_scroll);
    flyout.hourly_scroll_target = flyout.hourly_scroll_target.clamp(0.0, hr_max_scroll);
    flyout.hourly_scroll_x = flyout.hourly_inertia.position;

    // Subtle hourly strip header + borderless < / > scroll arrows when scrollable.
    gfx.draw_cached_text(
        ctx,
        i18n::weather_hourly_header(lang),
        10.0,
        DWRITE_FONT_WEIGHT_SEMI_BOLD,
        Some(DWRITE_TEXT_ALIGNMENT_LEADING),
        D2D_RECT_F { left: p_left, top: 230.0, right: p_right - 56.0, bottom: 245.0 },
        &text_muted,
    );
    if hr_max_scroll > 1.0 {
        let left_arrow = D2D_RECT_F {
            left: p_right - 46.0,
            top: 227.0,
            right: p_right - 24.0,
            bottom: 247.0,
        };
        let right_arrow = D2D_RECT_F {
            left: p_right - 22.0,
            top: 227.0,
            right: p_right,
            bottom: 247.0,
        };
        let can_l = flyout.hourly_scroll_x > 1.0;
        let can_r = flyout.hourly_scroll_x < hr_max_scroll - 1.0;
        if can_l {
            let l_scale = flyout.action_scale(WeatherFlyoutAction::HourlyScrollLeft);
            with_wf_scale(ctx, left_arrow, l_scale, || {
                if flyout.hovered_action == Some(WeatherFlyoutAction::HourlyScrollLeft) {
                    unsafe {
                        ctx.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT { rect: left_arrow, radiusX: 6.0, radiusY: 6.0 },
                            &glass_btn_hov,
                        );
                    }
                }
                draw_chevron_left_cached(
                    ctx,
                    Some(cache),
                    (left_arrow.left + left_arrow.right) * 0.5,
                    (left_arrow.top + left_arrow.bottom) * 0.5,
                    &white_100,
                );
            });
            push_scroll_hit(
                &mut flyout.hit_targets,
                left_arrow,
                WeatherFlyoutAction::HourlyScrollLeft,
                flyout.overview_scroll_y,
            );
        } else {
            draw_chevron_left_cached(
                ctx,
                Some(cache),
                (left_arrow.left + left_arrow.right) * 0.5,
                (left_arrow.top + left_arrow.bottom) * 0.5,
                &white_55,
            );
        }
        if can_r {
            let r_scale = flyout.action_scale(WeatherFlyoutAction::HourlyScrollRight);
            with_wf_scale(ctx, right_arrow, r_scale, || {
                if flyout.hovered_action == Some(WeatherFlyoutAction::HourlyScrollRight) {
                    unsafe {
                        ctx.FillRoundedRectangle(
                            &D2D1_ROUNDED_RECT { rect: right_arrow, radiusX: 6.0, radiusY: 6.0 },
                            &glass_btn_hov,
                        );
                    }
                }
                draw_chevron_right_cached(
                    ctx,
                    Some(cache),
                    (right_arrow.left + right_arrow.right) * 0.5,
                    (right_arrow.top + right_arrow.bottom) * 0.5,
                    &white_100,
                );
            });
            push_scroll_hit(
                &mut flyout.hit_targets,
                right_arrow,
                WeatherFlyoutAction::HourlyScrollRight,
                flyout.overview_scroll_y,
            );
        } else {
            draw_chevron_right_cached(
                ctx,
                Some(cache),
                (right_arrow.left + right_arrow.right) * 0.5,
                (right_arrow.top + right_arrow.bottom) * 0.5,
                &white_55,
            );
        }
    }

    // Store window-space strip rect for drag-scrolling & Shift+Wheel targeting.
    let strip_local = D2D_RECT_F {
        left: p_left,
        top: 248.0,
        right: p_right,
        bottom: 380.0,
    };
    flyout.hourly_strip_rect = D2D_RECT_F {
        left: strip_local.left,
        top: (strip_local.top - flyout.overview_scroll_y).max(scroll_top),
        right: strip_local.right,
        bottom: (strip_local.bottom - flyout.overview_scroll_y).min(h - 6.0),
    };

    if !upcoming.is_empty() {
        let count = upcoming.len();
        unsafe {
            ctx.PushAxisAlignedClip(&strip_local, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }

        let mut xs_unscrolled = Vec::with_capacity(count);
        let mut temps = Vec::with_capacity(count);
        let sx = flyout.hourly_scroll_x;

        for (i, item) in upcoming.iter().enumerate() {
            let ux0 = p_left + (i as f32) * col_w;
            let x0 = ux0 - sx;
            let x1 = x0 + col_w;
            let cx = (x0 + x1) * 0.5;
            xs_unscrolled.push(ux0 + col_w * 0.5);
            temps.push(item.temp);

            if x1 < p_left - 8.0 || x0 > p_right + 8.0 {
                continue;
            }

            let hour_label = if i == 0 {
                i18n::weather_now(lang)
            } else if item.time.len() >= 16 {
                &item.time[11..16]
            } else {
                &item.time
            };
            gfx.draw_cached_text(
                ctx,
                hour_label,
                10.5,
                DWRITE_FONT_WEIGHT_NORMAL,
                Some(DWRITE_TEXT_ALIGNMENT_CENTER),
                D2D_RECT_F { left: x0, top: 252.0, right: x1, bottom: 269.0 },
                if i == 0 { &text_primary } else { &text_muted },
            );
            draw_weather_condition_cached(
                ctx,
                Some(cache),
                D2D_RECT_F { left: cx - 10.0, top: 272.0, right: cx + 10.0, bottom: 292.0 },
                wmo_to_condition(item.weather_code, item.is_day),
                icon_palette,
            );
            gfx.draw_cached_text(
                ctx,
                &format!("{}°", item.temp.round() as i32),
                12.0,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                Some(DWRITE_TEXT_ALIGNMENT_CENTER),
                D2D_RECT_F { left: x0, top: 294.0, right: x1, bottom: 311.0 },
                &text_primary,
            );
            let p = item.precip_prob.unwrap_or(0);
            let p_color = if p >= 10 { cyan_precip } else { white_74 };
            let pb = if p >= 10 { &precip_brush } else { &text_muted };
            let p_text = format!("{p}%");
            let text_w_est = (p_text.len() as f32 * 5.8).max(16.0);
            let pair_w = 8.0 + 3.0 + text_w_est;
            let pair_left = cx - pair_w * 0.5;
            draw_droplet_icon_cached(
                ctx,
                Some(cache),
                D2D_RECT_F { left: pair_left, top: 361.0, right: pair_left + 8.0, bottom: 371.0 },
                &p_color,
            );
            gfx.draw_cached_text(
                ctx,
                &p_text,
                9.5,
                if p >= 10 { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL },
                Some(DWRITE_TEXT_ALIGNMENT_LEADING),
                D2D_RECT_F { left: pair_left + 10.5, top: 358.0, right: (x1 + 2.0).max(pair_left + 32.0), bottom: 375.0 },
                pb,
            );
        }
        let curve_key = (
            weather.current_time.clone(),
            count,
            (col_w * 10.0).round() as i32,
        );
        if flyout.cached_curve_key != curve_key {
            let pts = compute_curve_points(&temps, &xs_unscrolled, 318.0, 348.0);
            flyout.cached_curve_geo = build_temperature_curve_geo(ctx, &pts);
            flyout.cached_curve_pts = pts;
            flyout.cached_curve_key = curve_key;
        }
        draw_temperature_curve_cached(
            ctx,
            cache,
            flyout.cached_curve_geo.as_ref(),
            &flyout.cached_curve_pts,
            sx,
            is_dark,
        )?;

        unsafe {
            ctx.PopAxisAlignedClip();
        }
    }

    // Minimal horizontal scroll progress bar inside bottom of the hourly card.
    if hr_max_scroll > 1.0 {
        let track_w = 56.0;
        let tx0 = (p_left + p_right - track_w) * 0.5;
        let ty = 383.0;
        let track_b = cache.borrow_mut().solid(ctx, theme_pal.bar_track)?;
        let thumb_b = cache.borrow_mut().solid(
            ctx,
            if is_dark { rgba(1.0, 1.0, 1.0, 0.58) } else { rgba(0.08, 0.12, 0.22, 0.42) },
        )?;
        let frac = (flyout.hourly_scroll_x / hr_max_scroll).clamp(0.0, 1.0);
        let thumb_w = 22.0;
        let th_x0 = tx0 + frac * (track_w - thumb_w);
        unsafe {
            ctx.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: tx0, top: ty, right: tx0 + track_w, bottom: ty + 3.0 },
                    radiusX: 1.5,
                    radiusY: 1.5,
                },
                &track_b,
            );
            ctx.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: th_x0, top: ty, right: th_x0 + thumb_w, bottom: ty + 3.0 },
                    radiusX: 1.5,
                    radiusY: 1.5,
                },
                &thumb_b,
            );
        }
    }

    // 2c. Clickable 5-Day Forecast Preview Card (y: 404..) with vivid thermal gradient bars
    pop_wf_stagger(ctx, hr_saved);
    let (st_daily_p, st_daily_a) = flyout.open_stagger.sample(2, now);
    let daily_saved = push_wf_stagger(ctx, w, h + flyout.overview_scroll_y, st_daily_p, st_daily_a);
    let mut y = 404.0;
    let preview_days: Vec<_> = weather.daily.iter().take(5).collect();
    if !preview_days.is_empty() {
        let week_min = weather.daily.iter().map(|d| d.temp_min).fold(f32::INFINITY, f32::min);
        let week_max = weather.daily.iter().map(|d| d.temp_max).fold(f32::NEG_INFINITY, f32::max);
        let span = (week_max - week_min).max(1.0);

        let card_h = 34.0 + preview_days.len() as f32 * 25.0 + 10.0;
        let daily_card = D2D_RECT_F { left: c_left, top: y, right: c_right, bottom: y + card_h };
        let daily_act = WeatherFlyoutAction::OpenDetail(WeatherScreen::DailyForecast);
        let daily_scale = flyout.action_scale(daily_act);
        let mut daily_card_tf = Matrix3x2::identity();
        unsafe {
            ctx.GetTransform(&mut daily_card_tf);
            ctx.SetTransform(&mul_matrix3x2(
                scale_around_matrix(
                    (daily_card.left + daily_card.right) * 0.5,
                    (daily_card.top + daily_card.bottom) * 0.5,
                    daily_scale,
                    0.0,
                    0.0,
                ),
                daily_card_tf,
            ));
        }
        let daily_hover_t = ((daily_scale - 1.0) / 0.022).clamp(0.0, 1.0);
        draw_ios_weather_card_smooth(ctx, cache, daily_card, daily_hover_t, true, 18.0, is_dark);
        push_scroll_hit(&mut flyout.hit_targets, daily_card, daily_act, flyout.overview_scroll_y);

        gfx.draw_cached_text(
            ctx,
            i18n::weather_daily_header(lang),
            11.0,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            Some(DWRITE_TEXT_ALIGNMENT_LEADING),
            D2D_RECT_F { left: p_left, top: y + 10.0, right: p_right - 20.0, bottom: y + 26.0 },
            &text_muted,
        );
        draw_chevron_right(ctx, Some(cache), p_right - 6.0, y + 18.0, &white_74);

        let track_brush = cache.borrow_mut().solid(ctx, theme_pal.bar_track)?;
        let thermal_stops = [
            D2D1_GRADIENT_STOP { position: 0.0, color: rgba(0.32, 0.80, 1.0, 0.96) },
            D2D1_GRADIENT_STOP { position: 0.52, color: rgba(0.98, 0.86, 0.34, 0.96) },
            D2D1_GRADIENT_STOP { position: 1.0, color: rgba(1.0, 0.54, 0.22, 0.98) },
        ];

        let rows_top = y + 32.0;
        for (i, d) in preview_days.iter().enumerate() {
            let y0 = rows_top + i as f32 * 25.0;
            let y1 = y0 + 25.0;
            let cy = (y0 + y1) * 0.5;
            gfx.draw_cached_text(
                ctx,
                &format_short_day_label_loc(&d.date, i, lang),
                11.5,
                DWRITE_FONT_WEIGHT_NORMAL,
                Some(DWRITE_TEXT_ALIGNMENT_LEADING),
                D2D_RECT_F { left: p_left, top: y0, right: p_left + 74.0, bottom: y1 },
                if i == 0 { &text_primary } else { &text_secondary },
            );
            draw_weather_condition_cached(
                ctx,
                Some(cache),
                D2D_RECT_F { left: p_left + 78.0, top: cy - 8.5, right: p_left + 95.0, bottom: cy + 8.5 },
                wmo_to_condition(d.weather_code, true),
                icon_palette,
            );
            if let Some(p) = d.precip_prob_max.filter(|&p| p >= 10) {
                draw_droplet_icon_cached(
                    ctx,
                    Some(cache),
                    D2D_RECT_F { left: p_left + 104.0, top: cy - 5.0, right: p_left + 112.0, bottom: cy + 5.0 },
                    &cyan_precip,
                );
                gfx.draw_cached_text(
                    ctx,
                    &format!("{p}%"),
                    10.0,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    Some(DWRITE_TEXT_ALIGNMENT_LEADING),
                    D2D_RECT_F { left: p_left + 114.0, top: y0, right: p_left + 148.0, bottom: y1 },
                    &precip_brush,
                );
            }
            gfx.draw_cached_text(
                ctx,
                &format!("{}°", d.temp_min.round() as i32),
                11.0,
                DWRITE_FONT_WEIGHT_NORMAL,
                Some(DWRITE_TEXT_ALIGNMENT_TRAILING),
                D2D_RECT_F { left: p_right - 134.0, top: y0, right: p_right - 104.0, bottom: y1 },
                &text_muted,
            );
            let bar_l = p_right - 96.0;
            let bar_r = p_right - 36.0;
            let bar_w = (bar_r - bar_l).max(10.0);
            let f0 = ((d.temp_min - week_min) / span).clamp(0.0, 1.0);
            let f1 = ((d.temp_max - week_min) / span).clamp(f0, 1.0);
            let range_l = bar_l + f0 * bar_w;
            let range_r = (bar_l + f1 * bar_w).max(range_l + 5.0).min(bar_r);
            let range_brush_opt = cache
                .borrow_mut()
                .linear_gradient(
                    ctx,
                    &thermal_stops,
                    D2D_POINT_2F { x: bar_l, y: cy },
                    D2D_POINT_2F { x: bar_r, y: cy },
                    1.0,
                )
                .ok();
            unsafe {
                ctx.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: bar_l, top: cy - 2.2, right: bar_r, bottom: cy + 2.2 },
                        radiusX: 2.2,
                        radiusY: 2.2,
                    },
                    &track_brush,
                );
                if let Some(rb) = range_brush_opt {
                    ctx.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: range_l, top: cy - 2.2, right: range_r, bottom: cy + 2.2 },
                            radiusX: 2.2,
                            radiusY: 2.2,
                        },
                        &rb,
                    );
                }
            }
            gfx.draw_cached_text(
                ctx,
                &format!("{}°", d.temp_max.round() as i32),
                11.5,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                Some(DWRITE_TEXT_ALIGNMENT_TRAILING),
                D2D_RECT_F { left: p_right - 32.0, top: y0, right: p_right, bottom: y1 },
                &text_primary,
            );
        }
        unsafe {
            ctx.SetTransform(&daily_card_tf);
        }
        y += card_h + 10.0;
    }
    pop_wf_stagger(ctx, daily_saved);

    // 2d. 2-Column Interactive iOS 26 Liquid Glass Bento Metric Cards Grid
    let (st_r1_p, st_r1_a) = flyout.open_stagger.sample(3, now);
    let r1_saved = push_wf_stagger(ctx, w, h + flyout.overview_scroll_y, st_r1_p, st_r1_a);
    let gap = 10.0;
    let half_w = (card_w - gap) * 0.5;
    let tile_h = 92.0;

    // Row 1: Precipitation | Wind
    let today_prob = weather.daily.first().and_then(|d| d.precip_prob_max).unwrap_or(0);
    let today_mm = weather.daily.first().map(|d| d.precip_sum_mm).unwrap_or(0.0);
    let ic_col = white_74;
    let precip_r = D2D_RECT_F { left: c_left, top: y, right: c_left + half_w, bottom: y + tile_h };
    let precip_act = WeatherFlyoutAction::OpenDetail(WeatherScreen::Precipitation);
    let precip_scale = flyout.action_scale(precip_act);
    let precip_hover_t = ((precip_scale - 1.0) / 0.022).clamp(0.0, 1.0);
    with_wf_scale(ctx, precip_r, precip_scale, || {
        draw_metric_tile(
            gfx,
            ctx,
            cache,
            precip_r,
            i18n::weather_tile_precip(lang),
            &format!("{today_prob}%"),
            &i18n::weather_mm_today(lang, today_mm),
            precip_hover_t,
            is_dark,
            &white_74,
            &text_primary,
            &text_muted,
            &text_secondary,
        );
        draw_droplet_icon_cached(
            ctx,
            Some(cache),
            D2D_RECT_F { left: precip_r.left + 12.0, top: precip_r.top + 12.0, right: precip_r.left + 22.0, bottom: precip_r.top + 24.0 },
            &ic_col,
        );
    });
    push_scroll_hit(
        &mut flyout.hit_targets,
        precip_r,
        precip_act,
        flyout.overview_scroll_y,
    );

    let wind_r = D2D_RECT_F { left: c_left + half_w + gap, top: y, right: c_right, bottom: y + tile_h };
    let wind_act = WeatherFlyoutAction::OpenDetail(WeatherScreen::Wind);
    let wind_scale = flyout.action_scale(wind_act);
    let wind_hover_t = ((wind_scale - 1.0) / 0.022).clamp(0.0, 1.0);
    with_wf_scale(ctx, wind_r, wind_scale, || {
        draw_metric_tile(
            gfx,
            ctx,
            cache,
            wind_r,
            i18n::weather_tile_wind(lang),
            &format!("{} km/h", weather.wind_speed_kmh.round() as i32),
            &format!(
                "{} · {} {}",
                wind_compass_label_loc(weather.wind_direction_deg, lang),
                i18n::weather_gusts_short(lang),
                weather.wind_gusts_kmh.round() as i32
            ),
            wind_hover_t,
            is_dark,
            &white_74,
            &text_primary,
            &text_muted,
            &text_secondary,
        );
        draw_wind_icon_cached(
            ctx,
            Some(cache),
            D2D_RECT_F { left: wind_r.left + 12.0, top: wind_r.top + 12.0, right: wind_r.left + 24.0, bottom: wind_r.top + 24.0 },
            &ic_col,
        );
    });
    push_scroll_hit(
        &mut flyout.hit_targets,
        wind_r,
        wind_act,
        flyout.overview_scroll_y,
    );
    y += tile_h + gap;
    pop_wf_stagger(ctx, r1_saved);

    // Row 2: Air Quality | Humidity
    let (st_r2_p, st_r2_a) = flyout.open_stagger.sample(4, now);
    let r2_saved = push_wf_stagger(ctx, w, h + flyout.overview_scroll_y, st_r2_p, st_r2_a);
    let aqi_r = D2D_RECT_F { left: c_left, top: y, right: c_left + half_w, bottom: y + tile_h };
    let aqi_act = WeatherFlyoutAction::OpenDetail(WeatherScreen::AirQuality);
    let aqi_scale = flyout.action_scale(aqi_act);
    let aqi_hover_t = ((aqi_scale - 1.0) / 0.022).clamp(0.0, 1.0);
    let aqi_opt = weather.air_quality.as_ref().and_then(|a| a.us_aqi.or(a.eu_aqi));
    let (aqi_val, aqi_cat) = match aqi_opt {
        Some(v) => (format!("{v}"), aqi_category_loc(v, lang).0),
        None if weather.provider != WeatherProvider::OpenMeteo => {
            ("--".into(), i18n::weather_unavailable(lang))
        }
        None => ("--".into(), i18n::weather_loading_short(lang)),
    };
    let mut aqi_res = Ok(());
    with_wf_scale(ctx, aqi_r, aqi_scale, || {
        draw_ios_weather_card_smooth(ctx, cache, aqi_r, aqi_hover_t, true, 18.0, is_dark);
        draw_aqi_icon_cached(
            ctx,
            Some(cache),
            D2D_RECT_F { left: aqi_r.left + 12.0, top: aqi_r.top + 12.0, right: aqi_r.left + 24.0, bottom: aqi_r.top + 24.0 },
            &ic_col,
        );
        gfx.draw_cached_text(
            ctx,
            i18n::weather_tile_aqi(lang),
            10.5,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            Some(DWRITE_TEXT_ALIGNMENT_LEADING),
            D2D_RECT_F { left: aqi_r.left + 28.0, top: aqi_r.top + 10.0, right: aqi_r.right - 22.0, bottom: aqi_r.top + 26.0 },
            &text_muted,
        );
        draw_chevron_right(ctx, Some(cache), aqi_r.right - 12.0, aqi_r.top + 18.0, &white_74);
        gfx.draw_cached_text(
            ctx,
            &aqi_val,
            23.0,
            DWRITE_FONT_WEIGHT_LIGHT,
            Some(DWRITE_TEXT_ALIGNMENT_LEADING),
            D2D_RECT_F { left: aqi_r.left + 12.0, top: aqi_r.top + 28.0, right: aqi_r.left + 64.0, bottom: aqi_r.top + 60.0 },
            &text_primary,
        );
        gfx.draw_cached_text(
            ctx,
            aqi_cat,
            10.5,
            DWRITE_FONT_WEIGHT_NORMAL,
            Some(DWRITE_TEXT_ALIGNMENT_LEADING),
            D2D_RECT_F { left: aqi_r.left + 64.0, top: aqi_r.top + 38.0, right: aqi_r.right - 10.0, bottom: aqi_r.top + 56.0 },
            &text_secondary,
        );
        aqi_res = draw_segmented_scale_bar(
            ctx,
            Some(cache),
            D2D_RECT_F { left: aqi_r.left + 12.0, top: aqi_r.top + 69.0, right: aqi_r.right - 12.0, bottom: aqi_r.top + 74.0 },
            &[
                rgba(0.24, 0.82, 0.45, 0.94),
                rgba(0.95, 0.82, 0.25, 0.94),
                rgba(0.98, 0.56, 0.22, 0.94),
                rgba(0.92, 0.30, 0.32, 0.94),
            ],
            (aqi_opt.unwrap_or(0) as f32 / 250.0).clamp(0.0, 1.0),
        );
    });
    aqi_res?;
    push_scroll_hit(&mut flyout.hit_targets, aqi_r, aqi_act, flyout.overview_scroll_y);

    let hum_r = D2D_RECT_F { left: c_left + half_w + gap, top: y, right: c_right, bottom: y + tile_h };
    let hum_act = WeatherFlyoutAction::OpenDetail(WeatherScreen::Humidity);
    let hum_scale = flyout.action_scale(hum_act);
    let hum_hover_t = ((hum_scale - 1.0) / 0.022).clamp(0.0, 1.0);
    with_wf_scale(ctx, hum_r, hum_scale, || {
        draw_metric_tile(
            gfx,
            ctx,
            cache,
            hum_r,
            i18n::weather_tile_humidity(lang),
            &format!("{}%", weather.humidity_percent),
            &format!("{} {}°", i18n::weather_dew_point(lang), weather.dew_point.round() as i32),
            hum_hover_t,
            is_dark,
            &white_74,
            &text_primary,
            &text_muted,
            &text_secondary,
        );
        draw_droplet_icon_cached(
            ctx,
            Some(cache),
            D2D_RECT_F { left: hum_r.left + 12.0, top: hum_r.top + 12.0, right: hum_r.left + 22.0, bottom: hum_r.top + 24.0 },
            &ic_col,
        );
    });
    push_scroll_hit(
        &mut flyout.hit_targets,
        hum_r,
        hum_act,
        flyout.overview_scroll_y,
    );
    y += tile_h + gap;
    pop_wf_stagger(ctx, r2_saved);

    // Row 3: Sunrise & Sunset (with mini solar arc) | UV Index
    let (st_r3_p, st_r3_a) = flyout.open_stagger.sample(5, now);
    let r3_saved = push_wf_stagger(ctx, w, h + flyout.overview_scroll_y, st_r3_p, st_r3_a);
    let sun_r = D2D_RECT_F { left: c_left, top: y, right: c_left + half_w, bottom: y + tile_h };
    let sun_act = WeatherFlyoutAction::OpenDetail(WeatherScreen::SunriseSunset);
    let sun_scale = flyout.action_scale(sun_act);
    let sun_hover_t = ((sun_scale - 1.0) / 0.022).clamp(0.0, 1.0);
    let sr = weather.daily.first().and_then(|d| d.sunrise.as_deref());
    let ss = weather.daily.first().and_then(|d| d.sunset.as_deref());
    let s_prog = compute_solar_progress(&weather.current_time, sr, ss);
    let sun_times = format!(
        "↑ {}   ↓ {}",
        sr.map(format_hhmm).unwrap_or_else(|| "--:--".into()),
        ss.map(format_hhmm).unwrap_or_else(|| "--:--".into()),
    );
    let mut sun_res = Ok(());
    with_wf_scale(ctx, sun_r, sun_scale, || {
        draw_ios_weather_card_smooth(ctx, cache, sun_r, sun_hover_t, true, 18.0, is_dark);
        draw_sun_horizon_icon_cached(
            ctx,
            Some(cache),
            D2D_RECT_F { left: sun_r.left + 12.0, top: sun_r.top + 12.0, right: sun_r.left + 24.0, bottom: sun_r.top + 24.0 },
            &ic_col,
        );
        gfx.draw_cached_text(
            ctx,
            i18n::weather_tile_sun(lang),
            10.5,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            Some(DWRITE_TEXT_ALIGNMENT_LEADING),
            D2D_RECT_F { left: sun_r.left + 28.0, top: sun_r.top + 10.0, right: sun_r.right - 22.0, bottom: sun_r.top + 26.0 },
            &text_muted,
        );
        draw_chevron_right(ctx, Some(cache), sun_r.right - 12.0, sun_r.top + 18.0, &white_74);
        sun_res = draw_solar_arc(
            ctx,
            Some(cache),
            D2D_RECT_F { left: sun_r.left + 14.0, top: sun_r.top + 28.0, right: sun_r.right - 14.0, bottom: sun_r.top + 66.0 },
            s_prog,
            true,
            is_dark,
        );
        gfx.draw_cached_text(
            ctx,
            &sun_times,
            10.5,
            DWRITE_FONT_WEIGHT_NORMAL,
            Some(DWRITE_TEXT_ALIGNMENT_LEADING),
            D2D_RECT_F { left: sun_r.left + 12.0, top: sun_r.top + 68.0, right: sun_r.right - 10.0, bottom: sun_r.top + 86.0 },
            &text_secondary,
        );
    });
    sun_res?;
    push_scroll_hit(&mut flyout.hit_targets, sun_r, sun_act, flyout.overview_scroll_y);

    let uv_r = D2D_RECT_F { left: c_left + half_w + gap, top: y, right: c_right, bottom: y + tile_h };
    let uv_act = WeatherFlyoutAction::OpenDetail(WeatherScreen::UvIndex);
    let uv_scale = flyout.action_scale(uv_act);
    let uv_hover_t = ((uv_scale - 1.0) / 0.022).clamp(0.0, 1.0);
    let mut uv_res = Ok(());
    with_wf_scale(ctx, uv_r, uv_scale, || {
        draw_ios_weather_card_smooth(ctx, cache, uv_r, uv_hover_t, true, 18.0, is_dark);
        draw_uv_icon_cached(
            ctx,
            Some(cache),
            D2D_RECT_F { left: uv_r.left + 12.0, top: uv_r.top + 12.0, right: uv_r.left + 24.0, bottom: uv_r.top + 24.0 },
            &ic_col,
        );
        gfx.draw_cached_text(
            ctx,
            i18n::weather_tile_uv(lang),
            10.5,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            Some(DWRITE_TEXT_ALIGNMENT_LEADING),
            D2D_RECT_F { left: uv_r.left + 28.0, top: uv_r.top + 10.0, right: uv_r.right - 22.0, bottom: uv_r.top + 26.0 },
            &text_muted,
        );
        draw_chevron_right(ctx, Some(cache), uv_r.right - 12.0, uv_r.top + 18.0, &white_74);
        gfx.draw_cached_text(
            ctx,
            &format!("{:.1}", weather.uv_index),
            23.0,
            DWRITE_FONT_WEIGHT_LIGHT,
            Some(DWRITE_TEXT_ALIGNMENT_LEADING),
            D2D_RECT_F { left: uv_r.left + 12.0, top: uv_r.top + 28.0, right: uv_r.left + 72.0, bottom: uv_r.top + 60.0 },
            &text_primary,
        );
        gfx.draw_cached_text(
            ctx,
            uv_risk_label_loc(weather.uv_index, lang),
            10.5,
            DWRITE_FONT_WEIGHT_NORMAL,
            Some(DWRITE_TEXT_ALIGNMENT_LEADING),
            D2D_RECT_F { left: uv_r.left + 72.0, top: uv_r.top + 38.0, right: uv_r.right - 10.0, bottom: uv_r.top + 56.0 },
            &text_secondary,
        );
        uv_res = draw_segmented_scale_bar(
            ctx,
            Some(cache),
            D2D_RECT_F { left: uv_r.left + 12.0, top: uv_r.top + 69.0, right: uv_r.right - 12.0, bottom: uv_r.top + 74.0 },
            &[
                rgba(0.28, 0.84, 0.44, 0.94),
                rgba(0.96, 0.84, 0.24, 0.94),
                rgba(0.98, 0.56, 0.20, 0.94),
                rgba(0.92, 0.28, 0.30, 0.94),
            ],
            (weather.uv_index / 11.0).clamp(0.0, 1.0),
        );
    });
    uv_res?;
    push_scroll_hit(&mut flyout.hit_targets, uv_r, uv_act, flyout.overview_scroll_y);
    y += tile_h + gap;
    pop_wf_stagger(ctx, r3_saved);

    // Row 4: Full-width Atmospheric Pressure Card
    let (st_r4_p, st_r4_a) = flyout.open_stagger.sample(6, now);
    let r4_saved = push_wf_stagger(ctx, w, h + flyout.overview_scroll_y, st_r4_p, st_r4_a);
    let pres_h = 68.0;
    let pres_r = D2D_RECT_F { left: c_left, top: y, right: c_right, bottom: y + pres_h };
    let pres_act = WeatherFlyoutAction::OpenDetail(WeatherScreen::Pressure);
    let pres_scale = flyout.action_scale(pres_act);
    let pres_hover_t = ((pres_scale - 1.0) / 0.022).clamp(0.0, 1.0);
    with_wf_scale(ctx, pres_r, pres_scale, || {
        draw_ios_weather_card_smooth(ctx, cache, pres_r, pres_hover_t, true, 18.0, is_dark);
        draw_pressure_icon_cached(
            ctx,
            Some(cache),
            D2D_RECT_F { left: pres_r.left + 14.0, top: pres_r.top + 12.0, right: pres_r.left + 26.0, bottom: pres_r.top + 24.0 },
            &ic_col,
        );
        gfx.draw_cached_text(
            ctx,
            i18n::weather_tile_pressure(lang),
            10.5,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            Some(DWRITE_TEXT_ALIGNMENT_LEADING),
            D2D_RECT_F { left: pres_r.left + 30.0, top: pres_r.top + 10.0, right: pres_r.right - 26.0, bottom: pres_r.top + 26.0 },
            &text_muted,
        );
        draw_chevron_right(ctx, Some(cache), pres_r.right - 14.0, pres_r.top + 34.0, &white_74);
        gfx.draw_cached_text(
            ctx,
            &format!("{:.0} hPa  ·  {}", weather.pressure_hpa, pressure_trend_loc(weather, lang)),
            17.5,
            DWRITE_FONT_WEIGHT_LIGHT,
            Some(DWRITE_TEXT_ALIGNMENT_LEADING),
            D2D_RECT_F { left: pres_r.left + 14.0, top: pres_r.top + 28.0, right: pres_r.right - 34.0, bottom: pres_r.top + 56.0 },
            &text_primary,
        );
    });
    push_scroll_hit(&mut flyout.hit_targets, pres_r, pres_act, flyout.overview_scroll_y);
    y += pres_h + 32.0;
    pop_wf_stagger(ctx, r4_saved);

    unsafe {
        ctx.SetTransform(&prev_transform);
        ctx.PopLayer();
    }

    // Floating city search autocomplete dropdown + "Use My Location" row above all scrolled cards.
    if (flyout.editing_city || flyout.city_dropdown_anim.value > 0.02) && capture_hits {
        let p = flyout.city_dropdown_anim.value;
        let alpha = p.clamp(0.0, 1.0);
        let scale = (0.94 + 0.06 * p).clamp(0.85, 1.06);
        let mut dd_tf = Matrix3x2::identity();
        let dd_layer = D2D1_LAYER_PARAMETERS1 {
            contentBounds: D2D_RECT_F { left: 0.0, top: 0.0, right: w, bottom: h },
            geometricMask: ManuallyDrop::new(None),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: alpha,
            opacityBrush: ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        unsafe {
            ctx.GetTransform(&mut dd_tf);
            ctx.PushLayer(&dd_layer, None);
            ctx.SetTransform(&mul_matrix3x2(
                scale_around_matrix(w * 0.5, 46.0, scale, 0.0, (1.0 - p) * -6.0),
                dd_tf,
            ));
        }
        let auto_on = state.config.weather.auto_location && state.config.weather.location_consent_granted;
        draw_flyout_city_dropdown(gfx, ctx, cache, w, pad, header_right, flyout, lang, auto_on, is_dark)?;
        unsafe {
            ctx.SetTransform(&dd_tf);
            ctx.PopLayer();
            drop(ManuallyDrop::into_inner(dd_layer.geometricMask));
            drop(ManuallyDrop::into_inner(dd_layer.opacityBrush));
        }
    }

    // Compact location consent prompt overlay inside the Weather Flyout.
    if (flyout.show_location_prompt || flyout.location_prompt_anim.value > 0.02) && capture_hits {
        let p = flyout.location_prompt_anim.value;
        let alpha = p.clamp(0.0, 1.0);
        let scale = (0.92 + 0.08 * p).clamp(0.82, 1.08);
        let mut m_tf = Matrix3x2::identity();
        let m_layer = D2D1_LAYER_PARAMETERS1 {
            contentBounds: D2D_RECT_F { left: 0.0, top: 0.0, right: w, bottom: h },
            geometricMask: ManuallyDrop::new(None),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: alpha,
            opacityBrush: ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        unsafe {
            ctx.GetTransform(&mut m_tf);
            ctx.PushLayer(&m_layer, None);
            ctx.SetTransform(&mul_matrix3x2(
                scale_around_matrix(w * 0.5, h * 0.5, scale, 0.0, 0.0),
                m_tf,
            ));
        }
        draw_flyout_location_prompt(gfx, ctx, cache, w, h, flyout, lang, is_dark)?;
        unsafe {
            ctx.SetTransform(&m_tf);
            ctx.PopLayer();
            drop(ManuallyDrop::into_inner(m_layer.geometricMask));
            drop(ManuallyDrop::into_inner(m_layer.opacityBrush));
        }
    }

    let viewport_h = (h - scroll_top - 6.0).max(100.0);
    let content_h = y - scroll_top;
    Ok((content_h - viewport_h).max(0.0))
}

fn push_wf_stagger(
    ctx: &ID2D1DeviceContext,
    w: f32,
    h: f32,
    progress: f32,
    opacity: f32,
) -> Option<Matrix3x2> {
    if (progress - 1.0).abs() < 0.001 && opacity >= 0.999 {
        return None;
    }
    let mut prev_tf = Matrix3x2::identity();
    let dy = (1.0 - progress) * 14.0;
    let params = D2D1_LAYER_PARAMETERS1 {
        contentBounds: D2D_RECT_F { left: 0.0, top: 0.0, right: w, bottom: h },
        geometricMask: ManuallyDrop::new(None),
        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        maskTransform: Matrix3x2::identity(),
        opacity: opacity.clamp(0.0, 1.0),
        opacityBrush: ManuallyDrop::new(None),
        layerOptions: D2D1_LAYER_OPTIONS1_NONE,
    };
    unsafe {
        ctx.GetTransform(&mut prev_tf);
        ctx.PushLayer(&params, None);
        ctx.SetTransform(&mul_matrix3x2(Matrix3x2::translation(0.0, dy), prev_tf));
    }
    drop(ManuallyDrop::into_inner(params.geometricMask));
    drop(ManuallyDrop::into_inner(params.opacityBrush));
    Some(prev_tf)
}

fn pop_wf_stagger(ctx: &ID2D1DeviceContext, saved: Option<Matrix3x2>) {
    if let Some(prev_tf) = saved {
        unsafe {
            ctx.SetTransform(&prev_tf);
            ctx.PopLayer();
        }
    }
}

fn with_wf_scale<F: FnOnce()>(ctx: &ID2D1DeviceContext, rect: D2D_RECT_F, scale: f32, draw: F) {
    if (scale - 1.0).abs() < 0.001 {
        draw();
        return;
    }
    let mut prev_tf = Matrix3x2::identity();
    let local = scale_around_matrix(
        (rect.left + rect.right) * 0.5,
        (rect.top + rect.bottom) * 0.5,
        scale,
        0.0,
        0.0,
    );
    unsafe {
        ctx.GetTransform(&mut prev_tf);
        ctx.SetTransform(&mul_matrix3x2(local, prev_tf));
    }
    draw();
    unsafe {
        ctx.SetTransform(&prev_tf);
    }
}

fn draw_flyout_city_dropdown(
    gfx: &GraphicsContext,
    ctx: &ID2D1DeviceContext,
    cache: &RefCell<D2DCache>,
    _w: f32,
    pad: f32,
    header_right: f32,
    flyout: &mut WeatherFlyoutState,
    lang: Language,
    auto_location_on: bool,
    is_dark: bool,
) -> Result<()> {
    let sug_count = flyout.city_suggestions.len().min(5);
    let row_h = 34.0;
    let locate_h = 34.0;
    let err_h = if flyout.location_error.is_some() { 22.0 } else { 0.0 };
    let status_h = if sug_count == 0 && flyout.city_search_loading { 30.0 } else { 0.0 };
    let dd_h = 6.0 + locate_h + err_h + sug_count as f32 * row_h + status_h;
    let dd = D2D_RECT_F {
        left: pad,
        top: 46.0,
        right: header_right.max(pad + 180.0),
        bottom: 46.0 + dd_h,
    };
    let pal = ThemePalette::for_theme(if is_dark { ResolvedTheme::Dark } else { ResolvedTheme::Light });
    let bg = cache.borrow_mut().solid(
        ctx,
        if is_dark { rgba(0.06, 0.11, 0.20, 0.94) } else { rgba(0.97, 0.98, 1.0, 0.96) },
    )?;
    let border = cache.borrow_mut().solid(ctx, pal.flyout_border)?;
    let hov_b = cache.borrow_mut().solid(
        ctx,
        if is_dark { rgba(1.0, 1.0, 1.0, 0.14) } else { rgba(0.08, 0.12, 0.22, 0.08) },
    )?;
    let div_b = cache.borrow_mut().solid(
        ctx,
        if is_dark { rgba(1.0, 1.0, 1.0, 0.12) } else { rgba(0.08, 0.12, 0.22, 0.10) },
    )?;
    let pri_b = cache.borrow_mut().solid(ctx, pal.text_primary)?;
    let sec_b = cache.borrow_mut().solid(ctx, pal.text_secondary)?;
    let acc_c = if is_dark { rgba(0.45, 0.78, 1.0, 0.98) } else { rgba(0.00, 0.40, 0.90, 0.96) };
    let acc_b = cache.borrow_mut().solid(ctx, acc_c)?;

    let rr = D2D1_ROUNDED_RECT {
        rect: dd,
        radiusX: FLUENT_CARD_RADIUS,
        radiusY: FLUENT_CARD_RADIUS,
    };
    unsafe {
        ctx.FillRoundedRectangle(&rr, &bg);
        ctx.DrawRoundedRectangle(&rr, &border, 1.0, None);
    }

    let loc_row = D2D_RECT_F {
        left: dd.left + 4.0,
        top: dd.top + 3.0,
        right: dd.right - 4.0,
        bottom: dd.top + 3.0 + locate_h,
    };
    let turn_off_w = if auto_location_on { 68.0 } else { 0.0 };
    let loc_click_r = D2D_RECT_F {
        right: (loc_row.right - turn_off_w - if auto_location_on { 4.0 } else { 0.0 }).max(loc_row.left + 80.0),
        ..loc_row
    };
    if flyout.hovered_action == Some(WeatherFlyoutAction::RequestAutoLocation) {
        unsafe {
            ctx.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT { rect: loc_click_r, radiusX: 7.0, radiusY: 7.0 },
                &hov_b,
            );
        }
    }
    draw_fluent_locate_icon_cached(
        ctx,
        Some(cache),
        D2D_RECT_F { left: loc_row.left + 8.0, top: loc_row.top + 9.0, right: loc_row.left + 23.0, bottom: loc_row.top + 24.0 },
        &acc_c,
    );
    let n_fmt = gfx.create_text_format(11.5, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
    let s_fmt = gfx.create_text_format(9.5, DWRITE_FONT_WEIGHT_NORMAL)?;
    let loc_lbl = if flyout.locating {
        i18n::locating_status(lang)
    } else if auto_location_on {
        i18n::auto_location_on_label(lang)
    } else {
        i18n::btn_use_my_location(lang)
    };
    draw_single_line(
        ctx,
        loc_lbl,
        &n_fmt,
        D2D_RECT_F { left: loc_row.left + 30.0, top: loc_row.top, right: loc_click_r.right - 6.0, bottom: loc_row.bottom },
        &acc_b,
    );
    if flyout.editing_city {
        flyout.hit_targets.push((loc_click_r, WeatherFlyoutAction::RequestAutoLocation));
    }

    if auto_location_on {
        let off_r = D2D_RECT_F {
            left: loc_row.right - turn_off_w + 2.0,
            top: loc_row.top + 5.0,
            right: loc_row.right - 4.0,
            bottom: loc_row.bottom - 5.0,
        };
        let off_hov = flyout.hovered_action == Some(WeatherFlyoutAction::DisableAutoLocation);
        let off_bg = cache.borrow_mut().solid(
            ctx,
            if off_hov { rgba(1.0, 0.34, 0.30, 0.38) } else { rgba(1.0, 0.34, 0.30, 0.22) },
        )?;
        let off_fg = cache.borrow_mut().solid(ctx, rgba(1.0, 0.72, 0.70, 0.98))?;
        let off_fmt = gfx.create_aligned_text_format(10.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER)?;
        unsafe {
            ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: off_r, radiusX: 7.0, radiusY: 7.0 }, &off_bg);
        }
        draw_single_line(ctx, i18n::btn_turn_off(lang), &off_fmt, off_r, &off_fg);
        if flyout.editing_city {
            flyout.hit_targets.push((off_r, WeatherFlyoutAction::DisableAutoLocation));
        }
    }

    let mut cy = loc_row.bottom;
    if let Some(ref err_msg) = flyout.location_error {
        let err_b = cache.borrow_mut().solid(ctx, rgba(1.0, 0.56, 0.52, 0.95))?;
        draw_single_line(
            ctx,
            err_msg,
            &s_fmt,
            D2D_RECT_F { left: dd.left + 12.0, top: cy, right: dd.right - 12.0, bottom: cy + err_h },
            &err_b,
        );
        cy += err_h;
    }
    if sug_count > 0 || flyout.city_search_loading {
        draw_divider(ctx, dd.left + 10.0, dd.right - 10.0, cy + 1.0, &div_b);
        cy += 2.0;
    }

    if sug_count == 0 && flyout.city_search_loading {
        draw_single_line(
            ctx,
            i18n::city_searching(lang),
            &s_fmt,
            D2D_RECT_F { left: dd.left + 12.0, top: cy, right: dd.right - 12.0, bottom: cy + status_h },
            &sec_b,
        );
    }

    for i in 0..sug_count {
        let item = flyout.city_suggestions[i].clone();
        let row = D2D_RECT_F {
            left: dd.left + 4.0,
            top: cy + i as f32 * row_h,
            right: dd.right - 4.0,
            bottom: cy + (i + 1) as f32 * row_h,
        };
        let act = WeatherFlyoutAction::SelectCitySuggestion(i);
        if flyout.selected_suggestion == Some(i) || flyout.hovered_action == Some(act) {
            unsafe {
                ctx.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT { rect: row, radiusX: 7.0, radiusY: 7.0 },
                    &hov_b,
                );
            }
        }
        draw_location_pin_icon_cached(
            ctx,
            Some(cache),
            D2D_RECT_F { left: row.left + 9.0, top: row.top + 10.0, right: row.left + 22.0, bottom: row.top + 23.0 },
            &pal.text_muted,
        );
        draw_single_line(
            ctx,
            &item.name,
            &n_fmt,
            D2D_RECT_F { left: row.left + 30.0, top: row.top + 2.0, right: row.right - 8.0, bottom: row.top + 19.0 },
            &pri_b,
        );
        let sec = item.secondary_label();
        if !sec.is_empty() {
            draw_single_line(
                ctx,
                &sec,
                &s_fmt,
                D2D_RECT_F { left: row.left + 30.0, top: row.top + 17.0, right: row.right - 8.0, bottom: row.bottom - 2.0 },
                &sec_b,
            );
        }
        flyout.hit_targets.push((row, act));
    }

    Ok(())
}

fn draw_flyout_location_prompt(
    gfx: &GraphicsContext,
    ctx: &ID2D1DeviceContext,
    cache: &RefCell<D2DCache>,
    w: f32,
    h: f32,
    flyout: &mut WeatherFlyoutState,
    lang: Language,
    is_dark: bool,
) -> Result<()> {
    if flyout.show_location_prompt {
        flyout.hit_targets.clear();
        flyout.hit_targets.push((
            D2D_RECT_F { left: 0.0, top: 0.0, right: w, bottom: h },
            WeatherFlyoutAction::DismissLocationConsent,
        ));
    }
    let pal = ThemePalette::for_theme(if is_dark { ResolvedTheme::Dark } else { ResolvedTheme::Light });
    let scrim = cache.borrow_mut().solid(
        ctx,
        if is_dark { rgba(0.0, 0.0, 0.0, 0.56) } else { rgba(0.08, 0.12, 0.22, 0.28) },
    )?;
    unsafe {
        ctx.FillRectangle(&D2D_RECT_F { left: 0.0, top: 0.0, right: w, bottom: h }, &scrim);
    }

    let mw = (w - 36.0).clamp(240.0, 340.0);
    let mh = 216.0;
    let modal = D2D_RECT_F {
        left: (w - mw) * 0.5,
        top: (h - mh) * 0.5,
        right: (w + mw) * 0.5,
        bottom: (h + mh) * 0.5,
    };
    let bg = cache.borrow_mut().solid(
        ctx,
        if is_dark { rgba(0.08, 0.13, 0.22, 0.96) } else { rgba(0.97, 0.98, 1.0, 0.98) },
    )?;
    let border = cache.borrow_mut().solid(ctx, pal.flyout_border)?;
    let pri_b = cache.borrow_mut().solid(ctx, pal.text_primary)?;
    let sec_b = cache.borrow_mut().solid(ctx, pal.text_secondary)?;
    let acc_c = pal.accent_bg;
    let acc_b = cache.borrow_mut().solid(ctx, acc_c)?;
    let acc_fg = cache.borrow_mut().solid(ctx, pal.accent_fg)?;
    let pill_b = cache.borrow_mut().solid(ctx, pal.button_bg)?;
    let pill_hov = cache.borrow_mut().solid(ctx, pal.button_hover_bg)?;

    unsafe {
        ctx.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: modal,
                radiusX: FLUENT_CARD_RADIUS,
                radiusY: FLUENT_CARD_RADIUS,
            },
            &bg,
        );
        ctx.DrawRoundedRectangle(
            &D2D1_ROUNDED_RECT {
                rect: modal,
                radiusX: FLUENT_CARD_RADIUS,
                radiusY: FLUENT_CARD_RADIUS,
            },
            &border,
            1.0,
            None,
        );
    }
    draw_fluent_shield_icon_cached(
        ctx,
        Some(cache),
        D2D_RECT_F { left: modal.left + 16.0, top: modal.top + 16.0, right: modal.left + 38.0, bottom: modal.top + 38.0 },
        &acc_c,
    );
    let t_fmt = gfx.create_text_format(14.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?;
    draw_single_line(
        ctx,
        i18n::perm_location_title(lang),
        &t_fmt,
        D2D_RECT_F { left: modal.left + 46.0, top: modal.top + 14.0, right: modal.right - 16.0, bottom: modal.top + 40.0 },
        &pri_b,
    );
    let b_fmt = gfx.create_wrapped_text_format(11.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING)?;
    if let Ok((layout, _)) = gfx.measure_wrapped_text_layout(i18n::perm_location_body(lang), &b_fmt, mw - 32.0) {
        unsafe {
            ctx.DrawTextLayout(
                D2D_POINT_2F { x: modal.left + 16.0, y: modal.top + 48.0 },
                &layout,
                &sec_b,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
    }

    let gap = 8.0;
    let bw = (mw - 32.0 - gap) * 0.5;
    let by0 = modal.bottom - 48.0;
    let by1 = modal.bottom - 16.0;
    let deny_r = D2D_RECT_F { left: modal.left + 16.0, top: by0, right: modal.left + 16.0 + bw, bottom: by1 };
    let allow_r = D2D_RECT_F { left: deny_r.right + gap, top: by0, right: modal.right - 16.0, bottom: by1 };
    let bfmt = gfx.create_aligned_text_format(11.5, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER)?;
    unsafe {
        ctx.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT { rect: deny_r, radiusX: 8.0, radiusY: 8.0 },
            if flyout.hovered_action == Some(WeatherFlyoutAction::DismissLocationConsent) { &pill_hov } else { &pill_b },
        );
        ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: allow_r, radiusX: 8.0, radiusY: 8.0 }, &acc_b);
    }
    draw_single_line(ctx, i18n::btn_deny_location(lang), &bfmt, deny_r, &pri_b);
    draw_single_line(ctx, i18n::btn_allow_location(lang), &bfmt, allow_r, &acc_fg);
    if flyout.show_location_prompt {
        flyout.hit_targets.push((modal, WeatherFlyoutAction::ConsumeModalBody));
        flyout.hit_targets.push((deny_r, WeatherFlyoutAction::DismissLocationConsent));
        flyout.hit_targets.push((allow_r, WeatherFlyoutAction::ConfirmLocationConsent));
    }
    Ok(())
}

/// Airy iOS 26 Liquid Glass Bento card fill + crisp top-lit hairline specular rim.
/// When `backdrop` is provided, fills the card with the live GPU Gaussian-blurred weather scene
/// so rain/snow particles visibly blur as they glide behind foreground glass cards.
pub(crate) fn draw_ios_weather_card(
    ctx: &ID2D1DeviceContext,
    cache: &RefCell<D2DCache>,
    rect: D2D_RECT_F,
    hovered: bool,
    interactive: bool,
    radius: f32,
    is_dark: bool,
) {
    draw_ios_weather_card_smooth(
        ctx,
        cache,
        rect,
        if hovered { 1.0 } else { 0.0 },
        interactive,
        radius,
        is_dark,
    );
}

pub(crate) fn draw_ios_weather_card_smooth(
    ctx: &ID2D1DeviceContext,
    cache: &RefCell<D2DCache>,
    rect: D2D_RECT_F,
    hover_t: f32,
    interactive: bool,
    radius: f32,
    is_dark: bool,
) {
    if weather_backdrop::draw_frosted_weather_card_backdrop(
        ctx,
        cache,
        rect,
        hover_t,
        radius,
        is_dark,
    ) {
        return;
    }

    let ht = hover_t.clamp(0.0, 1.0);
    let (fill, border) = if is_dark {
        (
            rgba(0.05, 0.07, 0.11, 0.44 + 0.08 * ht),
            rgba(1.0, 1.0, 1.0, 0.14 + 0.10 * ht),
        )
    } else {
        (
            rgba(0.96, 0.98, 1.0, 0.56 + 0.10 * ht),
            rgba(0.08, 0.12, 0.22, 0.12 + 0.06 * ht),
        )
    };
    draw_liquid_glass_rect_cached(
        ctx,
        Some(cache),
        rect,
        radius,
        Some(fill),
        Some(border),
        true,
        if interactive { 0.5 * ht } else { 0.0 },
        None,
        is_dark,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_metric_tile(
    gfx: &GraphicsContext,
    ctx: &ID2D1DeviceContext,
    cache: &RefCell<D2DCache>,
    rect: D2D_RECT_F,
    label: &str,
    value: &str,
    subtitle: &str,
    hover_t: f32,
    is_dark: bool,
    chevron_col: &D2D1_COLOR_F,
    tp: &ID2D1SolidColorBrush,
    tm: &ID2D1SolidColorBrush,
    ts: &ID2D1SolidColorBrush,
) {
    draw_ios_weather_card_smooth(ctx, cache, rect, hover_t, true, 18.0, is_dark);
    gfx.draw_cached_text(
        ctx,
        label,
        10.5,
        DWRITE_FONT_WEIGHT_SEMI_BOLD,
        Some(DWRITE_TEXT_ALIGNMENT_LEADING),
        D2D_RECT_F { left: rect.left + 28.0, top: rect.top + 10.0, right: rect.right - 22.0, bottom: rect.top + 26.0 },
        tm,
    );
    draw_chevron_right(ctx, Some(cache), rect.right - 12.0, rect.top + 18.0, chevron_col);
    gfx.draw_cached_text(
        ctx,
        value,
        23.0,
        DWRITE_FONT_WEIGHT_LIGHT,
        Some(DWRITE_TEXT_ALIGNMENT_LEADING),
        D2D_RECT_F { left: rect.left + 12.0, top: rect.top + 28.0, right: rect.right - 10.0, bottom: rect.top + 60.0 },
        tp,
    );
    gfx.draw_cached_text(
        ctx,
        subtitle,
        10.5,
        DWRITE_FONT_WEIGHT_NORMAL,
        Some(DWRITE_TEXT_ALIGNMENT_LEADING),
        D2D_RECT_F { left: rect.left + 12.0, top: rect.top + 64.0, right: rect.right - 10.0, bottom: rect.top + 84.0 },
        ts,
    );
}

fn build_temperature_curve_geo(
    ctx: &ID2D1DeviceContext,
    pts: &[(f32, f32)],
) -> Option<ID2D1PathGeometry> {
    if pts.len() < 2 {
        return None;
    }
    let factory = unsafe { ctx.GetFactory().ok()? };
    let path = unsafe { factory.CreatePathGeometry().ok()? };
    let sink = unsafe { path.Open().ok()? };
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
        sink.Close().ok()?;
    }
    Some(path)
}

/// Draws a cached smooth cubic Bezier curve shifted by `-scroll_x` with cached brushes.
fn draw_temperature_curve_cached(
    ctx: &ID2D1DeviceContext,
    cache: &RefCell<D2DCache>,
    geo: Option<&ID2D1PathGeometry>,
    pts: &[(f32, f32)],
    scroll_x: f32,
    is_dark: bool,
) -> Result<()> {
    if pts.is_empty() {
        return Ok(());
    }
    let glow_brush = cache.borrow_mut().solid(
        ctx,
        if is_dark { rgba(1.0, 1.0, 1.0, 0.20) } else { rgba(0.08, 0.32, 0.68, 0.16) },
    )?;
    let line_brush = cache.borrow_mut().solid(
        ctx,
        if is_dark { rgba(1.0, 1.0, 1.0, 0.90) } else { rgba(0.08, 0.32, 0.68, 0.92) },
    )?;
    let dot_halo = cache.borrow_mut().solid(
        ctx,
        if is_dark { rgba(1.0, 1.0, 1.0, 0.26) } else { rgba(0.08, 0.32, 0.68, 0.42) },
    )?;
    let dot_fill = cache.borrow_mut().solid(ctx, rgba(1.0, 1.0, 1.0, 0.98))?;

    let mut prev_tf = Matrix3x2::identity();
    unsafe {
        ctx.GetTransform(&mut prev_tf);
        ctx.SetTransform(&mul_matrix3x2(Matrix3x2::translation(-scroll_x, 0.0), prev_tf));
        if let Some(path) = geo {
            ctx.DrawGeometry(path, &glow_brush, 5.0, None);
            ctx.DrawGeometry(path, &line_brush, 2.0, None);
        }
        for &(x, y) in pts {
            ctx.FillEllipse(
                &D2D1_ELLIPSE { point: D2D_POINT_2F { x, y }, radiusX: 4.8, radiusY: 4.8 },
                &dot_halo,
            );
            ctx.FillEllipse(
                &D2D1_ELLIPSE { point: D2D_POINT_2F { x, y }, radiusX: 3.0, radiusY: 3.0 },
                &dot_fill,
            );
        }
        ctx.SetTransform(&prev_tf);
    }
    Ok(())
}

fn draw_glass_button(
    ctx: &ID2D1DeviceContext,
    cache: Option<&RefCell<D2DCache>>,
    rect: D2D_RECT_F,
    bg: &ID2D1SolidColorBrush,
    is_dark: bool,
) {
    let w = (rect.right - rect.left).max(1.0);
    let h = (rect.bottom - rect.top).max(1.0);
    let radius = capsule_radius(w, h);
    let col = unsafe { bg.GetColor() };
    let is_hov = if is_dark { col.a > 0.20 } else { col.a > 0.10 };
    draw_liquid_glass_rect_cached(
        ctx,
        cache,
        rect,
        radius,
        Some(col),
        None,
        true,
        if is_hov { 1.0 } else { 0.0 },
        None,
        is_dark,
    );
}

fn draw_divider(
    ctx: &ID2D1DeviceContext,
    x0: f32,
    x1: f32,
    y: f32,
    brush: &ID2D1SolidColorBrush,
) {
    unsafe {
        ctx.DrawLine(
            D2D_POINT_2F { x: x0, y },
            D2D_POINT_2F { x: x1, y },
            brush,
            1.0,
            None,
        );
    }
}

pub(crate) fn draw_single_line(
    ctx: &ID2D1DeviceContext,
    text: &str,
    format: &windows::Win32::Graphics::DirectWrite::IDWriteTextFormat,
    rect: D2D_RECT_F,
    brush: &ID2D1SolidColorBrush,
) {
    let utf16: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        ctx.DrawText(
            &utf16,
            format,
            &rect,
            brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
            DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}

fn inset_rect(r: D2D_RECT_F, amount: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.left + amount,
        top: r.top + amount,
        right: r.right - amount,
        bottom: r.bottom - amount,
    }
}

pub(crate) fn rgba(r: f32, g: f32, b: f32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r, g, b, a }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::TemperatureUnit;
    use crate::weather::types::{DailyForecastItem, HourlyForecastItem};

    fn sample_weather(condition: WeatherCondition, precip: Option<u8>) -> WeatherData {
        WeatherData {
            provider: WeatherProvider::OpenMeteo,
            city_name: "Çankaya".into(),
            country: Some("Turkey".into()),
            latitude: 39.9,
            longitude: 32.85,
            current_time: "2026-12-20T12:00".into(),
            temperature: 6.4,
            apparent_temperature: 4.1,
            humidity_percent: 58,
            dew_point: -1.2,
            wind_speed_kmh: 12.0,
            wind_direction_deg: 180.0,
            wind_gusts_kmh: 22.0,
            precip_mm: 0.0,
            pressure_hpa: 1018.0,
            uv_index: 2.5,
            weather_code: 0,
            is_day: true,
            condition,
            description: "Clear sky".into(),
            unit: TemperatureUnit::Celsius,
            air_quality: None,
            hourly: vec![HourlyForecastItem {
                time: "2026-12-20T12:00".into(),
                temp: 6.4,
                weather_code: 0,
                is_day: true,
                precip_prob: precip,
                ..Default::default()
            }],
            daily: vec![DailyForecastItem {
                date: "2026-12-20".into(),
                temp_max: 11.2,
                temp_min: -0.8,
                weather_code: 0,
                precip_prob_max: precip,
                ..Default::default()
            }],
        }
    }

    #[test]
    fn sky_gradients_cover_all_conditions_with_valid_channels() {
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
            let acrylic = sky_gradient_for_condition(cond, true);
            let solid = sky_gradient_for_condition(cond, false);
            for c in acrylic {
                assert!((0.0..=1.0).contains(&c.r));
                assert!((0.0..=1.0).contains(&c.g));
                assert!((0.0..=1.0).contains(&c.b));
                assert!((0.35..=0.70).contains(&c.a));
            }
            for c in solid {
                assert!((c.a - 1.0).abs() < 1e-4);
            }
        }
        let day = sky_gradient_for_condition(WeatherCondition::ClearDay, false)[0];
        let night = sky_gradient_for_condition(WeatherCondition::ClearNight, false)[0];
        assert!(day.b > night.b);
    }

    #[test]
    fn weather_summary_reflects_condition_high_low_and_precip() {
        let clear = sample_weather(WeatherCondition::ClearDay, Some(5));
        assert_eq!(
            build_weather_summary(&clear),
            "Clear skies expected today. High of 11°, low of -1°."
        );

        let cloudy_wet = sample_weather(WeatherCondition::Cloudy, Some(70));
        let summary = build_weather_summary(&cloudy_wet);
        assert!(summary.contains("Mostly cloudy"));
        assert!(summary.contains("70%"));
        assert!(summary.contains("High of 11°"));
        assert!(summary.contains("low of -1°"));
    }

    #[test]
    fn curve_points_normalize_temps_and_handle_flat_series() {
        let pts = compute_curve_points(&[10.0, 20.0, 15.0], &[0.0, 50.0, 100.0], 10.0, 50.0);
        assert_eq!(pts.len(), 3);
        assert!((pts[0].1 - 50.0).abs() < 1e-4);
        assert!((pts[1].1 - 10.0).abs() < 1e-4);
        assert!((pts[2].1 - 30.0).abs() < 1e-4);

        let flat = compute_curve_points(&[5.0, 5.0, 5.0], &[0.0, 25.0, 50.0], 10.0, 50.0);
        for &(_, y) in &flat {
            assert!((y - 30.0).abs() < 1e-4);
        }
    }

    #[test]
    fn weather_flyout_state_push_pop_and_reset() {
        let mut st = WeatherFlyoutState::default();
        assert_eq!(st.screen, WeatherScreen::Overview);
        assert!(!st.is_transitioning());
        assert!(!st.pop_screen());

        st.push_screen(WeatherScreen::Wind);
        assert_eq!(st.screen, WeatherScreen::Wind);
        assert_eq!(st.prev_screen, WeatherScreen::Overview);
        assert!(st.slide_forward);
        assert!(st.is_transitioning());

        st.overview_max_scroll = 300.0;
        st.detail_max_scroll = 200.0;
        st.on_mouse_wheel(-120);
        assert!(st.detail_scroll_target > 0.0);
        assert_eq!(st.overview_scroll_target, 0.0);

        assert!(st.pop_screen());
        assert_eq!(st.screen, WeatherScreen::Overview);
        assert_eq!(st.prev_screen, WeatherScreen::Wind);
        assert!(!st.slide_forward);
        assert!(st.is_transitioning());

        st.reset_to_overview();
        assert_eq!(st.screen, WeatherScreen::Overview);
        assert!(!st.is_transitioning());
        assert_eq!(st.detail_scroll_target, 0.0);
        assert_eq!(st.hourly_scroll_target, 0.0);
        assert!(st.cursor_pos.is_none());
    }

    #[test]
    fn hourly_strip_metrics_allow_12_hour_horizontal_scroll() {
        let (col_w_12, max_12) = compute_hourly_strip_metrics(12, 340.0);
        assert!(col_w_12 > 50.0 && col_w_12 < 70.0);
        assert!(max_12 > 340.0, "12 hours must scroll well beyond 5.5 visible columns");

        let (_col_w_5, max_5) = compute_hourly_strip_metrics(5, 340.0);
        assert_eq!(max_5, 0.0);
        assert_eq!(compute_hourly_strip_metrics(0, 340.0).1, 0.0);
    }
}
