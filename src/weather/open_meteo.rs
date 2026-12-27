use crate::config::{Language, TemperatureUnit, WeatherProvider};
use crate::weather::types::{
    wmo_description, wmo_to_condition, AirQualityData, CitySuggestion, DailyForecastItem,
    HourlyForecastItem, WeatherData,
};
use anyhow::{anyhow, Context, Result};
use serde::Deserialize;
use tokio::sync::mpsc;
use tracing::debug;

const GEOCODE_URL: &str = "https://geocoding-api.open-meteo.com/v1/search";
const FORECAST_URL: &str = "https://api.open-meteo.com/v1/forecast";
const AIR_QUALITY_URL: &str = "https://air-quality-api.open-meteo.com/v1/air-quality";

#[derive(Debug, Clone)]
pub struct GeoLocation {
    pub query: String,
    pub name: String,
    pub country: Option<String>,
    pub latitude: f64,
    pub longitude: f64,
}

#[derive(Debug, Deserialize)]
struct GeocodeResponse {
    results: Option<Vec<GeocodeResult>>,
}

#[derive(Debug, Deserialize)]
struct GeocodeResult {
    name: String,
    #[serde(default)]
    admin1: Option<String>,
    country: Option<String>,
    latitude: f64,
    longitude: f64,
}

#[derive(Debug, Deserialize)]
struct ForecastResponse {
    current: CurrentBlock,
    hourly: Option<HourlyBlock>,
    daily: Option<DailyBlock>,
}

#[derive(Debug, Deserialize)]
struct CurrentBlock {
    #[serde(default)]
    time: String,
    temperature_2m: f32,
    relative_humidity_2m: Option<f32>,
    apparent_temperature: Option<f32>,
    is_day: Option<u8>,
    weather_code: Option<u8>,
    wind_speed_10m: Option<f32>,
    wind_direction_10m: Option<f32>,
    wind_gusts_10m: Option<f32>,
    precipitation: Option<f32>,
    pressure_msl: Option<f32>,
    uv_index: Option<f32>,
    dew_point_2m: Option<f32>,
}

#[derive(Debug, Deserialize)]
struct HourlyBlock {
    time: Vec<String>,
    temperature_2m: Vec<f32>,
    #[serde(default)]
    precipitation_probability: Vec<Option<f32>>,
    #[serde(default)]
    precipitation: Vec<Option<f32>>,
    #[serde(default)]
    weather_code: Vec<Option<u8>>,
    #[serde(default)]
    is_day: Vec<Option<u8>>,
    #[serde(default)]
    wind_speed_10m: Vec<Option<f32>>,
    #[serde(default)]
    wind_gusts_10m: Vec<Option<f32>>,
    #[serde(default)]
    relative_humidity_2m: Vec<Option<f32>>,
    #[serde(default)]
    uv_index: Vec<Option<f32>>,
    #[serde(default)]
    pressure_msl: Vec<Option<f32>>,
}

#[derive(Debug, Deserialize)]
struct DailyBlock {
    time: Vec<String>,
    temperature_2m_max: Vec<f32>,
    temperature_2m_min: Vec<f32>,
    #[serde(default)]
    apparent_temperature_max: Vec<Option<f32>>,
    #[serde(default)]
    apparent_temperature_min: Vec<Option<f32>>,
    #[serde(default)]
    weather_code: Vec<Option<u8>>,
    #[serde(default)]
    precipitation_probability_max: Vec<Option<f32>>,
    #[serde(default)]
    precipitation_sum: Vec<Option<f32>>,
    #[serde(default)]
    wind_speed_10m_max: Vec<Option<f32>>,
    #[serde(default)]
    uv_index_max: Vec<Option<f32>>,
    #[serde(default)]
    sunrise: Vec<Option<String>>,
    #[serde(default)]
    sunset: Vec<Option<String>>,
}

#[derive(Debug, Deserialize)]
struct AirQualityResponse {
    current: Option<AirQualityCurrent>,
}

#[derive(Debug, Deserialize)]
struct AirQualityCurrent {
    us_aqi: Option<f32>,
    european_aqi: Option<f32>,
    pm2_5: Option<f32>,
    pm10: Option<f32>,
    nitrogen_dioxide: Option<f32>,
    ozone: Option<f32>,
    carbon_monoxide: Option<f32>,
}

#[derive(Debug)]
#[allow(dead_code)]
pub enum WeatherCommand {
    Refresh,
    UpdateConfig(crate::config::WeatherConfig),
    Shutdown,
}

#[derive(Clone)]
#[allow(dead_code)]
pub struct WeatherServiceHandle {
    tx: mpsc::UnboundedSender<WeatherCommand>,
}

#[allow(dead_code)]
impl WeatherServiceHandle {
    pub fn request_refresh(&self) {
        let _ = self.tx.send(WeatherCommand::Refresh);
    }

    pub fn update_config(&self, cfg: crate::config::WeatherConfig) {
        let _ = self.tx.send(WeatherCommand::UpdateConfig(cfg));
    }

    pub fn shutdown(&self) {
        let _ = self.tx.send(WeatherCommand::Shutdown);
    }
}

pub async fn fetch_open_meteo_for_coords(
    client: &reqwest::Client,
    geo: &GeoLocation,
    units: TemperatureUnit,
) -> Result<WeatherData> {
    let unit_str = match units {
        TemperatureUnit::Celsius => "celsius",
        TemperatureUnit::Fahrenheit => "fahrenheit",
    };

    let lat_s = geo.latitude.to_string();
    let lon_s = geo.longitude.to_string();

    let forecast_fut = async {
        let resp = client
            .get(FORECAST_URL)
            .query(&[
                ("latitude", lat_s.as_str()),
                ("longitude", lon_s.as_str()),
                (
                    "current",
                    "temperature_2m,relative_humidity_2m,apparent_temperature,is_day,weather_code,wind_speed_10m,wind_direction_10m,wind_gusts_10m,precipitation,pressure_msl,uv_index,dew_point_2m",
                ),
                (
                    "hourly",
                    "temperature_2m,precipitation_probability,precipitation,weather_code,is_day,wind_speed_10m,wind_gusts_10m,relative_humidity_2m,uv_index,pressure_msl",
                ),
                (
                    "daily",
                    "weather_code,temperature_2m_max,temperature_2m_min,apparent_temperature_max,apparent_temperature_min,precipitation_probability_max,precipitation_sum,wind_speed_10m_max,uv_index_max,sunrise,sunset",
                ),
                ("temperature_unit", unit_str),
                ("timezone", "auto"),
                ("forecast_days", "7"),
            ])
            .send()
            .await
            .context("Open-Meteo forecast request failed")?
            .error_for_status()
            .context("Open-Meteo forecast returned error status")?;

        let body = resp.text().await.context("Failed reading forecast body")?;
        parse_forecast_json(&body, geo, units)
    };

    let aqi_fut = fetch_air_quality(client, &lat_s, &lon_s);

    let (forecast_res, aqi_opt) = tokio::join!(forecast_fut, aqi_fut);
    let mut weather = forecast_res?;
    weather.air_quality = aqi_opt;
    Ok(weather)
}

pub async fn search_city_suggestions(
    client: &reqwest::Client,
    query: &str,
    lang: Language,
) -> Result<Vec<CitySuggestion>> {
    let trimmed = query.trim();
    if trimmed.chars().count() < 2 {
        return Ok(Vec::new());
    }
    let lang_code = match lang {
        Language::En => "en",
        Language::Tr => "tr",
    };
    let resp = client
        .get(GEOCODE_URL)
        .query(&[
            ("name", trimmed),
            ("count", "6"),
            ("language", lang_code),
            ("format", "json"),
        ])
        .send()
        .await
        .context("Open-Meteo autocomplete request failed")?
        .error_for_status()
        .context("Open-Meteo autocomplete returned error status")?;

    let body = resp.text().await.context("Failed reading autocomplete body")?;
    parse_city_suggestions_json(&body)
}

pub fn parse_city_suggestions_json(json: &str) -> Result<Vec<CitySuggestion>> {
    let parsed: GeocodeResponse =
        serde_json::from_str(json).context("Failed parsing Open-Meteo suggestions JSON")?;
    let mut out = Vec::new();
    for r in parsed.results.unwrap_or_default() {
        out.push(CitySuggestion {
            name: r.name,
            admin1: r.admin1,
            country: r.country,
            latitude: r.latitude,
            longitude: r.longitude,
        });
    }
    Ok(out)
}

async fn fetch_air_quality(
    client: &reqwest::Client,
    lat: &str,
    lon: &str,
) -> Option<AirQualityData> {
    let resp = client
        .get(AIR_QUALITY_URL)
        .query(&[
            ("latitude", lat),
            ("longitude", lon),
            (
                "current",
                "us_aqi,european_aqi,pm2_5,pm10,nitrogen_dioxide,ozone,carbon_monoxide",
            ),
            ("timezone", "auto"),
        ])
        .send()
        .await;

    let resp = match resp {
        Ok(r) => match r.error_for_status() {
            Ok(ok) => ok,
            Err(e) => {
                debug!("Open-Meteo Air Quality returned error status: {e:#}");
                return None;
            }
        },
        Err(e) => {
            debug!("Open-Meteo Air Quality request failed: {e:#}");
            return None;
        }
    };

    let body = match resp.text().await {
        Ok(b) => b,
        Err(e) => {
            debug!("Failed reading Air Quality body: {e:#}");
            return None;
        }
    };

    match parse_air_quality_json(&body) {
        Ok(aq) => aq,
        Err(e) => {
            debug!("Failed parsing Air Quality JSON: {e:#}");
            None
        }
    }
}

pub(crate) async fn geocode_city(client: &reqwest::Client, city: &str) -> Result<GeoLocation> {
    let resp = client
        .get(GEOCODE_URL)
        .query(&[
            ("name", city),
            ("count", "1"),
            ("language", "en"),
            ("format", "json"),
        ])
        .send()
        .await
        .context("Open-Meteo geocoding request failed")?
        .error_for_status()
        .context("Open-Meteo geocoding returned error status")?;

    let body = resp.text().await.context("Failed reading geocoding body")?;
    parse_geocode_json(&body, city)
}

pub fn parse_geocode_json(json: &str, query: &str) -> Result<GeoLocation> {
    let parsed: GeocodeResponse =
        serde_json::from_str(json).context("Failed parsing Open-Meteo geocoding JSON")?;
    let first = parsed
        .results
        .and_then(|mut v| if v.is_empty() { None } else { Some(v.remove(0)) })
        .ok_or_else(|| anyhow!("No Open-Meteo location found for '{query}'"))?;

    Ok(GeoLocation {
        query: query.to_string(),
        name: first.name,
        country: first.country,
        latitude: first.latitude,
        longitude: first.longitude,
    })
}

pub fn parse_air_quality_json(json: &str) -> Result<Option<AirQualityData>> {
    let parsed: AirQualityResponse =
        serde_json::from_str(json).context("Failed parsing Open-Meteo Air Quality JSON")?;
    let Some(cur) = parsed.current else {
        return Ok(None);
    };
    Ok(Some(AirQualityData {
        us_aqi: cur.us_aqi.map(|v| v.round().clamp(0.0, 500.0) as u16),
        eu_aqi: cur.european_aqi.map(|v| v.round().clamp(0.0, 500.0) as u16),
        pm2_5: cur.pm2_5,
        pm10: cur.pm10,
        no2: cur.nitrogen_dioxide,
        o3: cur.ozone,
        co: cur.carbon_monoxide,
    }))
}

pub fn parse_forecast_json(
    json: &str,
    geo: &GeoLocation,
    units: TemperatureUnit,
) -> Result<WeatherData> {
    let parsed: ForecastResponse =
        serde_json::from_str(json).context("Failed parsing Open-Meteo forecast JSON")?;

    let code = parsed.current.weather_code.unwrap_or(2);
    let is_day = parsed.current.is_day.unwrap_or(1) != 0;
    let cur_wind = parsed.current.wind_speed_10m.unwrap_or(0.0);
    let cur_pressure = parsed.current.pressure_msl.unwrap_or(1013.0);

    let hourly = parsed
        .hourly
        .map(|h| {
            let count = h.time.len().min(h.temperature_2m.len()).min(48);
            (0..count)
                .map(|i| {
                    let h_code = h.weather_code.get(i).and_then(|v| *v).unwrap_or(code);
                    let h_mm = h.precipitation.get(i).and_then(|v| *v).unwrap_or(0.0);
                    let h_prob = h
                        .precipitation_probability
                        .get(i)
                        .and_then(|v| *v)
                        .map(|p| p.round().clamp(0.0, 100.0) as u8)
                        .or_else(|| {
                            Some(crate::weather::met_norway::estimate_precip_prob(h_mm, h_code))
                        });
                    HourlyForecastItem {
                        time: h.time[i].clone(),
                        temp: h.temperature_2m[i],
                        weather_code: h_code,
                        is_day: h.is_day.get(i).and_then(|v| *v).unwrap_or(1) != 0,
                        precip_prob: h_prob,
                        precip_mm: h_mm,
                    wind_speed_kmh: h
                        .wind_speed_10m
                        .get(i)
                        .and_then(|v| *v)
                        .unwrap_or(0.0),
                    wind_gusts_kmh: h
                        .wind_gusts_10m
                        .get(i)
                        .and_then(|v| *v)
                        .unwrap_or(0.0),
                    humidity: h
                        .relative_humidity_2m
                        .get(i)
                        .and_then(|v| *v)
                        .unwrap_or(0.0)
                        .round()
                        .clamp(0.0, 100.0) as u8,
                    uv_index: h.uv_index.get(i).and_then(|v| *v).unwrap_or(0.0),
                        pressure_hpa: h
                            .pressure_msl
                            .get(i)
                            .and_then(|v| *v)
                            .unwrap_or(cur_pressure),
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    let daily = parsed
        .daily
        .map(|d| {
            let count = d
                .time
                .len()
                .min(d.temperature_2m_max.len())
                .min(d.temperature_2m_min.len())
                .min(7);
            (0..count)
                .map(|i| DailyForecastItem {
                    date: d.time[i].clone(),
                    temp_max: d.temperature_2m_max[i],
                    temp_min: d.temperature_2m_min[i],
                    apparent_max: d.apparent_temperature_max.get(i).and_then(|v| *v),
                    apparent_min: d.apparent_temperature_min.get(i).and_then(|v| *v),
                    weather_code: d.weather_code.get(i).and_then(|v| *v).unwrap_or(code),
                    precip_prob_max: d
                        .precipitation_probability_max
                        .get(i)
                        .and_then(|v| *v)
                        .map(|p| p.round().clamp(0.0, 100.0) as u8),
                    precip_sum_mm: d.precipitation_sum.get(i).and_then(|v| *v).unwrap_or(0.0),
                    wind_max_kmh: d
                        .wind_speed_10m_max
                        .get(i)
                        .and_then(|v| *v)
                        .unwrap_or(0.0),
                    uv_max: d.uv_index_max.get(i).and_then(|v| *v).unwrap_or(0.0),
                    sunrise: d.sunrise.get(i).and_then(|v| v.clone()),
                    sunset: d.sunset.get(i).and_then(|v| v.clone()),
                })
                .collect()
        })
        .unwrap_or_default();

    let humidity_percent = parsed
        .current
        .relative_humidity_2m
        .unwrap_or(0.0)
        .round()
        .clamp(0.0, 100.0) as u8;

    let dew_point = parsed.current.dew_point_2m.unwrap_or_else(|| {
        // Simple fallback approximation when legacy fixture omits dew_point_2m.
        let t = parsed.current.temperature_2m;
        let offset = match units {
            TemperatureUnit::Celsius => (100.0 - humidity_percent as f32) / 5.0,
            TemperatureUnit::Fahrenheit => ((100.0 - humidity_percent as f32) / 5.0) * 1.8,
        };
        t - offset
    });

    Ok(WeatherData {
        provider: WeatherProvider::OpenMeteo,
        city_name: geo.name.clone(),
        country: geo.country.clone(),
        latitude: geo.latitude,
        longitude: geo.longitude,
        current_time: parsed.current.time,
        temperature: parsed.current.temperature_2m,
        apparent_temperature: parsed
            .current
            .apparent_temperature
            .unwrap_or(parsed.current.temperature_2m),
        humidity_percent,
        dew_point,
        wind_speed_kmh: cur_wind,
        wind_direction_deg: parsed.current.wind_direction_10m.unwrap_or(0.0),
        wind_gusts_kmh: parsed.current.wind_gusts_10m.unwrap_or(cur_wind),
        precip_mm: parsed.current.precipitation.unwrap_or(0.0),
        pressure_hpa: cur_pressure,
        uv_index: parsed.current.uv_index.unwrap_or(0.0),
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
    fn parses_geocode_and_rich_forecast_fixtures() {
        let geo_json = r#"{
            "results": [
                {
                    "name": "Istanbul",
                    "country": "Türkiye",
                    "latitude": 41.01384,
                    "longitude": 28.94966
                }
            ]
        }"#;
        let geo = parse_geocode_json(geo_json, "Istanbul").expect("geocode");
        assert_eq!(geo.name, "Istanbul");
        assert!((geo.latitude - 41.01384).abs() < 1e-4);

        let forecast_json = r#"{
            "current": {
                "time": "2026-12-20T10:15",
                "temperature_2m": 15.4,
                "relative_humidity_2m": 62,
                "apparent_temperature": 14.2,
                "is_day": 1,
                "weather_code": 61,
                "wind_speed_10m": 18.5,
                "wind_direction_10m": 210.0,
                "wind_gusts_10m": 31.2,
                "precipitation": 1.2,
                "pressure_msl": 1009.4,
                "uv_index": 2.1,
                "dew_point_2m": 8.4
            },
            "hourly": {
                "time": ["2026-12-20T10:00", "2026-12-20T11:00"],
                "temperature_2m": [15.4, 16.0],
                "precipitation_probability": [70, 50],
                "precipitation": [1.1, 0.4],
                "weather_code": [61, 2],
                "is_day": [1, 1],
                "wind_speed_10m": [18.5, 16.0],
                "wind_gusts_10m": [31.2, 27.5],
                "relative_humidity_2m": [62, 58],
                "uv_index": [2.1, 3.4],
                "pressure_msl": [1009.4, 1010.2]
            },
            "daily": {
                "time": ["2026-12-20", "2026-12-21"],
                "temperature_2m_max": [17.0, 14.5],
                "temperature_2m_min": [10.0, 8.2],
                "apparent_temperature_max": [16.1, 13.0],
                "apparent_temperature_min": [8.4, 6.2],
                "weather_code": [61, 3],
                "precipitation_probability_max": [80, 20],
                "precipitation_sum": [5.6, 0.2],
                "wind_speed_10m_max": [29.0, 19.5],
                "uv_index_max": [3.8, 2.5],
                "sunrise": ["2026-12-20T08:21", "2026-12-21T08:22"],
                "sunset": ["2026-12-20T17:38", "2026-12-21T17:38"]
            }
        }"#;
        let weather =
            parse_forecast_json(forecast_json, &geo, TemperatureUnit::Celsius).expect("forecast");
        assert_eq!(weather.format_short_temp(), "15°");
        assert_eq!(weather.humidity_percent, 62);
        assert!((weather.dew_point - 8.4).abs() < 1e-3);
        assert!((weather.wind_direction_deg - 210.0).abs() < 1e-3);
        assert!((weather.wind_gusts_kmh - 31.2).abs() < 1e-3);
        assert!((weather.precip_mm - 1.2).abs() < 1e-3);
        assert!((weather.pressure_hpa - 1009.4).abs() < 1e-3);
        assert!((weather.uv_index - 2.1).abs() < 1e-3);
        assert_eq!(weather.condition, WeatherCondition::Rain);
        assert_eq!(weather.description, "Light rain");
        assert_eq!(weather.hourly.len(), 2);
        assert_eq!(weather.hourly[0].precip_prob, Some(70));
        assert!((weather.hourly[0].precip_mm - 1.1).abs() < 1e-3);
        assert_eq!(weather.hourly[1].humidity, 58);
        assert_eq!(weather.daily.len(), 2);
        assert_eq!(weather.daily[1].precip_prob_max, Some(20));
        assert!((weather.daily[0].precip_sum_mm - 5.6).abs() < 1e-3);
        assert_eq!(weather.daily[0].sunrise.as_deref(), Some("2026-12-20T08:21"));
    }

    #[test]
    fn parses_legacy_minimal_forecast_and_air_quality() {
        let geo = GeoLocation {
            query: "Ankara".into(),
            name: "Ankara".into(),
            country: Some("Turkey".into()),
            latitude: 39.9,
            longitude: 32.85,
        };
        let minimal = r#"{
            "current": { "temperature_2m": 8.0, "relative_humidity_2m": 50 }
        }"#;
        let w = parse_forecast_json(minimal, &geo, TemperatureUnit::Celsius).expect("minimal");
        assert_eq!(w.format_short_temp(), "8°");
        assert_eq!(w.humidity_percent, 50);
        assert_eq!(w.hourly.len(), 0);
        assert_eq!(w.daily.len(), 0);
        assert!(w.air_quality.is_none());

        let aq_json = r#"{
            "current": {
                "us_aqi": 42.4,
                "european_aqi": 31.0,
                "pm2_5": 9.8,
                "pm10": 18.4,
                "nitrogen_dioxide": 14.2,
                "ozone": 56.1,
                "carbon_monoxide": 210.0
            }
        }"#;
        let aq = parse_air_quality_json(aq_json).expect("aq").expect("some");
        assert_eq!(aq.us_aqi, Some(42));
        assert_eq!(aq.eu_aqi, Some(31));
        assert!((aq.pm2_5.unwrap() - 9.8).abs() < 1e-3);
        assert!((aq.co.unwrap() - 210.0).abs() < 1e-3);
    }

    #[test]
    fn parses_city_suggestions_with_admin1_dedup() {
        let json = r#"{
            "results": [
                {
                    "name": "Kadikoy",
                    "admin1": "Istanbul",
                    "country": "Türkiye",
                    "latitude": 40.9901,
                    "longitude": 29.0291
                },
                {
                    "name": "Istanbul",
                    "admin1": "Istanbul",
                    "country": "Türkiye",
                    "latitude": 41.0138,
                    "longitude": 28.9497
                }
            ]
        }"#;
        let list = parse_city_suggestions_json(json).expect("suggestions");
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].display_label(), "Kadikoy, Istanbul, Türkiye");
        assert_eq!(list[0].secondary_label(), "Istanbul, Türkiye");
        assert_eq!(list[1].display_label(), "Istanbul, Türkiye");
    }
}
