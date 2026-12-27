use crate::config::MediaSourceMode;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const UNIX_EPOCH_TO_WINRT_TICKS: i64 = 116_444_736_000_000_000;
const TICKS_PER_MS: i64 = 10_000;
const MAX_EXTRAPOLATION_MS: i64 = 6 * 60 * 60 * 1000; // 6 hours sanity bound

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaybackStatus {
    #[default]
    Closed,
    Opened,
    Changing,
    Stopped,
    Playing,
    Paused,
}

#[derive(Debug, Clone)]
pub struct TimelineState {
    pub start_ms: u64,
    pub end_ms: u64,
    pub position_ms: u64,
    pub last_updated_winrt_ticks: i64,
    pub received_at: Instant,
}

impl Default for TimelineState {
    fn default() -> Self {
        Self {
            start_ms: 0,
            end_ms: 0,
            position_ms: 0,
            last_updated_winrt_ticks: 0,
            received_at: Instant::now(),
        }
    }
}

impl TimelineState {
    /// Extrapolates the live playback position (in ms) from the last SMTC timeline update.
    /// Frozen when paused/stopped; clamped to `end_ms` when known.
    #[allow(dead_code)]
    pub fn effective_position_ms(
        &self,
        status: PlaybackStatus,
        now_winrt_ticks: i64,
        now_instant: Instant,
    ) -> u64 {
        let pos = if status == PlaybackStatus::Playing {
            let elapsed_ms = if self.last_updated_winrt_ticks > 0 {
                let delta_ticks = now_winrt_ticks - self.last_updated_winrt_ticks;
                let delta_ms = delta_ticks / TICKS_PER_MS;
                if (0..=MAX_EXTRAPOLATION_MS).contains(&delta_ms) {
                    delta_ms as u64
                } else {
                    now_instant.saturating_duration_since(self.received_at).as_millis() as u64
                }
            } else {
                now_instant.saturating_duration_since(self.received_at).as_millis() as u64
            };
            self.position_ms.saturating_add(elapsed_ms)
        } else {
            self.position_ms
        };

        if self.end_ms > 0 {
            pos.min(self.end_ms)
        } else {
            pos
        }
    }
}

/// Converts current wall-clock time to WinRT DateTime 100ns ticks since 1601-01-01 UTC.
#[allow(dead_code)]
pub fn now_winrt_ticks() -> i64 {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let unix_ticks = (dur.as_secs() as i64)
        .saturating_mul(10_000_000)
        .saturating_add((dur.subsec_nanos() / 100) as i64);
    unix_ticks.saturating_add(UNIX_EPOCH_TO_WINRT_TICKS)
}

/// Strictly matches Spotify SMTC sessions (desktop exe or Microsoft Store UWP package).
/// Rejects all browsers and other media players.
pub fn is_spotify_aumid(aumid: &str) -> bool {
    let lower = aumid.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    lower == "spotify.exe"
        || lower.ends_with("\\spotify.exe")
        || lower.starts_with("spotifyab.spotifymusic")
}

/// Derives a friendly display name from an SMTC `SourceAppUserModelId`.
pub fn friendly_app_name_from_aumid(aumid: &str) -> String {
    let trimmed = aumid.trim();
    if trimmed.is_empty() {
        return "Music".to_string();
    }
    if is_spotify_aumid(trimmed) {
        return "Spotify".to_string();
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("applemusic") {
        return "Apple Music".to_string();
    }
    if lower.contains("zunemusic") {
        return "Media Player".to_string();
    }
    if lower.contains("spotube") {
        return "Spotube".to_string();
    }
    if lower.contains("tidal") {
        return "TIDAL".to_string();
    }
    if lower.contains("deezer") {
        return "Deezer".to_string();
    }
    if lower.contains("soundcloud") {
        return "SoundCloud".to_string();
    }
    if lower.contains("youtube") && lower.contains("music") {
        return "YouTube Music".to_string();
    }
    if lower.contains("vlc") {
        return "VLC".to_string();
    }
    if lower.contains("foobar") {
        return "foobar2000".to_string();
    }
    if lower.contains("chrome") {
        return "Chrome".to_string();
    }
    if lower.contains("msedge") || lower.contains("edge") {
        return "Edge".to_string();
    }
    if lower.contains("firefox") {
        return "Firefox".to_string();
    }
    if lower.contains("brave") {
        return "Brave".to_string();
    }
    if lower.contains("opera") {
        return "Opera".to_string();
    }

    // Fallback: take basename after '\', '/', or '!', strip `.exe` and package hash.
    let base = trimmed
        .rsplit(['\\', '/', '!'])
        .next()
        .unwrap_or(trimmed);
    let no_ext = base
        .strip_suffix(".exe")
        .or_else(|| base.strip_suffix(".EXE"))
        .unwrap_or(base);
    let clean = no_ext.split('_').next().unwrap_or(no_ext).trim();
    if clean.is_empty() {
        return "Music".to_string();
    }
    let mut chars = clean.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => "Music".to_string(),
    }
}

/// Derives a likely lowercase executable filename (e.g. `"spotify.exe"`) from an SMTC AUMID.
pub fn process_exe_hint_from_aumid(aumid: &str) -> Option<String> {
    let trimmed = aumid.trim();
    if trimmed.is_empty() {
        return None;
    }
    if is_spotify_aumid(trimmed) {
        return Some("spotify.exe".to_string());
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.ends_with(".exe") {
        let base = lower.rsplit(['\\', '/']).next().unwrap_or(&lower);
        return (!base.is_empty()).then(|| base.to_string());
    }
    if lower.contains("applemusic") {
        return Some("applemusic.exe".to_string());
    }
    if lower.contains("spotube") {
        return Some("spotube.exe".to_string());
    }
    if lower.contains("tidal") {
        return Some("tidal.exe".to_string());
    }
    if lower.contains("deezer") {
        return Some("deezer.exe".to_string());
    }
    if lower.contains("chrome") {
        return Some("chrome.exe".to_string());
    }
    if lower.contains("msedge") {
        return Some("msedge.exe".to_string());
    }
    if lower.contains("firefox") {
        return Some("firefox.exe".to_string());
    }
    if lower.contains("brave") {
        return Some("brave.exe".to_string());
    }
    if lower.contains("vlc") {
        return Some("vlc.exe".to_string());
    }
    None
}

/// Returns `true` if `aumid` matches the configured `MediaSourceMode` and optional custom filter.
pub fn matches_media_source(aumid: &str, mode: MediaSourceMode, custom_filter: &str) -> bool {
    let trimmed = aumid.trim();
    if trimmed.is_empty() {
        return false;
    }
    match mode {
        MediaSourceMode::SpotifyOnly => is_spotify_aumid(trimmed),
        MediaSourceMode::Any => true,
        MediaSourceMode::Custom => {
            let tokens: Vec<String> = custom_filter
                .split([',', ';'])
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .collect();
            if tokens.is_empty() {
                return is_spotify_aumid(trimmed);
            }
            let aumid_lower = trimmed.to_ascii_lowercase();
            let friendly_lower = friendly_app_name_from_aumid(trimmed).to_ascii_lowercase();
            tokens
                .iter()
                .any(|tok| aumid_lower.contains(tok) || friendly_lower.contains(tok))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn strictly_matches_spotify_aumids() {
        assert!(is_spotify_aumid("Spotify.exe"));
        assert!(is_spotify_aumid("spotify.exe"));
        assert!(is_spotify_aumid(
            r"C:\Users\Ilhan\AppData\Roaming\Spotify\Spotify.exe"
        ));
        assert!(is_spotify_aumid(
            "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"
        ));

        assert!(!is_spotify_aumid(""));
        assert!(!is_spotify_aumid("chrome.exe"));
        assert!(!is_spotify_aumid("msedge.exe"));
        assert!(!is_spotify_aumid("firefox.exe"));
        assert!(!is_spotify_aumid("vlc.exe"));
        assert!(!is_spotify_aumid("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"));
        assert!(!is_spotify_aumid("spotify-clone.exe"));
        assert!(!is_spotify_aumid("my_spotify_app"));
    }

    #[test]
    fn friendly_names_exe_hints_and_source_modes_work() {
        assert_eq!(friendly_app_name_from_aumid("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), "Spotify");
        assert_eq!(friendly_app_name_from_aumid(r"C:\Apps\Spotube.exe"), "Spotube");
        assert_eq!(friendly_app_name_from_aumid("chrome.exe"), "Chrome");
        assert_eq!(friendly_app_name_from_aumid("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App"), "Apple Music");

        assert_eq!(process_exe_hint_from_aumid("Spotify.exe").as_deref(), Some("spotify.exe"));
        assert_eq!(process_exe_hint_from_aumid("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify").as_deref(), Some("spotify.exe"));
        assert_eq!(process_exe_hint_from_aumid(r"C:\Program Files\VideoLAN\VLC\vlc.exe").as_deref(), Some("vlc.exe"));
        assert_eq!(process_exe_hint_from_aumid("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App").as_deref(), Some("applemusic.exe"));

        assert!(matches_media_source("Spotify.exe", MediaSourceMode::SpotifyOnly, ""));
        assert!(!matches_media_source("chrome.exe", MediaSourceMode::SpotifyOnly, ""));
        assert!(matches_media_source("chrome.exe", MediaSourceMode::Any, ""));
        assert!(matches_media_source("Spotube.exe", MediaSourceMode::Custom, "spotube, vlc"));
        assert!(matches_media_source("AppleInc.AppleMusicWin_abc!App", MediaSourceMode::Custom, "apple music"));
        assert!(!matches_media_source("chrome.exe", MediaSourceMode::Custom, "spotube, vlc"));
        assert!(matches_media_source("Spotify.exe", MediaSourceMode::Custom, ""));
        assert!(!matches_media_source("chrome.exe", MediaSourceMode::Custom, ""));
    }

    #[test]
    fn timeline_extrapolates_only_while_playing_and_clamps() {
        let base_instant = Instant::now();
        let base_ticks = 133_000_000_000_000_000i64;
        let tl = TimelineState {
            start_ms: 0,
            end_ms: 180_000,
            position_ms: 42_000,
            last_updated_winrt_ticks: base_ticks,
            received_at: base_instant,
        };

        // Playing + 5s later via WinRT ticks
        assert_eq!(
            tl.effective_position_ms(
                PlaybackStatus::Playing,
                base_ticks + 5_000 * TICKS_PER_MS,
                base_instant + Duration::from_secs(5),
            ),
            47_000
        );

        // Paused stays frozen
        assert_eq!(
            tl.effective_position_ms(
                PlaybackStatus::Paused,
                base_ticks + 15_000 * TICKS_PER_MS,
                base_instant + Duration::from_secs(15),
            ),
            42_000
        );

        // Playing past end clamps to end_ms
        assert_eq!(
            tl.effective_position_ms(
                PlaybackStatus::Playing,
                base_ticks + 200_000 * TICKS_PER_MS,
                base_instant + Duration::from_secs(200),
            ),
            180_000
        );
    }

    #[test]
    fn timeline_falls_back_to_instant_when_ticks_missing() {
        let base_instant = Instant::now();
        let tl = TimelineState {
            start_ms: 0,
            end_ms: 60_000,
            position_ms: 10_000,
            last_updated_winrt_ticks: 0,
            received_at: base_instant,
        };
        assert_eq!(
            tl.effective_position_ms(
                PlaybackStatus::Playing,
                0,
                base_instant + Duration::from_millis(2_500),
            ),
            12_500
        );
    }
}
