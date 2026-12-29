using System.Text.Json.Serialization;

namespace Catget.Settings.Models;

public sealed class GeneralConfig
{
    [JsonPropertyName("monitor")]
    public string Monitor { get; set; } = "primary";

    [JsonPropertyName("theme")]
    public string Theme { get; set; } = "auto";

    [JsonPropertyName("language")]
    public string Language { get; set; } = "en";

    [JsonPropertyName("start_with_windows")]
    public bool StartWithWindows { get; set; }

    [JsonPropertyName("opacity")]
    public double Opacity { get; set; } = 0.92;
}

public sealed class MusicConfig
{
    [JsonPropertyName("enabled")]
    public bool Enabled { get; set; } = true;

    [JsonPropertyName("slot")]
    public string Slot { get; set; } = "auto_right";

    [JsonPropertyName("offset_x")]
    public int OffsetX { get; set; }

    [JsonPropertyName("offset_y")]
    public int OffsetY { get; set; }

    [JsonPropertyName("max_width")]
    public int MaxWidth { get; set; } = 260;

    [JsonPropertyName("height")]
    public int Height { get; set; } = 36;

    [JsonPropertyName("scale")]
    public double Scale { get; set; } = 1.0;

    [JsonPropertyName("padding")]
    public int Padding { get; set; } = 10;

    [JsonPropertyName("font_size")]
    public double FontSize { get; set; } = 12.0;

    [JsonPropertyName("album_art_size")]
    public int AlbumArtSize { get; set; } = 24;

    [JsonPropertyName("max_lyrics_width")]
    public int MaxLyricsWidth { get; set; }

    [JsonPropertyName("spotify_only")]
    public bool SpotifyOnly { get; set; } = true;

    [JsonPropertyName("media_source_mode")]
    public string MediaSourceMode { get; set; } = "spotify_only";

    [JsonPropertyName("media_app_filter")]
    public string MediaAppFilter { get; set; } = string.Empty;

    [JsonPropertyName("eq_audio_source")]
    public string EqAudioSource { get; set; } = "system";

    [JsonPropertyName("show_lyrics_on_taskbar")]
    public bool ShowLyricsOnTaskbar { get; set; } = true;

    [JsonPropertyName("show_background")]
    public bool ShowBackground { get; set; } = true;

    [JsonPropertyName("show_border")]
    public bool ShowBorder { get; set; } = true;

    [JsonPropertyName("lyric_offset_ms")]
    public long LyricOffsetMs { get; set; }
}

public sealed class WeatherConfig
{
    [JsonPropertyName("enabled")]
    public bool Enabled { get; set; } = true;

    [JsonPropertyName("slot")]
    public string Slot { get; set; } = "auto_left";

    [JsonPropertyName("offset_x")]
    public int OffsetX { get; set; }

    [JsonPropertyName("offset_y")]
    public int OffsetY { get; set; }

    [JsonPropertyName("max_width")]
    public int MaxWidth { get; set; } = 110;

    [JsonPropertyName("height")]
    public int Height { get; set; } = 36;

    [JsonPropertyName("scale")]
    public double Scale { get; set; } = 1.0;

    [JsonPropertyName("padding")]
    public int Padding { get; set; } = 10;

    [JsonPropertyName("font_size")]
    public double FontSize { get; set; } = 12.5;

    [JsonPropertyName("provider")]
    public string Provider { get; set; } = "open_meteo";

    [JsonPropertyName("city")]
    public string City { get; set; } = "Istanbul";

    [JsonPropertyName("latitude")]
    public double? Latitude { get; set; }

    [JsonPropertyName("longitude")]
    public double? Longitude { get; set; }

    [JsonPropertyName("auto_location")]
    public bool AutoLocation { get; set; }

    [JsonPropertyName("location_consent_granted")]
    public bool LocationConsentGranted { get; set; }

    [JsonPropertyName("units")]
    public string Units { get; set; } = "celsius";

    [JsonPropertyName("refresh_minutes")]
    public int RefreshMinutes { get; set; } = 15;

    [JsonPropertyName("show_background")]
    public bool ShowBackground { get; set; } = true;

    [JsonPropertyName("show_border")]
    public bool ShowBorder { get; set; } = true;
}

public sealed class ConfigModel
{
    [JsonPropertyName("general")]
    public GeneralConfig General { get; set; } = new();

    [JsonPropertyName("music")]
    public MusicConfig Music { get; set; } = new();

    [JsonPropertyName("weather")]
    public WeatherConfig Weather { get; set; } = new();
}

public sealed class CitySuggestion
{
    [JsonPropertyName("name")]
    public string Name { get; set; } = string.Empty;

    [JsonPropertyName("admin1")]
    public string? Admin1 { get; set; }

    [JsonPropertyName("country")]
    public string? Country { get; set; }

    [JsonPropertyName("latitude")]
    public double Latitude { get; set; }

    [JsonPropertyName("longitude")]
    public double Longitude { get; set; }

    public string DisplayLabel
    {
        get
        {
            var parts = new List<string> { Name };
            if (!string.IsNullOrWhiteSpace(Admin1) && !Admin1.Equals(Name, StringComparison.OrdinalIgnoreCase))
            {
                parts.Add(Admin1);
            }
            if (!string.IsNullOrWhiteSpace(Country))
            {
                parts.Add(Country);
            }
            return string.Join(", ", parts);
        }
    }

    public override string ToString() => DisplayLabel;
}

public sealed class MediaAppInfo
{
    [JsonPropertyName("aumid")]
    public string Aumid { get; set; } = string.Empty;

    [JsonPropertyName("display_name")]
    public string DisplayName { get; set; } = string.Empty;
}

public sealed class AudioAppInfo
{
    [JsonPropertyName("exe_name")]
    public string ExeName { get; set; } = string.Empty;

    [JsonPropertyName("display_name")]
    public string DisplayName { get; set; } = string.Empty;
}

public sealed class UpdateState
{
    [JsonPropertyName("status")]
    public string Status { get; set; } = "idle";

    [JsonPropertyName("current_version")]
    public string CurrentVersion { get; set; } = "0.4.0";

    [JsonPropertyName("latest_version")]
    public string? LatestVersion { get; set; }

    [JsonPropertyName("release_url")]
    public string? ReleaseUrl { get; set; }

    [JsonPropertyName("release_notes")]
    public string? ReleaseNotes { get; set; }

    [JsonPropertyName("download_url")]
    public string? DownloadUrl { get; set; }

    [JsonPropertyName("sha256_url")]
    public string? Sha256Url { get; set; }

    [JsonPropertyName("error")]
    public string? Error { get; set; }

    [JsonPropertyName("checked_at")]
    public string? CheckedAt { get; set; }
}

public sealed class LivePreviewSnapshot
{
    [JsonPropertyName("weather_temp")]
    public string WeatherTemp { get; set; } = "21°";

    [JsonPropertyName("weather_city")]
    public string WeatherCity { get; set; } = "Istanbul";

    [JsonPropertyName("weather_condition")]
    public string WeatherCondition { get; set; } = "PartlyCloudyDay";

    [JsonPropertyName("weather_bg_css")]
    public string WeatherBgCss { get; set; } = string.Empty;

    [JsonPropertyName("weather_hover_css")]
    public string WeatherHoverCss { get; set; } = string.Empty;

    [JsonPropertyName("weather_border_css")]
    public string WeatherBorderCss { get; set; } = string.Empty;

    [JsonPropertyName("weather_accent_css")]
    public string WeatherAccentCss { get; set; } = string.Empty;

    [JsonPropertyName("spotify_active")]
    public bool SpotifyActive { get; set; } = true;

    [JsonPropertyName("spotify_playing")]
    public bool SpotifyPlaying { get; set; } = true;

    [JsonPropertyName("track_title")]
    public string TrackTitle { get; set; } = "Midnight City";

    [JsonPropertyName("track_artist")]
    public string TrackArtist { get; set; } = "M83";

    [JsonPropertyName("active_lyric")]
    public string? ActiveLyric { get; set; } = "Waiting in a car, waiting for a ride in the dark";

    [JsonPropertyName("album_art_data_url")]
    public string? AlbumArtDataUrl { get; set; }

    [JsonPropertyName("music_bg_css")]
    public string MusicBgCss { get; set; } = string.Empty;

    [JsonPropertyName("music_hover_css")]
    public string MusicHoverCss { get; set; } = string.Empty;

    [JsonPropertyName("music_border_css")]
    public string MusicBorderCss { get; set; } = string.Empty;

    [JsonPropertyName("music_accent_css")]
    public string MusicAccentCss { get; set; } = string.Empty;

    [JsonPropertyName("widgets_adjacent")]
    public bool WidgetsAdjacent { get; set; }

    [JsonPropertyName("weather_first_when_adjacent")]
    public bool WeatherFirstWhenAdjacent { get; set; } = true;

    [JsonPropertyName("taskbar_alignment")]
    public string TaskbarAlignment { get; set; } = "center";

    [JsonPropertyName("accent_hex")]
    public string AccentHex { get; set; } = "#0078D4";
}

public sealed class SettingsStatePayload
{
    [JsonPropertyName("config")]
    public ConfigModel Config { get; set; } = new();

    [JsonPropertyName("resolved_theme")]
    public string ResolvedTheme { get; set; } = "dark";

    [JsonPropertyName("backdrop_supported")]
    public bool BackdropSupported { get; set; } = true;

    [JsonPropertyName("move_mode")]
    public bool MoveMode { get; set; }

    [JsonPropertyName("accent_rgb")]
    public float[] AccentRgb { get; set; } = [0f, 0.47f, 0.83f];

    [JsonPropertyName("version")]
    public string Version { get; set; } = "0.4.0";

    [JsonPropertyName("config_path")]
    public string ConfigPath { get; set; } = string.Empty;

    [JsonPropertyName("lyrics_cache_path")]
    public string LyricsCachePath { get; set; } = string.Empty;

    [JsonPropertyName("locating")]
    public bool Locating { get; set; }

    [JsonPropertyName("location_error")]
    public string? LocationError { get; set; }

    [JsonPropertyName("city_suggestions")]
    public List<CitySuggestion> CitySuggestions { get; set; } = [];

    [JsonPropertyName("city_search_loading")]
    public bool CitySearchLoading { get; set; }

    [JsonPropertyName("available_media_apps")]
    public List<MediaAppInfo> AvailableMediaApps { get; set; } = [];

    [JsonPropertyName("available_audio_apps")]
    public List<AudioAppInfo> AvailableAudioApps { get; set; } = [];

    [JsonPropertyName("update")]
    public UpdateState Update { get; set; } = new();

    [JsonPropertyName("weather_is_default_advanced")]
    public bool WeatherIsDefaultAdvanced { get; set; } = true;

    [JsonPropertyName("music_is_default_advanced")]
    public bool MusicIsDefaultAdvanced { get; set; } = true;

    [JsonPropertyName("has_saved_weather_custom")]
    public bool HasSavedWeatherCustom { get; set; }

    [JsonPropertyName("has_saved_music_custom")]
    public bool HasSavedMusicCustom { get; set; }

    [JsonPropertyName("preview")]
    public LivePreviewSnapshot Preview { get; set; } = new();

    public static SettingsStatePayload CreateFallback() => new();
}
