use crate::config::{TemperatureUnit, WeatherProvider};
use crate::weather::open_meteo::GeoLocation;
use crate::weather::types::{
    wmo_description, wmo_to_condition, DailyForecastItem, HourlyForecastItem, WeatherData,
};
use anyhow::{anyhow, Context, Result};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct WttrResponse {
    current_condition: Vec<WttrCurrent>,
    #[serde(default)]
    weather: Vec<WttrDay>,
}

#[derive(Debug, Deserialize)]
struct WttrCurrent {
    #[serde(default, rename = "temp_C")]
    temp_c: String,
    #[serde(default, rename = "temp_F")]
    temp_f: String,
    #[serde(default, rename = "FeelsLikeC")]
    feels_c: String,
    #[serde(default, rename = "FeelsLikeF")]
    feels_f: String,
    #[serde(default)]
    humidity: String,
    #[serde(default, rename = "windspeedKmph")]
    wind_kmph: String,
    #[serde(default, rename = "winddirDegree")]
    wind_deg: String,
    #[serde(default, rename = "precipMM")]
    precip_mm: String,
    #[serde(default)]
    pressure: String,
    #[serde(default, rename = "uvIndex")]
    uv_index: String,
    #[serde(default, rename = "weatherCode")]
    weather_code: String,
    #[serde(default, rename = "localObsDateTime")]
    local_obs: String,
}

#[derive(Debug, Deserialize)]
struct WttrDay {
    #[serde(default)]
    date: String,
    #[serde(default, rename = "maxtempC")]
    max_c: String,
    #[serde(default, rename = "mintempC")]
    min_c: String,
    #[serde(default, rename = "maxtempF")]
    max_f: String,
    #[serde(default, rename = "mintempF")]
    min_f: String,
    #[serde(default, rename = "uvIndex")]
    uv_index: String,
    #[serde(default)]
    astronomy: Vec<WttrAstronomy>,
    #[serde(default)]
    hourly: Vec<WttrHourly>,
}

#[derive(Debug, Deserialize)]
struct WttrAstronomy {
    #[serde(default)]
    sunrise: String,
    #[serde(default)]
    sunset: String,
}

#[derive(Debug, Deserialize)]
struct WttrHourly {
    #[serde(default)]
    time: String,
    #[serde(default, rename = "tempC")]
    temp_c: String,
    #[serde(default, rename = "tempF")]
    temp_f: String,
    #[serde(default, rename = "weatherCode")]
    weather_code: String,
    #[serde(default, rename = "chanceofrain")]
    chance_rain: String,
    #[serde(default, rename = "precipMM")]
    precip_mm: String,
    #[serde(default, rename = "windspeedKmph")]
    wind_kmph: String,
    #[serde(default, rename = "WindGustKmph")]
    gust_kmph: String,
    #[serde(default)]
    humidity: String,
    #[serde(default, rename = "uvIndex")]
    uv_index: String,
    #[serde(default)]
    pressure: String,
}

pub fn wwo_to_wmo(wwo: u16) -> u8 {
    match wwo {
        113 => 0,
        116 => 2,
        119 | 122 => 3,
        143 | 248 | 260 => 45,
        176 | 263 | 266 | 281 | 284 => 51,
        293 | 296 | 353 => 61,
        299 | 302 | 356 => 63,
        305 | 308 | 359 => 65,
        182 | 185 | 311 | 314 | 317 | 320 => 66,
        179 | 227 | 230 | 323 | 326 | 329 | 332 | 335 | 338 | 368 | 371 => 73,
        200 | 386 | 389 | 392 | 395 => 95,
        _ => 2,
    }
}

/// Converts `"07:32 AM"` / `"05:45 PM"` to `"07:32"` / `"17:45"`.
pub fn parse_12h_to_24h(s: &str) -> Option<String> {
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() != 2 {
        return None;
    }
    let (hh_s, mm_s) = parts[0].split_once(':')?;
    let mut hh: u32 = hh_s.parse().ok()?;
    let mm: u32 = mm_s.parse().ok()?;
    let ampm = parts[1].to_ascii_uppercase();
    if ampm == "PM" && hh < 12 {
        hh += 12;
    } else if ampm == "AM" && hh == 12 {
        hh = 0;
    }
    Some(format!("{hh:02}:{mm:02}"))
}

fn parse_f(s: &str, fallback: f32) -> f32 {
    s.trim().parse::<f32>().unwrap_or(fallback)
}

pub async fn fetch_wttr(
    client: &reqwest::Client,
    geo: &GeoLocation,
    units: TemperatureUnit,
) -> Result<WeatherData> {
    let url = format!("https://wttr.in/{:.4},{:.4}?format=j1", geo.latitude, geo.longitude);
    let resp = client
        .get(&url)
        .header(reqwest::header::USER_AGENT, "taskbar-widgets/0.1")
        .send()
        .await
        .context("wttr.in request failed")?
        .error_for_status()
        .context("wttr.in returned error status")?;
    let body = resp.text().await.context("Failed reading wttr.in body")?;
    parse_wttr_json(&body, geo, units)
}

pub fn parse_wttr_json(
    json: &str,
    geo: &GeoLocation,
    units: TemperatureUnit,
) -> Result<WeatherData> {
    let parsed: WttrResponse = serde_json::from_str(json).context("Failed parsing wttr.in JSON")?;
    let cur = parsed
        .current_condition
        .first()
        .ok_or_else(|| anyhow!("wttr.in response missing current_condition"))?;

    let temp = match units {
        TemperatureUnit::Celsius => parse_f(&cur.temp_c, 0.0),
        TemperatureUnit::Fahrenheit => parse_f(&cur.temp_f, 32.0),
    };
    let feels = match units {
        TemperatureUnit::Celsius => parse_f(&cur.feels_c, temp),
        TemperatureUnit::Fahrenheit => parse_f(&cur.feels_f, temp),
    };
    let humidity = parse_f(&cur.humidity, 0.0).round().clamp(0.0, 100.0) as u8;
    let wind_kmh = parse_f(&cur.wind_kmph, 0.0);
    let code = wwo_to_wmo(cur.weather_code.trim().parse::<u16>().unwrap_or(116));
    let is_day = !cur.local_obs.to_ascii_uppercase().contains("PM")
        || cur.local_obs.contains("12:")
        || cur.local_obs.contains("01:")
        || cur.local_obs.contains("02:")
        || cur.local_obs.contains("03:")
        || cur.local_obs.contains("04:")
        || cur.local_obs.contains("05:");

    let dew_offset = match units {
        TemperatureUnit::Celsius => (100.0 - humidity as f32) / 5.0,
        TemperatureUnit::Fahrenheit => ((100.0 - humidity as f32) / 5.0) * 1.8,
    };

    let mut hourly = Vec::new();
    let mut daily = Vec::new();
    let mut current_time = parsed
        .weather
        .first()
        .map(|d| format!("{}T12:00", d.date))
        .unwrap_or_default();

    for (di, day) in parsed.weather.iter().take(7).enumerate() {
        let astro = day.astronomy.first();
        let sunrise = astro.and_then(|a| parse_12h_to_24h(&a.sunrise));
        let sunset = astro.and_then(|a| parse_12h_to_24h(&a.sunset));

        let mut day_code = code;
        let mut day_precip = 0.0f32;
        let mut day_prob: Option<u8> = None;
        let mut day_wind = 0.0f32;

        for (hi, h) in day.hourly.iter().enumerate() {
            let hh_num = h.time.trim().parse::<u32>().unwrap_or((hi as u32) * 300) / 100;
            let hh = hh_num.min(23);
            let h_code = wwo_to_wmo(h.weather_code.trim().parse::<u16>().unwrap_or(116));
            let h_temp = match units {
                TemperatureUnit::Celsius => parse_f(&h.temp_c, temp),
                TemperatureUnit::Fahrenheit => parse_f(&h.temp_f, temp),
            };
            let h_prob = h.chance_rain.trim().parse::<u8>().ok();
            let h_mm = parse_f(&h.precip_mm, 0.0);
            let h_wind = parse_f(&h.wind_kmph, wind_kmh);
            let h_gust = parse_f(&h.gust_kmph, h_wind);
            let h_hum = parse_f(&h.humidity, humidity as f32).round().clamp(0.0, 100.0) as u8;
            let h_uv = parse_f(&h.uv_index, 0.0);
            let h_pres = parse_f(&h.pressure, 1013.0);

            if hi == 4 {
                day_code = h_code;
            }
            day_precip += h_mm;
            day_prob = match (day_prob, h_prob) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (None, b) => b,
                (a, None) => a,
            };
            day_wind = day_wind.max(h_wind);

            if di == 0 && hi == 0 && current_time.is_empty() {
                current_time = format!("{}T{hh:02}:00", day.date);
            }

            if hourly.len() < 48 {
                hourly.push(HourlyForecastItem {
                    time: format!("{}T{hh:02}:00", day.date),
                    temp: h_temp,
                    weather_code: h_code,
                    is_day: (6..=19).contains(&hh),
                    precip_prob: h_prob,
                    precip_mm: h_mm,
                    wind_speed_kmh: h_wind,
                    wind_gusts_kmh: h_gust,
                    humidity: h_hum,
                    uv_index: h_uv,
                    pressure_hpa: h_pres,
                });
            }
        }

        daily.push(DailyForecastItem {
            date: day.date.clone(),
            temp_max: match units {
                TemperatureUnit::Celsius => parse_f(&day.max_c, temp),
                TemperatureUnit::Fahrenheit => parse_f(&day.max_f, temp),
            },
            temp_min: match units {
                TemperatureUnit::Celsius => parse_f(&day.min_c, temp),
                TemperatureUnit::Fahrenheit => parse_f(&day.min_f, temp),
            },
            apparent_max: None,
            apparent_min: None,
            weather_code: day_code,
            precip_prob_max: day_prob,
            precip_sum_mm: day_precip,
            wind_max_kmh: day_wind,
            uv_max: parse_f(&day.uv_index, 0.0),
            sunrise,
            sunset,
        });
    }

    Ok(WeatherData {
        provider: WeatherProvider::WttrIn,
        city_name: geo.name.clone(),
        country: geo.country.clone(),
        latitude: geo.latitude,
        longitude: geo.longitude,
        current_time,
        temperature: temp,
        apparent_temperature: feels,
        humidity_percent: humidity,
        dew_point: temp - dew_offset,
        wind_speed_kmh: wind_kmh,
        wind_direction_deg: parse_f(&cur.wind_deg, 0.0),
        wind_gusts_kmh: wind_kmh * 1.35,
        precip_mm: parse_f(&cur.precip_mm, 0.0),
        pressure_hpa: parse_f(&cur.pressure, 1013.0),
        uv_index: parse_f(&cur.uv_index, 0.0),
        weather_code: code,
        is_day,
        condition: wmo_to_condition(code, is_day),
        description: wmo_description(code).to_string(),
        unit: units,
        air_quality: None,
        hourly,
        daily,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weather::types::WeatherCondition;

    #[test]
    fn parses_wttr_fixture_and_12h_times() {
        assert_eq!(parse_12h_to_24h("07:32 AM").as_deref(), Some("07:32"));
        assert_eq!(parse_12h_to_24h("05:45 PM").as_deref(), Some("17:45"));
        assert_eq!(parse_12h_to_24h("12:10 AM").as_deref(), Some("00:10"));
        assert_eq!(parse_12h_to_24h("12:10 PM").as_deref(), Some("12:10"));

        let geo = GeoLocation {
            query: "London".into(),
            name: "London".into(),
            country: Some("UK".into()),
            latitude: 51.5074,
            longitude: -0.1278,
        };
        let json = r#"{
            "current_condition": [{
                "temp_C": "11",
                "temp_F": "52",
                "FeelsLikeC": "9",
                "FeelsLikeF": "48",
                "humidity": "78",
                "windspeedKmph": "20",
                "winddirDegree": "240",
                "precipMM": "0.4",
                "pressure": "1008",
                "uvIndex": "2",
                "weatherCode": "296",
                "localObsDateTime": "2026-12-20 11:15 AM"
            }],
            "weather": [{
                "date": "2026-12-20",
                "maxtempC": "13",
                "mintempC": "7",
                "maxtempF": "55",
                "mintempF": "45",
                "uvIndex": "3",
                "astronomy": [{ "sunrise": "08:03 AM", "sunset": "03:54 PM" }],
                "hourly": [{
                    "time": "900",
                    "tempC": "10",
                    "tempF": "50",
                    "weatherCode": "116",
                    "chanceofrain": "40",
                    "precipMM": "0.2",
                    "windspeedKmph": "18",
                    "WindGustKmph": "29",
                    "humidity": "76",
                    "uvIndex": "1",
                    "pressure": "1009"
                }]
            }]
        }"#;
        let w = parse_wttr_json(json, &geo, TemperatureUnit::Celsius).expect("parse wttr");
        assert_eq!(w.provider, WeatherProvider::WttrIn);
        assert!((w.temperature - 11.0).abs() < 1e-3);
        assert_eq!(w.condition, WeatherCondition::Rain);
        assert_eq!(w.daily.len(), 1);
        assert_eq!(w.daily[0].sunrise.as_deref(), Some("08:03"));
        assert_eq!(w.daily[0].sunset.as_deref(), Some("15:54"));
        assert_eq!(w.hourly.len(), 1);
        assert_eq!(w.hourly[0].precip_prob, Some(40));
    }
}
