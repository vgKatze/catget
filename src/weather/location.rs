use crate::config::Language;
use crate::weather::types::DetectedLocation;
use anyhow::{anyhow, Context, Result};
use serde::Deserialize;
use std::time::Duration;
use tracing::{debug, info};

#[derive(Debug, Deserialize)]
struct BigDataCloudResp {
    #[serde(default)]
    city: String,
    #[serde(default)]
    locality: String,
    #[serde(default, rename = "principalSubdivision")]
    subdivision: String,
    #[serde(default, rename = "countryName")]
    country_name: String,
}

#[derive(Debug, Deserialize)]
struct GeoJsResp {
    #[serde(default)]
    city: String,
    #[serde(default)]
    country: String,
    #[serde(default)]
    latitude: String,
    #[serde(default)]
    longitude: String,
}

#[derive(Debug, Deserialize)]
struct IpWhoResp {
    #[serde(default)]
    success: bool,
    #[serde(default)]
    city: String,
    #[serde(default)]
    country: String,
    #[serde(default)]
    latitude: f64,
    #[serde(default)]
    longitude: f64,
}

pub fn parse_bigdatacloud_json(json: &str) -> Result<(String, Option<String>)> {
    let parsed: BigDataCloudResp =
        serde_json::from_str(json).context("Failed parsing BigDataCloud reverse geocode JSON")?;
    let name = if !parsed.city.trim().is_empty() {
        parsed.city.trim().to_string()
    } else if !parsed.locality.trim().is_empty() {
        parsed.locality.trim().to_string()
    } else if !parsed.subdivision.trim().is_empty() {
        parsed.subdivision.trim().to_string()
    } else {
        return Err(anyhow!("Reverse geocode returned no city name"));
    };
    let country = (!parsed.country_name.trim().is_empty())
        .then(|| parsed.country_name.trim().to_string());
    Ok((name, country))
}

pub fn parse_geojs_json(json: &str) -> Result<DetectedLocation> {
    let parsed: GeoJsResp =
        serde_json::from_str(json).context("Failed parsing geojs.io JSON")?;
    let lat: f64 = parsed
        .latitude
        .trim()
        .parse()
        .context("Invalid latitude in geojs.io response")?;
    let lon: f64 = parsed
        .longitude
        .trim()
        .parse()
        .context("Invalid longitude in geojs.io response")?;
    if parsed.city.trim().is_empty() {
        return Err(anyhow!("geojs.io response missing city"));
    }
    Ok(DetectedLocation {
        city: parsed.city.trim().to_string(),
        country: (!parsed.country.trim().is_empty()).then(|| parsed.country.trim().to_string()),
        latitude: lat.clamp(-90.0, 90.0),
        longitude: lon.clamp(-180.0, 180.0),
        source: "ip-geojs".to_string(),
    })
}

pub fn parse_ipwho_json(json: &str) -> Result<DetectedLocation> {
    let parsed: IpWhoResp = serde_json::from_str(json).context("Failed parsing ipwho.is JSON")?;
    if !parsed.success || parsed.city.trim().is_empty() {
        return Err(anyhow!("ipwho.is lookup unsuccessful"));
    }
    Ok(DetectedLocation {
        city: parsed.city.trim().to_string(),
        country: (!parsed.country.trim().is_empty()).then(|| parsed.country.trim().to_string()),
        latitude: parsed.latitude.clamp(-90.0, 90.0),
        longitude: parsed.longitude.clamp(-180.0, 180.0),
        source: "ip-ipwho".to_string(),
    })
}

fn try_windows_geolocation() -> Option<(f64, f64)> {
    use windows::Devices::Geolocation::{GeolocationAccessStatus, Geolocator};

    let access = Geolocator::RequestAccessAsync().ok()?.get().ok()?;
    if access != GeolocationAccessStatus::Allowed {
        debug!("Windows Location access not allowed: {:?}", access);
        return None;
    }
    let locator = Geolocator::new().ok()?;
    let pos = locator.GetGeopositionAsync().ok()?.get().ok()?;
    let coord = pos.Coordinate().ok()?;
    let pt = coord.Point().ok()?.Position().ok()?;
    Some((pt.Latitude.clamp(-90.0, 90.0), pt.Longitude.clamp(-180.0, 180.0)))
}

async fn reverse_geocode_coords(
    client: &reqwest::Client,
    lat: f64,
    lon: f64,
    lang: Language,
) -> (String, Option<String>) {
    let loc_lang = match lang {
        Language::En => "en",
        Language::Tr => "tr",
    };
    let url = format!(
        "https://api.bigdatacloud.net/data/reverse-geocode-client?latitude={lat:.5}&longitude={lon:.5}&localityLanguage={loc_lang}"
    );
    if let Ok(resp) = client.get(&url).send().await {
        if let Ok(ok) = resp.error_for_status() {
            if let Ok(body) = ok.text().await {
                if let Ok(res) = parse_bigdatacloud_json(&body) {
                    return res;
                }
            }
        }
    }
    let fallback = match lang {
        Language::En => "Current Location",
        Language::Tr => "Mevcut Konum",
    };
    (fallback.to_string(), None)
}

/// Detects the user's approximate location strictly AFTER consent has been granted.
/// Tries native Windows Location first, then falls back cleanly to HTTPS IP lookup.
pub async fn detect_current_location(
    client: &reqwest::Client,
    lang: Language,
) -> Result<DetectedLocation> {
    let win_res = tokio::time::timeout(
        Duration::from_secs(5),
        tokio::task::spawn_blocking(try_windows_geolocation),
    )
    .await;

    if let Ok(Ok(Some((lat, lon)))) = win_res {
        let (city, country) = reverse_geocode_coords(client, lat, lon, lang).await;
        info!(city = %city, ?country, lat, lon, "Detected location via Windows Geolocation");
        return Ok(DetectedLocation {
            city,
            country,
            latitude: lat,
            longitude: lon,
            source: "windows".to_string(),
        });
    }

    // Fallback 1: geojs.io over HTTPS
    if let Ok(resp) = client.get("https://get.geojs.io/v1/ip/geo.json").send().await {
        if let Ok(ok) = resp.error_for_status() {
            if let Ok(body) = ok.text().await {
                if let Ok(loc) = parse_geojs_json(&body) {
                    info!(city = %loc.city, ?loc.country, "Detected location via HTTPS IP (geojs)");
                    return Ok(loc);
                }
            }
        }
    }

    // Fallback 2: ipwho.is over HTTPS
    let resp = client
        .get("https://ipwho.is/")
        .send()
        .await
        .context("HTTPS location fallback failed")?
        .error_for_status()
        .context("ipwho.is returned error status")?;
    let body = resp.text().await.context("Failed reading ipwho.is body")?;
    let loc = parse_ipwho_json(&body)?;
    info!(city = %loc.city, ?loc.country, "Detected location via HTTPS IP (ipwho)");
    Ok(loc)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_location_provider_fixtures() {
        let bdc = r#"{
            "city": "Istanbul",
            "locality": "Kadikoy",
            "principalSubdivision": "Istanbul",
            "countryName": "Türkiye"
        }"#;
        let (city, country) = parse_bigdatacloud_json(bdc).expect("bdc");
        assert_eq!(city, "Istanbul");
        assert_eq!(country.as_deref(), Some("Türkiye"));

        let gjs = r#"{
            "city": "Ankara",
            "country": "Turkey",
            "latitude": "39.9334",
            "longitude": "32.8597"
        }"#;
        let loc1 = parse_geojs_json(gjs).expect("geojs");
        assert_eq!(loc1.city, "Ankara");
        assert!((loc1.latitude - 39.9334).abs() < 1e-4);

        let ipw = r#"{
            "success": true,
            "city": "Izmir",
            "country": "Türkiye",
            "latitude": 38.4237,
            "longitude": 27.1428
        }"#;
        let loc2 = parse_ipwho_json(ipw).expect("ipwho");
        assert_eq!(loc2.city, "Izmir");
        assert!((loc2.longitude - 27.1428).abs() < 1e-4);
    }
}
