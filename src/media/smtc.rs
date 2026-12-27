use crate::config::MediaSourceMode;
use crate::media::timeline::{
    friendly_app_name_from_aumid, matches_media_source, PlaybackStatus, TimelineState,
};
use serde::Serialize;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};
use tracing::{debug, info, warn};
use windows::core::Interface;
use windows::Foundation::{EventRegistrationToken, TypedEventHandler};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession,
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
    MediaPropertiesChangedEventArgs, PlaybackInfoChangedEventArgs,
    SessionsChangedEventArgs, TimelinePropertiesChangedEventArgs,
};
use windows::Storage::Streams::{DataReader, IInputStream};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

const MAX_THUMBNAIL_BYTES: u64 = 5 * 1024 * 1024; // 5 MB safety limit
const THUMB_RETRY_DELAYS_MS: [u64; 3] = [250, 600, 1300];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MediaAppInfo {
    pub aumid: String,
    pub display_name: String,
}

#[derive(Debug, Clone, Default)]
pub struct MediaTrackState {
    pub active: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub status: PlaybackStatus,
    pub timeline: TimelineState,
    pub thumbnail_key: String,
    pub thumbnail_hash: u64,
    pub thumbnail_bytes: Option<Vec<u8>>,
    pub source_aumid: String,
    pub source_app_name: String,
    pub available_apps: Vec<MediaAppInfo>,
}

struct ThumbTracker {
    cached_key: String,
    cached_hash: u64,
    cached_bytes: Option<Vec<u8>>,
    prev_track_hash: Option<u64>,
    prev_track_album: String,
    retry: Option<(String, u8, Instant)>,
}

impl ThumbTracker {
    fn new() -> Self {
        Self {
            cached_key: String::new(),
            cached_hash: 0,
            cached_bytes: None,
            prev_track_hash: None,
            prev_track_album: String::new(),
            retry: None,
        }
    }

    fn clear(&mut self) {
        self.cached_key.clear();
        self.cached_hash = 0;
        self.cached_bytes = None;
        self.prev_track_hash = None;
        self.prev_track_album.clear();
        self.retry = None;
    }

    fn next_retry_deadline(&self) -> Option<Instant> {
        self.retry.as_ref().map(|(_, _, when)| *when)
    }
}

fn fnv1a_hash(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum MediaCommand {
    Refresh,
    UpdateSource {
        mode: MediaSourceMode,
        custom_filter: String,
    },
    TogglePlayPause,
    Next,
    Previous,
    SeekMs(u64),
    Shutdown,
}

#[derive(Clone)]
pub struct MediaServiceHandle {
    tx: Sender<MediaCommand>,
}

impl MediaServiceHandle {
    pub fn request_refresh(&self) {
        let _ = self.tx.send(MediaCommand::Refresh);
    }

    pub fn update_source(&self, mode: MediaSourceMode, custom_filter: String) {
        let _ = self.tx.send(MediaCommand::UpdateSource {
            mode,
            custom_filter,
        });
    }

    #[allow(dead_code)]
    pub fn toggle_play_pause(&self) {
        let _ = self.tx.send(MediaCommand::TogglePlayPause);
    }

    #[allow(dead_code)]
    pub fn next(&self) {
        let _ = self.tx.send(MediaCommand::Next);
    }

    #[allow(dead_code)]
    pub fn previous(&self) {
        let _ = self.tx.send(MediaCommand::Previous);
    }

    pub fn seek_to_ms(&self, position_ms: u64) {
        let _ = self.tx.send(MediaCommand::SeekMs(position_ms));
    }

    pub fn shutdown(&self) {
        let _ = self.tx.send(MediaCommand::Shutdown);
    }
}

enum InternalEvent {
    Command(MediaCommand),
    SessionsChanged,
    SessionChanged,
}

struct BoundSession {
    aumid: String,
    session: GlobalSystemMediaTransportControlsSession,
    media_token: Option<EventRegistrationToken>,
    playback_token: Option<EventRegistrationToken>,
    timeline_token: Option<EventRegistrationToken>,
}

impl BoundSession {
    fn unbind(self) {
        if let Some(tok) = self.media_token {
            let _ = self.session.RemoveMediaPropertiesChanged(tok);
        }
        if let Some(tok) = self.playback_token {
            let _ = self.session.RemovePlaybackInfoChanged(tok);
        }
        if let Some(tok) = self.timeline_token {
            let _ = self.session.RemoveTimelinePropertiesChanged(tok);
        }
    }
}

pub fn spawn_smtc_watcher(
    initial_mode: MediaSourceMode,
    initial_filter: String,
    on_update: Box<dyn Fn(MediaTrackState) + Send + 'static>,
) -> (MediaServiceHandle, thread::JoinHandle<()>) {
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let handle = thread::Builder::new()
        .name("smtc-media-watcher".to_string())
        .spawn(move || smtc_thread_main(initial_mode, initial_filter, cmd_rx, on_update))
        .expect("failed to spawn SMTC watcher thread");
    (MediaServiceHandle { tx: cmd_tx }, handle)
}

fn smtc_thread_main(
    mut source_mode: MediaSourceMode,
    mut custom_filter: String,
    cmd_rx: Receiver<MediaCommand>,
    on_update: Box<dyn Fn(MediaTrackState) + Send + 'static>,
) {
    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let should_uninit = hr.is_ok();

    let (ev_tx, ev_rx) = mpsc::channel::<InternalEvent>();
    let ev_tx_cmd = ev_tx.clone();
    let _bridge = thread::Builder::new()
        .name("smtc-cmd-bridge".to_string())
        .spawn(move || {
            while let Ok(cmd) = cmd_rx.recv() {
                let is_shutdown = matches!(cmd, MediaCommand::Shutdown);
                let _ = ev_tx_cmd.send(InternalEvent::Command(cmd));
                if is_shutdown {
                    break;
                }
            }
        })
        .ok();

    let manager = match request_session_manager() {
        Ok(m) => m,
        Err(e) => {
            warn!("SMTC SessionManager unavailable: {e:#}");
            if should_uninit {
                unsafe { CoUninitialize() };
            }
            return;
        }
    };

    let sessions_tx = ev_tx.clone();
    let sessions_handler = TypedEventHandler::<
        GlobalSystemMediaTransportControlsSessionManager,
        SessionsChangedEventArgs,
    >::new(move |_, _| {
        let _ = sessions_tx.send(InternalEvent::SessionsChanged);
        Ok(())
    });
    let sessions_token = manager.SessionsChanged(&sessions_handler).ok();

    let mut bound: Option<BoundSession> = None;
    let mut last_state = MediaTrackState::default();
    let mut thumb_tracker = ThumbTracker::new();

    // Initial bind + read
    let mut available_apps =
        rebind_matching_session(&manager, &ev_tx, &mut bound, source_mode, &custom_filter);
    emit_if_changed(
        bound.as_ref(),
        &available_apps,
        &mut thumb_tracker,
        &mut last_state,
        &on_update,
        true,
        false,
    );

    loop {
        let first = if let Some(deadline) = thumb_tracker.next_retry_deadline() {
            let wait = deadline.saturating_duration_since(Instant::now());
            match ev_rx.recv_timeout(wait) {
                Ok(ev) => Some(ev),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match ev_rx.recv() {
                Ok(ev) => Some(ev),
                Err(_) => break,
            }
        };

        let mut need_rebind = false;
        let mut need_read = first.is_none(); // timeout => retry thumbnail read
        let is_retry_timeout = first.is_none();
        let mut shutdown = false;

        if let Some(ev) = first {
            handle_internal_event(
                ev,
                bound.as_ref(),
                &mut source_mode,
                &mut custom_filter,
                &mut need_rebind,
                &mut need_read,
                &mut shutdown,
            );
        }

        // Coalesce bursts of SMTC events within a brief window
        if !shutdown && !is_retry_timeout {
            let deadline = Instant::now() + Duration::from_millis(25);
            while let Ok(next) = ev_rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                handle_internal_event(
                    next,
                    bound.as_ref(),
                    &mut source_mode,
                    &mut custom_filter,
                    &mut need_rebind,
                    &mut need_read,
                    &mut shutdown,
                );
                if shutdown {
                    break;
                }
            }
        }

        if shutdown {
            break;
        }

        if need_rebind {
            available_apps =
                rebind_matching_session(&manager, &ev_tx, &mut bound, source_mode, &custom_filter);
            need_read = true;
        }

        if need_read {
            emit_if_changed(
                bound.as_ref(),
                &available_apps,
                &mut thumb_tracker,
                &mut last_state,
                &on_update,
                false,
                is_retry_timeout,
            );
        }
    }

    if let Some(b) = bound.take() {
        b.unbind();
    }
    if let Some(tok) = sessions_token {
        let _ = manager.RemoveSessionsChanged(tok);
    }
    if should_uninit {
        unsafe { CoUninitialize() };
    }
    debug!("SMTC watcher exited cleanly");
}

fn handle_internal_event(
    ev: InternalEvent,
    bound: Option<&BoundSession>,
    source_mode: &mut MediaSourceMode,
    custom_filter: &mut String,
    need_rebind: &mut bool,
    need_read: &mut bool,
    shutdown: &mut bool,
) {
    match ev {
        InternalEvent::SessionsChanged => {
            *need_rebind = true;
            *need_read = true;
        }
        InternalEvent::SessionChanged => {
            *need_read = true;
        }
        InternalEvent::Command(cmd) => match cmd {
            MediaCommand::Refresh => {
                *need_rebind = true;
                *need_read = true;
            }
            MediaCommand::UpdateSource {
                mode,
                custom_filter: next_filter,
            } => {
                *source_mode = mode;
                *custom_filter = next_filter;
                *need_rebind = true;
                *need_read = true;
            }
            MediaCommand::TogglePlayPause => {
                if let Some(b) = bound {
                    if let Ok(op) = b.session.TryTogglePlayPauseAsync() {
                        let _ = op.get();
                    }
                }
            }
            MediaCommand::Next => {
                if let Some(b) = bound {
                    if let Ok(op) = b.session.TrySkipNextAsync() {
                        let _ = op.get();
                    }
                }
            }
            MediaCommand::Previous => {
                if let Some(b) = bound {
                    if let Ok(op) = b.session.TrySkipPreviousAsync() {
                        let _ = op.get();
                    }
                }
            }
            MediaCommand::SeekMs(pos_ms) => {
                if let Some(b) = bound {
                    let ticks = (pos_ms as i64).saturating_mul(10_000);
                    if let Ok(op) = b.session.TryChangePlaybackPositionAsync(ticks) {
                        let _ = op.get();
                    }
                }
                *need_read = true;
            }
            MediaCommand::Shutdown => {
                *shutdown = true;
            }
        },
    }
}

fn request_session_manager() -> windows::core::Result<GlobalSystemMediaTransportControlsSessionManager> {
    let op = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?;
    op.get()
}

fn find_matching_session(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
    mode: MediaSourceMode,
    custom_filter: &str,
) -> (Option<(String, GlobalSystemMediaTransportControlsSession)>, Vec<MediaAppInfo>) {
    let mut apps: Vec<MediaAppInfo> = Vec::new();
    let mut best_playing: Option<(String, GlobalSystemMediaTransportControlsSession)> = None;
    let mut best_fallback: Option<(String, GlobalSystemMediaTransportControlsSession)> = None;

    let Ok(sessions) = manager.GetSessions() else {
        return (None, apps);
    };
    let count = sessions.Size().unwrap_or(0);
    for i in 0..count {
        let Ok(session) = sessions.GetAt(i) else {
            continue;
        };
        let Ok(aumid_h) = session.SourceAppUserModelId() else {
            continue;
        };
        let aumid = aumid_h.to_string_lossy();
        if !aumid.trim().is_empty() && !apps.iter().any(|a| a.aumid.eq_ignore_ascii_case(&aumid)) {
            apps.push(MediaAppInfo {
                display_name: friendly_app_name_from_aumid(&aumid),
                aumid: aumid.clone(),
            });
        }
        if matches_media_source(&aumid, mode, custom_filter) {
            let status = read_playback_status(&session);
            if status == PlaybackStatus::Playing && best_playing.is_none() {
                best_playing = Some((aumid, session));
            } else if best_fallback.is_none() {
                best_fallback = Some((aumid, session));
            }
        }
    }
    apps.sort_by(|a, b| a.display_name.to_ascii_lowercase().cmp(&b.display_name.to_ascii_lowercase()));
    (best_playing.or(best_fallback), apps)
}

fn rebind_matching_session(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
    ev_tx: &Sender<InternalEvent>,
    bound: &mut Option<BoundSession>,
    mode: MediaSourceMode,
    custom_filter: &str,
) -> Vec<MediaAppInfo> {
    let (found, apps) = find_matching_session(manager, mode, custom_filter);
    match (&*bound, found) {
        (Some(existing), Some((new_aumid, _))) if existing.aumid.eq_ignore_ascii_case(&new_aumid) => {
            if existing.session.GetPlaybackInfo().is_ok() {
                return apps;
            }
            if let Some(old) = bound.take() {
                old.unbind();
            }
            let (refound, _) = find_matching_session(manager, mode, custom_filter);
            if let Some((aumid, session)) = refound {
                *bound = Some(bind_session(aumid, session, ev_tx));
            }
        }
        (_, Some((aumid, session))) => {
            if let Some(old) = bound.take() {
                old.unbind();
            }
            info!(aumid = %aumid, ?mode, "Bound matching SMTC session");
            *bound = Some(bind_session(aumid, session, ev_tx));
        }
        (Some(_), None) => {
            if let Some(old) = bound.take() {
                info!(aumid = %old.aumid, "SMTC session closed or no longer matches filter");
                old.unbind();
            }
        }
        (None, None) => {}
    }
    apps
}

fn bind_session(
    aumid: String,
    session: GlobalSystemMediaTransportControlsSession,
    ev_tx: &Sender<InternalEvent>,
) -> BoundSession {
    let tx1 = ev_tx.clone();
    let media_handler = TypedEventHandler::<
        GlobalSystemMediaTransportControlsSession,
        MediaPropertiesChangedEventArgs,
    >::new(move |_, _| {
        let _ = tx1.send(InternalEvent::SessionChanged);
        Ok(())
    });
    let media_token = session.MediaPropertiesChanged(&media_handler).ok();

    let tx2 = ev_tx.clone();
    let playback_handler = TypedEventHandler::<
        GlobalSystemMediaTransportControlsSession,
        PlaybackInfoChangedEventArgs,
    >::new(move |_, _| {
        let _ = tx2.send(InternalEvent::SessionChanged);
        Ok(())
    });
    let playback_token = session.PlaybackInfoChanged(&playback_handler).ok();

    let tx3 = ev_tx.clone();
    let timeline_handler = TypedEventHandler::<
        GlobalSystemMediaTransportControlsSession,
        TimelinePropertiesChangedEventArgs,
    >::new(move |_, _| {
        let _ = tx3.send(InternalEvent::SessionChanged);
        Ok(())
    });
    let timeline_token = session.TimelinePropertiesChanged(&timeline_handler).ok();

    BoundSession {
        aumid,
        session,
        media_token,
        playback_token,
        timeline_token,
    }
}

fn emit_if_changed(
    bound: Option<&BoundSession>,
    available_apps: &[MediaAppInfo],
    thumbs: &mut ThumbTracker,
    last_state: &mut MediaTrackState,
    on_update: &dyn Fn(MediaTrackState),
    force_emit: bool,
    is_retry: bool,
) {
    let Some(b) = bound else {
        if force_emit || last_state.active || last_state.available_apps != available_apps {
            thumbs.clear();
            let idle = MediaTrackState {
                available_apps: available_apps.to_vec(),
                ..MediaTrackState::default()
            };
            *last_state = idle.clone();
            on_update(idle);
        }
        return;
    };

    let status = read_playback_status(&b.session);
    let timeline = read_timeline(&b.session);

    let (title, artist, album, thumbnail_ref) = match b.session.TryGetMediaPropertiesAsync() {
        Ok(op) => match op.get() {
            Ok(props) => (
                props.Title().map(|s| s.to_string_lossy()).unwrap_or_default(),
                props.Artist().map(|s| s.to_string_lossy()).unwrap_or_default(),
                props.AlbumTitle().map(|s| s.to_string_lossy()).unwrap_or_default(),
                props.Thumbnail().ok(),
            ),
            Err(e) => {
                debug!("TryGetMediaPropertiesAsync failed: {e}");
                (String::new(), String::new(), String::new(), None)
            }
        },
        Err(e) => {
            debug!("TryGetMediaPropertiesAsync call failed: {e}");
            (String::new(), String::new(), String::new(), None)
        }
    };

    let active = !title.is_empty() || !artist.is_empty();
    let thumb_key = if active {
        format!("{artist}||{title}||{album}")
    } else {
        String::new()
    };

    if !active {
        thumbs.clear();
    } else {
        let track_changed = thumb_key != thumbs.cached_key;
        if track_changed {
            if last_state.active && thumbs.cached_hash != 0 {
                thumbs.prev_track_hash = Some(thumbs.cached_hash);
                thumbs.prev_track_album = last_state.album.clone();
            }
            thumbs.cached_key = thumb_key.clone();
            thumbs.cached_hash = 0;
            thumbs.cached_bytes = None;
            thumbs.retry = None;
        }

        let need_attempt = track_changed
            || (thumbs.cached_bytes.is_none() && (is_retry || thumbnail_ref.is_some()));

        if need_attempt {
            let attempt = match thumbs.retry.as_ref() {
                Some((k, n, _)) if *k == thumb_key => *n,
                _ => 0,
            };
            let is_final_attempt = attempt as usize >= THUMB_RETRY_DELAYS_MS.len();

            let bytes_opt = thumbnail_ref.as_ref().and_then(read_thumbnail_bytes);
            if let Some(bytes) = bytes_opt {
                let hash = fnv1a_hash(&bytes);
                let likely_stale = !is_final_attempt
                    && thumbs.prev_track_hash == Some(hash)
                    && !album.is_empty()
                    && !thumbs.prev_track_album.is_empty()
                    && !album.eq_ignore_ascii_case(&thumbs.prev_track_album);

                if likely_stale {
                    debug!(
                        title = %title,
                        attempt,
                        "SMTC thumbnail matches previous album; scheduling retry"
                    );
                    let delay = THUMB_RETRY_DELAYS_MS[attempt as usize];
                    thumbs.retry = Some((
                        thumb_key.clone(),
                        attempt + 1,
                        Instant::now() + Duration::from_millis(delay),
                    ));
                } else {
                    thumbs.cached_hash = hash;
                    thumbs.cached_bytes = Some(bytes);
                    thumbs.retry = None;
                }
            } else if !is_final_attempt {
                let delay = THUMB_RETRY_DELAYS_MS[attempt as usize];
                thumbs.retry = Some((
                    thumb_key.clone(),
                    attempt + 1,
                    Instant::now() + Duration::from_millis(delay),
                ));
            } else {
                thumbs.retry = None;
            }
        }
    }

    let source_aumid = b.aumid.clone();
    let source_app_name = friendly_app_name_from_aumid(&source_aumid);
    let next_state = MediaTrackState {
        active,
        title,
        artist,
        album,
        status,
        timeline,
        thumbnail_key: thumb_key,
        thumbnail_hash: thumbs.cached_hash,
        thumbnail_bytes: thumbs.cached_bytes.clone(),
        source_aumid,
        source_app_name,
        available_apps: available_apps.to_vec(),
    };

    let meaningful_change = force_emit
        || next_state.active != last_state.active
        || next_state.title != last_state.title
        || next_state.artist != last_state.artist
        || next_state.album != last_state.album
        || next_state.status != last_state.status
        || next_state.source_aumid != last_state.source_aumid
        || next_state.available_apps != last_state.available_apps
        || next_state.thumbnail_key != last_state.thumbnail_key
        || next_state.thumbnail_hash != last_state.thumbnail_hash
        || next_state.timeline.position_ms != last_state.timeline.position_ms
        || next_state.timeline.end_ms != last_state.timeline.end_ms
        || next_state.timeline.last_updated_winrt_ticks
            != last_state.timeline.last_updated_winrt_ticks;

    if meaningful_change {
        info!(
            active = next_state.active,
            app = %next_state.source_app_name,
            title = %next_state.title,
            artist = %next_state.artist,
            status = ?next_state.status,
            pos_ms = next_state.timeline.position_ms,
            end_ms = next_state.timeline.end_ms,
            has_thumb = next_state.thumbnail_bytes.is_some(),
            thumb_hash = format_args!("{:016x}", next_state.thumbnail_hash),
            "SMTC media state updated"
        );
        *last_state = next_state.clone();
        on_update(next_state);
    }
}

fn read_playback_status(session: &GlobalSystemMediaTransportControlsSession) -> PlaybackStatus {
    let Ok(info) = session.GetPlaybackInfo() else {
        return PlaybackStatus::Closed;
    };
    let Ok(status) = info.PlaybackStatus() else {
        return PlaybackStatus::Closed;
    };
    match status {
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Opened => PlaybackStatus::Opened,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Changing => PlaybackStatus::Changing,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Stopped => PlaybackStatus::Stopped,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing => PlaybackStatus::Playing,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused => PlaybackStatus::Paused,
        _ => PlaybackStatus::Closed,
    }
}

fn read_timeline(session: &GlobalSystemMediaTransportControlsSession) -> TimelineState {
    let Ok(tl) = session.GetTimelineProperties() else {
        return TimelineState::default();
    };
    let start_ms = tl
        .StartTime()
        .map(|t| (t.Duration.max(0) / 10_000) as u64)
        .unwrap_or(0);
    let end_ms = tl
        .EndTime()
        .map(|t| (t.Duration.max(0) / 10_000) as u64)
        .unwrap_or(0);
    let position_ms = tl
        .Position()
        .map(|t| (t.Duration.max(0) / 10_000) as u64)
        .unwrap_or(0);
    let last_updated_winrt_ticks = tl.LastUpdatedTime().map(|d| d.UniversalTime).unwrap_or(0);

    TimelineState {
        start_ms,
        end_ms,
        position_ms,
        last_updated_winrt_ticks,
        received_at: Instant::now(),
    }
}

fn read_thumbnail_bytes(
    thumb: &windows::Storage::Streams::IRandomAccessStreamReference,
) -> Option<Vec<u8>> {
    let stream = thumb.OpenReadAsync().ok()?.get().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > MAX_THUMBNAIL_BYTES {
        let _ = stream.Close();
        return None;
    }
    let _ = stream.Seek(0);
    let Ok(input) = stream.cast::<IInputStream>() else {
        let _ = stream.Close();
        return None;
    };
    let Ok(reader) = DataReader::CreateDataReader(&input) else {
        let _ = stream.Close();
        return None;
    };

    let mut out = Vec::with_capacity(size as usize);
    let mut remaining = size;
    while remaining > 0 {
        let chunk = remaining.min(65_536) as u32;
        let loaded = match reader.LoadAsync(chunk).and_then(|op| op.get()) {
            Ok(n) => n,
            Err(_) => break,
        };
        if loaded == 0 {
            break;
        }
        let mut buf = vec![0u8; loaded as usize];
        if reader.ReadBytes(&mut buf).is_err() {
            break;
        }
        out.extend_from_slice(&buf);
        remaining = remaining.saturating_sub(loaded as u64);
    }

    let _ = reader.Close();
    let _ = stream.Close();
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}
