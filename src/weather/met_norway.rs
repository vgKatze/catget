use crate::config::{TemperatureUnit, WeatherProvider};
use crate::weather::open_meteo::GeoLocation;
use crate::weather::types::{
    wmo_description, wmo_to_condition, DailyForecastItem, HourlyForecastItem, WeatherData,
};
use anyhow::{anyhow, Context, Result};
use serde::Deserialize;
use std::collections::BTreeMap;

const MET_NORWAY_URL: &str = "https://api.met.no/weatherapi/locationforecast/2.0/complete";

#[derive(Debug, Deserialize)]
struct MetResponse {
    properties: MetProperties,
}

#[derive(Debug, Deserialize)]
struct MetProperties {
    timeseries: Vec<MetTimeseries>,
}

#[derive(Debug, Deserialize)]
struct MetTimeseries {
    time: String,
    data: MetData,
}

#[derive(Debug, Deserialize)]
struct MetData {
    instant: MetInstant,
    #[serde(default)]
    next_1_hours: Option<MetPeriod>,
    #[serde(default)]
    next_6_hours: Option<MetPeriod>,
    #[serde(default)]
    next_12_hours: Option<MetPeriod>,
}

#[derive(Debug, Deserialize)]
struct MetInstant {
    details: MetInstantDetails,
}

#[derive(Debug, Deserialize)]
struct MetInstantDetails {
    air_temperature: Option<f32>,
    relative_humidity: Option<f32>,
    wind_speed: Option<f32>,
    wind_from_direction: Option<f32>,
    wind_speed_of_gust: Option<f32>,
    air_pressure_at_sea_level: Option<f32>,
    dew_point_temperature: Option<f32>,
    ultraviolet_index_clear_sky: Option<f32>,
}

#[derive(Debug, Deserialize)]
struct MetPeriod {
    summary: Option<MetSummary>,
    details: Option<MetPeriodDetails>,
}

#[derive(Debug, Deserialize)]
struct MetSummary {
    symbol_code: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MetPeriodDetails {
    precipitation_amount: Option<f32>,
    probability_of_precipitation: Option<f32>,
}

#[inline]
fn conv_temp(celsius: f32, units: TemperatureUnit) -> f32 {
    match units {
        TemperatureUnit::Celsius => celsius,
        TemperatureUnit::Fahrenheit => celsius * 1.8 + 32.0,
    }
}

/// Estimates precipitation probability (%) when a provider omits it (e.g. MET Norway outside Nordics).
pub fn estimate_precip_prob(p_mm: f32, wmo_code: u8) -> u8 {
    if p_mm >= 2.5 {
        90
    } else if p_mm >= 1.0 {
        80
    } else if p_mm >= 0.4 {
        65
    } else if p_mm >= 0.1 {
        45
    } else if p_mm > 0.0 {
        25
    } else if matches!(wmo_code, 95..=99) {
        75
    } else if matches!(wmo_code, 63..=65 | 73..=75 | 81..=82) {
        60
    } else if matches!(wmo_code, 51..=61 | 66..=71 | 80) {
        40
    } else {
        0
    }
}

pub fn met_symbol_to_wmo(symbol: &str) -> (u8, bool) {
    let s = symbol.to_ascii_lowercase();
    let is_day = !s.contains("_night");
    let base = s.split('_').next().unwrap_or(s.as_str());
    let code = if base.contains("thunder") {
        95
    } else if base.contains("heavysnow") {
        75
    } else if base.contains("lightsnow") || base.contains("snow") {
        71
    } else if base.contains("sleet") {
        66
    } else if base.contains("heavyrain") {
        65
    } else if base.contains("lightrain") || base.contains("rainshowers") {
        61
    } else if base.contains("rain") {
        63
    } else if base.contains("fog") {
        45
    } else if base == "cloudy" {
        3
    } else if base == "partlycloudy" {
        2
    } else if base == "fair" {
        1
    } else if base == "clearsky" {
        0
    } else {
        2
    };
    (code, is_day)
}

pub async fn fetch_met_norway(
    client: &reqwest::Client,
    geo: &GeoLocation,
    units: TemperatureUnit,
) -> Result<WeatherData> {
    let url = format!(
        "{MET_NORWAY_URL}?lat={:.4}&lon={:.4}",
        geo.latitude, geo.longitude
    );
    let resp = client
        .get(&url)
        .header(
            reqwest::header::USER_AGENT,
            "catget/0.3 (Windows desktop weather widget)",
        )
        .send()
        .await
        .context("MET Norway request failed")?
        .error_for_status()
        .context("MET Norway returned error status")?;
    let body = resp.text().await.context("Failed reading MET Norway body")?;
    parse_met_norway_json(&body, geo, units)
}

pub fn parse_met_norway_json(
    json: &str,
    geo: &GeoLocation,
    units: TemperatureUnit,
) -> Result<WeatherData> {
    let parsed: MetResponse =
        serde_json::from_str(json).context("Failed parsing MET Norway JSON")?;
    let first = parsed
        .properties
        .timeseries
        .first()
        .ok_or_else(|| anyhow!("MET Norway response contained no timeseries"))?;

    let d0 = &first.data.instant.details;
    let sym0 = first
        .data
        .next_1_hours
        .as_ref()
        .and_then(|p| p.summary.as_ref())
        .and_then(|s| s.symbol_code.as_deref())
        .or_else(|| {
            first
                .data
                .next_6_hours
                .as_ref()
                .and_then(|p| p.summary.as_ref())
                .and_then(|s| s.symbol_code.as_deref())
        })
        .unwrap_or("partlycloudy_day");
    let (code0, is_day0) = met_symbol_to_wmo(sym0);

    let temp_c = d0.air_temperature.unwrap_or(0.0);
    let wind_kmh = d0.wind_speed.unwrap_or(0.0) * 3.6;
    let gust_kmh = d0.wind_speed_of_gust.unwrap_or(d0.wind_speed.unwrap_or(0.0)) * 3.6;
    let humidity = d0.relative_humidity.unwrap_or(0.0).round().clamp(0.0, 100.0) as u8;
    let dew_c = d0
        .dew_point_temperature
        .unwrap_or(temp_c - (100.0 - humidity as f32) / 5.0);
    let precip0 = first
        .data
        .next_1_hours
        .as_ref()
        .and_then(|p| p.details.as_ref())
        .and_then(|d| d.precipitation_amount)
        .unwrap_or(0.0);

    let mut hourly = Vec::new();
    let mut daily_acc: BTreeMap<String, Vec<(f32, u8, f32, Option<u8>, f32, f32)>> =
        BTreeMap::new();

    for entry in &parsed.properties.timeseries {
        let iso = entry.time.trim_end_matches('Z');
        let time_short = if iso.len() >= 16 { &iso[..16] } else { iso };
        let det = &entry.data.instant.details;
        let sym = entry
            .data
            .next_1_hours
            .as_ref()
            .and_then(|p| p.summary.as_ref())
            .and_then(|s| s.symbol_code.as_deref())
            .or_else(|| {
                entry
                    .data
                    .next_6_hours
                    .as_ref()
                    .and_then(|p| p.summary.as_ref())
                    .and_then(|s| s.symbol_code.as_deref())
            })
            .unwrap_or(sym0);
        let (wc, day_flag) = met_symbol_to_wmo(sym);
        let t_c = det.air_temperature.unwrap_or(temp_c);
        let t = conv_temp(t_c, units);
        let p_mm = entry
            .data
            .next_1_hours
            .as_ref()
            .and_then(|p| p.details.as_ref())
            .and_then(|d| d.precipitation_amount)
            .or_else(|| {
                entry
                    .data
                    .next_6_hours
                    .as_ref()
                    .and_then(|p| p.details.as_ref())
                    .and_then(|d| d.precipitation_amount.map(|v| v / 6.0))
            })
            .unwrap_or(0.0);
        let p_prob = entry
            .data
            .next_1_hours
            .as_ref()
            .and_then(|p| p.details.as_ref())
            .and_then(|d| d.probability_of_precipitation)
            .or_else(|| {
                entry
                    .data
                    .next_6_hours
                    .as_ref()
                    .and_then(|p| p.details.as_ref())
                    .and_then(|d| d.probability_of_precipitation)
            })
            .or_else(|| {
                entry
                    .data
                    .next_12_hours
                    .as_ref()
                    .and_then(|p| p.details.as_ref())
                    .and_then(|d| d.probability_of_precipitation)
            })
            .map(|v| v.round().clamp(0.0, 100.0) as u8)
            .or_else(|| Some(estimate_precip_prob(p_mm, wc)));
        let w_kmh = det.wind_speed.unwrap_or(0.0) * 3.6;
        let g_kmh = det.wind_speed_of_gust.unwrap_or(det.wind_speed.unwrap_or(0.0)) * 3.6;
        let hum = det.relative_humidity.unwrap_or(0.0).round().clamp(0.0, 100.0) as u8;
        let uv = det.ultraviolet_index_clear_sky.unwrap_or(0.0);
        let pres = det.air_pressure_at_sea_level.unwrap_or(1013.0);

        if hourly.len() < 48 {
            hourly.push(HourlyForecastItem {
                time: time_short.to_string(),
                temp: t,
                weather_code: wc,
                is_day: day_flag,
                precip_prob: p_prob,
                precip_mm: p_mm,
                wind_speed_kmh: w_kmh,
                wind_gusts_kmh: g_kmh,
                humidity: hum,
                uv_index: uv,
                pressure_hpa: pres,
            });
        }

        if let Some(date) = iso.get(..10) {
            daily_acc
                .entry(date.to_string())
                .or_default()
                .push((t, wc, p_mm, p_prob, w_kmh, uv));
        }
    }

    let daily: Vec<DailyForecastItem> = daily_acc
        .into_iter()
        .take(7)
        .map(|(date, rows)| {
            let temp_min = rows.iter().map(|r| r.0).fold(f32::INFINITY, f32::min);
            let temp_max = rows.iter().map(|r| r.0).fold(f32::NEG_INFINITY, f32::max);
            let precip_sum_mm: f32 = rows.iter().map(|r| r.2).sum();
            let precip_prob_max = rows.iter().filter_map(|r| r.3).max();
            let wind_max_kmh = rows.iter().map(|r| r.4).fold(0.0f32, f32::max);
            let uv_max = rows.iter().map(|r| r.5).fold(0.0f32, f32::max);
            let weather_code = rows
                .get(rows.len() / 2)
                .map(|r| r.1)
                .unwrap_or(code0);
            DailyForecastItem {
                date,
                temp_max,
                temp_min,
                apparent_max: None,
                apparent_min: None,
                weather_code,
                precip_prob_max,
                precip_sum_mm,
                wind_max_kmh,
                uv_max,
                sunrise: None,
                sunset: None,
            }
        })
        .collect();

    let cur_iso = first.time.trim_end_matches('Z');
    let cur_time = if cur_iso.len() >= 16 {
        cur_iso[..16].to_string()
    } else {
        cur_iso.to_string()
    };

    Ok(WeatherData {
        provider: WeatherProvider::MetNorway,
        city_name: geo.name.clone(),
        country: geo.country.clone(),
        latitude: geo.latitude,
        longitude: geo.longitude,
        current_time: cur_time,
        temperature: conv_temp(temp_c, units),
        apparent_temperature: conv_temp(temp_c, units),
        humidity_percent: humidity,
        dew_point: conv_temp(dew_c, units),
        wind_speed_kmh: wind_kmh,
        wind_direction_deg: d0.wind_from_direction.unwrap_or(0.0),
        wind_gusts_kmh: gust_kmh,
        precip_mm: precip0,
        pressure_hpa: d0.air_pressure_at_sea_level.unwrap_or(1013.0),
        uv_index: d0.ultraviolet_index_clear_sky.unwrap_or(0.0),
        weather_code: code0,
        is_day: is_day0,
        condition: wmo_to_condition(code0, is_day0),
        description: wmo_description(code0).to_string(),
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
    fn parses_met_norway_compact_fixture_and_converts_units() {
        let geo = GeoLocation {
            query: "Oslo".into(),
            name: "Oslo".into(),
            country: Some("Norway".into()),
            latitude: 59.91,
            longitude: 10.75,
        };
        let json = r#"{
            "properties": {
                "timeseries": [
                    {
                        "time": "2026-12-20T12:00:00Z",
                        "data": {
                            "instant": {
                                "details": {
                                    "air_temperature": 10.0,
                                    "relative_humidity": 72.0,
                                    "wind_speed": 5.0,
                                    "wind_from_direction": 180.0,
                                    "air_pressure_at_sea_level": 1012.4
                                }
                            },
                            "next_1_hours": {
                                "summary": { "symbol_code": "lightrain_day" },
                                "details": { "precipitation_amount": 0.6, "probability_of_precipitation": 65.0 }
                            }
                        }
                    },
                    {
                        "time": "2026-12-21T03:00:00Z",
                        "data": {
                            "instant": {
                                "details": {
                                    "air_temperature": 4.0,
                                    "relative_humidity": 80.0,
                                    "wind_speed": 3.0,
                                    "wind_from_direction": 200.0,
                                    "air_pressure_at_sea_level": 1014.0
                                }
                            },
                            "next_1_hours": {
                                "summary": { "symbol_code": "clearsky_night" },
                                "details": { "precipitation_amount": 0.0 }
                            }
                        }
                    }
                ]
            }
        }"#;
        let w = parse_met_norway_json(json, &geo, TemperatureUnit::Fahrenheit).expect("parse met");
        assert_eq!(w.provider, WeatherProvider::MetNorway);
        assert!((w.temperature - 50.0).abs() < 1e-3);
        assert!((w.wind_speed_kmh - 18.0).abs() < 1e-3);
        assert_eq!(w.condition, WeatherCondition::Rain);
        assert_eq!(w.hourly.len(), 2);
        assert_eq!(w.daily.len(), 2);
        assert_eq!(w.hourly[0].precip_prob, Some(65), "0.4mm rain should estimate 65% when provider omits probability");
        assert_eq!(w.hourly[1].precip_prob, Some(0));
        assert_eq!(met_symbol_to_wmo("clearsky_night"), (0, false));
        assert_eq!(met_symbol_to_wmo("heavyrainandthunder"), (95, true));
    }

    #[test]
    fn estimate_precip_prob_scales_with_amount_and_wmo() {
        assert_eq!(estimate_precip_prob(0.0, 0), 0);
        assert_eq!(estimate_precip_prob(0.0, 61), 40);
        assert_eq!(estimate_precip_prob(0.0, 63), 60);
        assert_eq!(estimate_precip_prob(0.0, 95), 75);
        assert_eq!(estimate_precip_prob(0.05, 3), 25);
        assert_eq!(estimate_precip_prob(0.2, 3), 45);
        assert_eq!(estimate_precip_prob(0.6, 3), 65);
        assert_eq!(estimate_precip_prob(1.5, 3), 80);
        assert_eq!(estimate_precip_prob(3.2, 3), 90);
    }
}
