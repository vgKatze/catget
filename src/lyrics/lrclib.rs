use crate::lyrics::lrc::ParsedLyrics;
use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::mpsc;
use tracing::{debug, info, warn};

const LRCLIB_GET_URL: &str = "https://lrclib.net/api/get";
const LRCLIB_SEARCH_URL: &str = "https://lrclib.net/api/search";
const LRCLIB_USER_AGENT: &str = "taskbar-widgets/0.1 (https://github.com/taskbar-widgets)";
const MAX_MISS_CACHE: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackLookup {
    pub track_key: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_secs: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LyricsLoadStatus {
    #[default]
    Idle,
    Loading,
    Loaded,
    NotFound,
}

#[derive(Debug, Clone, Default)]
pub struct LyricsState {
    pub track_key: String,
    pub status: LyricsLoadStatus,
    pub lyrics: Option<ParsedLyrics>,
}

impl LyricsState {
    pub fn has_synced_for(&self, track_key: &str) -> bool {
        self.track_key == track_key
            && self
                .lyrics
                .as_ref()
                .map(|l| l.has_synced())
                .unwrap_or(false)
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
#[allow(dead_code)]
pub struct LrclibTrackResponse {
    pub track_name: Option<String>,
    pub artist_name: Option<String>,
    pub duration: Option<f64>,
    #[serde(default)]
    pub instrumental: bool,
    pub plain_lyrics: Option<String>,
    pub synced_lyrics: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
struct CachedLyricsFile {
    track_key: String,
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
    instrumental: bool,
}

#[derive(Debug)]
pub enum LyricsCommand {
    Lookup(TrackLookup),
    Clear,
    Refresh,
    Shutdown,
}

#[derive(Clone)]
pub struct LyricsServiceHandle {
    tx: mpsc::UnboundedSender<LyricsCommand>,
}

impl LyricsServiceHandle {
    pub fn lookup(&self, track: TrackLookup) {
        let _ = self.tx.send(LyricsCommand::Lookup(track));
    }

    pub fn clear(&self) {
        let _ = self.tx.send(LyricsCommand::Clear);
    }

    pub fn refresh(&self) {
        let _ = self.tx.send(LyricsCommand::Refresh);
    }

    pub fn shutdown(&self) {
        let _ = self.tx.send(LyricsCommand::Shutdown);
    }
}

pub fn lyrics_cache_dir() -> Option<PathBuf> {
    ProjectDirs::from("", "", "taskbar-widgets").map(|p| p.cache_dir().join("lyrics"))
}

pub fn cache_key_hash(artist: &str, title: &str, duration_secs: Option<u64>) -> String {
    let norm_artist = primary_artist(artist).to_ascii_lowercase();
    let norm_title = clean_track_title(title).to_ascii_lowercase();
    let dur_bucket = duration_secs.map(|d| d / 3).unwrap_or(0);
    let combined = format!("{norm_artist}||{norm_title}||{dur_bucket}");
    // Deterministic FNV-1a 64-bit hash
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in combined.bytes() {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn cache_file_path(cache_dir: &Path, lookup: &TrackLookup) -> PathBuf {
    let hex = cache_key_hash(&lookup.artist, &lookup.title, lookup.duration_secs);
    cache_dir.join(format!("{hex}.json"))
}

fn load_from_disk_cache(cache_dir: &Path, lookup: &TrackLookup) -> Option<ParsedLyrics> {
    let path = cache_file_path(cache_dir, lookup);
    let raw = fs::read_to_string(path).ok()?;
    let cached: CachedLyricsFile = serde_json::from_str(&raw).ok()?;
    Some(ParsedLyrics::from_lrclib(
        cached.synced_lyrics.as_deref(),
        cached.plain_lyrics.as_deref(),
        cached.instrumental,
    ))
}

fn save_to_disk_cache(
    cache_dir: &Path,
    lookup: &TrackLookup,
    synced_lyrics: Option<&str>,
    plain_lyrics: Option<&str>,
    instrumental: bool,
) {
    if fs::create_dir_all(cache_dir).is_err() {
        return;
    }
    let path = cache_file_path(cache_dir, lookup);
    let payload = CachedLyricsFile {
        track_key: lookup.track_key.clone(),
        synced_lyrics: synced_lyrics.map(|s| s.to_string()),
        plain_lyrics: plain_lyrics.map(|s| s.to_string()),
        instrumental,
    };
    if let Ok(json) = serde_json::to_string(&payload) {
        let _ = fs::write(path, json);
    }
}

/// Strips noisy trailing remaster/edition/featuring suffixes to improve LRCLIB match rates.
pub fn clean_track_title(title: &str) -> String {
    let mut s = title.trim().to_string();

    loop {
        let before = s.clone();

        // Strip trailing parenthetical/bracketed noise tags.
        for (open, close) in [('(', ')'), ('[', ']')] {
            if s.ends_with(close) {
                if let Some(open_idx) = s.rfind(open) {
                    let inner = s[open_idx + 1..s.len() - 1].to_ascii_lowercase();
                    if is_noisy_title_tag(&inner) {
                        s.truncate(open_idx);
                        s = s.trim_end().to_string();
                    }
                }
            }
        }

        // Strip trailing " - ..." suffix if it looks like a remaster/version/edition tag.
        if let Some(dash_idx) = s.rfind(" - ") {
            let suffix = s[dash_idx + 3..].to_ascii_lowercase();
            if is_noisy_title_tag(&suffix) {
                s.truncate(dash_idx);
                s = s.trim_end().to_string();
            }
        }

        if s == before || s.is_empty() {
            break;
        }
    }

    if s.is_empty() {
        title.trim().to_string()
    } else {
        s
    }
}

fn is_noisy_title_tag(lower: &str) -> bool {
    let keywords = [
        "remaster",
        "radio edit",
        "single version",
        "album version",
        "deluxe",
        "bonus track",
        "explicit",
        "clean",
        "feat.",
        "feat ",
        "ft.",
        "ft ",
        "with ",
        "mono",
        "stereo",
        "anniversary",
        "expanded",
        "special edition",
        "acoustic version",
        "original mix",
    ];
    keywords.iter().any(|kw| lower.contains(kw))
}

/// Returns the primary (first) artist name for cleaner LRCLIB queries.
pub fn primary_artist(artist: &str) -> String {
    let trimmed = artist.trim();
    for sep in [", ", "; ", " & ", " feat. ", " ft. ", " Feat. ", " Ft. ", " x ", " X "] {
        if let Some((first, _)) = trimmed.split_once(sep) {
            let f = first.trim();
            if !f.is_empty() {
                return f.to_string();
            }
        }
    }
    trimmed.to_string()
}

/// Selects the best LRCLIB search hit: prefers non-empty synced lyrics and closest duration.
pub fn select_best_search_match(
    results: Vec<LrclibTrackResponse>,
    target_duration_secs: Option<u64>,
) -> Option<LrclibTrackResponse> {
    if results.is_empty() {
        return None;
    }

    let score = |item: &LrclibTrackResponse| -> (i32, i64) {
        let has_synced = item
            .synced_lyrics
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        let has_plain = item
            .plain_lyrics
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);

        let dur_diff = match (target_duration_secs, item.duration) {
            (Some(target), Some(actual)) => ((target as f64) - actual).abs().round() as i64,
            _ => 0,
        };
        let dur_ok = target_duration_secs.is_none() || dur_diff <= 8;

        let tier = if has_synced && dur_ok {
            4
        } else if has_synced {
            3
        } else if has_plain && dur_ok {
            2
        } else if item.instrumental && dur_ok {
            2
        } else if has_plain {
            1
        } else {
            0
        };

        (tier, -dur_diff)
    };

    results
        .into_iter()
        .max_by_key(|item| score(item))
        .filter(|best| score(best).0 > 0)
}

pub fn build_lrclib_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(LRCLIB_USER_AGENT)
        .build()
        .context("Failed to build HTTP client for LRCLIB")
}

/// Fetches lyrics from LRCLIB with disk caching and fallback search.
/// Returns `(parsed_lyrics, from_cache)`.
pub async fn fetch_lyrics_from_lrclib(
    client: &reqwest::Client,
    lookup: &TrackLookup,
    cache_dir: Option<&Path>,
    bypass_cache: bool,
) -> Result<Option<(ParsedLyrics, bool)>> {
    if !bypass_cache {
        if let Some(dir) = cache_dir {
            if let Some(cached) = load_from_disk_cache(dir, lookup) {
                return Ok(Some((cached, true)));
            }
        }
    }

    let cleaned_title = clean_track_title(&lookup.title);
    let first_artist = primary_artist(&lookup.artist);

    let mut best_plain_candidate: Option<LrclibTrackResponse> = None;

    // 1. Exact /api/get
    if let Some(hit) = query_lrclib_get(
        client,
        &lookup.title,
        &lookup.artist,
        if lookup.album.is_empty() {
            None
        } else {
            Some(lookup.album.as_str())
        },
        lookup.duration_secs,
    )
    .await?
    {
        if has_nonempty(&hit.synced_lyrics) || hit.instrumental {
            return Ok(Some((persist_and_parse(cache_dir, lookup, &hit), false)));
        }
        if has_nonempty(&hit.plain_lyrics) {
            best_plain_candidate = Some(hit);
        }
    }

    // 2. Cleaned title + primary artist /api/get (without album)
    if cleaned_title != lookup.title || first_artist != lookup.artist {
        if let Some(hit) = query_lrclib_get(
            client,
            &cleaned_title,
            &first_artist,
            None,
            lookup.duration_secs,
        )
        .await?
        {
            if has_nonempty(&hit.synced_lyrics) || hit.instrumental {
                return Ok(Some((persist_and_parse(cache_dir, lookup, &hit), false)));
            }
            if best_plain_candidate.is_none() && has_nonempty(&hit.plain_lyrics) {
                best_plain_candidate = Some(hit);
            }
        }
    }

    // 3. Fallback /api/search
    if let Some(hit) = query_lrclib_search(client, &cleaned_title, &first_artist, lookup.duration_secs).await? {
        if has_nonempty(&hit.synced_lyrics) || hit.instrumental {
            return Ok(Some((persist_and_parse(cache_dir, lookup, &hit), false)));
        }
        if best_plain_candidate.is_none() && has_nonempty(&hit.plain_lyrics) {
            best_plain_candidate = Some(hit);
        }
    }

    if let Some(plain_hit) = best_plain_candidate {
        return Ok(Some((persist_and_parse(cache_dir, lookup, &plain_hit), false)));
    }

    Ok(None)
}

fn has_nonempty(opt: &Option<String>) -> bool {
    opt.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false)
}

fn persist_and_parse(
    cache_dir: Option<&Path>,
    lookup: &TrackLookup,
    hit: &LrclibTrackResponse,
) -> ParsedLyrics {
    if let Some(dir) = cache_dir {
        save_to_disk_cache(
            dir,
            lookup,
            hit.synced_lyrics.as_deref(),
            hit.plain_lyrics.as_deref(),
            hit.instrumental,
        );
    }
    ParsedLyrics::from_lrclib(
        hit.synced_lyrics.as_deref(),
        hit.plain_lyrics.as_deref(),
        hit.instrumental,
    )
}

async fn query_lrclib_get(
    client: &reqwest::Client,
    title: &str,
    artist: &str,
    album: Option<&str>,
    duration_secs: Option<u64>,
) -> Result<Option<LrclibTrackResponse>> {
    let mut params: Vec<(&str, String)> = vec![
        ("track_name", title.to_string()),
        ("artist_name", artist.to_string()),
    ];
    if let Some(al) = album {
        params.push(("album_name", al.to_string()));
    }
    if let Some(dur) = duration_secs.filter(|&d| d > 0) {
        params.push(("duration", dur.to_string()));
    }

    let resp = client
        .get(LRCLIB_GET_URL)
        .query(&params)
        .send()
        .await
        .context("LRCLIB /api/get request failed")?;

    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let resp = resp
        .error_for_status()
        .context("LRCLIB /api/get returned error status")?;
    let parsed: LrclibTrackResponse = resp
        .json()
        .await
        .context("Failed parsing LRCLIB /api/get JSON")?;
    Ok(Some(parsed))
}

async fn query_lrclib_search(
    client: &reqwest::Client,
    title: &str,
    artist: &str,
    duration_secs: Option<u64>,
) -> Result<Option<LrclibTrackResponse>> {
    let resp = client
        .get(LRCLIB_SEARCH_URL)
        .query(&[("track_name", title), ("artist_name", artist)])
        .send()
        .await
        .context("LRCLIB /api/search request failed")?;

    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    let resp = resp
        .error_for_status()
        .context("LRCLIB /api/search returned error status")?;
    let results: Vec<LrclibTrackResponse> = resp
        .json()
        .await
        .context("Failed parsing LRCLIB /api/search JSON")?;
    Ok(select_best_search_match(results, duration_secs))
}

pub fn spawn_lyrics_service(
    rt_handle: &tokio::runtime::Handle,
    on_update: Box<dyn Fn(LyricsState) + Send + 'static>,
) -> LyricsServiceHandle {
    let (tx, mut rx) = mpsc::unbounded_channel();

    rt_handle.spawn(async move {
        let client = match build_lrclib_client() {
            Ok(c) => c,
            Err(e) => {
                warn!("Lyrics service disabled: {e:#}");
                return;
            }
        };
        let cache_dir = lyrics_cache_dir();
        let mut miss_cache: HashMap<String, ()> = HashMap::new();
        let mut current_lookup: Option<TrackLookup> = None;
        let mut generation: u64 = 0;

        let (res_tx, mut res_rx) = mpsc::unbounded_channel::<(u64, String, bool, Option<(ParsedLyrics, bool)>)>();

        loop {
            tokio::select! {
                cmd = rx.recv() => match cmd {
                    Some(LyricsCommand::Lookup(lookup)) => {
                        let key = lookup.track_key.clone();
                        let hash = cache_key_hash(&lookup.artist, &lookup.title, lookup.duration_secs);
                        current_lookup = Some(lookup.clone());
                        generation = generation.wrapping_add(1);
                        let my_gen = generation;

                        if miss_cache.contains_key(&hash) {
                            on_update(LyricsState {
                                track_key: key,
                                status: LyricsLoadStatus::NotFound,
                                lyrics: None,
                            });
                            continue;
                        }

                        // Fast path: disk cache hit without flickering Loading state
                        if let Some(dir) = cache_dir.as_deref() {
                            if let Some(cached) = load_from_disk_cache(dir, &lookup) {
                                debug!(title = %lookup.title, synced = cached.synced.len(), "Lyrics disk cache hit");
                                on_update(LyricsState {
                                    track_key: key,
                                    status: LyricsLoadStatus::Loaded,
                                    lyrics: Some(cached),
                                });
                                continue;
                            }
                        }

                        on_update(LyricsState {
                            track_key: key.clone(),
                            status: LyricsLoadStatus::Loading,
                            lyrics: None,
                        });

                        let c = client.clone();
                        let dir = cache_dir.clone();
                        let out = res_tx.clone();
                        tokio::spawn(async move {
                            let result = fetch_lyrics_from_lrclib(&c, &lookup, dir.as_deref(), false).await;
                            match result {
                                Ok(opt) => {
                                    let _ = out.send((my_gen, hash, false, opt));
                                }
                                Err(e) => {
                                    warn!(title = %lookup.title, "LRCLIB lookup error: {e:#}");
                                    let _ = out.send((my_gen, hash, true, None));
                                }
                            }
                        });
                    }
                    Some(LyricsCommand::Refresh) => {
                        if let Some(lookup) = current_lookup.clone() {
                            let hash = cache_key_hash(&lookup.artist, &lookup.title, lookup.duration_secs);
                            miss_cache.remove(&hash);
                            generation = generation.wrapping_add(1);
                            let my_gen = generation;

                            on_update(LyricsState {
                                track_key: lookup.track_key.clone(),
                                status: LyricsLoadStatus::Loading,
                                lyrics: None,
                            });

                            let c = client.clone();
                            let dir = cache_dir.clone();
                            let out = res_tx.clone();
                            tokio::spawn(async move {
                                let result = fetch_lyrics_from_lrclib(&c, &lookup, dir.as_deref(), true).await;
                                match result {
                                    Ok(opt) => {
                                        let _ = out.send((my_gen, hash, false, opt));
                                    }
                                    Err(e) => {
                                        warn!(title = %lookup.title, "LRCLIB refresh error: {e:#}");
                                        let _ = out.send((my_gen, hash, true, None));
                                    }
                                }
                            });
                        }
                    }
                    Some(LyricsCommand::Clear) => {
                        generation = generation.wrapping_add(1);
                        current_lookup = None;
                        on_update(LyricsState::default());
                    }
                    Some(LyricsCommand::Shutdown) | None => break,
                },
                Some((res_gen, hash, was_error, opt)) = res_rx.recv() => {
                    if res_gen != generation {
                        continue; // Discard stale result from a previously skipped track
                    }
                    let Some(cur) = current_lookup.as_ref() else {
                        continue;
                    };
                    match opt {
                        Some((parsed, from_cache)) => {
                            info!(
                                title = %cur.title,
                                artist = %cur.artist,
                                synced_lines = parsed.synced.len(),
                                plain_lines = parsed.plain.len(),
                                instrumental = parsed.instrumental,
                                from_cache,
                                "Lyrics loaded"
                            );
                            on_update(LyricsState {
                                track_key: cur.track_key.clone(),
                                status: LyricsLoadStatus::Loaded,
                                lyrics: Some(parsed),
                            });
                        }
                        None => {
                            if !was_error {
                                if miss_cache.len() >= MAX_MISS_CACHE {
                                    miss_cache.clear();
                                }
                                miss_cache.insert(hash, ());
                            }
                            info!(title = %cur.title, artist = %cur.artist, was_error, "No lyrics found");
                            on_update(LyricsState {
                                track_key: cur.track_key.clone(),
                                status: LyricsLoadStatus::NotFound,
                                lyrics: None,
                            });
                        }
                    }
                }
            }
        }
    });

    LyricsServiceHandle { tx }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_noisy_track_titles_and_artists() {
        assert_eq!(clean_track_title("Yellow - Remastered 2011"), "Yellow");
        assert_eq!(
            clean_track_title("Blinding Lights (Radio Edit) [Explicit]"),
            "Blinding Lights"
        );
        assert_eq!(
            clean_track_title("Starboy (feat. Daft Punk)"),
            "Starboy"
        );
        assert_eq!(
            clean_track_title("Bohemian Rhapsody - 2011 Remaster"),
            "Bohemian Rhapsody"
        );
        // Preserves legitimate subtitles
        assert_eq!(clean_track_title("Live Forever"), "Live Forever");
        assert_eq!(clean_track_title("Part I - Dawn"), "Part I - Dawn");

        assert_eq!(primary_artist("Daft Punk, Pharrell Williams"), "Daft Punk");
        assert_eq!(primary_artist("Coldplay & BTS"), "Coldplay");
        assert_eq!(primary_artist("The Weeknd feat. Gesaffelstein"), "The Weeknd");
        assert_eq!(primary_artist("Radiohead"), "Radiohead");
    }

    #[test]
    fn selects_best_synced_search_match_by_duration() {
        let candidates = vec![
            LrclibTrackResponse {
                track_name: Some("Yellow".into()),
                artist_name: Some("Coldplay".into()),
                duration: Some(266.0),
                instrumental: false,
                plain_lyrics: Some("Look at the stars".into()),
                synced_lyrics: None,
            },
            LrclibTrackResponse {
                track_name: Some("Yellow".into()),
                artist_name: Some("Coldplay".into()),
                duration: Some(290.0),
                instrumental: false,
                plain_lyrics: None,
                synced_lyrics: Some("[00:35.00]Look at the stars".into()),
            },
            LrclibTrackResponse {
                track_name: Some("Yellow".into()),
                artist_name: Some("Coldplay".into()),
                duration: Some(267.0),
                instrumental: false,
                plain_lyrics: None,
                synced_lyrics: Some("[00:35.50]Look at the stars".into()),
            },
        ];

        let best = select_best_search_match(candidates, Some(266)).expect("best match");
        assert_eq!(best.duration, Some(267.0));
        assert!(best.synced_lyrics.is_some());
    }

    #[test]
    fn disk_cache_round_trips_parsed_lyrics() {
        let temp_dir = std::env::temp_dir().join("taskbar_widgets_lyrics_cache_test");
        let _ = fs::remove_dir_all(&temp_dir);

        let lookup = TrackLookup {
            track_key: "Coldplay||Yellow||Parachutes".into(),
            title: "Yellow".into(),
            artist: "Coldplay".into(),
            album: "Parachutes".into(),
            duration_secs: Some(266),
        };

        save_to_disk_cache(
            &temp_dir,
            &lookup,
            Some("[00:35.00]Look at the stars\n[00:40.00]Look how they shine for you"),
            Some("Look at the stars\nLook how they shine for you"),
            false,
        );

        let loaded = load_from_disk_cache(&temp_dir, &lookup).expect("loaded cache");
        assert_eq!(loaded.synced.len(), 2);
        assert_eq!(loaded.synced[0].text, "Look at the stars");
        assert_eq!(loaded.plain.len(), 2);

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
