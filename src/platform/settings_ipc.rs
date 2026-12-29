use crate::config::{
    Config, Language, MediaSourceMode, TemperatureUnit, ThemeMode, WeatherProvider, WidgetSlot,
};
use crate::media::audio_viz::AudioAppInfo;
use crate::media::smtc::MediaAppInfo;
use crate::platform::theme::ResolvedTheme;
use crate::platform::updater::UpdateState;
use crate::weather::types::CitySuggestion;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Default)]
pub struct LivePreviewSnapshot {
    pub weather_temp: String,
    pub weather_city: String,
    pub weather_condition: String,
    pub weather_bg_css: String,
    pub weather_hover_css: String,
    pub weather_border_css: String,
    pub weather_accent_css: String,
    pub spotify_active: bool,
    pub spotify_playing: bool,
    pub track_title: String,
    pub track_artist: String,
    pub active_lyric: Option<String>,
    pub album_art_data_url: Option<String>,
    pub music_bg_css: String,
    pub music_hover_css: String,
    pub music_border_css: String,
    pub music_accent_css: String,
    pub widgets_adjacent: bool,
    pub weather_first_when_adjacent: bool,
    pub taskbar_alignment: &'static str,
    pub accent_hex: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SettingsStatePayload {
    pub config: Config,
    pub resolved_theme: &'static str,
    pub backdrop_supported: bool,
    pub move_mode: bool,
    pub accent_rgb: [f32; 3],
    pub version: &'static str,
    pub config_path: String,
    pub lyrics_cache_path: String,
    pub locating: bool,
    pub location_error: Option<String>,
    pub city_suggestions: Vec<CitySuggestion>,
    pub city_search_loading: bool,
    pub available_media_apps: Vec<MediaAppInfo>,
    pub available_audio_apps: Vec<AudioAppInfo>,
    pub update: UpdateState,
    pub weather_is_default_advanced: bool,
    pub music_is_default_advanced: bool,
    pub has_saved_weather_custom: bool,
    pub has_saved_music_custom: bool,
    pub preview: LivePreviewSnapshot,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SettingsServerMessage {
    State { payload: SettingsStatePayload },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SettingsIpcCommand {
    Ready,
    UpdateConfig {
        patch: Value,
        #[serde(default = "default_true")]
        commit: bool,
    },
    ToggleMoveMode,
    ResetLayout,
    ResetDefaults,
    ToggleAdvancedPreset {
        target: String,
    },
    ToggleStartup,
    OpenConfigFile,
    OpenLyricsCache,
    RefreshWeather,
    ResyncSpotify,
    RefreshAudioApps,
    CheckForUpdates,
    InstallUpdate,
    OpenReleaseUrl,
    SearchCities {
        query: String,
    },
    ClearCitySearch,
    SelectCity {
        name: String,
        latitude: f64,
        longitude: f64,
    },
    ApplyCity {
        city: String,
    },
    DetectLocation,
    GrantLocationConsent,
    SetAutoLocation {
        enabled: bool,
    },
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PatchOutcome {
    pub language_changed: bool,
    pub theme_changed: bool,
    pub opacity_changed: bool,
    pub weather_changed: bool,
    pub weather_visual_changed: bool,
    pub inspector_changed: bool,
    pub music_changed: bool,
    pub media_source_changed: bool,
    pub eq_source_changed: bool,
    pub lyrics_changed: bool,
}

impl PatchOutcome {
    pub fn any(&self) -> bool {
        self.language_changed
            || self.theme_changed
            || self.opacity_changed
            || self.weather_changed
            || self.weather_visual_changed
            || self.inspector_changed
            || self.music_changed
            || self.media_source_changed
            || self.eq_source_changed
            || self.lyrics_changed
    }
}

pub fn theme_as_str(t: ResolvedTheme) -> &'static str {
    match t {
        ResolvedTheme::Dark => "dark",
        ResolvedTheme::Light => "light",
    }
}

/// Applies a partial JSON config patch onto `cfg`, validates bounds, and reports
/// which subsystems need to refresh or re-layout.
pub fn apply_config_patch(cfg: &mut Config, patch: &Value) -> PatchOutcome {
    let mut out = PatchOutcome::default();
    let Some(root) = patch.as_object() else {
        return out;
    };

    if let Some(gen) = root.get("general").and_then(|v| v.as_object()) {
        if let Some(mon) = gen.get("monitor").and_then(|v| v.as_str()) {
            let trimmed = mon.trim();
            if !trimmed.is_empty() && cfg.general.monitor != trimmed {
                cfg.general.monitor = trimmed.to_string();
                out.inspector_changed = true;
            }
        }
        if let Some(v) = gen.get("theme") {
            if let Ok(t) = serde_json::from_value::<ThemeMode>(v.clone()) {
                if cfg.general.theme != t {
                    cfg.general.theme = t;
                    out.theme_changed = true;
                }
            }
        }
        if let Some(v) = gen.get("language") {
            if let Ok(l) = serde_json::from_value::<Language>(v.clone()) {
                if cfg.general.language != l {
                    cfg.general.language = l;
                    out.language_changed = true;
                }
            }
        }
        if let Some(op) = gen.get("opacity").and_then(|v| v.as_f64()) {
            let f = op as f32;
            if (cfg.general.opacity - f).abs() > 1e-4 {
                cfg.general.opacity = f;
                out.opacity_changed = true;
            }
        }
    }

    if let Some(w) = root.get("weather").and_then(|v| v.as_object()) {
        if let Some(b) = w.get("enabled").and_then(|v| v.as_bool()) {
            cfg.weather.enabled = b;
            out.inspector_changed = true;
        }
        if let Some(v) = w.get("slot") {
            if let Ok(slot) = serde_json::from_value::<WidgetSlot>(v.clone()) {
                cfg.weather.slot = slot;
                out.inspector_changed = true;
            }
        }
        if let Some(n) = w.get("offset_x").and_then(|v| v.as_i64()) {
            cfg.weather.offset_x = n as i32;
            out.inspector_changed = true;
        }
        if let Some(n) = w.get("offset_y").and_then(|v| v.as_i64()) {
            cfg.weather.offset_y = n as i32;
            out.inspector_changed = true;
        }
        if let Some(n) = w.get("max_width").and_then(|v| v.as_u64()) {
            cfg.weather.max_width = n as u32;
            out.inspector_changed = true;
        }
        if let Some(n) = w.get("height").and_then(|v| v.as_u64()) {
            cfg.weather.height = n as u32;
            out.inspector_changed = true;
        }
        if let Some(f) = w.get("scale").and_then(|v| v.as_f64()) {
            cfg.weather.scale = f as f32;
            out.inspector_changed = true;
        }
        if let Some(n) = w.get("padding").and_then(|v| v.as_u64()) {
            cfg.weather.padding = n as u32;
            out.inspector_changed = true;
        }
        if let Some(f) = w.get("font_size").and_then(|v| v.as_f64()) {
            cfg.weather.font_size = f as f32;
            out.inspector_changed = true;
        }
        if let Some(v) = w.get("provider") {
            if let Ok(prov) = serde_json::from_value::<WeatherProvider>(v.clone()) {
                if cfg.weather.provider != prov {
                    cfg.weather.provider = prov;
                    out.weather_changed = true;
                }
            }
        }
        if let Some(v) = w.get("units") {
            if let Ok(u) = serde_json::from_value::<TemperatureUnit>(v.clone()) {
                if cfg.weather.units != u {
                    cfg.weather.units = u;
                    out.weather_changed = true;
                }
            }
        }
        if let Some(n) = w.get("refresh_minutes").and_then(|v| v.as_u64()) {
            let mins = n as u32;
            if cfg.weather.refresh_minutes != mins {
                cfg.weather.refresh_minutes = mins;
                out.weather_changed = true;
            }
        }
        if let Some(b) = w.get("auto_location").and_then(|v| v.as_bool()) {
            cfg.weather.auto_location = b;
            out.weather_changed = true;
        }
        if let Some(b) = w.get("show_background").and_then(|v| v.as_bool()) {
            cfg.weather.show_background = b;
            out.weather_visual_changed = true;
        }
        if let Some(b) = w.get("show_border").and_then(|v| v.as_bool()) {
            cfg.weather.show_border = b;
            out.weather_visual_changed = true;
        }
    }

    if let Some(m) = root.get("music").and_then(|v| v.as_object()) {
        if let Some(b) = m.get("enabled").and_then(|v| v.as_bool()) {
            cfg.music.enabled = b;
            out.inspector_changed = true;
            out.music_changed = true;
        }
        if let Some(v) = m.get("slot") {
            if let Ok(slot) = serde_json::from_value::<WidgetSlot>(v.clone()) {
                cfg.music.slot = slot;
                out.inspector_changed = true;
            }
        }
        if let Some(n) = m.get("offset_x").and_then(|v| v.as_i64()) {
            cfg.music.offset_x = n as i32;
            out.inspector_changed = true;
        }
        if let Some(n) = m.get("offset_y").and_then(|v| v.as_i64()) {
            cfg.music.offset_y = n as i32;
            out.inspector_changed = true;
        }
        if let Some(n) = m.get("max_width").and_then(|v| v.as_u64()) {
            cfg.music.max_width = n as u32;
            out.inspector_changed = true;
        }
        if let Some(n) = m.get("height").and_then(|v| v.as_u64()) {
            cfg.music.height = n as u32;
            out.inspector_changed = true;
        }
        if let Some(f) = m.get("scale").and_then(|v| v.as_f64()) {
            cfg.music.scale = f as f32;
            out.inspector_changed = true;
        }
        if let Some(n) = m.get("padding").and_then(|v| v.as_u64()) {
            cfg.music.padding = n as u32;
            out.music_changed = true;
        }
        if let Some(f) = m.get("font_size").and_then(|v| v.as_f64()) {
            cfg.music.font_size = f as f32;
            out.music_changed = true;
        }
        if let Some(n) = m.get("album_art_size").and_then(|v| v.as_u64()) {
            cfg.music.album_art_size = n as u32;
            out.music_changed = true;
        }
        if let Some(n) = m.get("max_lyrics_width").and_then(|v| v.as_u64()) {
            cfg.music.max_lyrics_width = n as u32;
            out.music_changed = true;
        }
        if let Some(b) = m.get("show_lyrics_on_taskbar").and_then(|v| v.as_bool()) {
            cfg.music.show_lyrics_on_taskbar = b;
            out.lyrics_changed = true;
            out.music_changed = true;
        }
        if let Some(b) = m.get("show_background").and_then(|v| v.as_bool()) {
            cfg.music.show_background = b;
            out.music_changed = true;
        }
        if let Some(b) = m.get("show_border").and_then(|v| v.as_bool()) {
            cfg.music.show_border = b;
            out.music_changed = true;
        }
        if let Some(n) = m.get("lyric_offset_ms").and_then(|v| v.as_i64()) {
            cfg.music.lyric_offset_ms = n;
            out.lyrics_changed = true;
            out.music_changed = true;
        }
        if let Some(v) = m.get("media_source_mode") {
            if let Ok(mode) = serde_json::from_value::<MediaSourceMode>(v.clone()) {
                if cfg.music.media_source_mode != mode {
                    cfg.music.media_source_mode = mode;
                    cfg.music.spotify_only = matches!(mode, MediaSourceMode::SpotifyOnly);
                    out.media_source_changed = true;
                    out.music_changed = true;
                }
            }
        }
        if let Some(s) = m.get("media_app_filter").and_then(|v| v.as_str()) {
            let trimmed = s.trim().to_string();
            if cfg.music.media_app_filter != trimmed {
                cfg.music.media_app_filter = trimmed;
                out.media_source_changed = true;
                out.music_changed = true;
            }
        }
        if let Some(s) = m.get("eq_audio_source").and_then(|v| v.as_str()) {
            let trimmed = s.trim().to_string();
            let next = if trimmed.is_empty() {
                "system".to_string()
            } else {
                trimmed
            };
            if cfg.music.eq_audio_source != next {
                cfg.music.eq_audio_source = next;
                out.eq_source_changed = true;
                out.music_changed = true;
            }
        }
    }

    cfg.validate();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn deserializes_all_ipc_commands() {
        let samples = vec![
            r#"{"type":"ready"}"#,
            r#"{"type":"updateConfig","patch":{"general":{"theme":"dark"}},"commit":true}"#,
            r#"{"type":"updateConfig","patch":{"general":{"opacity":0.8}}}"#,
            r#"{"type":"toggleMoveMode"}"#,
            r#"{"type":"resetLayout"}"#,
            r#"{"type":"resetDefaults"}"#,
            r#"{"type":"toggleStartup"}"#,
            r#"{"type":"openConfigFile"}"#,
            r#"{"type":"openLyricsCache"}"#,
            r#"{"type":"refreshWeather"}"#,
            r#"{"type":"resyncSpotify"}"#,
            r#"{"type":"searchCities","query":"Izmir"}"#,
            r#"{"type":"clearCitySearch"}"#,
            r#"{"type":"selectCity","name":"Izmir","latitude":38.42,"longitude":27.14}"#,
            r#"{"type":"applyCity","city":"Ankara"}"#,
            r#"{"type":"detectLocation"}"#,
            r#"{"type":"grantLocationConsent"}"#,
            r#"{"type":"setAutoLocation","enabled":false}"#,
        ];

        for s in samples {
            let parsed: SettingsIpcCommand =
                serde_json::from_str(s).unwrap_or_else(|e| panic!("failed parsing {s}: {e}"));
            if let SettingsIpcCommand::UpdateConfig { commit, .. } = parsed {
                if !s.contains("\"commit\"") {
                    assert!(commit, "commit must default to true");
                }
            }
        }
    }

    #[test]
    fn patch_updates_fields_clamps_and_reports_flags() {
        let mut cfg = Config::default();
        let outcome = apply_config_patch(
            &mut cfg,
            &json!({
                "general": { "language": "tr", "theme": "dark", "opacity": 0.1 },
                "weather": { "provider": "met_norway", "units": "fahrenheit", "max_width": 999, "show_background": false, "show_border": false },
                "music": { "show_border": false, "lyric_offset_ms": 9999 }
            }),
        );

        assert!(outcome.language_changed);
        assert!(outcome.theme_changed);
        assert!(outcome.opacity_changed);
        assert!(outcome.weather_changed);
        assert!(outcome.weather_visual_changed);
        assert!(outcome.inspector_changed);
        assert!(outcome.music_changed);
        assert!(outcome.lyrics_changed);

        assert_eq!(cfg.general.language, Language::Tr);
        assert_eq!(cfg.general.theme, ThemeMode::Dark);
        assert!((cfg.general.opacity - 0.1).abs() < 1e-4);
        assert_eq!(cfg.weather.provider, WeatherProvider::MetNorway);
        assert_eq!(cfg.weather.units, TemperatureUnit::Fahrenheit);
        assert_eq!(cfg.weather.max_width, 280);
        assert!(!cfg.weather.show_background);
        assert!(!cfg.weather.show_border);
        assert!(!cfg.music.show_border);
        assert_eq!(cfg.music.lyric_offset_ms, 2000);
    }

    #[test]
    fn state_message_serializes_with_type_tag() {
        let msg = SettingsServerMessage::State {
            payload: SettingsStatePayload {
                config: Config::default(),
                resolved_theme: "dark",
                backdrop_supported: true,
                move_mode: false,
                accent_rgb: [0.0, 0.47, 0.83],
                version: "0.5.0",
                config_path: "config.toml".to_string(),
                lyrics_cache_path: "lyrics".to_string(),
                locating: false,
                location_error: None,
                city_suggestions: Vec::new(),
                city_search_loading: false,
                available_media_apps: Vec::new(),
                available_audio_apps: Vec::new(),
                update: UpdateState::initial("0.5.0"),
                weather_is_default_advanced: true,
                music_is_default_advanced: true,
                has_saved_weather_custom: false,
                has_saved_music_custom: false,
                preview: LivePreviewSnapshot::default(),
            },
        };
        let v = serde_json::to_value(msg).expect("serialize");
        assert_eq!(v["type"], "state");
    }
}
