import type {
  SettingsIpcCommand,
  SettingsServerMessage,
  SettingsStatePayload,
} from './types';

declare global {
  interface Window {
    ipc?: {
      postMessage: (message: string) => void;
    };
    __TW_RECEIVE__?: (message: SettingsServerMessage) => void;
    __TW_INITIAL_STATE__?: SettingsStatePayload;
  }
}

export function isNativeHost(): boolean {
  return typeof window !== 'undefined' && typeof window.ipc?.postMessage === 'function';
}

export function sendCommand(command: SettingsIpcCommand): void {
  if (typeof window !== 'undefined' && window.ipc?.postMessage) {
    window.ipc.postMessage(JSON.stringify(command));
  }
}

export function subscribeHostMessages(
  handler: (message: SettingsServerMessage) => void
): () => void {
  window.__TW_RECEIVE__ = handler;
  return () => {
    if (window.__TW_RECEIVE__ === handler) {
      delete window.__TW_RECEIVE__;
    }
  };
}

export const DEV_FALLBACK_STATE: SettingsStatePayload = {
  config: {
    general: {
      monitor: 'primary',
      theme: 'auto',
      language: 'tr',
      start_with_windows: true,
      opacity: 1.0,
    },
    music: {
      enabled: true,
      slot: 'auto_left',
      offset_x: 0,
      offset_y: 0,
      max_width: 260,
      height: 0,
      scale: 1.0,
      padding: 10,
      font_size: 11.5,
      album_art_size: 26,
      max_lyrics_width: 0,
      spotify_only: true,
      media_source_mode: 'spotify_only',
      media_app_filter: '',
      eq_audio_source: 'system',
      show_lyrics_on_taskbar: true,
      show_background: true,
      show_border: true,
      lyric_offset_ms: 0,
    },
    weather: {
      enabled: true,
      slot: 'auto_left',
      offset_x: 0,
      offset_y: 0,
      max_width: 118,
      height: 0,
      scale: 1.0,
      padding: 10,
      font_size: 12.5,
      provider: 'open_meteo',
      city: 'Istanbul',
      latitude: 41.0082,
      longitude: 28.9784,
      auto_location: false,
      location_consent_granted: false,
      units: 'celsius',
      refresh_minutes: 15,
      show_background: true,
      show_border: true,
    },
  },
  resolved_theme: 'dark',
  move_mode: false,
  accent_rgb: [0.04, 0.52, 1.0],
  version: '0.3.0',
  config_path: 'C:\\Users\\User\\AppData\\Roaming\\taskbar-widgets\\config\\config.toml',
  lyrics_cache_path: 'C:\\Users\\User\\AppData\\Local\\taskbar-widgets\\cache\\lyrics',
  locating: false,
  location_error: null,
  city_suggestions: [],
  city_search_loading: false,
  available_media_apps: [],
  available_audio_apps: [],
  update: {
    status: 'idle',
    current_version: '0.3.0',
    latest_version: null,
    release_url: null,
    release_notes: null,
    download_url: null,
    sha256_url: null,
    error: null,
    checked_at: null,
  },
  weather_is_default_advanced: true,
  music_is_default_advanced: true,
  has_saved_weather_custom: false,
  has_saved_music_custom: false,
  preview: {
    weather_temp: '18°',
    weather_city: 'Istanbul',
    weather_condition: 'PartlyCloudyDay',
    weather_bg_css: 'rgba(51, 92, 143, 0.340)',
    weather_hover_css: 'rgba(66, 112, 168, 0.460)',
    weather_border_css: 'rgba(173, 214, 255, 0.320)',
    weather_accent_css: 'rgba(255, 209, 102, 0.940)',
    spotify_active: true,
    spotify_playing: true,
    track_title: 'Midnight City',
    track_artist: 'M83',
    active_lyric: 'Waiting in a car, waiting for a ride in the dark',
    album_art_data_url: null,
    music_bg_css: 'rgba(38, 66, 112, 0.360)',
    music_hover_css: 'rgba(52, 86, 142, 0.480)',
    music_border_css: 'rgba(148, 188, 255, 0.300)',
    music_accent_css: 'rgba(94, 158, 255, 0.960)',
    widgets_adjacent: false,
    weather_first_when_adjacent: true,
    taskbar_alignment: 'center',
    accent_hex: '#0A84FF',
  },
};
