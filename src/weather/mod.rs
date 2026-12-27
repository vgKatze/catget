pub mod location;
pub mod met_norway;
pub mod open_meteo;
pub mod types;
pub mod wttr;

use crate::config::{Language, WeatherConfig, WeatherProvider};
use crate::weather::location::detect_current_location;
use crate::weather::met_norway::fetch_met_norway;
use crate::weather::open_meteo::{
    fetch_open_meteo_for_coords, geocode_city, search_city_suggestions, GeoLocation,
};
use crate::weather::types::{CitySuggestion, DetectedLocation, WeatherData};
use crate::weather::wttr::fetch_wttr;
use anyhow::Result;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tracing::{info, warn};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CitySearchTarget {
    Settings,
    Flyout,
}

#[derive(Debug)]
pub enum WeatherCommand {
    Refresh,
    UpdateConfig(WeatherConfig),
    SearchCities {
        query: String,
        lang: Language,
        target: CitySearchTarget,
    },
    DetectLocation {
        lang: Language,
    },
    Shutdown,
}

#[derive(Clone)]
pub struct WeatherServiceHandle {
    tx: mpsc::UnboundedSender<WeatherCommand>,
}

impl WeatherServiceHandle {
    pub fn request_refresh(&self) {
        let _ = self.tx.send(WeatherCommand::Refresh);
    }

    pub fn update_config(&self, cfg: WeatherConfig) {
        let _ = self.tx.send(WeatherCommand::UpdateConfig(cfg));
    }

    pub fn search_cities(&self, query: String, lang: Language, target: CitySearchTarget) {
        let _ = self.tx.send(WeatherCommand::SearchCities {
            query,
            lang,
            target,
        });
    }

    pub fn detect_location(&self, lang: Language) {
        let _ = self.tx.send(WeatherCommand::DetectLocation { lang });
    }

    pub fn shutdown(&self) {
        let _ = self.tx.send(WeatherCommand::Shutdown);
    }
}

pub struct WeatherServiceCallbacks {
    pub on_weather: Box<dyn Fn(WeatherData) + Send + 'static>,
    pub on_suggestions: Box<dyn Fn(CitySearchTarget, String, Vec<CitySuggestion>) + Send + Sync + 'static>,
    pub on_location: Box<dyn Fn(Result<DetectedLocation, String>) + Send + Sync + 'static>,
}

async fn resolve_geo_for_config(
    client: &reqwest::Client,
    cfg: &WeatherConfig,
    cached_geo: &mut Option<GeoLocation>,
) -> Result<GeoLocation> {
    if let (Some(lat), Some(lon)) = (cfg.latitude, cfg.longitude) {
        let geo = GeoLocation {
            query: cfg.city.clone(),
            name: cfg.city.clone(),
            country: None,
            latitude: lat,
            longitude: lon,
        };
        *cached_geo = Some(geo.clone());
        return Ok(geo);
    }

    let trimmed = cfg.city.trim();
    if let Some(existing) = cached_geo.as_ref() {
        if existing.query.eq_ignore_ascii_case(trimmed) {
            return Ok(existing.clone());
        }
    }
    let resolved = geocode_city(client, trimmed).await?;
    *cached_geo = Some(resolved.clone());
    Ok(resolved)
}

async fn fetch_weather_dispatch(
    client: &reqwest::Client,
    cfg: &WeatherConfig,
    cached_geo: &mut Option<GeoLocation>,
) -> Result<WeatherData> {
    let geo = resolve_geo_for_config(client, cfg, cached_geo).await?;
    match cfg.provider {
        WeatherProvider::OpenMeteo => fetch_open_meteo_for_coords(client, &geo, cfg.units).await,
        WeatherProvider::MetNorway => fetch_met_norway(client, &geo, cfg.units).await,
        WeatherProvider::WttrIn => fetch_wttr(client, &geo, cfg.units).await,
    }
}

pub fn spawn_weather_service(
    rt_handle: &tokio::runtime::Handle,
    initial_cfg: WeatherConfig,
    callbacks: WeatherServiceCallbacks,
) -> WeatherServiceHandle {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let on_weather = callbacks.on_weather;
    let on_suggestions = Arc::new(callbacks.on_suggestions);
    let on_location = Arc::new(callbacks.on_location);

    rt_handle.spawn(async move {
        let client = match reqwest::Client::builder()
            .timeout(Duration::from_secs(12))
            .user_agent("taskbar-widgets/0.1 (Windows desktop weather widget)")
            .build()
        {
            Ok(c) => c,
            Err(e) => {
                warn!("Failed to build HTTP client for weather service: {e:#}");
                return;
            }
        };

        let mut cfg = initial_cfg;
        let mut cached_geo: Option<GeoLocation> = None;
        let mut has_success = false;
        let mut search_task: Option<tokio::task::JoinHandle<()>> = None;

        // If auto-location was previously consented and no coords cached yet, detect once on startup.
        if cfg.enabled && cfg.auto_location && cfg.location_consent_granted && cfg.latitude.is_none()
        {
            if let Ok(loc) = detect_current_location(&client, Language::En).await {
                cfg.city = loc.city.clone();
                cfg.latitude = Some(loc.latitude);
                cfg.longitude = Some(loc.longitude);
                on_location(Ok(loc));
            }
        }

        if cfg.enabled {
            match fetch_weather_dispatch(&client, &cfg, &mut cached_geo).await {
                Ok(data) => {
                    info!(
                        provider = %data.provider.display_name(),
                        city = %data.city_name,
                        temp = %data.format_short_temp(),
                        condition = ?data.condition,
                        hourly = data.hourly.len(),
                        daily = data.daily.len(),
                        "Fetched initial weather"
                    );
                    has_success = true;
                    on_weather(data);
                }
                Err(e) => warn!("Initial weather fetch failed: {e:#}"),
            }
        }

        loop {
            let wait_secs = if has_success {
                (cfg.refresh_minutes.max(1) as u64) * 60
            } else {
                60
            };
            let sleep = tokio::time::sleep(Duration::from_secs(wait_secs));
            tokio::pin!(sleep);

            let should_fetch = tokio::select! {
                _ = &mut sleep => cfg.enabled,
                cmd = rx.recv() => match cmd {
                    Some(WeatherCommand::Refresh) => cfg.enabled,
                    Some(WeatherCommand::UpdateConfig(new_cfg)) => {
                        let loc_changed = !new_cfg.city.eq_ignore_ascii_case(&cfg.city)
                            || new_cfg.latitude != cfg.latitude
                            || new_cfg.longitude != cfg.longitude;
                        if loc_changed {
                            cached_geo = None;
                        }
                        cfg = new_cfg;
                        cfg.enabled
                    }
                    Some(WeatherCommand::SearchCities { query, lang, target }) => {
                        if let Some(prev) = search_task.take() {
                            prev.abort();
                        }
                        let c = client.clone();
                        let cb = Arc::clone(&on_suggestions);
                        search_task = Some(tokio::spawn(async move {
                            tokio::time::sleep(Duration::from_millis(240)).await;
                            let items = match search_city_suggestions(&c, &query, lang).await {
                                Ok(v) => v,
                                Err(e) => {
                                    warn!("City suggestion search failed: {e:#}");
                                    Vec::new()
                                }
                            };
                            cb(target, query, items);
                        }));
                        false
                    }
                    Some(WeatherCommand::DetectLocation { lang }) => {
                        let c = client.clone();
                        let cb = Arc::clone(&on_location);
                        tokio::spawn(async move {
                            let res = detect_current_location(&c, lang)
                                .await
                                .map_err(|e| format!("{e:#}"));
                            cb(res);
                        });
                        false
                    }
                    Some(WeatherCommand::Shutdown) | None => {
                        if let Some(prev) = search_task.take() {
                            prev.abort();
                        }
                        break;
                    }
                }
            };

            if should_fetch {
                match fetch_weather_dispatch(&client, &cfg, &mut cached_geo).await {
                    Ok(data) => {
                        info!(
                            provider = %data.provider.display_name(),
                            city = %data.city_name,
                            temp = %data.format_short_temp(),
                            condition = ?data.condition,
                            "Refreshed weather"
                        );
                        has_success = true;
                        on_weather(data);
                    }
                    Err(e) => warn!("Weather refresh failed: {e:#}"),
                }
            }
        }
    });

    WeatherServiceHandle { tx }
}
