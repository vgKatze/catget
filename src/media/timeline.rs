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
