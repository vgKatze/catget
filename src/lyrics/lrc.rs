#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricLine {
    pub time_ms: u64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveLyric {
    pub index: usize,
    pub text: String,
    pub started_at_ms: u64,
    pub next_at_ms: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedLyrics {
    pub synced: Vec<LyricLine>,
    pub plain: Vec<String>,
    pub instrumental: bool,
    pub offset_ms: i64,
}

impl ParsedLyrics {
    pub fn from_lrclib(
        synced_raw: Option<&str>,
        plain_raw: Option<&str>,
        instrumental: bool,
    ) -> Self {
        let (synced, offset_ms) = synced_raw.map(parse_lrc).unwrap_or_default();
        let plain = plain_raw
            .map(split_plain_lyrics)
            .unwrap_or_default();
        Self {
            synced,
            plain,
            instrumental,
            offset_ms,
        }
    }

    pub fn has_synced(&self) -> bool {
        !self.synced.is_empty()
    }

    pub fn active_line_at(&self, position_ms: u64, user_offset_ms: i64) -> Option<ActiveLyric> {
        if self.synced.is_empty() {
            return None;
        }
        let effective_ms = (position_ms as i64)
            .saturating_add(self.offset_ms)
            .saturating_add(user_offset_ms)
            .max(0) as u64;

        let idx = self.synced.partition_point(|l| l.time_ms <= effective_ms);
        if idx == 0 {
            return None;
        }
        let active_idx = idx - 1;
        let line = &self.synced[active_idx];
        let next_at_ms = self.synced.get(idx).map(|l| l.time_ms);
        Some(ActiveLyric {
            index: active_idx,
            text: line.text.clone(),
            started_at_ms: line.time_ms,
            next_at_ms,
        })
    }
}

/// Computes normalized 0.0..=1.0 marquee scroll progress for an active lyric line:
/// holds at 0.0 for the first 400ms, smoothly scrolls across the line window,
/// and holds at 1.0 for the final 350ms before the next line.
pub fn compute_marquee_progress(pos_ms: u64, started_at_ms: u64, next_at_ms: Option<u64>) -> f32 {
    let raw_end = next_at_ms.unwrap_or_else(|| started_at_ms.saturating_add(5_000));
    let end_ms = raw_end.max(started_at_ms.saturating_add(1_500));

    let hold_start = 400u64;
    let hold_end = 350u64;
    let scroll_start = started_at_ms.saturating_add(hold_start);
    let scroll_end = end_ms.saturating_sub(hold_end);

    if pos_ms <= scroll_start || scroll_end <= scroll_start {
        return 0.0;
    }
    if pos_ms >= scroll_end {
        return 1.0;
    }
    ((pos_ms - scroll_start) as f32 / (scroll_end - scroll_start) as f32).clamp(0.0, 1.0)
}

/// Parses an `.lrc` document into sorted timestamped lines and an optional `[offset:±ms]` header.
pub fn parse_lrc(raw: &str) -> (Vec<LyricLine>, i64) {
    let mut lines = Vec::new();
    let mut offset_ms: i64 = 0;

    for raw_line in raw.lines() {
        let mut rest = raw_line.trim_start_matches('\u{feff}').trim();
        if rest.is_empty() {
            continue;
        }

        let mut timestamps: Vec<u64> = Vec::new();
        let mut saw_metadata_only = false;

        while rest.starts_with('[') {
            let Some(close_idx) = rest.find(']') else {
                break;
            };
            let tag = &rest[1..close_idx];
            if let Some(ts) = parse_timestamp_tag(tag) {
                timestamps.push(ts);
                rest = &rest[close_idx + 1..];
            } else if let Some(off) = parse_offset_tag(tag) {
                offset_ms = off;
                saw_metadata_only = true;
                rest = &rest[close_idx + 1..];
                break;
            } else if is_known_metadata_tag(tag) {
                saw_metadata_only = true;
                rest = &rest[close_idx + 1..];
                break;
            } else {
                break;
            }
        }

        if timestamps.is_empty() {
            let _ = saw_metadata_only;
            continue;
        }

        let cleaned_text = strip_inline_word_tags(rest).trim().to_string();
        for time_ms in timestamps {
            lines.push(LyricLine {
                time_ms,
                text: cleaned_text.clone(),
            });
        }
    }

    lines.sort_by_key(|l| l.time_ms);
    (lines, offset_ms)
}

fn parse_timestamp_tag(tag: &str) -> Option<u64> {
    let trimmed = tag.trim();
    let (min_str, sec_part) = trimmed.split_once(':')?;
    if min_str.is_empty() || !min_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let minutes: u64 = min_str.parse().ok()?;

    // Support [mm:ss.xx], [mm:ss.xxx], [mm:ss.x], [mm:ss:xx], and [mm:ss]
    let (sec_str, frac_ms) = if let Some((s, frac)) = sec_part.split_once('.') {
        (s, parse_fraction_ms(frac)?)
    } else if let Some((s, frac)) = sec_part.split_once(':') {
        (s, parse_fraction_ms(frac)?)
    } else {
        (sec_part, 0u64)
    };

    if sec_str.is_empty() || !sec_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let seconds: u64 = sec_str.parse().ok()?;

    Some(
        minutes
            .saturating_mul(60_000)
            .saturating_add(seconds.saturating_mul(1_000))
            .saturating_add(frac_ms),
    )
}

fn parse_fraction_ms(frac: &str) -> Option<u64> {
    if frac.is_empty() || !frac.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    match frac.len() {
        1 => frac.parse::<u64>().ok().map(|v| v * 100),
        2 => frac.parse::<u64>().ok().map(|v| v * 10),
        3 => frac.parse::<u64>().ok(),
        _ => frac[..3].parse::<u64>().ok(),
    }
}

fn parse_offset_tag(tag: &str) -> Option<i64> {
    let (key, val) = tag.split_once(':')?;
    if !key.trim().eq_ignore_ascii_case("offset") {
        return None;
    }
    val.trim().parse::<i64>().ok()
}

fn is_known_metadata_tag(tag: &str) -> bool {
    let Some((key, _)) = tag.split_once(':') else {
        return false;
    };
    matches!(
        key.trim().to_ascii_lowercase().as_str(),
        "ar" | "ti" | "al" | "au" | "by" | "length" | "re" | "ve" | "tool" | "id"
    )
}

/// Removes enhanced-LRC inline word timestamps like `<00:12.34>` from lyric text.
fn strip_inline_word_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(open) = rest.find('<') {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 1..];
        if let Some(close) = after_open.find('>') {
            let inside = &after_open[..close];
            if parse_timestamp_tag(inside).is_some() {
                rest = &after_open[close + 1..];
                continue;
            }
            out.push('<');
            out.push_str(inside);
            out.push('>');
            rest = &after_open[close + 1..];
        } else {
            out.push('<');
            rest = after_open;
            break;
        }
    }
    out.push_str(rest);
    out
}

fn split_plain_lyrics(raw: &str) -> Vec<String> {
    let mut lines: Vec<String> = raw.lines().map(|l| l.trim().to_string()).collect();
    while lines.first().map(|s| s.is_empty()).unwrap_or(false) {
        lines.remove(0);
    }
    while lines.last().map(|s| s.is_empty()).unwrap_or(false) {
        lines.pop();
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_various_timestamps_multi_tags_and_offset() {
        let raw = "\
[ar:Coldplay]
[ti:Yellow]
[offset:-250]
[00:12.5]First line
[00:15.25][01:05.250]Repeated chorus
[00:20:50]Colon fraction
[00:25]No fraction
[00:30.00]<00:30.10>Enhanced <00:30.40>words
[00:35.00]
";
        let (lines, offset) = parse_lrc(raw);
        assert_eq!(offset, -250);
        assert_eq!(lines.len(), 7);
        assert_eq!(lines[0], LyricLine { time_ms: 12_500, text: "First line".into() });
        assert_eq!(lines[1], LyricLine { time_ms: 15_250, text: "Repeated chorus".into() });
        assert_eq!(lines[2], LyricLine { time_ms: 20_500, text: "Colon fraction".into() });
        assert_eq!(lines[3], LyricLine { time_ms: 25_000, text: "No fraction".into() });
        assert_eq!(lines[4], LyricLine { time_ms: 30_000, text: "Enhanced words".into() });
        assert_eq!(lines[5], LyricLine { time_ms: 35_000, text: "".into() });
        assert_eq!(lines[6], LyricLine { time_ms: 65_250, text: "Repeated chorus".into() });
    }

    #[test]
    fn active_line_lookup_handles_intro_boundaries_instrumental_and_offset() {
        let parsed = ParsedLyrics::from_lrclib(
            Some("[offset:100]\n[00:10.00]Line A\n[00:20.00]\n[00:30.00]Line B\n"),
            None,
            false,
        );

        // Intro before first line (even with +100ms header offset)
        assert!(parsed.active_line_at(9_800, 0).is_none());

        // Right at boundary with +100ms header offset
        let a = parsed.active_line_at(9_900, 0).expect("line A");
        assert_eq!(a.index, 0);
        assert_eq!(a.text, "Line A");
        assert_eq!(a.next_at_ms, Some(20_000));

        // Instrumental empty marker clears text
        let break_line = parsed.active_line_at(22_000, 0).expect("break");
        assert_eq!(break_line.index, 1);
        assert_eq!(break_line.text, "");

        // User offset shifts forward into Line B
        let b = parsed.active_line_at(29_400, 600).expect("line B");
        assert_eq!(b.index, 2);
        assert_eq!(b.text, "Line B");
        assert_eq!(b.next_at_ms, None);
    }

    #[test]
    fn marquee_progress_holds_ramps_and_clamps() {
        // Window: 1000..=5000, scroll active: 1400..=4650
        assert_eq!(compute_marquee_progress(1000, 1000, Some(5000)), 0.0);
        assert_eq!(compute_marquee_progress(1400, 1000, Some(5000)), 0.0);
        let mid = compute_marquee_progress(3025, 1000, Some(5000));
        assert!((mid - 0.5).abs() < 0.01);
        assert_eq!(compute_marquee_progress(4650, 1000, Some(5000)), 1.0);
        assert_eq!(compute_marquee_progress(4999, 1000, Some(5000)), 1.0);
    }
}
