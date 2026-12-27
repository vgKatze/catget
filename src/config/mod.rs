use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    En,
    Tr,
}

impl Default for Language {
    fn default() -> Self {
        Self::En
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    Auto,
    Dark,
    Light,
}

impl Default for ThemeMode {
    fn default() -> Self {
        Self::Auto
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetSlot {
    AutoLeft,
    AutoRight,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WeatherProvider {
    #[default]
    OpenMeteo,
    MetNorway,
    WttrIn,
}

impl WeatherProvider {
    pub fn display_name(self) -> &'static str {
        match self {
            WeatherProvider::OpenMeteo => "Open-Meteo",
            WeatherProvider::MetNorway => "MET Norway",
            WeatherProvider::WttrIn => "wttr.in",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TemperatureUnit {
    Celsius,
    Fahrenheit,
}

impl Default for TemperatureUnit {
    fn default() -> Self {
        Self::Celsius
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    pub monitor: String,
    pub theme: ThemeMode,
    pub language: Language,
    pub start_with_windows: bool,
    pub opacity: f32,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            monitor: "primary".to_string(),
            theme: ThemeMode::Auto,
            language: Language::En,
            start_with_windows: false,
            opacity: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MediaSourceMode {
    #[default]
    SpotifyOnly,
    Any,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherAdvancedPreset {
    pub refresh_minutes: u32,
    pub offset_x: i32,
    pub offset_y: i32,
    pub max_width: u32,
    pub height: u32,
    pub scale: f32,
    pub padding: u32,
    pub font_size: f32,
}

impl Default for WeatherAdvancedPreset {
    fn default() -> Self {
        Self {
            refresh_minutes: 15,
            offset_x: 0,
            offset_y: 0,
            max_width: 110,
            height: 0,
            scale: 1.0,
            padding: 10,
            font_size: 12.5,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MusicAdvancedPreset {
    pub lyric_offset_ms: i64,
    pub album_art_size: u32,
    pub max_lyrics_width: u32,
    pub offset_x: i32,
    pub offset_y: i32,
    pub max_width: u32,
    pub height: u32,
    pub scale: f32,
    pub padding: u32,
    pub font_size: f32,
}

impl Default for MusicAdvancedPreset {
    fn default() -> Self {
        Self {
            lyric_offset_ms: 0,
            album_art_size: 26,
            max_lyrics_width: 0,
            offset_x: 0,
            offset_y: 0,
            max_width: 260,
            height: 0,
            scale: 1.0,
            padding: 9,
            font_size: 11.5,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MusicConfig {
    pub enabled: bool,
    pub slot: WidgetSlot,
    pub offset_x: i32,
    pub offset_y: i32,
    pub max_width: u32,
    pub height: u32,
    pub scale: f32,
    pub padding: u32,
    pub font_size: f32,
    pub album_art_size: u32,
    pub max_lyrics_width: u32,
    pub spotify_only: bool,
    pub media_source_mode: MediaSourceMode,
    pub media_app_filter: String,
    pub eq_audio_source: String,
    pub show_lyrics_on_taskbar: bool,
    pub show_background: bool,
    pub show_border: bool,
    pub lyric_offset_ms: i64,
}

impl Default for MusicConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            slot: WidgetSlot::AutoLeft,
            offset_x: 0,
            offset_y: 0,
            max_width: 260,
            height: 0,
            scale: 1.0,
            padding: 9,
            font_size: 11.5,
            album_art_size: 26,
            max_lyrics_width: 0,
            spotify_only: true,
            media_source_mode: MediaSourceMode::SpotifyOnly,
            media_app_filter: String::new(),
            eq_audio_source: "system".to_string(),
            show_lyrics_on_taskbar: true,
            show_background: true,
            show_border: true,
            lyric_offset_ms: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherConfig {
    pub enabled: bool,
    pub slot: WidgetSlot,
    pub offset_x: i32,
    pub offset_y: i32,
    pub max_width: u32,
    pub height: u32,
    pub scale: f32,
    pub padding: u32,
    pub font_size: f32,
    pub provider: WeatherProvider,
    pub city: String,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub auto_location: bool,
    pub location_consent_granted: bool,
    pub units: TemperatureUnit,
    pub refresh_minutes: u32,
    pub show_background: bool,
    pub show_border: bool,
}

impl Default for WeatherConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            slot: WidgetSlot::AutoLeft,
            offset_x: 0,
            offset_y: 0,
            max_width: 110,
            height: 0,
            scale: 1.0,
            padding: 10,
            font_size: 12.5,
            provider: WeatherProvider::OpenMeteo,
            city: "Istanbul".to_string(),
            latitude: None,
            longitude: None,
            auto_location: false,
            location_consent_granted: false,
            units: TemperatureUnit::Celsius,
            refresh_minutes: 15,
            show_background: true,
            show_border: true,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: GeneralConfig,
    pub music: MusicConfig,
    pub weather: WeatherConfig,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_weather_custom: Option<WeatherAdvancedPreset>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_music_custom: Option<MusicAdvancedPreset>,
}

impl Config {
    pub fn weather_advanced_snapshot(&self) -> WeatherAdvancedPreset {
        WeatherAdvancedPreset {
            refresh_minutes: self.weather.refresh_minutes,
            offset_x: self.weather.offset_x,
            offset_y: self.weather.offset_y,
            max_width: self.weather.max_width,
            height: self.weather.height,
            scale: self.weather.scale,
            padding: self.weather.padding,
            font_size: self.weather.font_size,
        }
    }

    pub fn apply_weather_advanced(&mut self, p: &WeatherAdvancedPreset) {
        self.weather.refresh_minutes = p.refresh_minutes;
        self.weather.offset_x = p.offset_x;
        self.weather.offset_y = p.offset_y;
        self.weather.max_width = p.max_width;
        self.weather.height = p.height;
        self.weather.scale = p.scale;
        self.weather.padding = p.padding;
        self.weather.font_size = p.font_size;
    }

    pub fn music_advanced_snapshot(&self) -> MusicAdvancedPreset {
        MusicAdvancedPreset {
            lyric_offset_ms: self.music.lyric_offset_ms,
            album_art_size: self.music.album_art_size,
            max_lyrics_width: self.music.max_lyrics_width,
            offset_x: self.music.offset_x,
            offset_y: self.music.offset_y,
            max_width: self.music.max_width,
            height: self.music.height,
            scale: self.music.scale,
            padding: self.music.padding,
            font_size: self.music.font_size,
        }
    }

    pub fn apply_music_advanced(&mut self, p: &MusicAdvancedPreset) {
        self.music.lyric_offset_ms = p.lyric_offset_ms;
        self.music.album_art_size = p.album_art_size;
        self.music.max_lyrics_width = p.max_lyrics_width;
        self.music.offset_x = p.offset_x;
        self.music.offset_y = p.offset_y;
        self.music.max_width = p.max_width;
        self.music.height = p.height;
        self.music.scale = p.scale;
        self.music.padding = p.padding;
        self.music.font_size = p.font_size;
    }

    pub fn is_weather_advanced_default(&self) -> bool {
        let cur = self.weather_advanced_snapshot();
        let def = WeatherAdvancedPreset::default();
        cur.refresh_minutes == def.refresh_minutes
            && cur.offset_x == def.offset_x
            && cur.offset_y == def.offset_y
            && cur.max_width == def.max_width
            && cur.height == def.height
            && (cur.scale - def.scale).abs() < 1e-3
            && cur.padding == def.padding
            && (cur.font_size - def.font_size).abs() < 1e-3
    }

    pub fn is_music_advanced_default(&self) -> bool {
        let cur = self.music_advanced_snapshot();
        let def = MusicAdvancedPreset::default();
        cur.lyric_offset_ms == def.lyric_offset_ms
            && cur.album_art_size == def.album_art_size
            && cur.max_lyrics_width == def.max_lyrics_width
            && cur.offset_x == def.offset_x
            && cur.offset_y == def.offset_y
            && cur.max_width == def.max_width
            && cur.height == def.height
            && (cur.scale - def.scale).abs() < 1e-3
            && cur.padding == def.padding
            && (cur.font_size - def.font_size).abs() < 1e-3
    }

    pub fn toggle_weather_advanced_preset(&mut self) {
        if !self.is_weather_advanced_default() {
            self.saved_weather_custom = Some(self.weather_advanced_snapshot());
            self.apply_weather_advanced(&WeatherAdvancedPreset::default());
        } else if let Some(saved) = self.saved_weather_custom.clone() {
            self.apply_weather_advanced(&saved);
        }
    }

    pub fn toggle_music_advanced_preset(&mut self) {
        if !self.is_music_advanced_default() {
            self.saved_music_custom = Some(self.music_advanced_snapshot());
            self.apply_music_advanced(&MusicAdvancedPreset::default());
        } else if let Some(saved) = self.saved_music_custom.clone() {
            self.apply_music_advanced(&saved);
        }
    }

    pub fn toggle_all_advanced_presets(&mut self) {
        let weather_default = self.is_weather_advanced_default();
        let music_default = self.is_music_advanced_default();
        if !weather_default || !music_default {
            if !weather_default {
                self.saved_weather_custom = Some(self.weather_advanced_snapshot());
                self.apply_weather_advanced(&WeatherAdvancedPreset::default());
            }
            if !music_default {
                self.saved_music_custom = Some(self.music_advanced_snapshot());
                self.apply_music_advanced(&MusicAdvancedPreset::default());
            }
        } else {
            if let Some(saved) = self.saved_weather_custom.clone() {
                self.apply_weather_advanced(&saved);
            }
            if let Some(saved) = self.saved_music_custom.clone() {
                self.apply_music_advanced(&saved);
            }
        }
    }

    pub fn config_path() -> Result<PathBuf> {
        let proj = ProjectDirs::from("", "", "catget")
            .context("Could not resolve %APPDATA% directory for catget")?;
        Ok(proj.config_dir().join("config.toml"))
    }

    /// One-time seamless migration from legacy `taskbar-widgets/config/config.toml`.
    fn maybe_migrate_legacy_config(new_path: &Path) {
        if new_path.exists() {
            return;
        }
        let Some(legacy_proj) = ProjectDirs::from("", "", "taskbar-widgets") else {
            return;
        };
        let legacy_path = legacy_proj.config_dir().join("config.toml");
        if legacy_path.is_file() {
            if let Some(parent) = new_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::copy(&legacy_path, new_path);
        }
    }

    pub fn load_or_create() -> Result<(Self, PathBuf)> {
        let path = Self::config_path()?;
        Self::maybe_migrate_legacy_config(&path);
        let cfg = Self::load_or_create_at(&path)?;
        Ok((cfg, path))
    }

    pub fn load_or_create_at(path: &Path) -> Result<Self> {
        if !path.exists() {
            let default_cfg = Self::default();
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).with_context(|| {
                    format!("Failed to create config directory {}", parent.display())
                })?;
            }
            let content = toml::to_string_pretty(&default_cfg)
                .context("Failed to serialize default configuration")?;
            fs::write(path, content)
                .with_context(|| format!("Failed to write default config to {}", path.display()))?;
            return Ok(default_cfg);
        }

        let raw = fs::read_to_string(path)
            .with_context(|| format!("Failed to read config from {}", path.display()))?;
        let mut cfg: Config = toml::from_str(&raw)
            .with_context(|| format!("Failed to parse TOML config at {}", path.display()))?;
        cfg.validate();
        Ok(cfg)
    }

    pub fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).with_context(|| {
                format!("Failed to create config directory {}", parent.display())
            })?;
        }
        let content =
            toml::to_string_pretty(self).context("Failed to serialize configuration to TOML")?;
        fs::write(path, content)
            .with_context(|| format!("Failed to write config to {}", path.display()))?;
        Ok(())
    }

    pub fn validate(&mut self) {
        self.general.opacity = self.general.opacity.clamp(0.0, 1.0);

        self.music.offset_x = self.music.offset_x.clamp(-1600, 1600);
        self.music.offset_y = self.music.offset_y.clamp(-24, 24);
        self.music.max_width = self.music.max_width.clamp(48, 520);
        if self.music.height > 0 {
            self.music.height = self.music.height.clamp(24, 64);
        }
        self.music.scale = self.music.scale.clamp(0.75, 1.50);
        self.music.padding = self.music.padding.clamp(4, 24);
        self.music.font_size = self.music.font_size.clamp(9.0, 17.0);
        self.music.album_art_size = self.music.album_art_size.clamp(16, 40);
        if self.music.max_lyrics_width > 0 {
            self.music.max_lyrics_width = self.music.max_lyrics_width.clamp(80, 560);
        }
        self.music.lyric_offset_ms = self.music.lyric_offset_ms.clamp(-2000, 2000);
        self.music.spotify_only = matches!(self.music.media_source_mode, MediaSourceMode::SpotifyOnly);
        self.music.media_app_filter = self.music.media_app_filter.trim().to_string();
        let eq_src = self.music.eq_audio_source.trim().to_string();
        self.music.eq_audio_source = if eq_src.is_empty() {
            "system".to_string()
        } else {
            eq_src
        };

        self.weather.offset_x = self.weather.offset_x.clamp(-1600, 1600);
        self.weather.offset_y = self.weather.offset_y.clamp(-24, 24);
        self.weather.max_width = self.weather.max_width.clamp(48, 280);
        if self.weather.height > 0 {
            self.weather.height = self.weather.height.clamp(24, 64);
        }
        self.weather.scale = self.weather.scale.clamp(0.75, 1.50);
        self.weather.padding = self.weather.padding.clamp(4, 24);
        self.weather.font_size = self.weather.font_size.clamp(9.0, 18.0);
        self.weather.refresh_minutes = self.weather.refresh_minutes.clamp(1, 180);
        self.weather.latitude = self.weather.latitude.map(|v| v.clamp(-90.0, 90.0));
        self.weather.longitude = self.weather.longitude.map(|v| v.clamp(-180.0, 180.0));
        if self.weather.auto_location && !self.weather.location_consent_granted {
            self.weather.auto_location = false;
        }
        if self.weather.city.trim().is_empty() {
            self.weather.city = "Istanbul".to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_round_trips_toml() {
        let original = Config::default();
        let serialized = toml::to_string_pretty(&original).expect("serialize default config");
        let parsed: Config = toml::from_str(&serialized).expect("deserialize default config");

        assert_eq!(parsed.general.monitor, "primary");
        assert_eq!(parsed.general.theme, ThemeMode::Auto);
        assert_eq!(parsed.general.language, Language::En);
        assert!(!parsed.general.start_with_windows);

        assert!(parsed.music.enabled);
        assert_eq!(parsed.music.slot, WidgetSlot::AutoLeft);
        assert!(parsed.music.spotify_only);
        assert_eq!(parsed.music.media_source_mode, MediaSourceMode::SpotifyOnly);
        assert_eq!(parsed.music.eq_audio_source, "system");
        assert!(parsed.music.show_lyrics_on_taskbar);
        assert_eq!(parsed.music.max_width, 260);

        assert!(parsed.weather.enabled);
        assert_eq!(parsed.weather.slot, WidgetSlot::AutoLeft);
        assert_eq!(parsed.weather.city, "Istanbul");
        assert_eq!(parsed.weather.units, TemperatureUnit::Celsius);
        assert_eq!(parsed.weather.refresh_minutes, 15);
    }

    #[test]
    fn partial_toml_uses_defaults() {
        let raw = r#"
[weather]
city = "London"
units = "fahrenheit"
"#;
        let parsed: Config = toml::from_str(raw).expect("parse partial config");
        assert_eq!(parsed.weather.city, "London");
        assert_eq!(parsed.weather.units, TemperatureUnit::Fahrenheit);
        assert_eq!(parsed.weather.max_width, 110);
        assert!(parsed.music.spotify_only);
    }

    #[test]
    fn save_to_and_reload_round_trips() {
        let temp_dir = std::env::temp_dir().join("taskbar_widgets_cfg_save_test");
        let _ = fs::remove_dir_all(&temp_dir);
        let path = temp_dir.join("config.toml");

        let mut cfg = Config::default();
        cfg.weather.city = "Ankara".to_string();
        cfg.weather.units = TemperatureUnit::Fahrenheit;
        cfg.music.show_lyrics_on_taskbar = false;

        cfg.save_to(&path).expect("save config");
        let reloaded = Config::load_or_create_at(&path).expect("reload config");
        assert_eq!(reloaded.weather.city, "Ankara");
        assert_eq!(reloaded.weather.units, TemperatureUnit::Fahrenheit);
        assert!(!reloaded.music.show_lyrics_on_taskbar);

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn legacy_toml_gets_fine_control_defaults_and_validate_clamps() {
        let legacy = r#"
[weather]
city = "Çankaya"
slot = "left"

[music]
slot = "left"
offset_x = 9999
height = 10
scale = 3.0
max_lyrics_width = 20
lyric_offset_ms = -9000

[general]
opacity = 0.1
"#;
        let mut cfg: Config = toml::from_str(legacy).expect("parse legacy config");
        assert_eq!(cfg.weather.city, "Çankaya");
        assert_eq!(cfg.weather.slot, WidgetSlot::Left);
        assert_eq!(cfg.weather.offset_y, 0);
        assert_eq!(cfg.weather.height, 0);
        assert!((cfg.weather.scale - 1.0).abs() < 1e-4);
        assert_eq!(cfg.music.album_art_size, 26);

        cfg.validate();
        assert!((cfg.general.opacity - 0.1).abs() < 1e-4);
        assert_eq!(cfg.music.offset_x, 1600);
        assert_eq!(cfg.music.height, 24);
        assert!((cfg.music.scale - 1.50).abs() < 1e-4);
        assert_eq!(cfg.music.max_lyrics_width, 80);
        assert_eq!(cfg.music.lyric_offset_ms, -2000);
    }

    #[test]
    fn language_round_trips_and_defaults_to_english() {
        let mut cfg = Config::default();
        assert_eq!(cfg.general.language, Language::En);

        cfg.general.language = Language::Tr;
        let toml_s = toml::to_string_pretty(&cfg).expect("serialize");
        assert!(toml_s.contains("language = \"tr\""));
        let reparsed: Config = toml::from_str(&toml_s).expect("deserialize");
        assert_eq!(reparsed.general.language, Language::Tr);

        let partial = "[general]\nopacity = 0.9\n";
        let p_cfg: Config = toml::from_str(partial).expect("parse partial");
        assert_eq!(p_cfg.general.language, Language::En);
    }

    #[test]
    fn new_music_and_weather_fields_round_trip_and_validate() {
        let mut cfg = Config::default();
        assert!(cfg.music.show_background);
        assert!(cfg.music.show_border);
        assert_eq!(cfg.weather.provider, WeatherProvider::OpenMeteo);
        assert!(!cfg.weather.auto_location);
        assert!(!cfg.weather.location_consent_granted);
        assert!(cfg.weather.latitude.is_none());
        assert!(cfg.weather.longitude.is_none());

        cfg.music.show_background = false;
        cfg.music.show_border = false;
        cfg.weather.provider = WeatherProvider::MetNorway;
        cfg.weather.latitude = Some(41.0082);
        cfg.weather.longitude = Some(28.9784);
        cfg.weather.location_consent_granted = true;
        cfg.weather.auto_location = true;

        let toml_s = toml::to_string_pretty(&cfg).expect("serialize");
        let reparsed: Config = toml::from_str(&toml_s).expect("deserialize");
        assert!(!reparsed.music.show_background);
        assert!(!reparsed.music.show_border);
        assert_eq!(reparsed.weather.provider, WeatherProvider::MetNorway);
        assert!((reparsed.weather.latitude.unwrap() - 41.0082).abs() < 1e-4);
        assert!((reparsed.weather.longitude.unwrap() - 28.9784).abs() < 1e-4);
        assert!(reparsed.weather.auto_location);
        assert!(reparsed.weather.location_consent_granted);

        // Consent gate: auto_location must be forced false when consent is missing.
        let mut gated = Config::default();
        gated.weather.auto_location = true;
        gated.weather.location_consent_granted = false;
        gated.weather.latitude = Some(250.0);
        gated.weather.longitude = Some(-300.0);
        gated.validate();
        assert!(!gated.weather.auto_location);
        assert!((gated.weather.latitude.unwrap() - 90.0).abs() < 1e-6);
        assert!((gated.weather.longitude.unwrap() - (-180.0)).abs() < 1e-6);

        // Legacy TOML missing new fields keeps safe defaults.
        let legacy = "[music]\nenabled = true\n[weather]\ncity = \"Izmir\"\n";
        let leg: Config = toml::from_str(legacy).expect("parse legacy");
        assert!(leg.music.show_background);
        assert!(leg.music.show_border);
        assert!(leg.weather.show_background);
        assert!(leg.weather.show_border);
        assert_eq!(leg.weather.provider, WeatherProvider::OpenMeteo);
        assert!(!leg.weather.auto_location);
        assert!(!leg.weather.location_consent_granted);
    }

    #[test]
    fn media_source_eq_source_and_advanced_preset_toggles_work() {
        let mut cfg = Config::default();
        assert!(cfg.is_weather_advanced_default());
        assert!(cfg.is_music_advanced_default());

        cfg.music.media_source_mode = MediaSourceMode::Custom;
        cfg.music.media_app_filter = " spotube, youtube music ".to_string();
        cfg.music.eq_audio_source = "app:chrome.exe".to_string();
        cfg.validate();
        assert!(!cfg.music.spotify_only);
        assert_eq!(cfg.music.media_app_filter, "spotube, youtube music");
        assert_eq!(cfg.music.eq_audio_source, "app:chrome.exe");

        // Customize advanced fields
        cfg.weather.offset_x = 42;
        cfg.weather.max_width = 180;
        cfg.music.lyric_offset_ms = 250;
        cfg.music.scale = 1.25;
        assert!(!cfg.is_weather_advanced_default());
        assert!(!cfg.is_music_advanced_default());

        // Toggle weather normal -> saves custom, resets to default
        cfg.toggle_weather_advanced_preset();
        assert!(cfg.is_weather_advanced_default());
        assert_eq!(cfg.weather.offset_x, 0);
        assert_eq!(cfg.saved_weather_custom.as_ref().unwrap().offset_x, 42);

        // Toggle weather again -> restores custom
        cfg.toggle_weather_advanced_preset();
        assert!(!cfg.is_weather_advanced_default());
        assert_eq!(cfg.weather.offset_x, 42);
        assert_eq!(cfg.weather.max_width, 180);

        // Toggle all -> resets both, saves both
        cfg.toggle_all_advanced_presets();
        assert!(cfg.is_weather_advanced_default());
        assert!(cfg.is_music_advanced_default());

        // Toggle all again -> restores both
        cfg.toggle_all_advanced_presets();
        assert_eq!(cfg.weather.offset_x, 42);
        assert_eq!(cfg.music.lyric_offset_ms, 250);
        assert!((cfg.music.scale - 1.25).abs() < 1e-4);
    }
}
