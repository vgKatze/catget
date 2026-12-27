export type Language = 'en' | 'tr';
export type ThemeMode = 'auto' | 'dark' | 'light';
export type ResolvedTheme = 'dark' | 'light';
export type WidgetSlot = 'auto_left' | 'auto_right' | 'left' | 'right';
export type WeatherProvider = 'open_meteo' | 'met_norway' | 'wttr_in';
export type TemperatureUnit = 'celsius' | 'fahrenheit';
export type SettingsTab = 'general' | 'weather' | 'music' | 'about';

export interface GeneralConfig {
  monitor: string;
  theme: ThemeMode;
  language: Language;
  start_with_windows: boolean;
  opacity: number;
}

export interface MusicConfig {
  enabled: boolean;
  slot: WidgetSlot;
  offset_x: number;
  offset_y: number;
  max_width: number;
  height: number;
  scale: number;
  padding: number;
  font_size: number;
  album_art_size: number;
  max_lyrics_width: number;
  spotify_only: boolean;
  show_lyrics_on_taskbar: boolean;
  show_background: boolean;
  show_border: boolean;
  lyric_offset_ms: number;
}

export interface WeatherConfig {
  enabled: boolean;
  slot: WidgetSlot;
  offset_x: number;
  offset_y: number;
  max_width: number;
  height: number;
  scale: number;
  padding: number;
  font_size: number;
  provider: WeatherProvider;
  city: string;
  latitude: number | null;
  longitude: number | null;
  auto_location: boolean;
  location_consent_granted: boolean;
  units: TemperatureUnit;
  refresh_minutes: number;
  show_background: boolean;
  show_border: boolean;
}

export interface Config {
  general: GeneralConfig;
  music: MusicConfig;
  weather: WeatherConfig;
}

export interface CitySuggestion {
  name: string;
  admin1: string | null;
  country: string | null;
  latitude: number;
  longitude: number;
}

export interface LivePreviewSnapshot {
  weather_temp: string;
  weather_city: string;
  weather_condition: string;
  weather_bg_css: string;
  weather_hover_css: string;
  weather_border_css: string;
  weather_accent_css: string;
  spotify_active: boolean;
  spotify_playing: boolean;
  track_title: string;
  track_artist: string;
  active_lyric: string | null;
  album_art_data_url: string | null;
  music_bg_css: string;
  music_hover_css: string;
  music_border_css: string;
  music_accent_css: string;
  widgets_adjacent: boolean;
  weather_first_when_adjacent: boolean;
  taskbar_alignment: 'center' | 'left';
  accent_hex: string;
}

export interface SettingsStatePayload {
  config: Config;
  resolved_theme: ResolvedTheme;
  move_mode: boolean;
  accent_rgb: [number, number, number];
  version: string;
  config_path: string;
  lyrics_cache_path: string;
  locating: boolean;
  location_error: string | null;
  city_suggestions: CitySuggestion[];
  city_search_loading: boolean;
  preview: LivePreviewSnapshot;
}

export type SettingsServerMessage =
  | { type: 'state'; payload: SettingsStatePayload }
  | { type: 'selectTab'; tab: SettingsTab };

export type SettingsIpcCommand =
  | { type: 'ready' }
  | { type: 'updateConfig'; patch: Record<string, unknown>; commit: boolean }
  | { type: 'toggleMoveMode' }
  | { type: 'resetLayout' }
  | { type: 'resetDefaults' }
  | { type: 'toggleStartup' }
  | { type: 'openConfigFile' }
  | { type: 'openLyricsCache' }
  | { type: 'refreshWeather' }
  | { type: 'resyncSpotify' }
  | { type: 'searchCities'; query: string }
  | { type: 'clearCitySearch' }
  | {
      type: 'selectCity';
      name: string;
      latitude: number;
      longitude: number;
    }
  | { type: 'applyCity'; city: string }
  | { type: 'detectLocation' }
  | { type: 'grantLocationConsent' }
  | { type: 'setAutoLocation'; enabled: boolean };
