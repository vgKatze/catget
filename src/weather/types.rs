use crate::config::{Language, TemperatureUnit, WeatherProvider};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatherCondition {
    ClearDay,
    ClearNight,
    PartlyCloudyDay,
    PartlyCloudyNight,
    Cloudy,
    Fog,
    Drizzle,
    Rain,
    Snow,
    Thunderstorm,
}

#[derive(Debug, Clone, Default)]
pub struct AirQualityData {
    pub us_aqi: Option<u16>,
    pub eu_aqi: Option<u16>,
    pub pm2_5: Option<f32>,
    pub pm10: Option<f32>,
    pub no2: Option<f32>,
    pub o3: Option<f32>,
    pub co: Option<f32>,
}

#[derive(Debug, Clone, Default)]
pub struct HourlyForecastItem {
    pub time: String,
    pub temp: f32,
    pub weather_code: u8,
    pub is_day: bool,
    pub precip_prob: Option<u8>,
    pub precip_mm: f32,
    pub wind_speed_kmh: f32,
    pub wind_gusts_kmh: f32,
    pub humidity: u8,
    pub uv_index: f32,
    pub pressure_hpa: f32,
}

#[derive(Debug, Clone, Default)]
pub struct DailyForecastItem {
    pub date: String,
    pub temp_max: f32,
    pub temp_min: f32,
    pub apparent_max: Option<f32>,
    pub apparent_min: Option<f32>,
    pub weather_code: u8,
    pub precip_prob_max: Option<u8>,
    pub precip_sum_mm: f32,
    pub wind_max_kmh: f32,
    pub uv_max: f32,
    pub sunrise: Option<String>,
    pub sunset: Option<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct CitySuggestion {
    pub name: String,
    pub admin1: Option<String>,
    pub country: Option<String>,
    pub latitude: f64,
    pub longitude: f64,
}

impl CitySuggestion {
    #[allow(dead_code)]
    pub fn display_label(&self) -> String {
        let mut parts: Vec<&str> = vec![self.name.as_str()];
        if let Some(a1) = self.admin1.as_deref() {
            let trimmed = a1.trim();
            if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case(&self.name) {
                parts.push(trimmed);
            }
        }
        if let Some(c) = self.country.as_deref() {
            let trimmed = c.trim();
            if !trimmed.is_empty() {
                parts.push(trimmed);
            }
        }
        parts.join(", ")
    }

    pub fn secondary_label(&self) -> String {
        let mut parts: Vec<&str> = Vec::new();
        if let Some(a1) = self.admin1.as_deref() {
            let trimmed = a1.trim();
            if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case(&self.name) {
                parts.push(trimmed);
            }
        }
        if let Some(c) = self.country.as_deref() {
            let trimmed = c.trim();
            if !trimmed.is_empty() {
                parts.push(trimmed);
            }
        }
        parts.join(", ")
    }
}

#[derive(Debug, Clone)]
pub struct DetectedLocation {
    pub city: String,
    pub country: Option<String>,
    pub latitude: f64,
    pub longitude: f64,
    pub source: String,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct WeatherData {
    pub provider: WeatherProvider,
    pub city_name: String,
    pub country: Option<String>,
    pub latitude: f64,
    pub longitude: f64,
    pub current_time: String,
    pub temperature: f32,
    pub apparent_temperature: f32,
    pub humidity_percent: u8,
    pub dew_point: f32,
    pub wind_speed_kmh: f32,
    pub wind_direction_deg: f32,
    pub wind_gusts_kmh: f32,
    pub precip_mm: f32,
    pub pressure_hpa: f32,
    pub uv_index: f32,
    pub weather_code: u8,
    pub is_day: bool,
    pub condition: WeatherCondition,
    pub description: String,
    pub unit: TemperatureUnit,
    pub air_quality: Option<AirQualityData>,
    pub hourly: Vec<HourlyForecastItem>,
    pub daily: Vec<DailyForecastItem>,
}

impl WeatherData {
    pub fn format_short_temp(&self) -> String {
        format!("{}°", self.temperature.round() as i32)
    }

    #[allow(dead_code)]
    pub fn unit_symbol(&self) -> &'static str {
        match self.unit {
            TemperatureUnit::Celsius => "C",
            TemperatureUnit::Fahrenheit => "F",
        }
    }

    /// Returns up to `count` upcoming hourly items starting at or after `current_time`'s hour.
    pub fn upcoming_hourly(&self, count: usize) -> Vec<&HourlyForecastItem> {
        let start_idx = if self.current_time.len() >= 13 {
            let prefix = &self.current_time[..13];
            self.hourly
                .iter()
                .position(|h| h.time.len() >= 13 && &h.time[..13] >= prefix)
                .unwrap_or(0)
        } else {
            0
        };
        self.hourly.iter().skip(start_idx).take(count).collect()
    }
}

#[allow(dead_code)]
pub fn format_short_day_label(date_iso: &str, index: usize) -> String {
    format_short_day_label_loc(date_iso, index, Language::En)
}

pub fn format_short_day_label_loc(date_iso: &str, index: usize, lang: Language) -> String {
    if index == 0 {
        return match lang {
            Language::En => "Today".to_string(),
            Language::Tr => "Bugün".to_string(),
        };
    }
    if index == 1 {
        return match lang {
            Language::En => "Tomorrow".to_string(),
            Language::Tr => "Yarın".to_string(),
        };
    }
    let parts: Vec<&str> = date_iso.split('-').collect();
    if parts.len() == 3 {
        let month = match (lang, parts[1]) {
            (Language::En, "01") => "Jan",
            (Language::En, "02") => "Feb",
            (Language::En, "03") => "Mar",
            (Language::En, "04") => "Apr",
            (Language::En, "05") => "May",
            (Language::En, "06") => "Jun",
            (Language::En, "07") => "Jul",
            (Language::En, "08") => "Aug",
            (Language::En, "09") => "Sep",
            (Language::En, "10") => "Oct",
            (Language::En, "11") => "Nov",
            (Language::En, "12") => "Dec",
            (Language::Tr, "01") => "Oca",
            (Language::Tr, "02") => "Şub",
            (Language::Tr, "03") => "Mar",
            (Language::Tr, "04") => "Nis",
            (Language::Tr, "05") => "May",
            (Language::Tr, "06") => "Haz",
            (Language::Tr, "07") => "Tem",
            (Language::Tr, "08") => "Ağu",
            (Language::Tr, "09") => "Eyl",
            (Language::Tr, "10") => "Eki",
            (Language::Tr, "11") => "Kas",
            (Language::Tr, "12") => "Ara",
            _ => return date_iso.to_string(),
        };
        let day = parts[2].trim_start_matches('0');
        let day = if day.is_empty() { "0" } else { day };
        return match lang {
            Language::En => format!("{month} {day}"),
            Language::Tr => format!("{day} {month}"),
        };
    }
    date_iso.to_string()
}

#[allow(dead_code)]
pub fn wind_compass_label(deg: f32) -> &'static str {
    wind_compass_label_loc(deg, Language::En)
}

pub fn wind_compass_label_loc(deg: f32, lang: Language) -> &'static str {
    let norm = ((deg % 360.0) + 360.0) % 360.0;
    let idx = ((norm + 22.5) / 45.0).floor() as usize % 8;
    const DIRS_EN: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
    const DIRS_TR: [&str; 8] = ["K", "KD", "D", "GD", "G", "GB", "B", "KB"];
    match lang {
        Language::En => DIRS_EN[idx],
        Language::Tr => DIRS_TR[idx],
    }
}

#[allow(dead_code)]
pub fn uv_risk_label(uv: f32) -> &'static str {
    uv_risk_label_loc(uv, Language::En)
}

pub fn uv_risk_label_loc(uv: f32, lang: Language) -> &'static str {
    match lang {
        Language::En => {
            if uv < 3.0 {
                "Low"
            } else if uv < 6.0 {
                "Moderate"
            } else if uv < 8.0 {
                "High"
            } else if uv < 11.0 {
                "Very High"
            } else {
                "Extreme"
            }
        }
        Language::Tr => {
            if uv < 3.0 {
                "Düşük"
            } else if uv < 6.0 {
                "Orta"
            } else if uv < 8.0 {
                "Yüksek"
            } else if uv < 11.0 {
                "Çok Yüksek"
            } else {
                "Aşırı"
            }
        }
    }
}

#[allow(dead_code)]
pub fn aqi_category(aqi: u16) -> (&'static str, &'static str) {
    aqi_category_loc(aqi, Language::En)
}

pub fn aqi_category_loc(aqi: u16, lang: Language) -> (&'static str, &'static str) {
    match lang {
        Language::En => match aqi {
            0..=50 => ("Good", "Clean air with little or no health risk."),
            51..=100 => ("Moderate", "Acceptable air quality for most people."),
            101..=150 => (
                "Sensitive",
                "Sensitive groups should limit prolonged outdoor exertion.",
            ),
            151..=200 => (
                "Unhealthy",
                "Everyone may begin to experience minor health effects.",
            ),
            201..=300 => (
                "Very Poor",
                "Health alert: reduce prolonged outdoor activity.",
            ),
            _ => ("Hazardous", "Avoid outdoor exertion when possible."),
        },
        Language::Tr => match aqi {
            0..=50 => ("İyi", "Temiz hava; sağlık riski yok denecek kadar az."),
            51..=100 => ("Orta", "Çoğu kişi için kabul edilebilir hava kalitesi."),
            101..=150 => (
                "Hassas",
                "Hassas gruplar uzun süreli dış mekan eforunu sınırlamalı.",
            ),
            151..=200 => (
                "Sağlıksız",
                "Herkes hafif düzeyde sağlık etkileri hissedebilir.",
            ),
            201..=300 => (
                "Çok Kötü",
                "Sağlık uyarısı: uzun süreli dış aktiviteleri azaltın.",
            ),
            _ => ("Tehlikeli", "Mümkün olduğunca dış mekanda efor sarf etmeyin."),
        },
    }
}

/// Computes pressure trend label by comparing the latest hourly reading with ~3h ahead/behind.
#[allow(dead_code)]
pub fn pressure_trend(weather: &WeatherData) -> &'static str {
    pressure_trend_loc(weather, Language::En)
}

pub fn pressure_trend_loc(weather: &WeatherData, lang: Language) -> &'static str {
    let upcoming = weather.upcoming_hourly(4);
    let (Some(first), Some(last)) = (upcoming.first(), upcoming.last()) else {
        return match lang {
            Language::En => "Steady",
            Language::Tr => "Sabit",
        };
    };
    let delta = last.pressure_hpa - first.pressure_hpa;
    match lang {
        Language::En => {
            if first.pressure_hpa <= 0.0 || last.pressure_hpa <= 0.0 {
                "Steady"
            } else if delta >= 1.2 {
                "Rising"
            } else if delta <= -1.2 {
                "Falling"
            } else {
                "Steady"
            }
        }
        Language::Tr => {
            if first.pressure_hpa <= 0.0 || last.pressure_hpa <= 0.0 {
                "Sabit"
            } else if delta >= 1.2 {
                "Yükseliyor"
            } else if delta <= -1.2 {
                "Düşüyor"
            } else {
                "Sabit"
            }
        }
    }
}

/// Parses `HH:MM` from either `"HH:MM"` or ISO `"YYYY-MM-DDTHH:MM"` into minutes since midnight.
pub fn parse_hhmm_minutes(s: &str) -> Option<u32> {
    let time_part = if let Some((_, rhs)) = s.split_once('T') {
        rhs
    } else {
        s
    };
    if time_part.len() < 5 {
        return None;
    }
    let hh: u32 = time_part.get(0..2)?.parse().ok()?;
    let mm: u32 = time_part.get(3..5)?.parse().ok()?;
    if hh > 23 || mm > 59 {
        return None;
    }
    Some(hh * 60 + mm)
}

pub fn format_hhmm(s: &str) -> String {
    let time_part = if let Some((_, rhs)) = s.split_once('T') {
        rhs
    } else {
        s
    };
    time_part.chars().take(5).collect()
}

pub fn compute_solar_progress(
    current_time: &str,
    sunrise: Option<&str>,
    sunset: Option<&str>,
) -> f32 {
    let (Some(now_m), Some(sr_m), Some(ss_m)) = (
        parse_hhmm_minutes(current_time),
        sunrise.and_then(parse_hhmm_minutes),
        sunset.and_then(parse_hhmm_minutes),
    ) else {
        return 0.5;
    };
    if ss_m <= sr_m {
        return 0.5;
    }
    ((now_m as f32 - sr_m as f32) / (ss_m as f32 - sr_m as f32)).clamp(0.0, 1.0)
}

pub fn format_daylight_duration(sunrise: Option<&str>, sunset: Option<&str>) -> String {
    let (Some(sr_m), Some(ss_m)) = (
        sunrise.and_then(parse_hhmm_minutes),
        sunset.and_then(parse_hhmm_minutes),
    ) else {
        return "--".to_string();
    };
    if ss_m <= sr_m {
        return "--".to_string();
    }
    let total = ss_m - sr_m;
    format!("{}h {:02}m", total / 60, total % 60)
}

pub fn wmo_to_condition(code: u8, is_day: bool) -> WeatherCondition {
    match code {
        0 => {
            if is_day {
                WeatherCondition::ClearDay
            } else {
                WeatherCondition::ClearNight
            }
        }
        1 | 2 => {
            if is_day {
                WeatherCondition::PartlyCloudyDay
            } else {
                WeatherCondition::PartlyCloudyNight
            }
        }
        3 => WeatherCondition::Cloudy,
        45 | 48 => WeatherCondition::Fog,
        51 | 53 | 55 | 56 | 57 => WeatherCondition::Drizzle,
        61 | 63 | 65 | 66 | 67 | 80 | 81 | 82 => WeatherCondition::Rain,
        71 | 73 | 75 | 77 | 85 | 86 => WeatherCondition::Snow,
        95 | 96 | 99 => WeatherCondition::Thunderstorm,
        _ => {
            if is_day {
                WeatherCondition::PartlyCloudyDay
            } else {
                WeatherCondition::PartlyCloudyNight
            }
        }
    }
}

pub fn wmo_description(code: u8) -> &'static str {
    wmo_description_loc(code, Language::En)
}

pub fn wmo_description_loc(code: u8, lang: Language) -> &'static str {
    match lang {
        Language::En => match code {
            0 => "Clear sky",
            1 => "Mainly clear",
            2 => "Partly cloudy",
            3 => "Overcast",
            45 => "Fog",
            48 => "Depositing rime fog",
            51 => "Light drizzle",
            53 => "Moderate drizzle",
            55 => "Dense drizzle",
            56 | 57 => "Freezing drizzle",
            61 => "Light rain",
            63 => "Moderate rain",
            65 => "Heavy rain",
            66 | 67 => "Freezing rain",
            71 => "Light snow",
            73 => "Moderate snow",
            75 => "Heavy snow",
            77 => "Snow grains",
            80 => "Light rain showers",
            81 => "Moderate rain showers",
            82 => "Violent rain showers",
            85 | 86 => "Snow showers",
            95 => "Thunderstorm",
            96 | 99 => "Thunderstorm with hail",
            _ => "Unknown",
        },
        Language::Tr => match code {
            0 => "Açık",
            1 => "Az bulutlu",
            2 => "Parçalı bulutlu",
            3 => "Kapalı",
            45 => "Sisli",
            48 => "Kırağı sisli",
            51 => "Hafif çisenti",
            53 => "Orta çisenti",
            55 => "Yoğun çisenti",
            56 | 57 => "Dondurucu çisenti",
            61 => "Hafif yağmur",
            63 => "Orta yağmur",
            65 => "Şiddetli yağmur",
            66 | 67 => "Dondurucu yağmur",
            71 => "Hafif kar",
            73 => "Orta kar",
            75 => "Yoğun kar",
            77 => "Kar taneleri",
            80 => "Hafif sağanak",
            81 => "Orta sağanak",
            82 => "Şiddetli sağanak",
            85 | 86 => "Kar sağanağı",
            95 => "Gök gürültülü fırtına",
            96 | 99 => "Dolulu fırtına",
            _ => "Bilinmiyor",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_weather() -> WeatherData {
        WeatherData {
            provider: WeatherProvider::OpenMeteo,
            city_name: "Istanbul".into(),
            country: Some("Turkey".into()),
            latitude: 41.0,
            longitude: 28.9,
            current_time: "2026-12-20T11:15".into(),
            temperature: 13.6,
            apparent_temperature: 12.1,
            humidity_percent: 65,
            dew_point: 7.2,
            wind_speed_kmh: 14.0,
            wind_direction_deg: 225.0,
            wind_gusts_kmh: 24.0,
            precip_mm: 0.0,
            pressure_hpa: 1015.0,
            uv_index: 3.2,
            weather_code: 2,
            is_day: true,
            condition: WeatherCondition::PartlyCloudyDay,
            description: "Partly cloudy".into(),
            unit: TemperatureUnit::Celsius,
            air_quality: None,
            hourly: vec![],
            daily: vec![],
        }
    }

    #[test]
    fn maps_wmo_codes_day_and_night() {
        assert_eq!(wmo_to_condition(0, true), WeatherCondition::ClearDay);
        assert_eq!(wmo_to_condition(0, false), WeatherCondition::ClearNight);
        assert_eq!(wmo_to_condition(2, true), WeatherCondition::PartlyCloudyDay);
        assert_eq!(
            wmo_to_condition(2, false),
            WeatherCondition::PartlyCloudyNight
        );
        assert_eq!(wmo_to_condition(3, true), WeatherCondition::Cloudy);
        assert_eq!(wmo_to_condition(45, false), WeatherCondition::Fog);
        assert_eq!(wmo_to_condition(53, true), WeatherCondition::Drizzle);
        assert_eq!(wmo_to_condition(61, true), WeatherCondition::Rain);
        assert_eq!(wmo_to_condition(73, false), WeatherCondition::Snow);
        assert_eq!(wmo_to_condition(95, true), WeatherCondition::Thunderstorm);
    }

    #[test]
    fn formats_short_temp_rounded() {
        assert_eq!(base_weather().format_short_temp(), "14°");
    }

    #[test]
    fn upcoming_hourly_slices_across_midnight() {
        let mut data = base_weather();
        data.current_time = "2026-12-20T23:20".into();
        data.hourly = vec![
            HourlyForecastItem {
                time: "2026-12-20T22:00".into(),
                temp: 10.0,
                weather_code: 0,
                is_day: false,
                ..Default::default()
            },
            HourlyForecastItem {
                time: "2026-12-20T23:00".into(),
                temp: 9.0,
                weather_code: 0,
                is_day: false,
                ..Default::default()
            },
            HourlyForecastItem {
                time: "2026-12-21T00:00".into(),
                temp: 8.0,
                weather_code: 2,
                is_day: false,
                precip_prob: Some(15),
                ..Default::default()
            },
            HourlyForecastItem {
                time: "2026-12-21T01:00".into(),
                temp: 7.0,
                weather_code: 2,
                is_day: false,
                precip_prob: Some(25),
                ..Default::default()
            },
        ];
        let slice = data.upcoming_hourly(3);
        assert_eq!(slice.len(), 3);
        assert_eq!(slice[0].time, "2026-12-20T23:00");
        assert_eq!(slice[1].time, "2026-12-21T00:00");
        assert_eq!(slice[2].time, "2026-12-21T01:00");
    }

    #[test]
    fn formats_day_labels() {
        assert_eq!(format_short_day_label("2026-12-20", 0), "Today");
        assert_eq!(format_short_day_label("2026-12-21", 1), "Tomorrow");
        assert_eq!(format_short_day_label("2026-12-22", 2), "Dec 22");
        assert_eq!(format_short_day_label("2027-01-05", 3), "Jan 5");
    }

    #[test]
    fn meteorological_helpers_handle_edge_cases() {
        assert_eq!(wind_compass_label(0.0), "N");
        assert_eq!(wind_compass_label(90.0), "E");
        assert_eq!(wind_compass_label(225.0), "SW");
        assert_eq!(wind_compass_label(-45.0), "NW");
        assert_eq!(wind_compass_label(359.0), "N");

        assert_eq!(uv_risk_label(1.5), "Low");
        assert_eq!(uv_risk_label(4.0), "Moderate");
        assert_eq!(uv_risk_label(7.2), "High");
        assert_eq!(uv_risk_label(9.0), "Very High");
        assert_eq!(uv_risk_label(12.0), "Extreme");

        assert_eq!(aqi_category(28).0, "Good");
        assert_eq!(aqi_category(75).0, "Moderate");
        assert_eq!(aqi_category(120).0, "Sensitive");
        assert_eq!(aqi_category(175).0, "Unhealthy");
        assert_eq!(aqi_category(240).0, "Very Poor");
        assert_eq!(aqi_category(360).0, "Hazardous");

        assert_eq!(parse_hhmm_minutes("2026-12-20T07:35"), Some(455));
        assert_eq!(parse_hhmm_minutes("17:05"), Some(1025));
        assert_eq!(parse_hhmm_minutes("invalid"), None);
        assert_eq!(format_hhmm("2026-12-20T07:35"), "07:35");

        let p = compute_solar_progress(
            "2026-12-20T12:00",
            Some("2026-12-20T07:00"),
            Some("2026-12-20T17:00"),
        );
        assert!((p - 0.5).abs() < 1e-4);
        assert_eq!(
            compute_solar_progress("2026-12-20T04:00", Some("07:00"), Some("17:00")),
            0.0
        );
        assert_eq!(
            compute_solar_progress("2026-12-20T22:00", Some("07:00"), Some("17:00")),
            1.0
        );
        assert_eq!(
            format_daylight_duration(Some("2026-12-20T07:15"), Some("2026-12-20T17:30")),
            "10h 15m"
        );

        let mut w = base_weather();
        w.hourly = vec![
            HourlyForecastItem { time: "2026-12-20T11:00".into(), pressure_hpa: 1010.0, ..Default::default() },
            HourlyForecastItem { time: "2026-12-20T12:00".into(), pressure_hpa: 1011.0, ..Default::default() },
            HourlyForecastItem { time: "2026-12-20T13:00".into(), pressure_hpa: 1012.0, ..Default::default() },
            HourlyForecastItem { time: "2026-12-20T14:00".into(), pressure_hpa: 1013.0, ..Default::default() },
        ];
        assert_eq!(pressure_trend(&w), "Rising");
        w.hourly[3].pressure_hpa = 1007.0;
        assert_eq!(pressure_trend(&w), "Falling");
        w.hourly[3].pressure_hpa = 1010.5;
        assert_eq!(pressure_trend(&w), "Steady");
    }

    #[test]
    fn localized_turkish_and_english_labels() {
        assert_eq!(format_short_day_label_loc("2026-12-20", 0, Language::Tr), "Bugün");
        assert_eq!(format_short_day_label_loc("2026-12-21", 1, Language::Tr), "Yarın");
        assert_eq!(format_short_day_label_loc("2026-12-22", 2, Language::Tr), "22 Ara");
        assert_eq!(wind_compass_label_loc(45.0, Language::Tr), "KD");
        assert_eq!(uv_risk_label_loc(4.0, Language::Tr), "Orta");
        assert_eq!(aqi_category_loc(20, Language::Tr).0, "İyi");
        assert_eq!(wmo_description_loc(2, Language::Tr), "Parçalı bulutlu");
    }
}
