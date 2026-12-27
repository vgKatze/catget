use crate::config::Config;
use crate::lyrics::lrc::compute_marquee_progress;
use crate::lyrics::lrclib::LyricsState;
use crate::media::smtc::MediaTrackState;
use crate::media::timeline::now_winrt_ticks;
use crate::platform::taskbar::LayoutResult;
use crate::platform::theme::{detect_windows_accent_color, ResolvedTheme};
use crate::weather::types::WeatherData;
use std::path::PathBuf;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WidgetKind {
    Weather,
    Music,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditZone {
    Move,
    ResizeLeft,
    ResizeRight,
}

pub fn hit_test_edit_zone(x_dip: f32, width_dip: f32) -> EditZone {
    let handle_w = 12.0_f32.min(width_dip * 0.28).max(6.0);
    if x_dip <= handle_w {
        EditZone::ResizeLeft
    } else if x_dip >= width_dip - handle_w {
        EditZone::ResizeRight
    } else {
        EditZone::Move
    }
}

#[derive(Debug, Clone)]
pub struct AppState {
    pub config: Config,
    pub config_path: PathBuf,
    pub theme: ResolvedTheme,
    pub windows_accent: (f32, f32, f32),
    pub layout: LayoutResult,
    pub weather: Option<WeatherData>,
    pub media: MediaTrackState,
    pub lyrics: LyricsState,
    pub weather_hovered: bool,
    pub music_hovered: bool,
    pub move_mode: bool,
    pub edit_hover_zone: Option<(WidgetKind, EditZone)>,
    pub active_edit: Option<(WidgetKind, EditZone)>,
    pub smoke_test: bool,
}

impl AppState {
    pub fn new(config: Config, config_path: PathBuf, theme: ResolvedTheme, smoke_test: bool) -> Self {
        Self {
            config,
            config_path,
            theme,
            windows_accent: detect_windows_accent_color(),
            layout: LayoutResult::hidden(),
            weather: None,
            media: MediaTrackState::default(),
            lyrics: LyricsState::default(),
            weather_hovered: false,
            music_hovered: false,
            move_mode: false,
            edit_hover_zone: None,
            active_edit: None,
            smoke_test,
        }
    }

    pub fn is_hovered(&self, kind: WidgetKind) -> bool {
        match kind {
            WidgetKind::Weather => self.weather_hovered,
            WidgetKind::Music => self.music_hovered,
        }
    }

    pub fn set_hovered(&mut self, kind: WidgetKind, hovered: bool) -> bool {
        let slot = match kind {
            WidgetKind::Weather => &mut self.weather_hovered,
            WidgetKind::Music => &mut self.music_hovered,
        };
        if *slot != hovered {
            *slot = hovered;
            true
        } else {
            false
        }
    }

    /// Returns `(line_index, line_text, scroll_progress)` for the active synced lyric line
    /// when lyrics are enabled on the taskbar and matched to the active Spotify track.
    pub fn current_active_lyric(&self) -> Option<(usize, String, f32)> {
        if !self.media.active || !self.config.music.show_lyrics_on_taskbar {
            return None;
        }
        if self.lyrics.track_key != self.media.thumbnail_key {
            return None;
        }
        let parsed = self.lyrics.lyrics.as_ref()?;
        if !parsed.has_synced() {
            return None;
        }
        let pos_ms = self.media.timeline.effective_position_ms(
            self.media.status,
            now_winrt_ticks(),
            Instant::now(),
        );
        let active = parsed.active_line_at(pos_ms, self.config.music.lyric_offset_ms)?;
        if active.text.trim().is_empty() {
            return None;
        }
        let scroll = compute_marquee_progress(pos_ms, active.started_at_ms, active.next_at_ms);
        Some((active.index, active.text, scroll))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_hit_zone_classifies_corners_and_center() {
        assert_eq!(hit_test_edit_zone(0.0, 200.0), EditZone::ResizeLeft);
        assert_eq!(hit_test_edit_zone(12.0, 200.0), EditZone::ResizeLeft);
        assert_eq!(hit_test_edit_zone(100.0, 200.0), EditZone::Move);
        assert_eq!(hit_test_edit_zone(188.0, 200.0), EditZone::ResizeRight);
        assert_eq!(hit_test_edit_zone(200.0, 200.0), EditZone::ResizeRight);

        // Compact 48px widget keeps usable move zone in the center
        assert_eq!(hit_test_edit_zone(5.0, 48.0), EditZone::ResizeLeft);
        assert_eq!(hit_test_edit_zone(24.0, 48.0), EditZone::Move);
        assert_eq!(hit_test_edit_zone(44.0, 48.0), EditZone::ResizeRight);
    }
}
