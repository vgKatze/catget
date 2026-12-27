#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod config;
mod i18n;
mod lyrics;
mod media;
mod platform;
mod ui;
mod weather;

use crate::app::{hit_test_edit_zone, AppState, EditZone, WidgetKind};
use crate::config::{Config, WidgetSlot};
use crate::lyrics::lrclib::{
    build_lrclib_client, fetch_lyrics_from_lrclib, lyrics_cache_dir, spawn_lyrics_service,
    LyricsServiceHandle, LyricsState, TrackLookup,
};
use crate::media::artwork::{
    spawn_artwork_service, ArtworkRequest, ArtworkServiceHandle, ArtworkSource, DecodedArtwork,
};
use crate::media::audio_viz::AudioVizService;
use crate::media::smtc::{spawn_smtc_watcher, MediaServiceHandle, MediaTrackState};
use crate::media::timeline::{now_winrt_ticks, process_exe_hint_from_aumid, PlaybackStatus};
use crate::platform::diag;
use crate::platform::flyout::{
    apply_flyout_backdrop, compute_flyout_rect, create_flyout_window, expand_flyout_window_rect,
    hide_flyout_window, preposition_hidden_flyout, register_flyout_class, show_flyout_window,
    FLYOUT_SHADOW_PAD_DIP, MUSIC_FLYOUT_H_DIP, MUSIC_FLYOUT_W_DIP, WEATHER_FLYOUT_H_DIP,
    WEATHER_FLYOUT_W_DIP,
};
use crate::platform::hooks::{
    refresh_taskbar_pid, WinEventGuard, WM_APP_DEBOUNCE_REFRESH, WM_APP_FOREGROUND_CHANGED,
    WM_APP_ZORDER_CHECK,
};
use crate::platform::settings_ipc::{
    apply_config_patch, theme_as_str, LivePreviewSnapshot, SettingsIpcCommand,
    SettingsServerMessage, SettingsStatePayload,
};
use crate::platform::settings_webview::SettingsWebViewHost;
use crate::platform::settings_win::{
    apply_settings_titlebar_theme, create_settings_window, destroy_settings_window,
    focus_settings_window, get_client_size, paint_settings_bg, register_settings_class,
    set_settings_window_title, SETTINGS_CLASS_NAME, SETTINGS_MIN_H_DIP, SETTINGS_MIN_W_DIP,
};
use crate::platform::startup::{is_startup_enabled, set_startup_enabled};
use crate::platform::taskbar::{
    compute_edit_resize, find_primary_taskbar_hwnd, solve_widget_placements, spawn_inspector,
    AdjacencySide, InspectorOutput, LayoutResult, Rect, TaskbarAlignment, TaskbarInspectorHandle,
    TaskbarSnapshot,
};
use crate::platform::theme::{detect_taskbar_theme, detect_windows_accent_color, ResolvedTheme};
use crate::platform::tray::{
    show_tray_context_menu, TrayIcon, CMD_TRAY_EXIT, CMD_TRAY_MOVE_MODE, CMD_TRAY_REFRESH_WEATHER,
    CMD_TRAY_RESYNC_SPOTIFY, CMD_TRAY_SETTINGS, CMD_TRAY_STARTUP, CMD_TRAY_TOGGLE_MUSIC,
    CMD_TRAY_TOGGLE_WEATHER, WM_APP_TRAY_CALLBACK,
};
use crate::platform::updater::{spawn_update_service, UpdateServiceHandle, UpdateState};
use crate::platform::vsync::{VsyncPacer, WM_APP_VSYNC_TICK};
use crate::platform::window::{
    apply_embedded_widget_placement, create_host_window, create_widget_window,
    embed_widget_in_taskbar, ensure_child_above_xaml_bridge, get_window_parent,
    handle_widget_windowposchanging, is_own_foreground, is_valid_window, open_path_with_shell,
    register_host_class, register_widget_class, show_context_menu, track_mouse_leave,
    CMD_OPEN_CONFIG, CMD_OPEN_SETTINGS, CMD_QUIT, CMD_REFRESH_LAYOUT, CMD_RELOAD_CONFIG,
    CMD_TOGGLE_MOVE_MODE, CMD_TOGGLE_STARTUP, HOST_CLASS_NAME,
};
use crate::ui::animation::{FlyoutAnimation, LyricLineTransition, SpringConfig, SpringValue};
use crate::ui::color_extract::{
    color_to_css_rgba, DynamicMusicPalette, DynamicWeatherPalette, MusicPaletteTransition,
    WeatherPaletteTransition,
};
use crate::ui::music_flyout::{
    bar_x_to_fraction, fraction_to_seek_ms, render_music_flyout_opt, MusicFlyoutAction,
    MusicFlyoutState,
};
use crate::ui::renderer::{GraphicsContext, WidgetSurface};
use crate::ui::taskbar_view::{render_widget_opt, ActiveTaskbarLyric, TaskbarWidgetMotion};
use crate::ui::weather_bg::{decode_weather_scene_cpu, DecodedWeatherScene, WeatherSceneCache};
use crate::ui::weather_flyout::{
    render_weather_flyout_opt, WeatherFlyoutAction, WeatherFlyoutState, WeatherScreen,
};
use crate::weather::{
    spawn_weather_service, CitySearchTarget, WeatherServiceCallbacks, WeatherServiceHandle,
};
use crate::weather::types::{CitySuggestion, DetectedLocation, WeatherCondition, WeatherData};
use anyhow::{Context, Result};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tracing::{error, info, warn};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Graphics::Gdi::{ScreenToClient, ValidateRect, HDC};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::SetDllDirectoryW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    GetAwarenessFromDpiAwarenessContext, GetDpiForWindow, GetThreadDpiAwarenessContext,
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, ChangeWindowMessageFilterEx, DefWindowProcW, DestroyWindow,
    DispatchMessageW, FindWindowW, GetCursorPos, GetForegroundWindow, GetMessageW,
    GetWindowThreadProcessId, IsWindowVisible, KillTimer, LoadCursorW, MessageBoxW, PostMessageW,
    PostQuitMessage, SetCursor, SetTimer, TranslateMessage, ASFW_ANY, IDC_ARROW, IDC_HAND,
    IDC_SIZEALL, IDC_SIZEWE, MA_NOACTIVATE, MB_ICONERROR, MB_OK, MINMAXINFO, MSG, MSGFLT_ALLOW,
    PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, WA_INACTIVE, WM_ACTIVATE, WM_CAPTURECHANGED,
    WM_CHAR, WM_CLOSE, WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ERASEBKGND,
    WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_PAINT, WM_POWERBROADCAST, WM_RBUTTONUP, WM_SETCURSOR, WM_SETTINGCHANGE,
    WM_SIZE, WM_TIMER, WM_WINDOWPOSCHANGING,
};

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_MOUSEHWHEEL: u32 = 0x020E;
const WM_DWMCOLORIZATIONCOLORCHANGED: u32 = 0x0320;
const WM_XBUTTONUP: u32 = 0x020C;
const WM_APP_LAYOUT_UPDATED: u32 = 0x8000 + 21;
const WM_APP_MEDIA_UPDATED: u32 = 0x8000 + 22;
const WM_APP_WEATHER_UPDATED: u32 = 0x8000 + 23;
const WM_APP_LYRICS_UPDATED: u32 = 0x8000 + 24;
const WM_APP_ARTWORK_READY: u32 = 0x8000 + 27;
const WM_APP_CITY_SUGGESTIONS: u32 = 0x8000 + 31;
const WM_APP_LOCATION_DETECTED: u32 = 0x8000 + 32;
const WM_APP_ACTIVATE_SETTINGS: u32 = 0x8000 + 35;
const WM_APP_QUIT_CLEAN: u32 = 0x8000 + 36;
const WM_APP_SETTINGS_IPC: u32 = 0x8000 + 37;
const WM_APP_WEATHER_SCENE_READY: u32 = 0x8000 + 38;
const WM_APP_UPDATE_STATE: u32 = 0x8000 + 39;
const TIMER_DEBOUNCE_REFRESH: usize = 1;
const TIMER_SMOKE_EXIT: usize = 2;
const TIMER_LYRICS_TICK: usize = 3;
const TIMER_FLYOUT_TICK: usize = 4;
const TIMER_AUTOHIDE_POLL: usize = 5;
const TIMER_SETTINGS_SYNC_THROTTLE: usize = 7;
const TIMER_BENCH_STEP: usize = 10;
const TIMER_FLYOUT_HIDE_WEATHER: usize = 12;
const TIMER_FLYOUT_HIDE_MUSIC: usize = 13;
const TIMER_OPEN_SETTINGS_INIT: usize = 14;
const TIMER_SETTINGS_SHOW_FALLBACK: usize = 15;
const TIMER_SETTINGS_BOUNDS_NUDGE: usize = 16;

#[derive(Debug, Clone, Copy)]
struct EditDragState {
    kind: WidgetKind,
    zone: EditZone,
    start_x_px: i32,
    orig_offset_x: i32,
    orig_width_dip: u32,
    anchor_is_right: bool,
}

struct SingleInstanceGuard(HANDLE);

enum InstanceAcquire {
    Primary(SingleInstanceGuard),
    AlreadyRunning,
    #[allow(dead_code)]
    Error(String),
}

impl SingleInstanceGuard {
    fn acquire() -> InstanceAcquire {
        match unsafe { CreateMutexW(None, false, w!("Local\\Catget.SingleInstance")) } {
            Ok(handle) => {
                if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
                    unsafe {
                        let _ = CloseHandle(handle);
                    }
                    InstanceAcquire::AlreadyRunning
                } else {
                    InstanceAcquire::Primary(Self(handle))
                }
            }
            Err(e) => {
                // 0x80070005 (E_ACCESSDENIED) means another session/integrity instance owns the mutex.
                if e.code().0 as u32 == 0x8007_0005 {
                    InstanceAcquire::AlreadyRunning
                } else {
                    InstanceAcquire::Error(format!("{e}"))
                }
            }
        }
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

const VK_BACK: usize = 0x08;
const VK_RETURN: usize = 0x0D;
const VK_ESCAPE: usize = 0x1B;
const VK_UP: usize = 0x26;
const VK_DOWN: usize = 0x28;

static PENDING_LAYOUT: OnceLock<Mutex<Option<InspectorOutput>>> = OnceLock::new();
static PENDING_MEDIA: OnceLock<Mutex<Option<MediaTrackState>>> = OnceLock::new();
static PENDING_WEATHER: OnceLock<Mutex<Option<WeatherData>>> = OnceLock::new();
static PENDING_LYRICS: OnceLock<Mutex<Option<LyricsState>>> = OnceLock::new();
static PENDING_ARTWORK: OnceLock<Mutex<Option<Arc<DecodedArtwork>>>> = OnceLock::new();
static PENDING_CITY_SUGGESTIONS: OnceLock<Mutex<Option<(CitySearchTarget, String, Vec<CitySuggestion>)>>> = OnceLock::new();
static PENDING_DETECTED_LOCATION: OnceLock<Mutex<Option<Result<DetectedLocation, String>>>> = OnceLock::new();
static PENDING_SETTINGS_IPC: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
static PENDING_WEATHER_SCENE: OnceLock<Mutex<Option<DecodedWeatherScene>>> = OnceLock::new();
static PENDING_UPDATE_STATE: OnceLock<Mutex<Option<UpdateState>>> = OnceLock::new();
static VSYNC_TICK_PENDING: OnceLock<Arc<AtomicBool>> = OnceLock::new();
static TASKBAR_CREATED_MSG: AtomicU32 = AtomicU32::new(0);
static HOST_HWND_RAW: AtomicIsize = AtomicIsize::new(0);

struct SecondaryWidgetPair {
    taskbar_hwnd: isize,
    monitor_rect: Rect,
    snapshot: TaskbarSnapshot,
    layout: LayoutResult,
    weather_hwnd: HWND,
    music_hwnd: HWND,
    weather_surface: WidgetSurface,
    music_surface: WidgetSurface,
    weather_motion: TaskbarWidgetMotion,
    music_motion: TaskbarWidgetMotion,
    weather_hovered: bool,
    music_hovered: bool,
}

struct UiRuntime {
    state: AppState,
    gfx: GraphicsContext,
    host_hwnd: HWND,
    weather_hwnd: HWND,
    music_hwnd: HWND,
    weather_flyout_hwnd: HWND,
    music_flyout_hwnd: HWND,
    weather_surface: WidgetSurface,
    music_surface: WidgetSurface,
    weather_flyout_surface: WidgetSurface,
    music_flyout_surface: WidgetSurface,
    music_flyout_backdrop: bool,
    weather_flyout_backdrop: bool,
    settings_host: Option<SettingsWebViewHost>,
    settings_locating: bool,
    settings_location_error: Option<String>,
    settings_city_suggestions: Vec<CitySuggestion>,
    settings_city_search_loading: bool,
    music_flyout_state: MusicFlyoutState,
    weather_flyout_state: WeatherFlyoutState,
    weather_scene_cache: WeatherSceneCache,
    tray_icon: Option<TrayIcon>,
    vsync: VsyncPacer,
    vsync_running: bool,
    audio_viz: AudioVizService,
    last_vsync_frame: Option<Instant>,
    weather_fx_started: Instant,
    weather_fx_active: bool,
    weather_scroll_settling: bool,
    music_scroll_settling: bool,
    last_snapshot: Option<TaskbarSnapshot>,
    edit_drag: Option<EditDragState>,
    pending_initial_settings: bool,
    weather_flyout_anim: FlyoutAnimation,
    music_flyout_anim: FlyoutAnimation,
    weather_motion: TaskbarWidgetMotion,
    music_motion: TaskbarWidgetMotion,
    active_flyout: Option<WidgetKind>,
    active_flyout_monitor: Option<usize>,
    morphing_out: Option<WidgetKind>,
    last_flyout_closed: Option<(WidgetKind, Rect, Instant)>,
    last_monitor_rect: Rect,
    secondary_widgets: Vec<SecondaryWidgetPair>,
    pending_location_enable_auto: bool,
    update_state: UpdateState,
    update_service: UpdateServiceHandle,
    album_art_cache: Option<(String, ID2D1Bitmap1)>,
    prev_album_art: Option<ID2D1Bitmap1>,
    art_crossfade: SpringValue,
    album_art_data_url: Option<String>,
    artwork_source: Option<ArtworkSource>,
    current_artwork_palettes: Option<(DynamicMusicPalette, DynamicMusicPalette)>,
    music_palette_transition: MusicPaletteTransition,
    weather_palette_transition: WeatherPaletteTransition,
    last_weather_condition: WeatherCondition,
    lyric_transition: LyricLineTransition,
    inspector: TaskbarInspectorHandle,
    media_service: MediaServiceHandle,
    weather_service: WeatherServiceHandle,
    lyrics_service: LyricsServiceHandle,
    artwork_service: ArtworkServiceHandle,
    tokio_handle: tokio::runtime::Handle,
    pending_scene_condition: Option<WeatherCondition>,
    debounce_active: bool,
    lyrics_timer_active: bool,
    lyrics_tick_fast: bool,
    flyout_timer_active: bool,
    autohide_timer_active: bool,
    color_fade_active: bool,
    weather_color_fade_active: bool,
    dirty_weather_widget: bool,
    dirty_music_widget: bool,
    dirty_weather_flyout: bool,
    dirty_music_flyout: bool,
    last_settings_sync_json: String,
    last_settings_sync_at: Option<Instant>,
    settings_sync_pending: bool,
    #[allow(dead_code)]
    zorder_settle_pending: bool,
    last_zorder_fix: Option<Instant>,
    zorder_backoff: bool,
    last_lyrics_lookup_key: String,
    last_artwork_request_key: (String, u64),
    last_rendered_lyric_key: Option<(Option<usize>, i32, bool)>,
    last_lyric_overflow: bool,
    smoke_rendered_weather: bool,
    smoke_rendered_music: bool,
    smoke_tested_flyouts: bool,
    smoke_tested_settings: bool,
    bench_active: bool,
    bench_step: u32,
    bench_phase_tag: &'static str,
    bench_last_vsync: Option<Instant>,
    bench_deltas_ms: Vec<f64>,
    bench_paint_ms: Vec<f64>,
    bench_hover_idx: usize,
}

thread_local! {
    static UI_RUNTIME: RefCell<Option<UiRuntime>> = const { RefCell::new(None) };
}

fn main() -> Result<()> {
    let res = run();
    if let Err(ref e) = res {
        diag::log_error("fatal startup/runtime error", e);
    }
    res
}

fn show_error_message_box(title: &str, body: &str) {
    let t: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let b: Vec<u16> = body.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let _ = MessageBoxW(None, PCWSTR(b.as_ptr()), PCWSTR(t.as_ptr()), MB_OK | MB_ICONERROR);
    }
}

fn signal_existing_instance_to_open_settings() -> bool {
    let mut existing = HWND::default();
    for attempt in 0..15 {
        if let Ok(h) = unsafe { FindWindowW(HOST_CLASS_NAME, w!("Catget Host")) } {
            if !h.0.is_null() {
                existing = h;
                break;
            }
        }
        if attempt < 14 {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    if existing.0.is_null() {
        diag::log_startup("secondary instance: HostWindow not found after 750ms retry");
        return false;
    }

    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(existing, Some(&mut pid));
        if pid != 0 {
            if AllowSetForegroundWindow(pid).is_err() {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
            }
        } else {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
        }
        let posted = PostMessageW(existing, WM_APP_ACTIVATE_SETTINGS, WPARAM(0), LPARAM(0));
        diag::log_startup(&format!(
            "secondary instance: posted WM_APP_ACTIVATE_SETTINGS to pid={pid} result={posted:?}"
        ));
    }

    // Keep secondary alive briefly so Windows foreground-activation grant remains valid
    // until SettingsWindow appears and takes focus.
    let deadline = Instant::now() + Duration::from_millis(600);
    while Instant::now() < deadline {
        if let Ok(sw) = unsafe { FindWindowW(SETTINGS_CLASS_NAME, PCWSTR::null()) } {
            if !sw.0.is_null()
                && unsafe { IsWindowVisible(sw).as_bool() }
                && unsafe { GetForegroundWindow() == sw }
            {
                diag::log_startup("secondary instance: confirmed SettingsWindow visible & foreground");
                return true;
            }
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    true
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();

    let env_filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(env_filter)
        .with_target(false)
        .init();

    // Ensure WebView2Loader.dll beside our exe is always discoverable regardless of CWD.
    let exe_path = std::env::current_exe().ok();
    let exe_dir = exe_path.as_ref().and_then(|p| p.parent().map(|d| d.to_path_buf()));
    if let Some(dir) = exe_dir.as_ref() {
        let wide: Vec<u16> = dir
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            let _ = SetDllDirectoryW(PCWSTR(wide.as_ptr()));
        }
    }
    let wv2_info = exe_dir
        .as_ref()
        .map(|d| {
            let p = d.join("WebView2Loader.dll");
            match std::fs::metadata(&p) {
                Ok(m) => format!("present ({} bytes)", m.len()),
                Err(e) => format!("MISSING ({e})"),
            }
        })
        .unwrap_or_else(|| "unknown".to_string());
    let cwd = std::env::current_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "<err>".to_string());
    diag::log_startup(&format!(
        "start args={args:?} exe={exe_path:?} cwd=\"{cwd}\" WebView2Loader.dll={wv2_info}"
    ));

    // Set explicit AppUserModelID matching the Start Menu shortcut so Taskbar/Search group cleanly.
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(w!("vgKatze.Catget"));
    }

    // Headless CLI verification: --test-lyrics "Artist|Title|DurationSecs"
    if let Some(pos) = args.iter().position(|a| a == "--test-lyrics") {
        let spec = args
            .get(pos + 1)
            .map(|s| s.as_str())
            .unwrap_or("Coldplay|Yellow|266");
        return run_lyrics_cli_test(spec);
    }

    let smoke_test = args.iter().any(|a| a == "--smoke-test");
    let bench_open = args.iter().any(|a| a == "--bench-open");
    let startup_launch = args.iter().any(|a| a == "--startup");
    let force_settings = args.iter().any(|a| a == "--settings");
    let interactive_launch = (!startup_launch || force_settings) && !smoke_test && !bench_open;

    let _instance_guard = if !smoke_test && !bench_open {
        match SingleInstanceGuard::acquire() {
            InstanceAcquire::Primary(g) => {
                diag::log_startup("single-instance: acquired primary lock");
                Some(g)
            }
            InstanceAcquire::AlreadyRunning => {
                diag::log_startup(&format!(
                    "single-instance: already running (interactive_launch={interactive_launch})"
                ));
                if interactive_launch {
                    let _ = signal_existing_instance_to_open_settings();
                }
                info!("Another instance of catget is already running; exiting");
                return Ok(());
            }
            InstanceAcquire::Error(err) => {
                diag::log_startup(&format!(
                    "single-instance: CreateMutexW unexpected error ({err}); continuing"
                ));
                None
            }
        }
    } else {
        None
    };

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let dpi_awareness = unsafe { GetAwarenessFromDpiAwarenessContext(GetThreadDpiAwarenessContext()) };

    let com_hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let should_uninit_com = com_hr.is_ok();

    let (config, config_path) = Config::load_or_create().context("Config::load_or_create")?;
    let theme = detect_taskbar_theme(config.general.theme);
    let initial_lang = config.general.language;
    info!(config_path = %config_path.display(), ?theme, ?initial_lang, ?dpi_awareness, smoke_test, "Starting catget");

    PENDING_LAYOUT.get_or_init(|| Mutex::new(None));
    PENDING_MEDIA.get_or_init(|| Mutex::new(None));
    PENDING_WEATHER.get_or_init(|| Mutex::new(None));
    PENDING_LYRICS.get_or_init(|| Mutex::new(None));
    PENDING_ARTWORK.get_or_init(|| Mutex::new(None));
    PENDING_CITY_SUGGESTIONS.get_or_init(|| Mutex::new(None));
    PENDING_DETECTED_LOCATION.get_or_init(|| Mutex::new(None));
    PENDING_SETTINGS_IPC.get_or_init(|| Mutex::new(Vec::new()));
    PENDING_WEATHER_SCENE.get_or_init(|| Mutex::new(None));
    PENDING_UPDATE_STATE.get_or_init(|| Mutex::new(None));

    let tokio_rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .context("tokio runtime build")?;

    register_host_class(Some(widget_wnd_proc)).context("register_host_class")?;
    register_widget_class(Some(widget_wnd_proc)).context("register_widget_class")?;
    register_flyout_class(Some(flyout_wnd_proc)).context("register_flyout_class")?;
    register_settings_class(Some(settings_wnd_proc)).context("register_settings_class")?;

    let host_hwnd = create_host_window().context("create_host_window")?;
    HOST_HWND_RAW.store(host_hwnd.0 as isize, Ordering::SeqCst);
    unsafe {
        let _ = ChangeWindowMessageFilterEx(host_hwnd, WM_APP_ACTIVATE_SETTINGS, MSGFLT_ALLOW, None);
        let _ = ChangeWindowMessageFilterEx(host_hwnd, WM_APP_QUIT_CLEAN, MSGFLT_ALLOW, None);
    }

    let initial_tb = find_primary_taskbar_hwnd();
    let weather_hwnd =
        create_widget_window(w!("Catget - Weather"), false, initial_tb)
            .context("create_widget_window(Weather)")?;
    let music_hwnd =
        create_widget_window(w!("Catget - Music"), true, initial_tb)
            .context("create_widget_window(Music)")?;
    let weather_init_w = (WEATHER_FLYOUT_W_DIP + 2.0 * FLYOUT_SHADOW_PAD_DIP) as i32;
    let weather_init_h = (WEATHER_FLYOUT_H_DIP + 2.0 * FLYOUT_SHADOW_PAD_DIP) as i32;
    let music_init_w = (MUSIC_FLYOUT_W_DIP + 2.0 * FLYOUT_SHADOW_PAD_DIP) as i32;
    let music_init_h = (MUSIC_FLYOUT_H_DIP + 2.0 * FLYOUT_SHADOW_PAD_DIP) as i32;
    let weather_flyout_hwnd = create_flyout_window(
        w!("Catget - Weather Flyout"),
        weather_init_w,
        weather_init_h,
    )
    .context("create_flyout_window(Weather)")?;
    let music_flyout_hwnd = create_flyout_window(
        w!("Catget - Music Flyout"),
        music_init_w,
        music_init_h,
    )
    .context("create_flyout_window(Music)")?;
    let _ = apply_flyout_backdrop(weather_flyout_hwnd, theme);
    let _ = apply_flyout_backdrop(music_flyout_hwnd, theme);
    let tray_icon = match TrayIcon::new(host_hwnd) {
        Ok(t) => Some(t),
        Err(e) => {
            warn!("Failed to initialize system tray icon: {e:#}");
            None
        }
    };
    let vsync = VsyncPacer::spawn(host_hwnd);
    let _ = VSYNC_TICK_PENDING.set(vsync.tick_pending_flag());
    let audio_viz = AudioVizService::spawn();
    audio_viz.set_eq_source(config.music.eq_audio_source.clone());
    audio_viz.refresh_audio_apps();

    let gfx = GraphicsContext::new().context("GraphicsContext::new")?;
    let weather_surface = WidgetSurface::new(&gfx, weather_hwnd, 110, 40, 96)
        .context("WidgetSurface::new(Weather)")?;
    let music_surface = WidgetSurface::new(&gfx, music_hwnd, 260, 40, 96)
        .context("WidgetSurface::new(Music)")?;
    let weather_flyout_surface = WidgetSurface::new_frosted(
        &gfx,
        weather_flyout_hwnd,
        weather_init_w as u32,
        weather_init_h as u32,
        96,
        FLYOUT_SHADOW_PAD_DIP,
        crate::platform::flyout::FLYOUT_CORNER_RADIUS,
    )
    .context("WidgetSurface::new_frosted(WeatherFlyout)")?;
    let music_flyout_surface = WidgetSurface::new_frosted(
        &gfx,
        music_flyout_hwnd,
        music_init_w as u32,
        music_init_h as u32,
        96,
        FLYOUT_SHADOW_PAD_DIP,
        crate::platform::flyout::FLYOUT_CORNER_RADIUS,
    )
    .context("WidgetSurface::new_frosted(MusicFlyout)")?;
    let weather_flyout_backdrop = weather_flyout_surface.has_live_frost();
    let music_flyout_backdrop = music_flyout_surface.has_live_frost();
    info!(
        initial_tb_found = initial_tb.is_some(),
        weather_flyout_backdrop,
        music_flyout_backdrop,
        tray_ready = tray_icon.is_some(),
        "Initialized embedded widgets, live frosted backdrops, and tray icon (WebView2 Settings lazy)"
    );

    let notify_layout_hwnd = host_hwnd.0 as isize;
    let (inspector, inspector_thread) = spawn_inspector(
        config.clone(),
        Box::new(move |output| {
            if let Some(slot) = PENDING_LAYOUT.get() {
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some(output);
                }
            }
            unsafe {
                let _ = PostMessageW(
                    HWND(notify_layout_hwnd as *mut _),
                    WM_APP_LAYOUT_UPDATED,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }),
    );

    inspector.update_own_hwnds(vec![
        weather_hwnd.0 as isize,
        music_hwnd.0 as isize,
        weather_flyout_hwnd.0 as isize,
        music_flyout_hwnd.0 as isize,
    ]);

    let notify_media_hwnd = host_hwnd.0 as isize;
    let (media_service, smtc_thread) = spawn_smtc_watcher(
        config.music.media_source_mode,
        config.music.media_app_filter.clone(),
        Box::new(move |media_state| {
            if let Some(slot) = PENDING_MEDIA.get() {
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some(media_state);
                }
            }
            unsafe {
                let _ = PostMessageW(
                    HWND(notify_media_hwnd as *mut _),
                    WM_APP_MEDIA_UPDATED,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }),
    );

    let notify_update_hwnd = host_hwnd.0 as isize;
    let initial_update_state = UpdateState::initial(env!("CARGO_PKG_VERSION"));
    let update_service = spawn_update_service(
        tokio_rt.handle(),
        env!("CARGO_PKG_VERSION").to_string(),
        Box::new(move |u_state| {
            if let Some(slot) = PENDING_UPDATE_STATE.get() {
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some(u_state);
                }
            }
            unsafe {
                let _ = PostMessageW(
                    HWND(notify_update_hwnd as *mut _),
                    WM_APP_UPDATE_STATE,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }),
    );

    let notify_weather_hwnd = host_hwnd.0 as isize;
    let notify_sug_hwnd = host_hwnd.0 as isize;
    let notify_loc_hwnd = host_hwnd.0 as isize;
    let weather_service = spawn_weather_service(
        tokio_rt.handle(),
        config.weather.clone(),
        WeatherServiceCallbacks {
            on_weather: Box::new(move |weather_data| {
                if let Some(slot) = PENDING_WEATHER.get() {
                    if let Ok(mut guard) = slot.lock() {
                        *guard = Some(weather_data);
                    }
                }
                unsafe {
                    let _ = PostMessageW(
                        HWND(notify_weather_hwnd as *mut _),
                        WM_APP_WEATHER_UPDATED,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }),
            on_suggestions: Box::new(move |target, query, items| {
                if let Some(slot) = PENDING_CITY_SUGGESTIONS.get() {
                    if let Ok(mut guard) = slot.lock() {
                        *guard = Some((target, query, items));
                    }
                }
                unsafe {
                    let _ = PostMessageW(
                        HWND(notify_sug_hwnd as *mut _),
                        WM_APP_CITY_SUGGESTIONS,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }),
            on_location: Box::new(move |res| {
                if let Some(slot) = PENDING_DETECTED_LOCATION.get() {
                    if let Ok(mut guard) = slot.lock() {
                        *guard = Some(res);
                    }
                }
                unsafe {
                    let _ = PostMessageW(
                        HWND(notify_loc_hwnd as *mut _),
                        WM_APP_LOCATION_DETECTED,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }),
        },
    );

    let notify_lyrics_hwnd = host_hwnd.0 as isize;
    let lyrics_service = spawn_lyrics_service(
        tokio_rt.handle(),
        Box::new(move |lyrics_state| {
            if let Some(slot) = PENDING_LYRICS.get() {
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some(lyrics_state);
                }
            }
            unsafe {
                let _ = PostMessageW(
                    HWND(notify_lyrics_hwnd as *mut _),
                    WM_APP_LYRICS_UPDATED,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }),
    );

    let notify_artwork_hwnd = host_hwnd.0 as isize;
    let artwork_service = spawn_artwork_service(
        tokio_rt.handle(),
        Box::new(move |decoded| {
            if let Some(slot) = PENDING_ARTWORK.get() {
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some(decoded);
                }
            }
            unsafe {
                let _ = PostMessageW(
                    HWND(notify_artwork_hwnd as *mut _),
                    WM_APP_ARTWORK_READY,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }),
    );

    let hooks = WinEventGuard::install(host_hwnd);
    TASKBAR_CREATED_MSG.store(hooks.taskbar_created_msg, Ordering::SeqCst);

    let initial_music_palette = DynamicMusicPalette::default_for_theme(theme);
    let initial_weather_condition = WeatherCondition::PartlyCloudyDay;
    let initial_weather_palette =
        DynamicWeatherPalette::for_condition(initial_weather_condition, theme);
    let mut config = config;
    config.general.start_with_windows = is_startup_enabled();
    let state = AppState::new(config, config_path, theme, smoke_test);
    UI_RUNTIME.with(|cell| {
        *cell.borrow_mut() = Some(UiRuntime {
            state,
            gfx,
            host_hwnd,
            weather_hwnd,
            music_hwnd,
            weather_flyout_hwnd,
            music_flyout_hwnd,
            weather_surface,
            music_surface,
            weather_flyout_surface,
            music_flyout_surface,
            music_flyout_backdrop,
            weather_flyout_backdrop,
            settings_host: None,
            settings_locating: false,
            settings_location_error: None,
            settings_city_suggestions: Vec::new(),
            settings_city_search_loading: false,
            music_flyout_state: MusicFlyoutState::default(),
            weather_flyout_state: WeatherFlyoutState::default(),
            weather_scene_cache: WeatherSceneCache::default(),
            tray_icon,
            vsync,
            vsync_running: false,
            audio_viz,
            last_vsync_frame: None,
            weather_fx_started: Instant::now(),
            weather_fx_active: false,
            weather_scroll_settling: false,
            music_scroll_settling: false,
            last_snapshot: None,
            edit_drag: None,
            pending_initial_settings: interactive_launch,
            weather_flyout_anim: FlyoutAnimation::default(),
            music_flyout_anim: FlyoutAnimation::default(),
            weather_motion: TaskbarWidgetMotion::default(),
            music_motion: TaskbarWidgetMotion::default(),
            active_flyout: None,
            active_flyout_monitor: None,
            morphing_out: None,
            last_flyout_closed: None,
            last_monitor_rect: Rect {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            secondary_widgets: Vec::new(),
            pending_location_enable_auto: false,
            update_state: initial_update_state,
            update_service,
            album_art_cache: None,
            prev_album_art: None,
            art_crossfade: SpringValue::new(1.0, SpringConfig::from_visual_duration(0.32, 0.0)),
            album_art_data_url: None,
            artwork_source: None,
            current_artwork_palettes: None,
            music_palette_transition: MusicPaletteTransition::new(initial_music_palette),
            weather_palette_transition: WeatherPaletteTransition::new(initial_weather_palette),
            last_weather_condition: initial_weather_condition,
            lyric_transition: LyricLineTransition::default(),
            inspector,
            media_service,
            weather_service,
            lyrics_service,
            artwork_service,
            tokio_handle: tokio_rt.handle().clone(),
            pending_scene_condition: None,
            debounce_active: false,
            lyrics_timer_active: false,
            lyrics_tick_fast: false,
            flyout_timer_active: false,
            autohide_timer_active: false,
            color_fade_active: false,
            weather_color_fade_active: false,
            dirty_weather_widget: false,
            dirty_music_widget: false,
            dirty_weather_flyout: false,
            dirty_music_flyout: false,
            last_settings_sync_json: String::new(),
            last_settings_sync_at: None,
            settings_sync_pending: false,
            zorder_settle_pending: false,
            last_zorder_fix: None,
            zorder_backoff: false,
            last_lyrics_lookup_key: String::new(),
            last_artwork_request_key: (String::new(), 0),
            last_rendered_lyric_key: None,
            last_lyric_overflow: false,
            smoke_rendered_weather: false,
            smoke_rendered_music: false,
            smoke_tested_flyouts: false,
            smoke_tested_settings: false,
            bench_active: bench_open,
            bench_step: 0,
            bench_phase_tag: "",
            bench_last_vsync: None,
            bench_deltas_ms: Vec::new(),
            bench_paint_ms: Vec::new(),
            bench_hover_idx: 0,
        });
    });

    // Pre-warm hidden Music flyout GPU surface (Weather is now 100% procedural, zero decode!).
    UI_RUNTIME.with(|cell| {
        if let Ok(mut guard) = cell.try_borrow_mut() {
            if let Some(rt) = guard.as_mut() {
                rerender_flyout(rt, WidgetKind::Music);
            }
        }
    });

    if bench_open {
        unsafe {
            let _ = SetTimer(host_hwnd, TIMER_BENCH_STEP, 1800, None);
        }
    } else if smoke_test {
        unsafe {
            let _ = SetTimer(host_hwnd, TIMER_SMOKE_EXIT, 3500, None);
        }
    } else if interactive_launch {
        unsafe {
            let _ = SetTimer(host_hwnd, TIMER_OPEN_SETTINGS_INIT, 150, None);
        }
    }

    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    drop(hooks);

    let shutdown_handles = UI_RUNTIME.with(|cell| {
        if let Some(mut rt) = cell.borrow_mut().take() {
            rt.vsync.shutdown();
            rt.audio_viz.shutdown();
            rt.update_service.shutdown();
            if rt.state.smoke_test {
                let (weather_fetched, weather_city, weather_temp, weather_condition) =
                    match rt.state.weather.as_ref() {
                        Some(w) => (
                            true,
                            w.city_name.clone(),
                            w.format_short_temp(),
                            format!("{:?}", w.condition),
                        ),
                        None => (false, String::new(), "--°".to_string(), "None".to_string()),
                    };
                let synced_lines = rt
                    .state
                    .lyrics
                    .lyrics
                    .as_ref()
                    .map(|l| l.synced.len())
                    .unwrap_or(0);
                info!(
                    weather_visible = rt.state.layout.weather.visible,
                    weather_rect = ?rt.state.layout.weather.rect,
                    weather_rendered = rt.smoke_rendered_weather,
                    weather_fetched,
                    weather_city = %weather_city,
                    weather_temp = %weather_temp,
                    weather_condition = %weather_condition,
                    music_visible = rt.state.layout.music.visible,
                    music_rect = ?rt.state.layout.music.rect,
                    music_rendered = rt.smoke_rendered_music,
                    flyouts_tested = rt.smoke_tested_flyouts,
                    settings_tested = rt.smoke_tested_settings,
                    tray_ready = rt.tray_icon.is_some(),
                    weather_flyout_backdrop = rt.weather_flyout_backdrop,
                    music_flyout_backdrop = rt.music_flyout_backdrop,
                    spotify_active = rt.state.media.active,
                    spotify_title = %rt.state.media.title,
                    spotify_artist = %rt.state.media.artist,
                    spotify_status = ?rt.state.media.status,
                    lyrics_status = ?rt.state.lyrics.status,
                    lyrics_synced_lines = synced_lines,
                    album_art_decoded = rt.album_art_cache.is_some(),
                    artwork_source = ?rt.artwork_source,
                    dynamic_accent = ?rt.music_palette_transition.current(Instant::now()).accent,
                    theme = ?rt.state.theme,
                    "Smoke test finished"
                );
            }
            Some((
                rt.inspector,
                rt.media_service,
                rt.weather_service,
                rt.lyrics_service,
                rt.artwork_service,
            ))
        } else {
            None
        }
    });

    if let Some((insp, media, weather, lyrics, artwork)) = shutdown_handles {
        insp.shutdown();
        media.shutdown();
        weather.shutdown();
        lyrics.shutdown();
        artwork.shutdown();
    }
    let _ = inspector_thread.join();
    let _ = smtc_thread.join();
    tokio_rt.shutdown_timeout(std::time::Duration::from_secs(2));

    if should_uninit_com {
        unsafe { CoUninitialize() };
    }

    info!("catget exited cleanly");
    Ok(())
}

fn run_lyrics_cli_test(spec: &str) -> Result<()> {
    let parts: Vec<&str> = spec.split('|').collect();
    let artist = parts.first().copied().unwrap_or("Coldplay").trim();
    let title = parts.get(1).copied().unwrap_or("Yellow").trim();
    let duration_secs: Option<u64> = parts.get(2).and_then(|s| s.trim().parse().ok());

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;

    rt.block_on(async {
        let client = build_lrclib_client()?;
        let cache_dir = lyrics_cache_dir();
        let lookup = TrackLookup {
            track_key: format!("{artist}||{title}||"),
            title: title.to_string(),
            artist: artist.to_string(),
            album: String::new(),
            duration_secs,
        };

        info!(artist, title, ?duration_secs, cache_dir = ?cache_dir, "Running LRCLIB live test");
        let first = fetch_lyrics_from_lrclib(&client, &lookup, cache_dir.as_deref(), true).await?;
        let Some((parsed, from_cache)) = first else {
            warn!("No lyrics returned from LRCLIB");
            return Ok(());
        };
        info!(
            from_cache,
            synced_lines = parsed.synced.len(),
            plain_lines = parsed.plain.len(),
            instrumental = parsed.instrumental,
            offset_ms = parsed.offset_ms,
            "First fetch succeeded"
        );
        for sample_ms in [0u64, 35_000, 60_000, 90_000] {
            let active = parsed.active_line_at(sample_ms, 0);
            info!(
                pos_s = sample_ms / 1000,
                line = active.as_ref().map(|a| a.text.as_str()).unwrap_or("<intro>"),
                "Timeline sample"
            );
        }

        let second = fetch_lyrics_from_lrclib(&client, &lookup, cache_dir.as_deref(), false).await?;
        let second_from_cache = second.map(|(_, c)| c).unwrap_or(false);
        info!(second_from_cache, "Second lookup cache verification");
        Ok(())
    })
}

fn widget_kind_from_hwnd(rt: &UiRuntime, hwnd: HWND) -> WidgetKind {
    if hwnd == rt.music_hwnd {
        return WidgetKind::Music;
    }
    for sec in &rt.secondary_widgets {
        if hwnd == sec.music_hwnd {
            return WidgetKind::Music;
        }
        if hwnd == sec.weather_hwnd {
            return WidgetKind::Weather;
        }
    }
    WidgetKind::Weather
}

fn widget_monitor_index_from_hwnd(rt: &UiRuntime, hwnd: HWND) -> Option<usize> {
    rt.secondary_widgets
        .iter()
        .position(|s| hwnd == s.weather_hwnd || hwnd == s.music_hwnd)
}

fn flyout_kind_from_hwnd(rt: &UiRuntime, hwnd: HWND) -> WidgetKind {
    if hwnd == rt.music_flyout_hwnd {
        WidgetKind::Music
    } else {
        WidgetKind::Weather
    }
}

fn pick_music_palette(rt: &UiRuntime) -> DynamicMusicPalette {
    if let Some((dark, light)) = rt.current_artwork_palettes {
        match rt.state.theme {
            ResolvedTheme::Dark => dark,
            ResolvedTheme::Light => light,
        }
    } else {
        DynamicMusicPalette::default_for_theme(rt.state.theme)
    }
}

fn pick_weather_palette(rt: &UiRuntime) -> DynamicWeatherPalette {
    let cond = rt
        .state
        .weather
        .as_ref()
        .map(|w| w.condition)
        .unwrap_or(WeatherCondition::PartlyCloudyDay);
    DynamicWeatherPalette::for_condition(cond, rt.state.theme)
}

fn sync_audio_viz(rt: &mut UiRuntime) {
    let music_playing =
        rt.state.media.active && rt.state.media.status == PlaybackStatus::Playing;
    let music_open = rt.active_flyout == Some(WidgetKind::Music);
    let custom_eq = rt.state.config.music.eq_audio_source.starts_with("app:");
    let any_music_visible = rt.state.layout.music.visible
        || rt.secondary_widgets.iter().any(|s| s.layout.music.visible);
    let want_active = !rt.state.smoke_test
        && (music_open || ((music_playing || custom_eq) && any_music_visible));
    rt.audio_viz.set_active(want_active);
}

fn sync_vsync_pacer(rt: &mut UiRuntime) {
    sync_audio_viz(rt);
    let now = Instant::now();
    let music_playing = rt.state.media.active && rt.state.media.status == PlaybackStatus::Playing;
    let lyric_anim = rt.state.layout.music.visible
        && music_playing
        && rt.state.config.music.show_lyrics_on_taskbar
        && (rt.last_lyric_overflow || rt.lyric_transition.is_animating(now));
    let viz_taskbar_anim = rt.state.layout.music.visible
        && music_playing
        && !rt.state.smoke_test
        && rt.music_surface.size_dip().0 >= 145.0;
    let widget_motion_anim = (rt.state.layout.weather.visible && rt.weather_motion.is_animating())
        || (rt.state.layout.music.visible && rt.music_motion.is_animating());

    let weather_anim = rt.active_flyout == Some(WidgetKind::Weather)
        && (rt.dirty_weather_flyout
            || rt.weather_fx_active
            || rt.weather_scroll_settling
            || rt.weather_flyout_state.is_transitioning()
            || rt.weather_flyout_state.is_animating(now));
    let music_flyout_anim = rt.active_flyout == Some(WidgetKind::Music)
        && (rt.dirty_music_flyout
            || rt.music_scroll_settling
            || rt.music_flyout_state.is_animating(now)
            || rt.music_flyout_state.scrubbing
            || rt.music_flyout_state.volume_scrubbing
            || music_playing
            || rt.color_fade_active
            || rt.art_crossfade.is_animating());
    let need_vsync = !rt.state.smoke_test
        && (weather_anim
            || music_flyout_anim
            || widget_motion_anim
            || rt.dirty_weather_widget
            || rt.dirty_music_widget
            || rt.color_fade_active
            || rt.weather_color_fade_active
            || rt.art_crossfade.is_animating()
            || lyric_anim
            || viz_taskbar_anim);

    if need_vsync && !rt.vsync_running {
        rt.last_vsync_frame = Some(now);
    } else if !need_vsync {
        rt.last_vsync_frame = None;
    }
    rt.vsync_running = need_vsync;
    rt.vsync.set_active(need_vsync);
}

fn trigger_music_palette_fade(rt: &mut UiRuntime, target: DynamicMusicPalette) {
    rt.music_palette_transition.set_target(target, Instant::now());
    rt.color_fade_active = true;
    sync_vsync_pacer(rt);
}

fn trigger_weather_palette_fade(rt: &mut UiRuntime, target: DynamicWeatherPalette) {
    rt.weather_palette_transition.set_target(target, Instant::now());
    rt.weather_color_fade_active = true;
    sync_vsync_pacer(rt);
}

fn stop_color_fade_if_done(rt: &mut UiRuntime) {
    let now = Instant::now();
    let mut changed = false;
    if rt.color_fade_active && !rt.music_palette_transition.is_active(now) {
        rt.color_fade_active = false;
        changed = true;
    }
    if rt.weather_color_fade_active && !rt.weather_palette_transition.is_active(now) {
        rt.weather_color_fade_active = false;
        changed = true;
    }
    if changed {
        sync_vsync_pacer(rt);
    }
}

fn sync_lyrics_timer(rt: &mut UiRuntime) {
    let should_run = rt.state.media.active
        && rt.state.media.status == PlaybackStatus::Playing
        && rt.state.config.music.show_lyrics_on_taskbar
        && rt.state.layout.music.visible
        && rt.state.lyrics.has_synced_for(&rt.state.media.thumbnail_key);

    // Low-frequency boundary detector only; active transitions & marquees ride hardware VSync!
    if should_run && !rt.lyrics_timer_active {
        unsafe {
            let _ = SetTimer(rt.host_hwnd, TIMER_LYRICS_TICK, 100, None);
        }
        rt.lyrics_timer_active = true;
        rt.lyrics_tick_fast = false;
    } else if !should_run && rt.lyrics_timer_active {
        unsafe {
            let _ = KillTimer(rt.host_hwnd, TIMER_LYRICS_TICK);
        }
        rt.lyrics_timer_active = false;
        rt.lyrics_tick_fast = false;
    }
    sync_vsync_pacer(rt);
}

fn sync_flyout_timer(rt: &mut UiRuntime) {
    // Low-frequency 5Hz progress/lyric beat when Music Flyout is open & playing;
    // hover, scrub, scroll, and lyric pill glide run at full hardware VSync!
    let music_playing = rt.state.media.active && rt.state.media.status == PlaybackStatus::Playing;
    let want_timer =
        rt.active_flyout == Some(WidgetKind::Music) && music_playing && !rt.state.smoke_test;
    if want_timer && !rt.flyout_timer_active {
        unsafe {
            let _ = SetTimer(rt.music_flyout_hwnd, TIMER_FLYOUT_TICK, 200, None);
        }
        rt.flyout_timer_active = true;
    } else if !want_timer && rt.flyout_timer_active {
        unsafe {
            let _ = KillTimer(rt.music_flyout_hwnd, TIMER_FLYOUT_TICK);
        }
        rt.flyout_timer_active = false;
    }
    sync_vsync_pacer(rt);
}

fn sync_weather_fx_timer(rt: &mut UiRuntime) {
    let should_run = rt.active_flyout == Some(WidgetKind::Weather) && !rt.state.smoke_test;
    rt.weather_fx_active = should_run;
    sync_vsync_pacer(rt);
}

fn start_weather_fx_now(rt: &mut UiRuntime) {
    if rt.active_flyout == Some(WidgetKind::Weather) && !rt.state.smoke_test {
        rt.weather_fx_active = true;
        sync_vsync_pacer(rt);
    }
}

fn sync_autohide_timer(rt: &mut UiRuntime) {
    let should_run = rt.state.layout.auto_hide_enabled;
    if should_run && !rt.autohide_timer_active {
        unsafe {
            let _ = SetTimer(rt.host_hwnd, TIMER_AUTOHIDE_POLL, 500, None);
        }
        rt.autohide_timer_active = true;
    } else if !should_run && rt.autohide_timer_active {
        unsafe {
            let _ = KillTimer(rt.host_hwnd, TIMER_AUTOHIDE_POLL);
        }
        rt.autohide_timer_active = false;
    }
}

#[allow(dead_code)]
fn request_weather_scene_decode(rt: &mut UiRuntime, condition: WeatherCondition) {
    if rt.weather_scene_cache.has_scene(condition)
        || rt.pending_scene_condition == Some(condition)
    {
        return;
    }
    rt.pending_scene_condition = Some(condition);
    let notify_hwnd = rt.host_hwnd.0 as isize;
    rt.tokio_handle.spawn_blocking(move || match decode_weather_scene_cpu(condition) {
        Ok(decoded) => {
            if let Some(slot) = PENDING_WEATHER_SCENE.get() {
                if let Ok(mut g) = slot.lock() {
                    *g = Some(decoded);
                }
            }
            unsafe {
                let _ = PostMessageW(
                    HWND(notify_hwnd as *mut _),
                    WM_APP_WEATHER_SCENE_READY,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
        Err(e) => warn!("Async weather scene decode failed for {condition:?}: {e:#}"),
    });
}

fn rerender_flyout(rt: &mut UiRuntime, kind: WidgetKind) {
    rerender_flyout_dt_opt(rt, kind, 0.0, true);
}

fn rerender_flyout_dt_opt(rt: &mut UiRuntime, kind: WidgetKind, dt_secs: f32, commit: bool) {
    match kind {
        WidgetKind::Music => {
            rt.dirty_music_flyout = false;
            let mp = rt.music_palette_transition.current(Instant::now());
            let viz = rt.audio_viz.snapshot();
            let fade = rt.art_crossfade.value;
            let art = rt
                .album_art_cache
                .as_ref()
                .filter(|_| rt.state.media.active)
                .map(|(_, b)| b);
            let prev_art = rt.prev_album_art.as_ref().filter(|_| rt.state.media.active && fade < 0.999);
            let anim_secs = rt.weather_fx_started.elapsed().as_secs_f32();
            match render_music_flyout_opt(
                &rt.gfx,
                &rt.music_flyout_surface,
                &rt.state,
                &mut rt.music_flyout_state,
                art,
                prev_art,
                fade,
                rt.music_flyout_backdrop,
                &mp,
                viz,
                anim_secs,
                dt_secs,
                commit,
            ) {
                Ok(settling) => rt.music_scroll_settling = settling,
                Err(e) => error!("Music flyout render failed: {e:#}"),
            }
        }
        WidgetKind::Weather => {
            rt.dirty_weather_flyout = false;
            let anim_secs = rt.weather_fx_started.elapsed().as_secs_f32();
            match render_weather_flyout_opt(
                &rt.gfx,
                &rt.weather_flyout_surface,
                &rt.state,
                &mut rt.weather_flyout_state,
                &mut rt.weather_scene_cache,
                rt.weather_flyout_backdrop,
                anim_secs,
                dt_secs,
                commit,
            ) {
                Ok(settling) => rt.weather_scroll_settling = settling,
                Err(e) => error!("Weather flyout render failed: {e:#}"),
            }
        }
    }
}

fn flyout_rect_for(rt: &UiRuntime, kind: WidgetKind) -> Rect {
    let (anchor, monitor_rect, dpi) = match rt.active_flyout_monitor.and_then(|i| rt.secondary_widgets.get(i)) {
        Some(sec) => match kind {
            WidgetKind::Weather => (sec.layout.weather.rect, sec.monitor_rect, sec.layout.weather.dpi.max(96)),
            WidgetKind::Music => (sec.layout.music.rect, sec.monitor_rect, sec.layout.music.dpi.max(96)),
        },
        None => match kind {
            WidgetKind::Weather => (rt.state.layout.weather.rect, rt.last_monitor_rect, rt.state.layout.weather.dpi.max(96)),
            WidgetKind::Music => (rt.state.layout.music.rect, rt.last_monitor_rect, rt.state.layout.music.dpi.max(96)),
        },
    };
    match kind {
        WidgetKind::Weather => compute_flyout_rect(
            anchor,
            monitor_rect,
            WEATHER_FLYOUT_W_DIP,
            WEATHER_FLYOUT_H_DIP,
            dpi,
        ),
        WidgetKind::Music => compute_flyout_rect(
            anchor,
            monitor_rect,
            MUSIC_FLYOUT_W_DIP,
            MUSIC_FLYOUT_H_DIP,
            dpi,
        ),
    }
}

fn flyout_pivot_px(surface: &WidgetSurface, dpi: u32, opens_above: bool) -> (f32, f32) {
    let (w, h) = surface.size_px();
    let pad_px = FLYOUT_SHADOW_PAD_DIP * (dpi.max(96) as f32 / 96.0);
    let px = w as f32 * 0.5;
    let py = if opens_above {
        (h as f32 - pad_px).max(0.0)
    } else {
        pad_px
    };
    (px, py)
}

fn close_active_flyout_instant(rt: &mut UiRuntime, record_debounce: bool) {
    unsafe {
        let _ = KillTimer(rt.host_hwnd, TIMER_FLYOUT_HIDE_WEATHER);
        let _ = KillTimer(rt.host_hwnd, TIMER_FLYOUT_HIDE_MUSIC);
    }
    let morph_prev = rt.morphing_out.take();
    let active_prev = rt.active_flyout.take();
    let hide_one = |rt: &mut UiRuntime, kind: WidgetKind| {
        match kind {
            WidgetKind::Music => {
                rt.music_flyout_state.hovered_action = None;
                rt.music_flyout_state.pressed_action = None;
                rt.music_flyout_state.scrubbing = false;
                rt.music_flyout_state.volume_scrubbing = false;
                rt.music_flyout_state.hover_bar_frac = None;
                hide_flyout_window(rt.music_flyout_hwnd);
                let (px, py) = flyout_pivot_px(
                    &rt.music_flyout_surface,
                    rt.state.layout.music.dpi,
                    rt.music_flyout_anim.opens_above,
                );
                let _ = rt.music_flyout_surface.set_compositor_transform(
                    &rt.gfx.dcomp_device,
                    1.0,
                    1.0,
                    px,
                    py,
                    0.0,
                );
                rt.music_flyout_anim.snap_hidden();
            }
            WidgetKind::Weather => {
                rt.weather_flyout_state.reset_to_overview();
                rt.weather_scroll_settling = false;
                hide_flyout_window(rt.weather_flyout_hwnd);
                let (px, py) = flyout_pivot_px(
                    &rt.weather_flyout_surface,
                    rt.state.layout.weather.dpi,
                    rt.weather_flyout_anim.opens_above,
                );
                let _ = rt.weather_flyout_surface.set_compositor_transform(
                    &rt.gfx.dcomp_device,
                    1.0,
                    1.0,
                    px,
                    py,
                    0.0,
                );
                rt.weather_flyout_anim.snap_hidden();
            }
        }
    };
    if let Some(m) = morph_prev {
        hide_one(rt, m);
    }
    if let Some(kind) = active_prev {
        if morph_prev != Some(kind) {
            hide_one(rt, kind);
        }
        if record_debounce {
            let closed_rect = flyout_rect_for(rt, kind);
            rt.last_flyout_closed = Some((kind, closed_rect, Instant::now()));
        }
        if rt.state.layout.widgets_adjacent {
            rt.dirty_weather_widget = true;
            rt.dirty_music_widget = true;
        }
    }
    sync_flyout_timer(rt);
    sync_weather_fx_timer(rt);
}

fn close_active_flyout(rt: &mut UiRuntime, record_debounce: bool) {
    if rt.state.smoke_test {
        close_active_flyout_instant(rt, record_debounce);
        return;
    }
    if let Some(kind) = rt.active_flyout.take() {
        let now = Instant::now();
        let closed_rect = flyout_rect_for(rt, kind);
        let (dpi, opens_above, timer_id) = match kind {
            WidgetKind::Music => {
                rt.music_flyout_state.hovered_action = None;
                rt.music_flyout_state.pressed_action = None;
                rt.music_flyout_state.scrubbing = false;
                rt.music_flyout_state.volume_scrubbing = false;
                rt.music_flyout_state.hover_bar_frac = None;
                (
                    rt.state.layout.music.dpi.max(96),
                    rt.music_flyout_anim.opens_above,
                    TIMER_FLYOUT_HIDE_MUSIC,
                )
            }
            WidgetKind::Weather => {
                rt.weather_flyout_state.hovered_action = None;
                rt.weather_flyout_state.pressed_action = None;
                rt.weather_flyout_state.cursor_pos = None;
                rt.weather_flyout_state.dragging_hourly = None;
                (
                    rt.state.layout.weather.dpi.max(96),
                    rt.weather_flyout_anim.opens_above,
                    TIMER_FLYOUT_HIDE_WEATHER,
                )
            }
        };
        let scale_dpi = dpi as f32 / 96.0;
        let dir = if opens_above { 1.0 } else { -1.0 };
        let surface = match kind {
            WidgetKind::Music => &rt.music_flyout_surface,
            WidgetKind::Weather => &rt.weather_flyout_surface,
        };
        let (px, py) = flyout_pivot_px(surface, dpi, opens_above);
        rt.morphing_out = Some(kind);
        let _ = surface.animate_compositor_popup(
            &rt.gfx.dcomp_device,
            1.0,
            0.0,
            1.0,
            0.92,
            px,
            py,
            0.0,
            12.0 * scale_dpi * dir,
            0.14,
            false,
        );
        unsafe {
            let _ = SetTimer(rt.host_hwnd, timer_id, 155, None);
        }
        if record_debounce {
            rt.last_flyout_closed = Some((kind, closed_rect, now));
        }
        if rt.state.layout.widgets_adjacent {
            rt.dirty_weather_widget = true;
            rt.dirty_music_widget = true;
        }
        sync_flyout_timer(rt);
        sync_weather_fx_timer(rt);
    }
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() as f64 - 1.0) * p.clamp(0.0, 1.0)).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn log_bench_vsync(rt: &mut UiRuntime) {
    let tag = rt.bench_phase_tag;
    rt.bench_phase_tag = "";
    let frames = rt.bench_paint_ms.len();
    let mut deltas = rt.bench_deltas_ms.clone();
    deltas.sort_by(|a, b| a.total_cmp(b));
    let mut paints = rt.bench_paint_ms.clone();
    paints.sort_by(|a, b| a.total_cmp(b));

    let avg_d = if deltas.is_empty() {
        0.0
    } else {
        deltas.iter().sum::<f64>() / deltas.len() as f64
    };
    let p50_d = percentile(&deltas, 0.50);
    let p95_d = percentile(&deltas, 0.95);
    let p99_d = percentile(&deltas, 0.99);
    let max_d = deltas.last().copied().unwrap_or(0.0);
    let stutter_frames = deltas.iter().filter(|&&d| d > 16.7).count();

    let avg_p = if paints.is_empty() {
        0.0
    } else {
        paints.iter().sum::<f64>() / paints.len() as f64
    };
    let p95_p = percentile(&paints, 0.95);
    let max_p = paints.last().copied().unwrap_or(0.0);
    let fps = if avg_d > 0.0 { 1000.0 / avg_d } else { 0.0 };

    let wc = rt.weather_flyout_surface.cache.borrow().stats();
    let mc = rt.music_flyout_surface.cache.borrow().stats();
    let tc = rt.weather_surface.cache.borrow().stats();
    let mtc = rt.music_surface.cache.borrow().stats();
    let hits = wc.hits + mc.hits + tc.hits + mtc.hits;
    let misses = wc.misses + mc.misses + tc.misses + mtc.misses;
    let evictions = wc.evictions + mc.evictions + tc.evictions + mtc.evictions;

    info!(
        phase = tag,
        frames,
        avg_d_ms = format_args!("{avg_d:.2}"),
        p50_d_ms = format_args!("{p50_d:.2}"),
        p95_d_ms = format_args!("{p95_d:.2}"),
        p99_d_ms = format_args!("{p99_d:.2}"),
        max_d_ms = format_args!("{max_d:.2}"),
        stutter_frames,
        avg_p_ms = format_args!("{avg_p:.2}"),
        p95_p_ms = format_args!("{p95_p:.2}"),
        max_p_ms = format_args!("{max_p:.2}"),
        effective_fps = format_args!("{fps:.1}"),
        cache_hits = hits,
        cache_misses = misses,
        cache_evictions = evictions,
        "BENCH vsync_loop"
    );
}

fn reset_bench_caches(rt: &UiRuntime) {
    rt.weather_flyout_surface.cache.borrow_mut().reset_stats();
    rt.music_flyout_surface.cache.borrow_mut().reset_stats();
    rt.weather_surface.cache.borrow_mut().reset_stats();
    rt.music_surface.cache.borrow_mut().reset_stats();
}

fn open_flyout(rt: &mut UiRuntime, kind: WidgetKind) {
    let t_total = Instant::now();
    let prev_open = rt.active_flyout.filter(|&p| p != kind);
    if prev_open.is_none() {
        close_active_flyout_instant(rt, false);
    } else if let Some(prev_kind) = prev_open {
        // Cancel any stale hide timer on the outgoing flyout before starting cross-morph.
        unsafe {
            match prev_kind {
                WidgetKind::Weather => {
                    let _ = KillTimer(rt.host_hwnd, TIMER_FLYOUT_HIDE_WEATHER);
                }
                WidgetKind::Music => {
                    let _ = KillTimer(rt.host_hwnd, TIMER_FLYOUT_HIDE_MUSIC);
                }
            }
        }
    }

    let (hwnd, anchor, monitor_rect, dpi, w_dip, h_dip) = match rt.active_flyout_monitor.and_then(|i| rt.secondary_widgets.get(i)) {
        Some(sec) => match kind {
            WidgetKind::Weather => (
                rt.weather_flyout_hwnd,
                sec.layout.weather.rect,
                sec.monitor_rect,
                sec.layout.weather.dpi.max(96),
                WEATHER_FLYOUT_W_DIP,
                WEATHER_FLYOUT_H_DIP,
            ),
            WidgetKind::Music => (
                rt.music_flyout_hwnd,
                sec.layout.music.rect,
                sec.monitor_rect,
                sec.layout.music.dpi.max(96),
                MUSIC_FLYOUT_W_DIP,
                MUSIC_FLYOUT_H_DIP,
            ),
        },
        None => match kind {
            WidgetKind::Weather => (
                rt.weather_flyout_hwnd,
                rt.state.layout.weather.rect,
                rt.last_monitor_rect,
                rt.state.layout.weather.dpi.max(96),
                WEATHER_FLYOUT_W_DIP,
                WEATHER_FLYOUT_H_DIP,
            ),
            WidgetKind::Music => (
                rt.music_flyout_hwnd,
                rt.state.layout.music.rect,
                rt.last_monitor_rect,
                rt.state.layout.music.dpi.max(96),
                MUSIC_FLYOUT_W_DIP,
                MUSIC_FLYOUT_H_DIP,
            ),
        },
    };

    let flyout_rect = compute_flyout_rect(anchor, monitor_rect, w_dip, h_dip, dpi);
    let win_rect = expand_flyout_window_rect(flyout_rect, dpi);
    let opens_above = flyout_rect.bottom <= anchor.top;
    let scale_dpi = dpi as f32 / 96.0;
    let dir = if opens_above { 1.0 } else { -1.0 };

    unsafe {
        match kind {
            WidgetKind::Weather => {
                let _ = KillTimer(rt.host_hwnd, TIMER_FLYOUT_HIDE_WEATHER);
            }
            WidgetKind::Music => {
                let _ = KillTimer(rt.host_hwnd, TIMER_FLYOUT_HIDE_MUSIC);
            }
        }
    }

    let now = Instant::now();
    let t_resize = Instant::now();
    match kind {
        WidgetKind::Weather => {
            rt.weather_fx_started = now;
            rt.weather_flyout_anim.opens_above = opens_above;
            if let Err(e) = rt.weather_flyout_surface.resize(
                win_rect.width().max(1) as u32,
                win_rect.height().max(1) as u32,
                dpi,
            ) {
                error!("Weather flyout resize failed: {e:#}");
            }
        }
        WidgetKind::Music => {
            rt.music_flyout_anim.opens_above = opens_above;
            if let Err(e) = rt.music_flyout_surface.resize(
                win_rect.width().max(1) as u32,
                win_rect.height().max(1) as u32,
                dpi,
            ) {
                error!("Music flyout resize failed: {e:#}");
            }
        }
    }
    let resize_ms = t_resize.elapsed().as_secs_f64() * 1000.0;

    let (pivot_x, pivot_y) = match kind {
        WidgetKind::Weather => flyout_pivot_px(&rt.weather_flyout_surface, dpi, opens_above),
        WidgetKind::Music => flyout_pivot_px(&rt.music_flyout_surface, dpi, opens_above),
    };

    let t_render = Instant::now();
    rt.active_flyout = Some(kind);
    rerender_flyout_dt_opt(rt, kind, 0.0, false);
    let render_ms = t_render.elapsed().as_secs_f64() * 1000.0;

    let t_show = Instant::now();
    if rt.state.smoke_test {
        let surface = match kind {
            WidgetKind::Weather => &rt.weather_flyout_surface,
            WidgetKind::Music => &rt.music_flyout_surface,
        };
        let _ = surface.set_compositor_transform(
            &rt.gfx.dcomp_device,
            1.0,
            1.0,
            pivot_x,
            pivot_y,
            0.0,
        );
        let _ = rt.gfx.commit_dcomp();
        show_flyout_window(hwnd, win_rect);
    } else if let Some(prev_kind) = prev_open {
        // Dynamic Island cross-morph directly inside dwm.exe (single batched Commit).
        let prev_rect = flyout_rect_for(rt, prev_kind);
        let prev_cx = prev_rect.left + prev_rect.width() / 2;
        let next_cx = flyout_rect.left + flyout_rect.width() / 2;
        let morph_dx_sign = if next_cx >= prev_cx { 1.0 } else { -1.0 };

        let (prev_dpi, prev_opens_above, prev_timer_id, prev_surface) = match prev_kind {
            WidgetKind::Weather => (
                rt.state.layout.weather.dpi.max(96),
                rt.weather_flyout_anim.opens_above,
                TIMER_FLYOUT_HIDE_WEATHER,
                &rt.weather_flyout_surface,
            ),
            WidgetKind::Music => (
                rt.state.layout.music.dpi.max(96),
                rt.music_flyout_anim.opens_above,
                TIMER_FLYOUT_HIDE_MUSIC,
                &rt.music_flyout_surface,
            ),
        };
        let prev_scale_dpi = prev_dpi as f32 / 96.0;
        let prev_dir = if prev_opens_above { 1.0 } else { -1.0 };
        let (prev_px, prev_py) = flyout_pivot_px(prev_surface, prev_dpi, prev_opens_above);

        // Set morphing_out BEFORE show_flyout_window so synchronous WM_ACTIVATE(WA_INACTIVE)
        // on the outgoing HWND won't abort the cross-morph.
        rt.morphing_out = Some(prev_kind);
        let _ = prev_surface.animate_compositor_morph_opt(
            &rt.gfx.dcomp_device,
            1.0,
            0.0,
            1.0,
            0.88,
            1.0,
            0.92,
            prev_px,
            prev_py,
            0.0,
            morph_dx_sign * 22.0 * prev_scale_dpi,
            0.0,
            8.0 * prev_scale_dpi * prev_dir,
            SpringConfig::snappy(),
            0.14,
            0.24,
            false,
        );
        unsafe {
            let _ = SetTimer(rt.host_hwnd, prev_timer_id, 240, None);
        }

        let in_surface = match kind {
            WidgetKind::Weather => &rt.weather_flyout_surface,
            WidgetKind::Music => &rt.music_flyout_surface,
        };
        let _ = in_surface.animate_compositor_morph_opt(
            &rt.gfx.dcomp_device,
            0.0,
            1.0,
            0.88,
            1.0,
            0.92,
            1.0,
            pivot_x,
            pivot_y,
            -morph_dx_sign * 22.0 * scale_dpi,
            0.0,
            14.0 * scale_dpi * dir,
            0.0,
            SpringConfig::popup_open(),
            0.14,
            0.50,
            false,
        );
        let _ = rt.gfx.commit_dcomp();
        show_flyout_window(hwnd, win_rect);
    } else {
        // Fresh GPU hardware spring open directly inside dwm.exe (zero SetWindowPos jitter).
        let surface = match kind {
            WidgetKind::Weather => &rt.weather_flyout_surface,
            WidgetKind::Music => &rt.music_flyout_surface,
        };
        let _ = surface.animate_compositor_spring_opt(
            &rt.gfx.dcomp_device,
            0.0,
            1.0,
            0.88,
            1.0,
            pivot_x,
            pivot_y,
            18.0 * scale_dpi * dir,
            0.0,
            SpringConfig::popup_open(),
            false,
        );
        let _ = rt.gfx.commit_dcomp();
        show_flyout_window(hwnd, win_rect);
    }
    if kind == WidgetKind::Weather && !rt.state.smoke_test {
        rt.weather_fx_started = Instant::now();
        rt.weather_fx_active = true;
    }
    let show_ms = t_show.elapsed().as_secs_f64() * 1000.0;
    let total_ms = t_total.elapsed().as_secs_f64() * 1000.0;
    if rt.bench_active {
        info!(
            ?kind,
            resize_ms = format_args!("{resize_ms:.2}"),
            render_ms = format_args!("{render_ms:.2}"),
            show_ms = format_args!("{show_ms:.2}"),
            total_ms = format_args!("{total_ms:.2}"),
            "BENCH open_flyout"
        );
    }
    if rt.state.layout.widgets_adjacent {
        rt.dirty_weather_widget = true;
        rt.dirty_music_widget = true;
    }
    sync_flyout_timer(rt);
    sync_weather_fx_timer(rt);
}

fn toggle_flyout(rt: &mut UiRuntime, kind: WidgetKind, monitor_idx: Option<usize>) {
    if rt.active_flyout == Some(kind) && rt.active_flyout_monitor == monitor_idx {
        close_active_flyout(rt, true);
        return;
    }
    if let Some((closed_kind, _, when)) = rt.last_flyout_closed {
        if closed_kind == kind && rt.active_flyout_monitor == monitor_idx && when.elapsed() < Duration::from_millis(220) {
            return;
        }
    }
    rt.active_flyout_monitor = monitor_idx;
    open_flyout(rt, kind);
}

fn run_smoke_test_flyouts(rt: &mut UiRuntime) {
    if !rt.state.smoke_test || rt.smoke_tested_flyouts {
        return;
    }
    rt.smoke_tested_flyouts = true;

    open_flyout(rt, WidgetKind::Weather);
    let detail_screens = [
        WeatherScreen::DailyForecast,
        WeatherScreen::Precipitation,
        WeatherScreen::Wind,
        WeatherScreen::AirQuality,
        WeatherScreen::Humidity,
        WeatherScreen::SunriseSunset,
        WeatherScreen::UvIndex,
        WeatherScreen::Pressure,
    ];
    for scr in detail_screens {
        rt.weather_flyout_state.screen = scr;
        rt.weather_flyout_state.slide_progress = 1.0;
        rerender_flyout(rt, WidgetKind::Weather);
    }
    rt.weather_flyout_state.reset_to_overview();
    info!(
        backdrop = rt.weather_flyout_backdrop,
        detail_views_rendered = detail_screens.len(),
        "Smoke test opened and rendered Weather flyout + all 8 detail views"
    );
    close_active_flyout(rt, false);

    open_flyout(rt, WidgetKind::Music);
    info!(
        backdrop = rt.music_flyout_backdrop,
        "Smoke test opened and rendered Music flyout"
    );
    close_active_flyout(rt, false);

    open_settings_window(rt);
    rt.smoke_tested_settings = rt.settings_host.is_some();
    info!(
        webview_created = rt.settings_host.is_some(),
        tray_ready = rt.tray_icon.is_some(),
        "Smoke test opened WebView2 Settings window and will now destroy it"
    );
    close_settings_window(rt);

    let tb_hwnd = HWND(rt.state.layout.taskbar_hwnd as *mut _);
    let weather_parent = get_window_parent(rt.weather_hwnd);
    let music_parent = get_window_parent(rt.music_hwnd);
    let weather_embedded = is_valid_window(rt.weather_hwnd) && weather_parent == tb_hwnd;
    let music_embedded = is_valid_window(rt.music_hwnd) && music_parent == tb_hwnd;
    let weather_above_bridge = ensure_child_above_xaml_bridge(rt.weather_hwnd, tb_hwnd);
    let music_above_bridge = ensure_child_above_xaml_bridge(rt.music_hwnd, tb_hwnd);
    info!(
        tb_hwnd = ?tb_hwnd,
        weather_parent = ?weather_parent,
        music_parent = ?music_parent,
        weather_embedded,
        music_embedded,
        weather_above_bridge,
        music_above_bridge,
        "Smoke test verified native Shell_TrayWnd child embedding"
    );
}

fn own_hwnd_list(rt: &UiRuntime) -> Vec<isize> {
    let mut list = vec![
        rt.weather_hwnd.0 as isize,
        rt.music_hwnd.0 as isize,
        rt.weather_flyout_hwnd.0 as isize,
        rt.music_flyout_hwnd.0 as isize,
    ];
    for sec in &rt.secondary_widgets {
        list.push(sec.weather_hwnd.0 as isize);
        list.push(sec.music_hwnd.0 as isize);
    }
    if let Some(host) = rt.settings_host.as_ref() {
        list.push(host.hwnd.0 as isize);
    }
    list
}

fn update_inspector_own_hwnds(rt: &UiRuntime) {
    rt.inspector.update_own_hwnds(own_hwnd_list(rt));
}

fn apply_widget_opacity(rt: &mut UiRuntime) {
    // Compositor visual opacity MUST stay at 1.0 so text, icons, EQ, and album art remain crisp.
    // Background opacity is painted directly in `taskbar_view.rs` via `config.general.opacity`.
    let _ = rt
        .weather_surface
        .set_compositor_transform(&rt.gfx.dcomp_device, 1.0, 1.0, 0.0, 0.0, 0.0);
    let _ = rt
        .music_surface
        .set_compositor_transform(&rt.gfx.dcomp_device, 1.0, 1.0, 0.0, 0.0, 0.0);
    for sec in &rt.secondary_widgets {
        let _ = sec
            .weather_surface
            .set_compositor_transform(&rt.gfx.dcomp_device, 1.0, 1.0, 0.0, 0.0, 0.0);
        let _ = sec
            .music_surface
            .set_compositor_transform(&rt.gfx.dcomp_device, 1.0, 1.0, 0.0, 0.0, 0.0);
    }
    rt.dirty_weather_widget = true;
    rt.dirty_music_widget = true;
}

fn build_settings_payload(rt: &UiRuntime) -> SettingsStatePayload {
    let now = Instant::now();
    let (weather_temp, weather_city, weather_condition) = match rt.state.weather.as_ref() {
        Some(w) => (
            w.format_short_temp(),
            w.city_name.clone(),
            format!("{:?}", w.condition),
        ),
        None => (
            "--°".to_string(),
            rt.state.config.weather.city.clone(),
            "PartlyCloudyDay".to_string(),
        ),
    };
    let active_lyric = rt.state.current_active_lyric().map(|(_, text, _)| text);
    let (ar, ag, ab) = rt.state.windows_accent;
    let accent_hex = format!(
        "#{:02X}{:02X}{:02X}",
        (ar.clamp(0.0, 1.0) * 255.0).round() as u8,
        (ag.clamp(0.0, 1.0) * 255.0).round() as u8,
        (ab.clamp(0.0, 1.0) * 255.0).round() as u8,
    );
    let lyrics_cache_path = lyrics_cache_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_default();

    let wp = rt.weather_palette_transition.current(now);
    let mp = rt.music_palette_transition.current(now);
    let taskbar_alignment = match rt.last_snapshot.as_ref().map(|s| s.alignment) {
        Some(TaskbarAlignment::Left) => "left",
        _ => "center",
    };
    let weather_first_when_adjacent =
        rt.state.layout.weather_adjacency == AdjacencySide::RightNeighbor;

    let backdrop_supported = rt
        .settings_host
        .as_ref()
        .map(|h| h.backdrop_supported)
        .unwrap_or(false);

    SettingsStatePayload {
        config: rt.state.config.clone(),
        resolved_theme: theme_as_str(rt.state.theme),
        backdrop_supported,
        move_mode: rt.state.move_mode,
        accent_rgb: [ar, ag, ab],
        version: env!("CARGO_PKG_VERSION"),
        config_path: rt.state.config_path.display().to_string(),
        lyrics_cache_path,
        locating: rt.settings_locating,
        location_error: rt.settings_location_error.clone(),
        city_suggestions: rt.settings_city_suggestions.clone(),
        city_search_loading: rt.settings_city_search_loading,
        available_media_apps: rt.state.media.available_apps.clone(),
        available_audio_apps: rt.audio_viz.available_audio_apps(),
        update: rt.update_state.clone(),
        weather_is_default_advanced: rt.state.config.is_weather_advanced_default(),
        music_is_default_advanced: rt.state.config.is_music_advanced_default(),
        has_saved_weather_custom: rt.state.config.saved_weather_custom.is_some(),
        has_saved_music_custom: rt.state.config.saved_music_custom.is_some(),
        preview: LivePreviewSnapshot {
            weather_temp,
            weather_city,
            weather_condition,
            weather_bg_css: color_to_css_rgba(wp.bg_tint),
            weather_hover_css: color_to_css_rgba(wp.hover_tint),
            weather_border_css: color_to_css_rgba(wp.border_tint),
            weather_accent_css: color_to_css_rgba(wp.accent),
            spotify_active: rt.state.media.active,
            spotify_playing: rt.state.media.active
                && rt.state.media.status == PlaybackStatus::Playing,
            track_title: rt.state.media.title.clone(),
            track_artist: rt.state.media.artist.clone(),
            active_lyric,
            album_art_data_url: rt.album_art_data_url.clone(),
            music_bg_css: color_to_css_rgba(mp.bg_tint),
            music_hover_css: color_to_css_rgba(mp.hover_tint),
            music_border_css: color_to_css_rgba(mp.border_tint),
            music_accent_css: color_to_css_rgba(mp.accent),
            widgets_adjacent: rt.state.layout.widgets_adjacent,
            weather_first_when_adjacent,
            taskbar_alignment,
            accent_hex,
        },
    }
}

fn sync_settings_webview(rt: &mut UiRuntime) {
    sync_settings_webview_throttled(rt, true);
}

fn sync_settings_webview_throttled(rt: &mut UiRuntime, immediate: bool) {
    if rt.settings_host.is_none() {
        return;
    }
    let now = Instant::now();
    if !immediate {
        if let Some(last) = rt.last_settings_sync_at {
            if now.duration_since(last) < Duration::from_millis(33) {
                if !rt.settings_sync_pending {
                    rt.settings_sync_pending = true;
                    unsafe {
                        let _ = SetTimer(rt.host_hwnd, TIMER_SETTINGS_SYNC_THROTTLE, 35, None);
                    }
                }
                return;
            }
        }
    }
    if rt.settings_sync_pending {
        rt.settings_sync_pending = false;
        unsafe {
            let _ = KillTimer(rt.host_hwnd, TIMER_SETTINGS_SYNC_THROTTLE);
        }
    }
    let msg = SettingsServerMessage::State {
        payload: build_settings_payload(rt),
    };
    let Ok(json) = serde_json::to_string(&msg) else {
        return;
    };
    if json == rt.last_settings_sync_json {
        return;
    }
    rt.last_settings_sync_json = json.clone();
    rt.last_settings_sync_at = Some(now);
    if let Some(host) = rt.settings_host.as_ref() {
        host.push_raw_json(&json);
    }
}

fn reveal_settings_window_if_hidden(rt: &mut UiRuntime) {
    if let Some(host) = rt.settings_host.as_mut() {
        let focused = focus_settings_window(host.hwnd);
        if !host.shown {
            host.shown = true;
            unsafe {
                let _ = KillTimer(rt.host_hwnd, TIMER_SETTINGS_SHOW_FALLBACK);
            }
            diag::log_startup(&format!(
                "settings window revealed (hwnd={:?}, foreground={focused})",
                host.hwnd
            ));
        }
    }
}

fn open_settings_window(rt: &mut UiRuntime) {
    close_active_flyout(rt, false);
    if let Some(host) = rt.settings_host.as_ref() {
        let hwnd = host.hwnd;
        let _ = apply_settings_titlebar_theme(hwnd, rt.state.theme);
        let focused = focus_settings_window(hwnd);
        sync_settings_webview(rt);
        diag::log_startup(&format!(
            "re-focused existing settings window (hwnd={hwnd:?}, foreground={focused})"
        ));
        return;
    }

    let dpi = rt
        .state
        .layout
        .weather
        .dpi
        .max(rt.state.layout.music.dpi)
        .max(96);
    let title = i18n::settings_window_title(rt.state.config.general.language);
    let hwnd = match create_settings_window(rt.last_monitor_rect, dpi, title) {
        Ok(h) => h,
        Err(e) => {
            diag::log_error("Failed to create Settings window", &e);
            error!("Failed to create Settings window: {e:#}");
            if !rt.state.smoke_test && !rt.bench_active {
                show_error_message_box("Catget", &format!("Failed to create Settings window:\n{e:#}"));
            }
            return;
        }
    };
    let backdrop_supported = apply_settings_titlebar_theme(hwnd, rt.state.theme);

    // Show immediately in interactive mode while Start Menu foreground permission is fresh.
    // WM_ERASEBKGND paints exact theme background (#161618 / #F2F2F7) so there is zero white flash.
    let shown_early = if !rt.state.smoke_test && !rt.bench_active {
        let fg = focus_settings_window(hwnd);
        diag::log_startup(&format!(
            "created & pre-focused settings window (hwnd={hwnd:?}, foreground={fg})"
        ));
        true
    } else {
        false
    };

    let initial_state_json = serde_json::to_string(&SettingsServerMessage::State {
        payload: build_settings_payload(rt),
    })
    .unwrap_or_else(|_| "{}".to_string());
    let mut initial_payload = build_settings_payload(rt);
    initial_payload.backdrop_supported = backdrop_supported;
    let initial_payload_json = serde_json::to_string(&initial_payload)
        .unwrap_or_else(|_| "null".to_string());
    let notify_hwnd = rt.host_hwnd.0 as isize;
    match SettingsWebViewHost::open(hwnd, rt.state.theme, backdrop_supported, &initial_payload_json, move |body| {
        if let Some(slot) = PENDING_SETTINGS_IPC.get() {
            if let Ok(mut queue) = slot.lock() {
                queue.push(body);
            }
        }
        unsafe {
            let _ = PostMessageW(
                HWND(notify_hwnd as *mut _),
                WM_APP_SETTINGS_IPC,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }) {
        Ok(mut host) => {
            host.shown = shown_early;
            let (cw, ch) = get_client_size(hwnd);
            host.resize(cw, ch);
            rt.last_settings_sync_json = initial_state_json;
            rt.settings_host = Some(host);
            update_inspector_own_hwnds(rt);
            unsafe {
                let _ = SetTimer(rt.host_hwnd, TIMER_SETTINGS_SHOW_FALLBACK, 450, None);
            }
            // Flush any IPC messages that arrived during nested WebView2 init.
            let queued: Vec<String> = PENDING_SETTINGS_IPC
                .get()
                .and_then(|m| m.lock().ok().map(|mut q| std::mem::take(&mut *q)))
                .unwrap_or_default();
            for msg_json in queued {
                handle_settings_ipc_command(rt, &msg_json);
            }
            diag::log_startup("WebView2 Settings host initialized successfully");
            info!("Created lazy WebView2 Settings window");
        }
        Err(e) => {
            diag::log_error("Failed to open WebView2 Settings host", &e);
            error!("Failed to open WebView2 Settings host: {e:#}");
            destroy_settings_window(hwnd);
            if !rt.state.smoke_test && !rt.bench_active {
                show_error_message_box(
                    "Catget — Settings Error",
                    &format!("Could not open Settings (WebView2):\n{e:#}\n\nCheck %LOCALAPPDATA%\\catget\\startup.log"),
                );
            }
        }
    }
}

fn close_settings_window(rt: &mut UiRuntime) {
    unsafe {
        let _ = KillTimer(rt.host_hwnd, TIMER_SETTINGS_SHOW_FALLBACK);
        let _ = KillTimer(rt.host_hwnd, TIMER_SETTINGS_BOUNDS_NUDGE);
    }
    if let Some(host) = rt.settings_host.take() {
        let hwnd = host.hwnd;
        drop(host);
        destroy_settings_window(hwnd);
        rt.settings_city_suggestions.clear();
        rt.settings_city_search_loading = false;
        rt.settings_locating = false;
        rt.settings_location_error = None;
        rt.last_settings_sync_json.clear();
        rt.last_settings_sync_at = None;
        rt.settings_sync_pending = false;
        let _ = unsafe { KillTimer(rt.host_hwnd, TIMER_SETTINGS_SYNC_THROTTLE) };
        update_inspector_own_hwnds(rt);
        info!("Closed and destroyed WebView2 Settings window (0 MB idle)");
    }
}

fn handle_settings_ipc_command(rt: &mut UiRuntime, raw: &str) {
    let cmd: SettingsIpcCommand = match serde_json::from_str(raw) {
        Ok(c) => c,
        Err(e) => {
            warn!("Ignored invalid Settings IPC message: {e}");
            return;
        }
    };

    match cmd {
        SettingsIpcCommand::Ready => {
            if let Some(host) = rt.settings_host.as_mut() {
                let (cw, ch) = get_client_size(host.hwnd);
                host.reveal_and_resize(cw, ch);
            }
            rt.audio_viz.refresh_audio_apps();
            sync_settings_webview(rt);
            reveal_settings_window_if_hidden(rt);
            unsafe {
                let _ = SetTimer(rt.host_hwnd, TIMER_SETTINGS_BOUNDS_NUDGE, 100, None);
            }
        }
        SettingsIpcCommand::UpdateConfig { patch, commit } => {
            let outcome = apply_config_patch(&mut rt.state.config, &patch);
            if outcome.language_changed {
                if let Some(host) = rt.settings_host.as_ref() {
                    set_settings_window_title(
                        host.hwnd,
                        i18n::settings_window_title(rt.state.config.general.language),
                    );
                }
            }
            if !commit {
                if outcome.opacity_changed {
                    apply_widget_opacity(rt);
                }
                if outcome.inspector_changed || outcome.weather_visual_changed || outcome.music_changed || outcome.lyrics_changed {
                    let tb_hwnd = HWND(rt.state.layout.taskbar_hwnd as *mut _);
                    if let Some(snap) = rt.last_snapshot.clone() {
                        let layout = solve_widget_placements(&snap, &rt.state.config);
                        rt.state.layout = layout;
                        apply_embedded_widget_placement(rt.weather_hwnd, tb_hwnd, layout.weather);
                        if layout.weather.visible {
                            let _ = rt.weather_surface.resize(
                                layout.weather.rect.width().max(1) as u32,
                                layout.weather.rect.height().max(1) as u32,
                                layout.weather.dpi,
                            );
                        }
                        apply_embedded_widget_placement(rt.music_hwnd, tb_hwnd, layout.music);
                        if layout.music.visible {
                            let _ = rt.music_surface.resize(
                                layout.music.rect.width().max(1) as u32,
                                layout.music.rect.height().max(1) as u32,
                                layout.music.dpi,
                            );
                        }
                    }
                    rt.last_rendered_lyric_key = None;
                    rt.dirty_weather_widget = true;
                    rt.dirty_music_widget = true;
                    sync_vsync_pacer(rt);
                }
                sync_settings_webview_throttled(rt, false);
                return;
            }

            if outcome.any() {
                if outcome.media_source_changed {
                    rt.media_service.update_source(
                        rt.state.config.music.media_source_mode,
                        rt.state.config.music.media_app_filter.clone(),
                    );
                }
                if outcome.eq_source_changed {
                    rt.audio_viz
                        .set_eq_source(rt.state.config.music.eq_audio_source.clone());
                    sync_vsync_pacer(rt);
                }
                apply_config_live(
                    rt,
                    true,
                    outcome.weather_changed,
                    outcome.inspector_changed,
                );
            }
        }
        SettingsIpcCommand::ToggleMoveMode => toggle_move_mode(rt),
        SettingsIpcCommand::ResetLayout => {
            rt.state.config.weather.slot = WidgetSlot::AutoLeft;
            rt.state.config.weather.offset_x = 0;
            rt.state.config.weather.offset_y = 0;
            rt.state.config.weather.max_width = 110;
            rt.state.config.music.slot = WidgetSlot::AutoRight;
            rt.state.config.music.offset_x = 0;
            rt.state.config.music.offset_y = 0;
            rt.state.config.music.max_width = 260;
            apply_config_live(rt, true, false, true);
        }
        SettingsIpcCommand::ResetDefaults => {
            let keep_startup = rt.state.config.general.start_with_windows;
            let mut fresh = Config::default();
            fresh.general.start_with_windows = keep_startup;
            rt.state.config = fresh;
            if let Some(host) = rt.settings_host.as_ref() {
                set_settings_window_title(
                    host.hwnd,
                    i18n::settings_window_title(rt.state.config.general.language),
                );
            }
            apply_config_live(rt, true, true, true);
        }
        SettingsIpcCommand::ToggleAdvancedPreset { target } => {
            match target.as_str() {
                "weather" => rt.state.config.toggle_weather_advanced_preset(),
                "music" => rt.state.config.toggle_music_advanced_preset(),
                _ => rt.state.config.toggle_all_advanced_presets(),
            }
            apply_config_live(rt, true, true, true);
        }
        SettingsIpcCommand::RefreshAudioApps => {
            rt.audio_viz.refresh_audio_apps();
            sync_settings_webview(rt);
        }
        SettingsIpcCommand::CheckForUpdates => {
            rt.update_service.check_now();
        }
        SettingsIpcCommand::InstallUpdate => {
            if let Some(url) = rt.update_state.download_url.clone() {
                rt.update_service
                    .install_update(url, rt.update_state.sha256_url.clone());
            }
        }
        SettingsIpcCommand::OpenReleaseUrl => {
            if let Some(url) = rt.update_state.release_url.as_deref() {
                let wide: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
                unsafe {
                    let _ = windows::Win32::UI::Shell::ShellExecuteW(
                        None,
                        w!("open"),
                        PCWSTR(wide.as_ptr()),
                        PCWSTR::null(),
                        PCWSTR::null(),
                        windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
                    );
                }
            }
        }
        SettingsIpcCommand::ToggleStartup => toggle_startup_setting(rt),
        SettingsIpcCommand::OpenConfigFile => open_path_with_shell(&rt.state.config_path),
        SettingsIpcCommand::OpenLyricsCache => {
            if let Some(dir) = lyrics_cache_dir() {
                let _ = std::fs::create_dir_all(&dir);
                open_path_with_shell(&dir);
            }
        }
        SettingsIpcCommand::RefreshWeather => rt.weather_service.request_refresh(),
        SettingsIpcCommand::ResyncSpotify => {
            rt.media_service.request_refresh();
            rt.lyrics_service.refresh();
        }
        SettingsIpcCommand::SearchCities { query } => {
            let trimmed = query.trim().to_string();
            if trimmed.chars().count() >= 2 {
                rt.settings_city_search_loading = true;
                sync_settings_webview(rt);
                rt.weather_service.search_cities(
                    trimmed,
                    rt.state.config.general.language,
                    CitySearchTarget::Settings,
                );
            } else {
                rt.settings_city_search_loading = false;
                rt.settings_city_suggestions.clear();
                sync_settings_webview(rt);
            }
        }
        SettingsIpcCommand::ClearCitySearch => {
            rt.settings_city_search_loading = false;
            rt.settings_city_suggestions.clear();
            sync_settings_webview(rt);
        }
        SettingsIpcCommand::SelectCity {
            name,
            latitude,
            longitude,
        } => {
            rt.state.config.weather.city = name;
            rt.state.config.weather.latitude = Some(latitude);
            rt.state.config.weather.longitude = Some(longitude);
            rt.state.config.weather.auto_location = false;
            rt.settings_city_suggestions.clear();
            rt.settings_city_search_loading = false;
            apply_config_live(rt, true, true, false);
        }
        SettingsIpcCommand::ApplyCity { city } => {
            let trimmed = city.trim().to_string();
            if !trimmed.is_empty() {
                rt.state.config.weather.city = trimmed;
                rt.state.config.weather.latitude = None;
                rt.state.config.weather.longitude = None;
                rt.state.config.weather.auto_location = false;
                rt.settings_city_suggestions.clear();
                rt.settings_city_search_loading = false;
                apply_config_live(rt, true, true, false);
            }
        }
        SettingsIpcCommand::DetectLocation => {
            if rt.state.config.weather.location_consent_granted {
                rt.settings_locating = true;
                rt.settings_location_error = None;
                rt.weather_service
                    .detect_location(rt.state.config.general.language);
                sync_settings_webview(rt);
            }
        }
        SettingsIpcCommand::GrantLocationConsent => {
            rt.settings_locating = true;
            rt.settings_location_error = None;
            rt.state.config.weather.location_consent_granted = true;
            rt.state.config.weather.auto_location = true;
            rt.weather_service
                .detect_location(rt.state.config.general.language);
            apply_config_live(rt, true, false, false);
        }
        SettingsIpcCommand::SetAutoLocation { enabled } => {
            if enabled && rt.state.config.weather.location_consent_granted {
                rt.state.config.weather.auto_location = true;
                rt.settings_locating = true;
                rt.settings_location_error = None;
                rt.weather_service
                    .detect_location(rt.state.config.general.language);
                apply_config_live(rt, true, false, false);
            } else {
                rt.state.config.weather.auto_location = false;
                apply_config_live(rt, true, false, false);
            }
        }
    }
}

fn apply_config_live(
    rt: &mut UiRuntime,
    save_to_disk: bool,
    notify_weather: bool,
    notify_inspector: bool,
) {
    rt.state.config.validate();
    let new_theme = detect_taskbar_theme(rt.state.config.general.theme);
    if new_theme != rt.state.theme {
        rt.state.theme = new_theme;
        let _ = apply_flyout_backdrop(rt.weather_flyout_hwnd, new_theme);
        let _ = apply_flyout_backdrop(rt.music_flyout_hwnd, new_theme);
        rt.weather_flyout_backdrop = rt.weather_flyout_surface.has_live_frost();
        rt.music_flyout_backdrop = rt.music_flyout_surface.has_live_frost();
        if let Some(host) = rt.settings_host.as_ref() {
            apply_settings_titlebar_theme(host.hwnd, new_theme);
            host.set_background_theme(new_theme);
        }
        let target = pick_music_palette(rt);
        trigger_music_palette_fade(rt, target);
        let w_target = pick_weather_palette(rt);
        trigger_weather_palette_fade(rt, w_target);
    }

    let tb_hwnd = HWND(rt.state.layout.taskbar_hwnd as *mut _);
    if let Some(snap) = rt.last_snapshot.clone() {
        let layout = solve_widget_placements(&snap, &rt.state.config);
        rt.state.layout = layout;
        apply_embedded_widget_placement(rt.weather_hwnd, tb_hwnd, layout.weather);
        if layout.weather.visible {
            let _ = rt.weather_surface.resize(
                layout.weather.rect.width().max(1) as u32,
                layout.weather.rect.height().max(1) as u32,
                layout.weather.dpi,
            );
        }
        apply_embedded_widget_placement(rt.music_hwnd, tb_hwnd, layout.music);
        if layout.music.visible {
            let _ = rt.music_surface.resize(
                layout.music.rect.width().max(1) as u32,
                layout.music.rect.height().max(1) as u32,
                layout.music.dpi,
            );
        }
    }

    apply_widget_opacity(rt);
    rt.last_rendered_lyric_key = None;
    rerender_widget(rt, WidgetKind::Weather);
    rerender_widget(rt, WidgetKind::Music);
    if let Some(active) = rt.active_flyout {
        rerender_flyout(rt, active);
    }
    sync_settings_webview_throttled(rt, save_to_disk);
    sync_lyrics_timer(rt);

    if notify_weather {
        rt.weather_service.update_config(rt.state.config.weather.clone());
    }
    if notify_inspector {
        rt.inspector.update_config(rt.state.config.clone());
    }
    if save_to_disk {
        if let Err(e) = rt.state.config.save_to(&rt.state.config_path) {
            warn!("Failed saving config: {e:#}");
        }
    }
}

fn toggle_move_mode(rt: &mut UiRuntime) {
    rt.state.move_mode = !rt.state.move_mode;
    if !rt.state.move_mode {
        rt.edit_drag = None;
        rt.state.edit_hover_zone = None;
        rt.state.active_edit = None;
    } else {
        close_active_flyout(rt, false);
    }
    rerender_widget(rt, WidgetKind::Weather);
    rerender_widget(rt, WidgetKind::Music);
    sync_settings_webview(rt);
    info!(move_mode = rt.state.move_mode, "Toggled widget Edit Mode");
}

fn toggle_startup_setting(rt: &mut UiRuntime) {
    let target = !is_startup_enabled();
    match set_startup_enabled(target) {
        Ok(()) => {
            info!(enabled = target, "Updated Windows startup registration");
            rt.state.config.general.start_with_windows = target;
            if let Err(e) = rt.state.config.save_to(&rt.state.config_path) {
                warn!("Failed saving config: {e:#}");
            }
            sync_settings_webview(rt);
        }
        Err(e) => warn!("Failed toggling Windows startup: {e:#}"),
    }
}

fn destroy_secondary_widgets(rt: &mut UiRuntime) {
    for sec in rt.secondary_widgets.drain(..) {
        unsafe {
            if is_valid_window(sec.music_hwnd) {
                let _ = DestroyWindow(sec.music_hwnd);
            }
            if is_valid_window(sec.weather_hwnd) {
                let _ = DestroyWindow(sec.weather_hwnd);
            }
        }
    }
    if rt.active_flyout_monitor.is_some() {
        rt.active_flyout_monitor = None;
        close_active_flyout_instant(rt, false);
    }
}

fn destroy_all_windows(rt: &mut UiRuntime) {
    close_active_flyout_instant(rt, false);
    close_settings_window(rt);
    destroy_secondary_widgets(rt);
    unsafe {
        let _ = DestroyWindow(rt.music_flyout_hwnd);
        let _ = DestroyWindow(rt.weather_flyout_hwnd);
        if is_valid_window(rt.music_hwnd) {
            let _ = DestroyWindow(rt.music_hwnd);
        }
        if is_valid_window(rt.weather_hwnd) {
            let _ = DestroyWindow(rt.weather_hwnd);
        }
        let _ = DestroyWindow(rt.host_hwnd);
    }
}

fn ensure_embedded_widgets_valid_and_parented(rt: &mut UiRuntime, tb_hwnd: HWND) {
    if !is_valid_window(tb_hwnd) {
        return;
    }
    let mut own_changed = false;

    if !is_valid_window(rt.weather_hwnd) {
        if let Ok(hwnd) = create_widget_window(w!("Catget - Weather"), false, Some(tb_hwnd))
        {
            rt.weather_hwnd = hwnd;
            if let Ok(surf) = WidgetSurface::new(&rt.gfx, hwnd, 110, 40, 96) {
                rt.weather_surface = surf;
            }
            own_changed = true;
            info!("Recreated and embedded Weather child widget after Explorer restart");
        }
    } else if embed_widget_in_taskbar(rt.weather_hwnd, tb_hwnd) {
        if let Ok(surf) = WidgetSurface::new(&rt.gfx, rt.weather_hwnd, 110, 40, 96) {
            rt.weather_surface = surf;
        }
        info!("Embedded Weather child widget inside Shell_TrayWnd");
    }

    if !is_valid_window(rt.music_hwnd) {
        if let Ok(hwnd) = create_widget_window(w!("Catget - Music"), true, Some(tb_hwnd)) {
            rt.music_hwnd = hwnd;
            if let Ok(surf) = WidgetSurface::new(&rt.gfx, hwnd, 260, 40, 96) {
                rt.music_surface = surf;
                rt.album_art_cache = None;
                rt.last_artwork_request_key = (String::new(), 0);
            }
            own_changed = true;
            info!("Recreated and embedded Music child widget after Explorer restart");
        }
    } else if embed_widget_in_taskbar(rt.music_hwnd, tb_hwnd) {
        if let Ok(surf) = WidgetSurface::new(&rt.gfx, rt.music_hwnd, 260, 40, 96) {
            rt.music_surface = surf;
            rt.album_art_cache = None;
            rt.last_artwork_request_key = (String::new(), 0);
        }
        info!("Embedded Music child widget inside Shell_TrayWnd");
    }

    if own_changed {
        rt.inspector.update_own_hwnds(own_hwnd_list(rt).to_vec());
    }
}

fn ensure_widgets_above_taskbar(rt: &mut UiRuntime) {
    if rt.state.layout.hidden_for_fullscreen || rt.state.layout.hidden_for_autohide {
        return;
    }
    let tb_hwnd = HWND(rt.state.layout.taskbar_hwnd as *mut _);
    if !is_valid_window(tb_hwnd) {
        return;
    }
    if rt.state.layout.weather.visible {
        let _ = ensure_child_above_xaml_bridge(rt.weather_hwnd, tb_hwnd);
    }
    if rt.state.layout.music.visible {
        let _ = ensure_child_above_xaml_bridge(rt.music_hwnd, tb_hwnd);
    }
    for sec in &rt.secondary_widgets {
        let sec_tb = HWND(sec.taskbar_hwnd as *mut _);
        if is_valid_window(sec_tb) {
            if sec.layout.weather.visible {
                let _ = ensure_child_above_xaml_bridge(sec.weather_hwnd, sec_tb);
            }
            if sec.layout.music.visible {
                let _ = ensure_child_above_xaml_bridge(sec.music_hwnd, sec_tb);
            }
        }
    }
    rt.last_zorder_fix = Some(Instant::now());
}

fn schedule_zorder_check(rt: &mut UiRuntime, _from_foreground_change: bool) {
    let cooldown_ok = rt
        .last_zorder_fix
        .map(|t| t.elapsed() >= Duration::from_millis(80))
        .unwrap_or(true);
    if cooldown_ok {
        ensure_widgets_above_taskbar(rt);
    }
}

fn apply_layout_and_render(rt: &mut UiRuntime, output: InspectorOutput) {
    let layout = output.layout;
    rt.state.layout = layout;
    rt.last_monitor_rect = output.snapshot.monitor_rect;
    rt.last_snapshot = Some(output.snapshot.clone());

    let tb_hwnd = HWND(layout.taskbar_hwnd as *mut _);
    ensure_embedded_widgets_valid_and_parented(rt, tb_hwnd);

    info!(
        taskbar = ?output.snapshot.taskbar_rect,
        alignment = ?output.snapshot.alignment,
        dpi = output.snapshot.dpi,
        free_gaps = ?output.snapshot.free_gaps,
        weather = ?layout.weather,
        music = ?layout.music,
        hidden_fullscreen = layout.hidden_for_fullscreen,
        hidden_autohide = layout.hidden_for_autohide,
        "Applying embedded taskbar widget layout"
    );

    // Render frame 1 BEFORE showing widgets so they never flash unpainted on startup.
    if layout.weather.visible {
        if let Err(e) = rt.weather_surface.resize(
            layout.weather.rect.width().max(1) as u32,
            layout.weather.rect.height().max(1) as u32,
            layout.weather.dpi,
        ) {
            error!("Weather surface resize failed: {e:#}");
        } else {
            rerender_widget(rt, WidgetKind::Weather);
            rt.smoke_rendered_weather = true;
        }
    }
    apply_embedded_widget_placement(rt.weather_hwnd, tb_hwnd, layout.weather);

    if layout.music.visible {
        if let Err(e) = rt.music_surface.resize(
            layout.music.rect.width().max(1) as u32,
            layout.music.rect.height().max(1) as u32,
            layout.music.dpi,
        ) {
            error!("Music surface resize failed: {e:#}");
        } else {
            rerender_widget(rt, WidgetKind::Music);
            rt.smoke_rendered_music = true;
        }
    }
    apply_embedded_widget_placement(rt.music_hwnd, tb_hwnd, layout.music);

    apply_widget_opacity(rt);
    reconcile_secondary_widgets(rt, &output.secondary);
    ensure_widgets_above_taskbar(rt);

    // Pre-position hidden flyout HWNDs (expanded with transparent bleed margin) so clicking never stalls.
    if rt.active_flyout != Some(WidgetKind::Weather) && rt.morphing_out != Some(WidgetKind::Weather) {
        let wr = expand_flyout_window_rect(
            flyout_rect_for(rt, WidgetKind::Weather),
            rt.state.layout.weather.dpi.max(96),
        );
        preposition_hidden_flyout(rt.weather_flyout_hwnd, wr);
    }
    if rt.active_flyout != Some(WidgetKind::Music) && rt.morphing_out != Some(WidgetKind::Music) {
        let mr = expand_flyout_window_rect(
            flyout_rect_for(rt, WidgetKind::Music),
            rt.state.layout.music.dpi.max(96),
        );
        preposition_hidden_flyout(rt.music_flyout_hwnd, mr);
    }

    if layout.hidden_for_fullscreen || layout.hidden_for_autohide {
        close_active_flyout_instant(rt, false);
    }

    sync_lyrics_timer(rt);
    sync_autohide_timer(rt);

    if rt.pending_initial_settings {
        rt.pending_initial_settings = false;
        unsafe {
            let _ = KillTimer(rt.host_hwnd, TIMER_OPEN_SETTINGS_INIT);
        }
        open_settings_window(rt);
    }
}

fn reconcile_secondary_widgets(rt: &mut UiRuntime, secondary: &[(TaskbarSnapshot, LayoutResult)]) {
    let mut own_changed = false;
    while rt.secondary_widgets.len() > secondary.len() {
        if let Some(sec) = rt.secondary_widgets.pop() {
            unsafe {
                if is_valid_window(sec.music_hwnd) {
                    let _ = DestroyWindow(sec.music_hwnd);
                }
                if is_valid_window(sec.weather_hwnd) {
                    let _ = DestroyWindow(sec.weather_hwnd);
                }
            }
            own_changed = true;
        }
    }

    for (idx, (snap, layout)) in secondary.iter().enumerate() {
        let tb_hwnd = HWND(snap.hwnd_raw as *mut _);
        if !is_valid_window(tb_hwnd) {
            continue;
        }
        if idx >= rt.secondary_widgets.len() {
            let Ok(w_hwnd) =
                create_widget_window(w!("Catget - Weather"), false, Some(tb_hwnd))
            else {
                continue;
            };
            let Ok(m_hwnd) =
                create_widget_window(w!("Catget - Music"), true, Some(tb_hwnd))
            else {
                unsafe { let _ = DestroyWindow(w_hwnd); }
                continue;
            };
            let Ok(w_surf) = WidgetSurface::new(&rt.gfx, w_hwnd, 110, 40, snap.dpi) else {
                unsafe {
                    let _ = DestroyWindow(w_hwnd);
                    let _ = DestroyWindow(m_hwnd);
                }
                continue;
            };
            let Ok(m_surf) = WidgetSurface::new(&rt.gfx, m_hwnd, 260, 40, snap.dpi) else {
                unsafe {
                    let _ = DestroyWindow(w_hwnd);
                    let _ = DestroyWindow(m_hwnd);
                }
                continue;
            };
            rt.secondary_widgets.push(SecondaryWidgetPair {
                taskbar_hwnd: snap.hwnd_raw,
                monitor_rect: snap.monitor_rect,
                snapshot: snap.clone(),
                layout: *layout,
                weather_hwnd: w_hwnd,
                music_hwnd: m_hwnd,
                weather_surface: w_surf,
                music_surface: m_surf,
                weather_motion: TaskbarWidgetMotion::default(),
                music_motion: TaskbarWidgetMotion::default(),
                weather_hovered: false,
                music_hovered: false,
            });
            own_changed = true;
        }

        let sec = &mut rt.secondary_widgets[idx];
        sec.taskbar_hwnd = snap.hwnd_raw;
        sec.monitor_rect = snap.monitor_rect;
        sec.snapshot = snap.clone();
        sec.layout = *layout;
        if embed_widget_in_taskbar(sec.weather_hwnd, tb_hwnd) {
            if let Ok(s) = WidgetSurface::new(&rt.gfx, sec.weather_hwnd, 110, 40, snap.dpi) {
                sec.weather_surface = s;
            }
        }
        if embed_widget_in_taskbar(sec.music_hwnd, tb_hwnd) {
            if let Ok(s) = WidgetSurface::new(&rt.gfx, sec.music_hwnd, 260, 40, snap.dpi) {
                sec.music_surface = s;
            }
        }
        if layout.weather.visible {
            let _ = sec.weather_surface.resize(
                layout.weather.rect.width().max(1) as u32,
                layout.weather.rect.height().max(1) as u32,
                layout.weather.dpi,
            );
        }
        apply_embedded_widget_placement(sec.weather_hwnd, tb_hwnd, layout.weather);
        if layout.music.visible {
            let _ = sec.music_surface.resize(
                layout.music.rect.width().max(1) as u32,
                layout.music.rect.height().max(1) as u32,
                layout.music.dpi,
            );
        }
        apply_embedded_widget_placement(sec.music_hwnd, tb_hwnd, layout.music);
    }

    if own_changed {
        update_inspector_own_hwnds(rt);
    }
    rerender_secondary_widgets(rt, 0.0, true);
}

fn rerender_secondary_widgets(rt: &mut UiRuntime, dt_secs: f32, commit: bool) {
    if rt.secondary_widgets.is_empty() {
        return;
    }
    let now = Instant::now();
    let wp = rt.weather_palette_transition.current(now);
    let mp = rt.music_palette_transition.current(now);
    let viz = rt.audio_viz.snapshot();
    let fade = rt.art_crossfade.value;
    let art = rt
        .album_art_cache
        .as_ref()
        .filter(|_| rt.state.media.active)
        .map(|(_, b)| b);
    let prev_art = rt
        .prev_album_art
        .as_ref()
        .filter(|_| rt.state.media.active && fade < 0.999);
    let active = rt.state.current_active_lyric();
    let tr = rt.lyric_transition.sample(now);
    let lyric_payload = active.as_ref().map(|(_, text, scroll)| ActiveTaskbarLyric {
        text: text.clone(),
        scroll_progress: *scroll,
        incoming_alpha: tr.incoming_alpha,
        incoming_dy_dip: tr.incoming_dy_dip,
        incoming_scale: tr.incoming_scale,
        outgoing: tr.outgoing,
    });

    for (idx, sec) in rt.secondary_widgets.iter_mut().enumerate() {
        let mut st = rt.state.clone();
        st.layout = sec.layout;
        st.weather_hovered = sec.weather_hovered;
        st.music_hovered = sec.music_hovered;

        if sec.layout.weather.visible {
            let neighbor_active = sec.layout.widgets_adjacent
                && (sec.music_hovered
                    || (rt.active_flyout == Some(WidgetKind::Music)
                        && rt.active_flyout_monitor == Some(idx)));
            let self_open = rt.active_flyout == Some(WidgetKind::Weather)
                && rt.active_flyout_monitor == Some(idx);
            let _ = render_widget_opt(
                &rt.gfx,
                &sec.weather_surface,
                &st,
                WidgetKind::Weather,
                None,
                None,
                1.0,
                None,
                crate::media::audio_viz::AudioVizSnapshot::default(),
                None,
                Some(&wp),
                sec.layout.weather_adjacency,
                neighbor_active,
                self_open,
                &mut sec.weather_motion,
                dt_secs,
                commit,
            );
        }
        if sec.layout.music.visible {
            let neighbor_active = sec.layout.widgets_adjacent
                && (sec.weather_hovered
                    || (rt.active_flyout == Some(WidgetKind::Weather)
                        && rt.active_flyout_monitor == Some(idx)));
            let self_open = rt.active_flyout == Some(WidgetKind::Music)
                && rt.active_flyout_monitor == Some(idx);
            let _ = render_widget_opt(
                &rt.gfx,
                &sec.music_surface,
                &st,
                WidgetKind::Music,
                art,
                prev_art,
                fade,
                lyric_payload.as_ref(),
                viz,
                Some(&mp),
                None,
                sec.layout.music_adjacency,
                neighbor_active,
                self_open,
                &mut sec.music_motion,
                dt_secs,
                commit,
            );
        }
    }
}

fn rerender_widget(rt: &mut UiRuntime, kind: WidgetKind) {
    rerender_widget_dt_opt(rt, kind, 0.0, true);
    rerender_secondary_widgets(rt, 0.0, true);
}

fn rerender_widget_dt_opt(rt: &mut UiRuntime, kind: WidgetKind, dt_secs: f32, commit: bool) {
    let now = Instant::now();
    match kind {
        WidgetKind::Weather => {
            rt.dirty_weather_widget = false;
            if !rt.state.layout.weather.visible {
                return;
            }
            let wp = rt.weather_palette_transition.current(now);
            let adj = rt.state.layout.weather_adjacency;
            let neighbor_active = rt.state.layout.widgets_adjacent
                && (rt.state.music_hovered || rt.active_flyout == Some(WidgetKind::Music));
            let self_open = rt.active_flyout == Some(WidgetKind::Weather);
            if let Err(e) = render_widget_opt(
                &rt.gfx,
                &rt.weather_surface,
                &rt.state,
                WidgetKind::Weather,
                None,
                None,
                1.0,
                None,
                crate::media::audio_viz::AudioVizSnapshot::default(),
                None,
                Some(&wp),
                adj,
                neighbor_active,
                self_open,
                &mut rt.weather_motion,
                dt_secs,
                commit,
            ) {
                error!("Widget Weather render failed: {e:#}");
            }
        }
        WidgetKind::Music => {
            rt.dirty_music_widget = false;
            if !rt.state.layout.music.visible {
                return;
            }
            let active = rt.state.current_active_lyric();
            let (a_idx, a_text) = match active.as_ref() {
                Some((idx, text, _)) => (Some(*idx), Some(text.as_str())),
                None => (None, None),
            };
            rt.lyric_transition
                .update(&rt.state.media.thumbnail_key, a_idx, a_text, now);
            let tr = rt.lyric_transition.sample(now);
            let lyric_payload = active.as_ref().map(|(_, text, scroll)| ActiveTaskbarLyric {
                text: text.clone(),
                scroll_progress: *scroll,
                incoming_alpha: tr.incoming_alpha,
                incoming_dy_dip: tr.incoming_dy_dip,
                incoming_scale: tr.incoming_scale,
                outgoing: tr.outgoing,
            });
            let mp = rt.music_palette_transition.current(now);
            let viz = rt.audio_viz.snapshot();
            let fade = rt.art_crossfade.value;
            let art = rt
                .album_art_cache
                .as_ref()
                .filter(|_| rt.state.media.active)
                .map(|(_, b)| b);
            let prev_art = rt.prev_album_art.as_ref().filter(|_| rt.state.media.active && fade < 0.999);
            let adj = rt.state.layout.music_adjacency;
            let neighbor_active = rt.state.layout.widgets_adjacent
                && (rt.state.weather_hovered || rt.active_flyout == Some(WidgetKind::Weather));
            let self_open = rt.active_flyout == Some(WidgetKind::Music);
            match render_widget_opt(
                &rt.gfx,
                &rt.music_surface,
                &rt.state,
                WidgetKind::Music,
                art,
                prev_art,
                fade,
                lyric_payload.as_ref(),
                viz,
                Some(&mp),
                None,
                adj,
                neighbor_active,
                self_open,
                &mut rt.music_motion,
                dt_secs,
                commit,
            ) {
                Ok((overflowed, _)) => {
                    rt.last_lyric_overflow = overflowed;
                    rt.last_rendered_lyric_key = Some(match active {
                        Some((idx, _, scroll)) => {
                            let bucket = if overflowed {
                                (scroll * 200.0).round() as i32
                            } else {
                                0
                            };
                            (Some(idx), bucket, tr.animating)
                        }
                        None => (None, 0, tr.animating),
                    });
                }
                Err(e) => error!("Widget Music render failed: {e:#}"),
            }
        }
    }
}

fn point_in_dips(hwnd: HWND, lparam: LPARAM) -> (f32, f32) {
    let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
    let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
    let dpi = unsafe {
        let d = GetDpiForWindow(hwnd);
        if d == 0 { 96 } else { d }
    };
    let scale = dpi as f32 / 96.0;
    (x_px / scale, y_px / scale)
}

fn flyout_point_in_card_dips(hwnd: HWND, lparam: LPARAM) -> (f32, f32) {
    let (x, y) = point_in_dips(hwnd, lparam);
    (x - FLYOUT_SHADOW_PAD_DIP, y - FLYOUT_SHADOW_PAD_DIP)
}

unsafe extern "system" fn widget_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),

        WM_ERASEBKGND => LRESULT(1),

        WM_PAINT => {
            let _ = ValidateRect(hwnd, None);
            LRESULT(0)
        }

        WM_WINDOWPOSCHANGING => {
            handle_widget_windowposchanging(lparam);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }

        WM_APP_ACTIVATE_SETTINGS => {
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        rt.pending_initial_settings = false;
                        let _ = KillTimer(rt.host_hwnd, TIMER_OPEN_SETTINGS_INIT);
                        open_settings_window(rt);
                    }
                }
            });
            LRESULT(0)
        }

        WM_APP_QUIT_CLEAN => {
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        destroy_all_windows(rt);
                    }
                }
            });
            LRESULT(0)
        }

        WM_APP_LAYOUT_UPDATED => {
            let pending = PENDING_LAYOUT
                .get()
                .and_then(|m| m.lock().ok().and_then(|mut g| g.take()));
            if let Some(output) = pending {
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            apply_layout_and_render(rt, output);
                        }
                    }
                });
            }
            LRESULT(0)
        }

        WM_APP_MEDIA_UPDATED => {
            let pending = PENDING_MEDIA
                .get()
                .and_then(|m| m.lock().ok().and_then(|mut g| g.take()));
            if let Some(media) = pending {
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            let track_changed = media.thumbnail_key != rt.last_lyrics_lookup_key;
                            let art_key = (media.thumbnail_key.clone(), media.thumbnail_hash);
                            let art_changed = art_key != rt.last_artwork_request_key;
                            if !media.active {
                                rt.last_lyrics_lookup_key.clear();
                                rt.last_artwork_request_key = (String::new(), 0);
                                rt.state.lyrics = LyricsState::default();
                                rt.album_art_cache = None;
                                rt.prev_album_art = None;
                                rt.art_crossfade.snap(1.0);
                                rt.album_art_data_url = None;
                                rt.artwork_source = None;
                                rt.current_artwork_palettes = None;
                                rt.lyrics_service.clear();
                                rt.artwork_service.clear();
                                let def = DynamicMusicPalette::default_for_theme(rt.state.theme);
                                trigger_music_palette_fade(rt, def);
                            } else {
                                if track_changed {
                                    // Keep previous album art visible until new cover finishes decoding (no placeholder flash!).
                                    rt.last_lyrics_lookup_key = media.thumbnail_key.clone();
                                    rt.artwork_source = None;
                                    let duration_secs = if media.timeline.end_ms > 0 {
                                        Some((media.timeline.end_ms + 500) / 1000)
                                    } else {
                                        None
                                    };
                                    rt.lyrics_service.lookup(TrackLookup {
                                        track_key: media.thumbnail_key.clone(),
                                        title: media.title.clone(),
                                        artist: media.artist.clone(),
                                        album: media.album.clone(),
                                        duration_secs,
                                    });
                                }
                                if art_changed || track_changed {
                                    rt.last_artwork_request_key = art_key;
                                    rt.artwork_service.resolve(ArtworkRequest {
                                        track_key: media.thumbnail_key.clone(),
                                        title: media.title.clone(),
                                        artist: media.artist.clone(),
                                        smtc_bytes: media.thumbnail_bytes.clone(),
                                        smtc_hash: media.thumbnail_hash,
                                    });
                                }
                            }

                            let mut media = media;
                            let target_exe = process_exe_hint_from_aumid(&media.source_aumid);
                            rt.audio_viz.set_volume_target_exe(target_exe);
                            if let Some((opt_ms, opt_at)) = rt.music_flyout_state.optimistic_seek {
                                let within_window = opt_at.elapsed() <= Duration::from_millis(650);
                                let close_to_target =
                                    (media.timeline.position_ms as i64 - opt_ms as i64).abs() <= 3_500;
                                if track_changed || !media.active || !within_window || close_to_target {
                                    rt.music_flyout_state.optimistic_seek = None;
                                } else {
                                    media.timeline.position_ms = opt_ms;
                                    media.timeline.received_at = opt_at;
                                    media.timeline.last_updated_winrt_ticks =
                                        rt.state.media.timeline.last_updated_winrt_ticks;
                                }
                            }
                            rt.state.media = media;
                            rerender_widget(rt, WidgetKind::Music);
                            sync_lyrics_timer(rt);
                            sync_flyout_timer(rt);
                            if rt.active_flyout == Some(WidgetKind::Music) {
                                rerender_flyout(rt, WidgetKind::Music);
                            }
                            sync_settings_webview(rt);
                        }
                    }
                });
            }
            LRESULT(0)
        }

        WM_APP_ARTWORK_READY => {
            let pending = PENDING_ARTWORK
                .get()
                .and_then(|m| m.lock().ok().and_then(|mut g| g.take()));
            if let Some(decoded) = pending {
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            if !rt.state.media.active
                                || decoded.track_key != rt.state.media.thumbnail_key
                            {
                                return;
                            }
                            match rt.gfx.create_bitmap_from_pbgra(
                                &rt.music_surface.d2d_context,
                                decoded.width,
                                decoded.height,
                                &decoded.pbgra_bytes,
                            ) {
                                Ok(bmp) => {
                                    if let Some((_, old_bmp)) = rt.album_art_cache.take() {
                                        rt.prev_album_art = Some(old_bmp);
                                        rt.art_crossfade.snap(0.0);
                                        rt.art_crossfade.set_target(1.0);
                                    } else {
                                        rt.prev_album_art = None;
                                        rt.art_crossfade.snap(1.0);
                                    }
                                    rt.album_art_cache = Some((decoded.track_key.clone(), bmp));
                                    rt.album_art_data_url = decoded.preview_data_url.clone();
                                    rt.artwork_source = Some(decoded.source);
                                    rt.current_artwork_palettes =
                                        Some((decoded.dark_palette, decoded.light_palette));
                                    rt.music_motion.trigger_art_pop();
                                    rt.music_flyout_state.trigger_art_pop();
                                    let target = pick_music_palette(rt);
                                    trigger_music_palette_fade(rt, target);
                                    rerender_widget(rt, WidgetKind::Music);
                                    if rt.active_flyout == Some(WidgetKind::Music) {
                                        rerender_flyout(rt, WidgetKind::Music);
                                    }
                                    sync_settings_webview_throttled(rt, true);
                                }
                                Err(e) => warn!("Failed uploading album art bitmap to GPU: {e:#}"),
                            }
                        }
                    }
                });
            }
            LRESULT(0)
        }

        WM_APP_LYRICS_UPDATED => {
            let pending = PENDING_LYRICS
                .get()
                .and_then(|m| m.lock().ok().and_then(|mut g| g.take()));
            if let Some(lyrics) = pending {
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            rt.state.lyrics = lyrics;
                            rt.last_rendered_lyric_key = None;
                            rerender_widget(rt, WidgetKind::Music);
                            sync_lyrics_timer(rt);
                            if rt.active_flyout == Some(WidgetKind::Music) {
                                rerender_flyout(rt, WidgetKind::Music);
                            }
                            sync_settings_webview(rt);
                        }
                    }
                });
            }
            LRESULT(0)
        }

        WM_APP_WEATHER_UPDATED => {
            let pending = PENDING_WEATHER
                .get()
                .and_then(|m| m.lock().ok().and_then(|mut g| g.take()));
            if let Some(weather) = pending {
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            let new_cond = weather.condition;
                            let cond_changed = new_cond != rt.last_weather_condition;
                            rt.state.weather = Some(weather);
                            if cond_changed {
                                rt.last_weather_condition = new_cond;
                                let target = DynamicWeatherPalette::for_condition(new_cond, rt.state.theme);
                                trigger_weather_palette_fade(rt, target);
                            }
                            rerender_widget(rt, WidgetKind::Weather);
                            if rt.active_flyout == Some(WidgetKind::Weather) {
                                rerender_flyout(rt, WidgetKind::Weather);
                            }
                            sync_settings_webview_throttled(rt, true);
                        }
                    }
                });
            }
            LRESULT(0)
        }

        WM_APP_WEATHER_SCENE_READY => {
            let pending = PENDING_WEATHER_SCENE
                .get()
                .and_then(|m| m.lock().ok().and_then(|mut g| g.take()));
            if let Some(decoded) = pending {
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            if rt.pending_scene_condition == Some(decoded.condition) {
                                rt.pending_scene_condition = None;
                            }
                            let cond = decoded.condition;
                            if let Err(e) = rt.weather_scene_cache.install_decoded(
                                &rt.gfx,
                                &rt.weather_flyout_surface.d2d_context,
                                decoded,
                            ) {
                                warn!("Failed uploading weather scene {cond:?}: {e:#}");
                                return;
                            }
                            if rt.active_flyout == Some(WidgetKind::Weather) {
                                rt.dirty_weather_flyout = true;
                                sync_vsync_pacer(rt);
                            }
                        }
                    }
                });
            }
            LRESULT(0)
        }

        WM_APP_SETTINGS_IPC => {
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        let messages: Vec<String> = PENDING_SETTINGS_IPC
                            .get()
                            .and_then(|m| m.lock().ok().map(|mut q| std::mem::take(&mut *q)))
                            .unwrap_or_default();
                        for msg_json in messages {
                            handle_settings_ipc_command(rt, &msg_json);
                        }
                    }
                }
            });
            LRESULT(0)
        }

        WM_APP_UPDATE_STATE => {
            let pending = PENDING_UPDATE_STATE
                .get()
                .and_then(|m| m.lock().ok().and_then(|mut g| g.take()));
            if let Some(u_state) = pending {
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            rt.update_state = u_state;
                            sync_settings_webview(rt);
                        }
                    }
                });
            }
            LRESULT(0)
        }

        WM_APP_CITY_SUGGESTIONS => {
            let pending = PENDING_CITY_SUGGESTIONS
                .get()
                .and_then(|m| m.lock().ok().and_then(|mut g| g.take()));
            if let Some((target, query, items)) = pending {
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            match target {
                                CitySearchTarget::Settings => {
                                    rt.settings_city_search_loading = false;
                                    rt.settings_city_suggestions = items;
                                    sync_settings_webview(rt);
                                }
                                CitySearchTarget::Flyout => {
                                    if rt.weather_flyout_state.editing_city
                                        && rt.weather_flyout_state.city_input.trim().eq_ignore_ascii_case(query.trim())
                                    {
                                        rt.weather_flyout_state.city_search_loading = false;
                                        rt.weather_flyout_state.city_suggestions = items;
                                        rt.weather_flyout_state.selected_suggestion = None;
                                        if rt.active_flyout == Some(WidgetKind::Weather) {
                                            rerender_flyout(rt, WidgetKind::Weather);
                                        }
                                    }
                                }
                            }
                        }
                    }
                });
            }
            LRESULT(0)
        }

        WM_APP_LOCATION_DETECTED => {
            let pending = PENDING_DETECTED_LOCATION
                .get()
                .and_then(|m| m.lock().ok().and_then(|mut g| g.take()));
            if let Some(res) = pending {
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            rt.settings_locating = false;
                            rt.weather_flyout_state.locating = false;
                            match res {
                                Ok(loc) => {
                                    info!(city = %loc.city, source = %loc.source, "Applied detected location");
                                    rt.settings_location_error = None;
                                    rt.weather_flyout_state.location_error = None;
                                    rt.weather_flyout_state.cancel_edit();
                                    rt.state.config.weather.city = loc.city;
                                    rt.state.config.weather.latitude = Some(loc.latitude);
                                    rt.state.config.weather.longitude = Some(loc.longitude);
                                    if rt.pending_location_enable_auto && rt.state.config.weather.location_consent_granted {
                                        rt.state.config.weather.auto_location = true;
                                    }
                                    rt.pending_location_enable_auto = false;
                                    apply_config_live(rt, true, true, false);
                                }
                                Err(err) => {
                                    warn!("Location detection failed: {err}");
                                    rt.pending_location_enable_auto = false;
                                    let lang = rt.state.config.general.language;
                                    let msg = i18n::location_failed(lang).to_string();
                                    rt.settings_location_error = Some(msg.clone());
                                    rt.weather_flyout_state.location_error = Some(msg);
                                    sync_settings_webview(rt);
                                    if rt.active_flyout == Some(WidgetKind::Weather) {
                                        rerender_flyout(rt, WidgetKind::Weather);
                                    }
                                }
                            }
                        }
                    }
                });
            }
            LRESULT(0)
        }

        WM_APP_FOREGROUND_CHANGED => {
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        // Auto-dismiss open top-level flyouts cleanly whenever Start Menu, Search,
                        // Quick Settings, Alt+Tab, or another app takes foreground focus.
                        // Embedded taskbar widgets stay steadily visible inside Shell_TrayWnd.
                        if rt.active_flyout.is_some() {
                            let own = own_hwnd_list(rt);
                            if !is_own_foreground(&own) {
                                close_active_flyout(rt, true);
                            }
                        }
                        if !rt.debounce_active {
                            rt.debounce_active = true;
                            let _ = SetTimer(rt.host_hwnd, TIMER_DEBOUNCE_REFRESH, 180, None);
                        }
                    }
                }
            });
            LRESULT(0)
        }

        WM_APP_ZORDER_CHECK => {
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        schedule_zorder_check(rt, false);
                    }
                }
            });
            LRESULT(0)
        }

        WM_APP_VSYNC_TICK => {
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        let now = Instant::now();
                        let dt = rt
                            .last_vsync_frame
                            .map(|prev| now.duration_since(prev).as_secs_f32().clamp(0.001, 0.05))
                            .unwrap_or(1.0 / 60.0);
                        if rt.bench_active && !rt.bench_phase_tag.is_empty() {
                            if let Some(prev) = rt.bench_last_vsync {
                                rt.bench_deltas_ms.push(now.duration_since(prev).as_secs_f64() * 1000.0);
                            }
                            rt.bench_last_vsync = Some(now);
                            if rt.bench_phase_tag == "weather_hover_sweep" {
                                let pts = [
                                    (100.0_f32, 500.0_f32),
                                    (100.0, 620.0),
                                    (290.0, 620.0),
                                    (100.0, 720.0),
                                    (290.0, 720.0),
                                    (100.0, 420.0),
                                ];
                                let (px, py) = pts[rt.bench_hover_idx % pts.len()];
                                rt.bench_hover_idx = rt.bench_hover_idx.wrapping_add(1);
                                rt.weather_flyout_state.cursor_pos = Some((px, py));
                                rt.weather_flyout_state.hovered_action =
                                    rt.weather_flyout_state.hit_test(px, py);
                                rt.dirty_weather_flyout = true;
                            } else if rt.bench_phase_tag == "taskbar_coupled_hover" {
                                let on = (rt.bench_hover_idx / 8) % 2 == 0;
                                rt.bench_hover_idx = rt.bench_hover_idx.wrapping_add(1);
                                rt.state.set_hovered(WidgetKind::Weather, on);
                                rt.state.set_hovered(WidgetKind::Music, !on);
                                rt.dirty_weather_widget = true;
                                rt.dirty_music_widget = true;
                            }
                        }
                        rt.last_vsync_frame = Some(now);

                        let t_paint = Instant::now();
                        let mut any_presented = false;
                        let art_fading = rt.art_crossfade.step(dt);
                        if !art_fading {
                            rt.prev_album_art = None;
                        }

                        let weather_anim = rt.active_flyout == Some(WidgetKind::Weather)
                            && (rt.dirty_weather_flyout
                                || rt.weather_fx_active
                                || rt.weather_scroll_settling
                                || rt.weather_flyout_state.is_transitioning()
                                || rt.weather_flyout_state.is_animating(now));
                        if weather_anim {
                            rerender_flyout_dt_opt(rt, WidgetKind::Weather, dt, false);
                            any_presented = true;
                        }
                        let music_playing = rt.state.media.active
                            && rt.state.media.status == PlaybackStatus::Playing;
                        let music_flyout_anim = rt.active_flyout == Some(WidgetKind::Music)
                            && (rt.dirty_music_flyout
                                || rt.music_scroll_settling
                                || rt.music_flyout_state.is_animating(now)
                                || rt.music_flyout_state.scrubbing
                                || rt.music_flyout_state.volume_scrubbing
                                || music_playing
                                || rt.color_fade_active
                                || art_fading);
                        if music_flyout_anim {
                            rerender_flyout_dt_opt(rt, WidgetKind::Music, dt, false);
                            any_presented = true;
                        }
                        if rt.dirty_weather_widget
                            || rt.weather_color_fade_active
                            || (rt.state.layout.weather.visible && rt.weather_motion.is_animating())
                        {
                            rerender_widget_dt_opt(rt, WidgetKind::Weather, dt, false);
                            any_presented = true;
                        }
                        let lyric_anim = rt.state.layout.music.visible
                            && music_playing
                            && rt.state.config.music.show_lyrics_on_taskbar
                            && (rt.last_lyric_overflow || rt.lyric_transition.is_animating(now));
                        let viz_taskbar_anim = rt.state.layout.music.visible
                            && music_playing
                            && !rt.state.smoke_test
                            && rt.music_surface.size_dip().0 >= 165.0;
                        if rt.dirty_music_widget
                            || rt.color_fade_active
                            || art_fading
                            || lyric_anim
                            || viz_taskbar_anim
                            || (rt.state.layout.music.visible && rt.music_motion.is_animating())
                        {
                            rerender_widget_dt_opt(rt, WidgetKind::Music, dt, false);
                            any_presented = true;
                        }
                        if any_presented {
                            rerender_secondary_widgets(rt, dt, false);
                            let _ = rt.gfx.commit_dcomp();
                        }
                        stop_color_fade_if_done(rt);
                        if rt.bench_active && !rt.bench_phase_tag.is_empty() {
                            rt.bench_paint_ms.push(t_paint.elapsed().as_secs_f64() * 1000.0);
                        }
                        sync_vsync_pacer(rt);
                    }
                }
            });
            // Always ack AFTER rendering & Commit (even if UI_RUNTIME was transiently borrowed).
            if let Some(flag) = VSYNC_TICK_PENDING.get() {
                flag.store(false, Ordering::Release);
            }
            LRESULT(0)
        }

        WM_APP_DEBOUNCE_REFRESH => {
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        if !rt.debounce_active {
                            rt.debounce_active = true;
                            let _ = SetTimer(rt.host_hwnd, TIMER_DEBOUNCE_REFRESH, 180, None);
                        }
                    }
                }
            });
            LRESULT(0)
        }

        WM_TIMER => {
            if wparam.0 == TIMER_DEBOUNCE_REFRESH {
                let _ = KillTimer(hwnd, TIMER_DEBOUNCE_REFRESH);
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            rt.debounce_active = false;
                            rt.inspector.request_refresh();
                        }
                    }
                });
                return LRESULT(0);
            } else if wparam.0 == TIMER_FLYOUT_HIDE_WEATHER {
                let _ = KillTimer(hwnd, TIMER_FLYOUT_HIDE_WEATHER);
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            if rt.morphing_out == Some(WidgetKind::Weather) {
                                rt.morphing_out = None;
                            }
                            if rt.active_flyout != Some(WidgetKind::Weather) {
                                hide_flyout_window(rt.weather_flyout_hwnd);
                                rt.weather_flyout_state.reset_to_overview();
                                rt.weather_scroll_settling = false;
                                let (px, py) = flyout_pivot_px(
                                    &rt.weather_flyout_surface,
                                    rt.state.layout.weather.dpi,
                                    rt.weather_flyout_anim.opens_above,
                                );
                                let _ = rt.weather_flyout_surface.set_compositor_transform(
                                    &rt.gfx.dcomp_device,
                                    1.0,
                                    1.0,
                                    px,
                                    py,
                                    0.0,
                                );
                            }
                        }
                    }
                });
                return LRESULT(0);
            } else if wparam.0 == TIMER_FLYOUT_HIDE_MUSIC {
                let _ = KillTimer(hwnd, TIMER_FLYOUT_HIDE_MUSIC);
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            if rt.morphing_out == Some(WidgetKind::Music) {
                                rt.morphing_out = None;
                            }
                            if rt.active_flyout != Some(WidgetKind::Music) {
                                hide_flyout_window(rt.music_flyout_hwnd);
                                let (px, py) = flyout_pivot_px(
                                    &rt.music_flyout_surface,
                                    rt.state.layout.music.dpi,
                                    rt.music_flyout_anim.opens_above,
                                );
                                let _ = rt.music_flyout_surface.set_compositor_transform(
                                    &rt.gfx.dcomp_device,
                                    1.0,
                                    1.0,
                                    px,
                                    py,
                                    0.0,
                                );
                            }
                        }
                    }
                });
                return LRESULT(0);
            } else if wparam.0 == TIMER_BENCH_STEP {
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            match rt.bench_step {
                                0 => {
                                    rt.bench_step = 1;
                                    reset_bench_caches(rt);
                                    open_flyout(rt, WidgetKind::Weather);
                                    start_weather_fx_now(rt);
                                    rt.bench_phase_tag = "weather_fx_vsync";
                                    rt.bench_last_vsync = None;
                                    rt.bench_deltas_ms.clear();
                                    rt.bench_paint_ms.clear();
                                    let _ = SetTimer(hwnd, TIMER_BENCH_STEP, 500, None);
                                }
                                1 => {
                                    rt.bench_step = 2;
                                    log_bench_vsync(rt);
                                    reset_bench_caches(rt);
                                    rt.bench_phase_tag = "weather_hover_sweep";
                                    rt.bench_hover_idx = 0;
                                    rt.bench_last_vsync = None;
                                    rt.bench_deltas_ms.clear();
                                    rt.bench_paint_ms.clear();
                                    rt.dirty_weather_flyout = true;
                                    sync_vsync_pacer(rt);
                                    let _ = SetTimer(hwnd, TIMER_BENCH_STEP, 420, None);
                                }
                                2 => {
                                    rt.bench_step = 3;
                                    log_bench_vsync(rt);
                                    reset_bench_caches(rt);
                                    rt.weather_flyout_state.on_mouse_wheel(-360);
                                    rt.weather_scroll_settling = true;
                                    rt.bench_phase_tag = "weather_scroll_vsync";
                                    rt.bench_last_vsync = None;
                                    rt.bench_deltas_ms.clear();
                                    rt.bench_paint_ms.clear();
                                    sync_vsync_pacer(rt);
                                    let _ = SetTimer(hwnd, TIMER_BENCH_STEP, 360, None);
                                }
                                3 => {
                                    rt.bench_step = 4;
                                    log_bench_vsync(rt);
                                    reset_bench_caches(rt);
                                    rt.weather_flyout_state.push_screen(WeatherScreen::DailyForecast);
                                    rt.weather_scroll_settling = true;
                                    rt.bench_phase_tag = "weather_slide_vsync";
                                    rt.bench_last_vsync = None;
                                    rt.bench_deltas_ms.clear();
                                    rt.bench_paint_ms.clear();
                                    sync_vsync_pacer(rt);
                                    let _ = SetTimer(hwnd, TIMER_BENCH_STEP, 360, None);
                                }
                                4 => {
                                    rt.bench_step = 5;
                                    log_bench_vsync(rt);
                                    // Direct Dynamic Island cross-morph Weather -> Music
                                    open_flyout(rt, WidgetKind::Music);
                                    reset_bench_caches(rt);
                                    rt.music_flyout_state.on_mouse_wheel(-360);
                                    rt.music_scroll_settling = true;
                                    rt.bench_phase_tag = "music_scroll_vsync";
                                    rt.bench_last_vsync = None;
                                    rt.bench_deltas_ms.clear();
                                    rt.bench_paint_ms.clear();
                                    sync_vsync_pacer(rt);
                                    let _ = SetTimer(hwnd, TIMER_BENCH_STEP, 360, None);
                                }
                                5 => {
                                    rt.bench_step = 6;
                                    log_bench_vsync(rt);
                                    close_active_flyout(rt, false);
                                    reset_bench_caches(rt);
                                    rt.bench_phase_tag = "taskbar_coupled_hover";
                                    rt.bench_hover_idx = 0;
                                    rt.bench_last_vsync = None;
                                    rt.bench_deltas_ms.clear();
                                    rt.bench_paint_ms.clear();
                                    rt.dirty_weather_widget = true;
                                    rt.dirty_music_widget = true;
                                    sync_vsync_pacer(rt);
                                    let _ = SetTimer(hwnd, TIMER_BENCH_STEP, 360, None);
                                }
                                6 => {
                                    rt.bench_step = 7;
                                    log_bench_vsync(rt);
                                    rt.state.set_hovered(WidgetKind::Weather, false);
                                    rt.state.set_hovered(WidgetKind::Music, false);
                                    rt.dirty_weather_widget = true;
                                    rt.dirty_music_widget = true;
                                    sync_vsync_pacer(rt);
                                    let _ = SetTimer(hwnd, TIMER_BENCH_STEP, 600, None);
                                }
                                _ => {
                                    let _ = KillTimer(hwnd, TIMER_BENCH_STEP);
                                    info!(
                                        active_flyout = ?rt.active_flyout,
                                        weather_anim = rt.weather_motion.is_animating(),
                                        music_anim = rt.music_motion.is_animating(),
                                        "BENCH idle_check_complete"
                                    );
                                    destroy_all_windows(rt);
                                }
                            }
                        }
                    }
                });
                return LRESULT(0);
            } else if wparam.0 == TIMER_LYRICS_TICK {
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            let now = Instant::now();
                            let active = rt.state.current_active_lyric();
                            let animating = rt.lyric_transition.is_animating(now);
                            let next_key = match active.as_ref() {
                                Some((idx, _, scroll)) => {
                                    let bucket = if rt.last_lyric_overflow {
                                        (scroll * 200.0).round() as i32
                                    } else {
                                        0
                                    };
                                    Some((Some(*idx), bucket, animating))
                                }
                                None => Some((None, 0, animating)),
                            };
                            if animating || next_key != rt.last_rendered_lyric_key {
                                rerender_widget(rt, WidgetKind::Music);
                                sync_lyrics_timer(rt);
                            }
                        }
                    }
                });
                return LRESULT(0);
            } else if wparam.0 == TIMER_SETTINGS_SYNC_THROTTLE {
                let _ = KillTimer(hwnd, TIMER_SETTINGS_SYNC_THROTTLE);
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            if rt.settings_sync_pending {
                                sync_settings_webview_throttled(rt, true);
                            }
                        }
                    }
                });
                return LRESULT(0);
            } else if wparam.0 == TIMER_AUTOHIDE_POLL {
                UI_RUNTIME.with(|cell| {
                    if let Ok(guard) = cell.try_borrow() {
                        if let Some(rt) = guard.as_ref() {
                            rt.inspector.request_refresh();
                        }
                    }
                });
                return LRESULT(0);
            } else if wparam.0 == TIMER_SETTINGS_SHOW_FALLBACK {
                let _ = KillTimer(hwnd, TIMER_SETTINGS_SHOW_FALLBACK);
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            if let Some(host) = rt.settings_host.as_mut() {
                                let (cw, ch) = get_client_size(host.hwnd);
                                host.reveal_and_resize(cw, ch);
                            }
                            reveal_settings_window_if_hidden(rt);
                        }
                    }
                });
                return LRESULT(0);
            } else if wparam.0 == TIMER_SETTINGS_BOUNDS_NUDGE {
                let _ = KillTimer(hwnd, TIMER_SETTINGS_BOUNDS_NUDGE);
                UI_RUNTIME.with(|cell| {
                    if let Ok(guard) = cell.try_borrow() {
                        if let Some(rt) = guard.as_ref() {
                            if let Some(host) = rt.settings_host.as_ref() {
                                let (cw, ch) = get_client_size(host.hwnd);
                                host.resize(cw, ch);
                            }
                        }
                    }
                });
                return LRESULT(0);
            } else if wparam.0 == TIMER_OPEN_SETTINGS_INIT {
                let _ = KillTimer(hwnd, TIMER_OPEN_SETTINGS_INIT);
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            if rt.pending_initial_settings {
                                rt.pending_initial_settings = false;
                                open_settings_window(rt);
                            }
                        }
                    }
                });
                return LRESULT(0);
            } else if wparam.0 == TIMER_SMOKE_EXIT {
                let _ = KillTimer(hwnd, TIMER_SMOKE_EXIT);
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            run_smoke_test_flyouts(rt);
                            destroy_all_windows(rt);
                        }
                    }
                });
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }

        WM_LBUTTONDOWN => {
            let (x_dip, _) = point_in_dips(hwnd, lparam);
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        if rt.state.move_mode {
                            let kind = widget_kind_from_hwnd(rt, hwnd);
                            let surface_w = match kind {
                                WidgetKind::Weather => rt.weather_surface.size_dip().0,
                                WidgetKind::Music => rt.music_surface.size_dip().0,
                            };
                            let zone = hit_test_edit_zone(x_dip, surface_w);
                            let mut pt = windows::Win32::Foundation::POINT::default();
                            let _ = GetCursorPos(&mut pt);
                            let (orig_ox, orig_w, anchor_is_right) = match kind {
                                WidgetKind::Weather => (
                                    rt.state.config.weather.offset_x,
                                    rt.state.config.weather.max_width,
                                    rt.state.layout.weather.anchor_is_right,
                                ),
                                WidgetKind::Music => (
                                    rt.state.config.music.offset_x,
                                    rt.state.config.music.max_width,
                                    rt.state.layout.music.anchor_is_right,
                                ),
                            };
                            rt.edit_drag = Some(EditDragState {
                                kind,
                                zone,
                                start_x_px: pt.x,
                                orig_offset_x: orig_ox,
                                orig_width_dip: orig_w,
                                anchor_is_right,
                            });
                            rt.state.active_edit = Some((kind, zone));
                            SetCapture(hwnd);
                            rerender_widget(rt, kind);
                            sync_vsync_pacer(rt);
                        } else {
                            let kind = widget_kind_from_hwnd(rt, hwnd);
                            match kind {
                                WidgetKind::Weather => rt.weather_motion.set_pressed(true),
                                WidgetKind::Music => rt.music_motion.set_pressed(true),
                            }
                            rerender_widget(rt, kind);
                            sync_vsync_pacer(rt);
                        }
                    }
                }
            });
            LRESULT(0)
        }

        WM_SETCURSOR => {
            if (lparam.0 & 0xFFFF) == 1 {
                let cursor_id = UI_RUNTIME.with(|cell| {
                    cell.try_borrow()
                        .ok()
                        .and_then(|g| {
                            g.as_ref().map(|rt| {
                                if !rt.state.move_mode {
                                    return IDC_ARROW;
                                }
                                let kind = widget_kind_from_hwnd(rt, hwnd);
                                let zone = if let Some(drag) = rt.edit_drag {
                                    drag.zone
                                } else {
                                    let mut pt = windows::Win32::Foundation::POINT::default();
                                    let _ = GetCursorPos(&mut pt);
                                    let _ = ScreenToClient(hwnd, &mut pt);
                                    let dpi = GetDpiForWindow(hwnd).max(96);
                                    let x_dip = pt.x as f32 / (dpi as f32 / 96.0);
                                    let w_dip = match kind {
                                        WidgetKind::Weather => rt.weather_surface.size_dip().0,
                                        WidgetKind::Music => rt.music_surface.size_dip().0,
                                    };
                                    hit_test_edit_zone(x_dip, w_dip)
                                };
                                match zone {
                                    EditZone::ResizeLeft | EditZone::ResizeRight => IDC_SIZEWE,
                                    EditZone::Move => IDC_SIZEALL,
                                }
                            })
                        })
                        .unwrap_or(IDC_ARROW)
                });
                if let Ok(cur) = LoadCursorW(None, cursor_id) {
                    let _ = SetCursor(cur);
                    return LRESULT(1);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }

        WM_MOUSEMOVE => {
            track_mouse_leave(hwnd);
            let (x_dip, _) = point_in_dips(hwnd, lparam);
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        if let Some(mut drag) = rt.edit_drag {
                            let mut pt = windows::Win32::Foundation::POINT::default();
                            let _ = GetCursorPos(&mut pt);
                            let dpi = match drag.kind {
                                WidgetKind::Weather => rt.state.layout.weather.dpi.max(96),
                                WidgetKind::Music => rt.state.layout.music.dpi.max(96),
                            };
                            let scale = dpi as f32 / 96.0;
                            let dx_dip = ((pt.x - drag.start_x_px) as f32 / scale).round() as i32;

                            match drag.zone {
                                EditZone::Move => {
                                    // Support dragging across center icons on centered Win11 taskbars.
                                    let mut switched_slot = false;
                                    if let Some(snap) = rt.last_snapshot.as_ref() {
                                        let substantial_min = (120.0 * scale).round() as i32;
                                        let gaps: Vec<_> = snap
                                            .free_gaps
                                            .iter()
                                            .copied()
                                            .filter(|g| g.width() >= substantial_min)
                                            .collect();
                                        if snap.alignment == TaskbarAlignment::Center && gaps.len() >= 2 {
                                            let left_gap = gaps[0];
                                            let right_gap = gaps[gaps.len() - 1];
                                            let pad = (8.0 * scale).round() as i32;
                                            let w_px = (drag.orig_width_dip as f32 * scale).round() as i32;
                                            if !drag.anchor_is_right && pt.x >= right_gap.left {
                                                let new_ox = ((pt.x - (right_gap.right - pad)) as f32 / scale)
                                                    .round() as i32;
                                                let clamped_ox = new_ox.clamp(-1600, 1600);
                                                match drag.kind {
                                                    WidgetKind::Weather => {
                                                        rt.state.config.weather.slot = WidgetSlot::Right;
                                                        rt.state.config.weather.offset_x = clamped_ox;
                                                        rt.state.config.weather.offset_y = 0;
                                                    }
                                                    WidgetKind::Music => {
                                                        rt.state.config.music.slot = WidgetSlot::Right;
                                                        rt.state.config.music.offset_x = clamped_ox;
                                                        rt.state.config.music.offset_y = 0;
                                                    }
                                                }
                                                drag.anchor_is_right = true;
                                                drag.start_x_px = pt.x;
                                                drag.orig_offset_x = clamped_ox;
                                                rt.edit_drag = Some(drag);
                                                switched_slot = true;
                                            } else if drag.anchor_is_right && pt.x <= left_gap.right {
                                                let new_ox = ((pt.x - w_px / 2 - (left_gap.left + pad)) as f32 / scale)
                                                    .round() as i32;
                                                let clamped_ox = new_ox.clamp(-1600, 1600);
                                                match drag.kind {
                                                    WidgetKind::Weather => {
                                                        rt.state.config.weather.slot = WidgetSlot::Left;
                                                        rt.state.config.weather.offset_x = clamped_ox;
                                                        rt.state.config.weather.offset_y = 0;
                                                    }
                                                    WidgetKind::Music => {
                                                        rt.state.config.music.slot = WidgetSlot::Left;
                                                        rt.state.config.music.offset_x = clamped_ox;
                                                        rt.state.config.music.offset_y = 0;
                                                    }
                                                }
                                                drag.anchor_is_right = false;
                                                drag.start_x_px = pt.x;
                                                drag.orig_offset_x = clamped_ox;
                                                rt.edit_drag = Some(drag);
                                                switched_slot = true;
                                            }
                                        }
                                    }
                                    if !switched_slot {
                                        let next_ox = (drag.orig_offset_x + dx_dip).clamp(-1600, 1600);
                                        match drag.kind {
                                            WidgetKind::Weather => {
                                                rt.state.config.weather.offset_x = next_ox;
                                                rt.state.config.weather.offset_y = 0;
                                            }
                                            WidgetKind::Music => {
                                                rt.state.config.music.offset_x = next_ox;
                                                rt.state.config.music.offset_y = 0;
                                            }
                                        }
                                    }
                                }
                                EditZone::ResizeLeft | EditZone::ResizeRight => {
                                    let max_w = match drag.kind {
                                        WidgetKind::Weather => 280,
                                        WidgetKind::Music => 520,
                                    };
                                    let (new_w, new_ox) = compute_edit_resize(
                                        drag.orig_width_dip,
                                        drag.orig_offset_x,
                                        dx_dip,
                                        drag.zone == EditZone::ResizeLeft,
                                        drag.anchor_is_right,
                                        48,
                                        max_w,
                                    );
                                    match drag.kind {
                                        WidgetKind::Weather => {
                                            rt.state.config.weather.max_width = new_w;
                                            rt.state.config.weather.offset_x = new_ox;
                                            rt.state.config.weather.offset_y = 0;
                                        }
                                        WidgetKind::Music => {
                                            rt.state.config.music.max_width = new_w;
                                            rt.state.config.music.offset_x = new_ox;
                                            rt.state.config.music.offset_y = 0;
                                        }
                                    }
                                }
                            }
                            apply_config_live(rt, false, false, false);
                            return;
                        }
                        let kind = widget_kind_from_hwnd(rt, hwnd);
                        if rt.state.move_mode {
                            let w_dip = match kind {
                                WidgetKind::Weather => rt.weather_surface.size_dip().0,
                                WidgetKind::Music => rt.music_surface.size_dip().0,
                            };
                            let next_hov = Some((kind, hit_test_edit_zone(x_dip, w_dip)));
                            if rt.state.edit_hover_zone != next_hov {
                                rt.state.edit_hover_zone = next_hov;
                                rerender_widget(rt, kind);
                            }
                            return;
                        }
                        if rt.state.set_hovered(kind, true) {
                            match kind {
                                WidgetKind::Weather => rt.dirty_weather_widget = true,
                                WidgetKind::Music => rt.dirty_music_widget = true,
                            }
                            if rt.state.layout.widgets_adjacent {
                                rt.dirty_weather_widget = true;
                                rt.dirty_music_widget = true;
                            }
                            sync_vsync_pacer(rt);
                        }
                    }
                }
            });
            LRESULT(0)
        }

        WM_CAPTURECHANGED => {
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        if rt.edit_drag.take().is_some() {
                            rt.state.active_edit = None;
                            apply_config_live(rt, true, false, true);
                        }
                    }
                }
            });
            LRESULT(0)
        }

        WM_MOUSELEAVE => {
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        let kind = widget_kind_from_hwnd(rt, hwnd);
                        if rt.state.move_mode {
                            if matches!(rt.state.edit_hover_zone, Some((k, _)) if k == kind) {
                                rt.state.edit_hover_zone = None;
                                rerender_widget(rt, kind);
                            }
                        } else {
                            match kind {
                                WidgetKind::Weather => rt.weather_motion.set_pressed(false),
                                WidgetKind::Music => rt.music_motion.set_pressed(false),
                            }
                            if rt.state.set_hovered(kind, false) {
                                match kind {
                                    WidgetKind::Weather => rt.dirty_weather_widget = true,
                                    WidgetKind::Music => rt.dirty_music_widget = true,
                                }
                                if rt.state.layout.widgets_adjacent {
                                    rt.dirty_weather_widget = true;
                                    rt.dirty_music_widget = true;
                                }
                            }
                            sync_vsync_pacer(rt);
                        }
                    }
                }
            });
            LRESULT(0)
        }

        WM_LBUTTONUP => {
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        if rt.edit_drag.take().is_some() {
                            rt.state.active_edit = None;
                            let _ = ReleaseCapture();
                            apply_config_live(rt, true, false, true);
                            return;
                        }
                        if rt.state.move_mode {
                            return;
                        }
                        let kind = widget_kind_from_hwnd(rt, hwnd);
                        let mon_idx = widget_monitor_index_from_hwnd(rt, hwnd);
                        match kind {
                            WidgetKind::Weather => rt.weather_motion.set_pressed(false),
                            WidgetKind::Music => rt.music_motion.set_pressed(false),
                        }
                        rerender_widget(rt, kind);
                        sync_vsync_pacer(rt);
                        toggle_flyout(rt, kind, mon_idx);
                    }
                }
            });
            LRESULT(0)
        }

        WM_APP_TRAY_CALLBACK => {
            let ev = (lparam.0 & 0xFFFF) as u32;
            if ev == WM_LBUTTONUP {
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            open_settings_window(rt);
                        }
                    }
                });
            } else if ev == WM_RBUTTONUP {
                let (move_mode, music_on, weather_on, lang) = UI_RUNTIME
                    .with(|cell| {
                        cell.try_borrow().ok().and_then(|g| {
                            g.as_ref().map(|rt| {
                                (
                                    rt.state.move_mode,
                                    rt.state.config.music.enabled,
                                    rt.state.config.weather.enabled,
                                    rt.state.config.general.language,
                                )
                            })
                        })
                    })
                    .unwrap_or((false, true, true, crate::config::Language::En));
                let startup_now = is_startup_enabled();
                let cmd = show_tray_context_menu(hwnd, move_mode, music_on, weather_on, startup_now, lang);
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            match cmd {
                                CMD_TRAY_SETTINGS => open_settings_window(rt),
                                CMD_TRAY_MOVE_MODE => toggle_move_mode(rt),
                                CMD_TRAY_TOGGLE_MUSIC => {
                                    rt.state.config.music.enabled = !rt.state.config.music.enabled;
                                    apply_config_live(rt, true, false, true);
                                }
                                CMD_TRAY_TOGGLE_WEATHER => {
                                    rt.state.config.weather.enabled =
                                        !rt.state.config.weather.enabled;
                                    apply_config_live(rt, true, false, true);
                                }
                                CMD_TRAY_REFRESH_WEATHER => rt.weather_service.request_refresh(),
                                CMD_TRAY_RESYNC_SPOTIFY => {
                                    rt.media_service.request_refresh();
                                    rt.lyrics_service.refresh();
                                }
                                CMD_TRAY_STARTUP => toggle_startup_setting(rt),
                                CMD_TRAY_EXIT => destroy_all_windows(rt),
                                _ => {}
                            }
                        }
                    }
                });
            }
            LRESULT(0)
        }

        WM_RBUTTONUP => {
            let startup_now = is_startup_enabled();
            let (move_mode, lang) = UI_RUNTIME
                .with(|cell| {
                    cell.try_borrow()
                        .ok()
                        .and_then(|g| g.as_ref().map(|rt| (rt.state.move_mode, rt.state.config.general.language)))
                })
                .unwrap_or((false, crate::config::Language::En));
            let cmd = show_context_menu(hwnd, move_mode, startup_now, lang);
            match cmd {
                CMD_OPEN_SETTINGS => {
                    UI_RUNTIME.with(|cell| {
                        if let Ok(mut guard) = cell.try_borrow_mut() {
                            if let Some(rt) = guard.as_mut() {
                                open_settings_window(rt);
                            }
                        }
                    });
                }
                CMD_TOGGLE_MOVE_MODE => {
                    UI_RUNTIME.with(|cell| {
                        if let Ok(mut guard) = cell.try_borrow_mut() {
                            if let Some(rt) = guard.as_mut() {
                                toggle_move_mode(rt);
                            }
                        }
                    });
                }
                CMD_OPEN_CONFIG => {
                    UI_RUNTIME.with(|cell| {
                        if let Ok(guard) = cell.try_borrow() {
                            if let Some(rt) = guard.as_ref() {
                                open_path_with_shell(&rt.state.config_path);
                            }
                        }
                    });
                }
                CMD_RELOAD_CONFIG => {
                    UI_RUNTIME.with(|cell| {
                        if let Ok(mut guard) = cell.try_borrow_mut() {
                            if let Some(rt) = guard.as_mut() {
                                match Config::load_or_create_at(&rt.state.config_path) {
                                    Ok(new_cfg) => {
                                        rt.state.theme = detect_taskbar_theme(new_cfg.general.theme);
                                        rt.weather_service.update_config(new_cfg.weather.clone());
                                        rt.state.config = new_cfg.clone();
                                        rt.inspector.update_config(new_cfg);
                                        rt.last_rendered_lyric_key = None;
                                        rerender_widget(rt, WidgetKind::Weather);
                                        rerender_widget(rt, WidgetKind::Music);
                                        if let Some(active) = rt.active_flyout {
                                            rerender_flyout(rt, active);
                                        }
                                        sync_lyrics_timer(rt);
                                        info!("Reloaded config");
                                    }
                                    Err(e) => warn!("Failed to reload config: {e:#}"),
                                }
                            }
                        }
                    });
                }
                CMD_REFRESH_LAYOUT => {
                    UI_RUNTIME.with(|cell| {
                        if let Ok(guard) = cell.try_borrow() {
                            if let Some(rt) = guard.as_ref() {
                                rt.inspector.request_refresh();
                                rt.weather_service.request_refresh();
                                rt.media_service.request_refresh();
                                rt.lyrics_service.refresh();
                            }
                        }
                    });
                }
                CMD_TOGGLE_STARTUP => {
                    let target = !startup_now;
                    match set_startup_enabled(target) {
                        Ok(()) => {
                            info!(enabled = target, "Updated Windows startup registration");
                            UI_RUNTIME.with(|cell| {
                                if let Ok(mut guard) = cell.try_borrow_mut() {
                                    if let Some(rt) = guard.as_mut() {
                                        rt.state.config.general.start_with_windows = target;
                                        if let Err(e) =
                                            rt.state.config.save_to(&rt.state.config_path)
                                        {
                                            warn!("Failed saving config: {e:#}");
                                        }
                                    }
                                }
                            });
                        }
                        Err(e) => warn!("Failed toggling Windows startup: {e:#}"),
                    }
                }
                CMD_QUIT => {
                    UI_RUNTIME.with(|cell| {
                        if let Ok(mut guard) = cell.try_borrow_mut() {
                            if let Some(rt) = guard.as_mut() {
                                destroy_all_windows(rt);
                            }
                        }
                    });
                }
                _ => {}
            }
            LRESULT(0)
        }

        WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        let new_theme = detect_taskbar_theme(rt.state.config.general.theme);
                        let new_accent = detect_windows_accent_color();
                        let theme_changed = new_theme != rt.state.theme;
                        let accent_changed = (new_accent.0 - rt.state.windows_accent.0).abs() > 0.005
                            || (new_accent.1 - rt.state.windows_accent.1).abs() > 0.005
                            || (new_accent.2 - rt.state.windows_accent.2).abs() > 0.005;
                        if theme_changed || accent_changed {
                            rt.state.theme = new_theme;
                            rt.state.windows_accent = new_accent;
                            let _ = apply_flyout_backdrop(rt.weather_flyout_hwnd, new_theme);
                            let _ = apply_flyout_backdrop(rt.music_flyout_hwnd, new_theme);
                            rt.weather_flyout_backdrop =
                                rt.weather_flyout_surface.has_live_frost();
                            rt.music_flyout_backdrop =
                                rt.music_flyout_surface.has_live_frost();
                            if let Some(host) = rt.settings_host.as_ref() {
                                apply_settings_titlebar_theme(host.hwnd, new_theme);
                                host.set_background_theme(new_theme);
                            }
                            if theme_changed {
                                let target = pick_music_palette(rt);
                                trigger_music_palette_fade(rt, target);
                                let w_target = pick_weather_palette(rt);
                                trigger_weather_palette_fade(rt, w_target);
                                info!(theme = ?new_theme, "Taskbar theme changed");
                            }
                            rerender_widget(rt, WidgetKind::Weather);
                            rerender_widget(rt, WidgetKind::Music);
                            if let Some(active) = rt.active_flyout {
                                rerender_flyout(rt, active);
                            }
                            sync_settings_webview(rt);
                        }
                        if msg == WM_SETTINGCHANGE {
                            rt.inspector.request_refresh();
                        }
                    }
                }
            });
            LRESULT(0)
        }

        WM_DISPLAYCHANGE => {
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        info!("Display configuration changed; refreshing taskbar widgets");
                        close_active_flyout_instant(rt, false);
                        rt.inspector.request_refresh();
                    }
                }
            });
            LRESULT(0)
        }

        WM_POWERBROADCAST => {
            if wparam.0 == PBT_APMRESUMEAUTOMATIC as usize
                || wparam.0 == PBT_APMRESUMESUSPEND as usize
            {
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            info!("System resumed from sleep; refreshing widgets and data");
                            close_active_flyout_instant(rt, false);
                            rt.inspector.request_refresh();
                            rt.weather_service.request_refresh();
                            rt.media_service.request_refresh();
                            rt.lyrics_service.refresh();
                        }
                    }
                });
            }
            LRESULT(1)
        }

        WM_DPICHANGED => {
            UI_RUNTIME.with(|cell| {
                if let Ok(guard) = cell.try_borrow() {
                    if let Some(rt) = guard.as_ref() {
                        rt.inspector.request_refresh();
                    }
                }
            });
            LRESULT(0)
        }

        WM_DESTROY => {
            if (hwnd.0 as isize) == HOST_HWND_RAW.load(Ordering::Relaxed) {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }

        other => {
            let tb_msg = TASKBAR_CREATED_MSG.load(Ordering::Relaxed);
            if tb_msg != 0 && other == tb_msg {
                info!("Explorer TaskbarCreated received; re-anchoring widgets");
                refresh_taskbar_pid();
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            close_active_flyout_instant(rt, false);
                            rt.last_zorder_fix = None;
                            rt.zorder_backoff = false;
                            if let Some(tray) = rt.tray_icon.as_mut() {
                                tray.reinstall();
                            }
                            rt.inspector.request_refresh();
                        }
                    }
                });
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

fn perform_music_seek(rt: &mut UiRuntime, target_ms: u64) {
    let clamped = if rt.state.media.timeline.end_ms > 0 {
        target_ms.min(rt.state.media.timeline.end_ms)
    } else {
        target_ms
    };
    let now = Instant::now();
    rt.music_flyout_state.manual_scroll_until = None;
    rt.music_flyout_state.optimistic_seek = Some((clamped, now));
    rt.state.media.timeline.position_ms = clamped;
    rt.state.media.timeline.received_at = now;
    rt.state.media.timeline.last_updated_winrt_ticks = now_winrt_ticks();
    rt.media_service.seek_to_ms(clamped);
    rt.last_rendered_lyric_key = None;
    rt.music_scroll_settling = true;
    rerender_flyout(rt, WidgetKind::Music);
    rerender_widget(rt, WidgetKind::Music);
    sync_vsync_pacer(rt);
}

unsafe extern "system" fn flyout_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),

        WM_PAINT => {
            let _ = ValidateRect(hwnd, None);
            LRESULT(0)
        }

        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) == WA_INACTIVE as usize {
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            let kind = flyout_kind_from_hwnd(rt, hwnd);
                            // Skip immediate hide if already performing a Dynamic Island morph-out.
                            if rt.morphing_out == Some(kind) {
                                return;
                            }
                            if rt.active_flyout == Some(kind) {
                                close_active_flyout(rt, true);
                            }
                        }
                    }
                });
            }
            LRESULT(0)
        }

        WM_TIMER => {
            if wparam.0 == TIMER_FLYOUT_TICK {
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            if rt.active_flyout == Some(WidgetKind::Music) {
                                rt.dirty_music_flyout = true;
                                sync_vsync_pacer(rt);
                            }
                        }
                    }
                });
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }

        WM_SETCURSOR => {
            if (lparam.0 & 0xFFFF) == 1 {
                let want_hand = UI_RUNTIME.with(|cell| {
                    cell.try_borrow()
                        .ok()
                        .and_then(|guard| {
                            guard.as_ref().map(|rt| match flyout_kind_from_hwnd(rt, hwnd) {
                                WidgetKind::Music => {
                                    rt.music_flyout_state.scrubbing
                                        || rt.music_flyout_state.hovered_action.is_some()
                                }
                                WidgetKind::Weather => {
                                    rt.weather_flyout_state.hovered_action.is_some()
                                }
                            })
                        })
                        .unwrap_or(false)
                });
                if let Ok(cur) = LoadCursorW(None, if want_hand { IDC_HAND } else { IDC_ARROW }) {
                    let _ = SetCursor(cur);
                    return LRESULT(1);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }

        WM_MOUSEMOVE => {
            track_mouse_leave(hwnd);
            let (x_dip, y_dip) = flyout_point_in_card_dips(hwnd, lparam);
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        let kind = flyout_kind_from_hwnd(rt, hwnd);
                        let (card_w, card_h) = match kind {
                            WidgetKind::Music => (MUSIC_FLYOUT_W_DIP, MUSIC_FLYOUT_H_DIP),
                            WidgetKind::Weather => (WEATHER_FLYOUT_W_DIP, WEATHER_FLYOUT_H_DIP),
                        };
                        let inside_card =
                            x_dip >= 0.0 && y_dip >= 0.0 && x_dip <= card_w && y_dip <= card_h;
                        match kind {
                            WidgetKind::Music => {
                                if rt.music_flyout_state.volume_scrubbing {
                                    let r = rt.music_flyout_state.volume_bar_rect;
                                    let lvl = ((r.bottom - y_dip) / (r.bottom - r.top).max(1.0))
                                        .clamp(0.0, 1.0);
                                    rt.audio_viz.set_volume(lvl);
                                    rt.dirty_music_flyout = true;
                                    sync_vsync_pacer(rt);
                                    return;
                                }
                                if rt.music_flyout_state.scrubbing {
                                    let r = rt.music_flyout_state.progress_bar_rect;
                                    let frac = bar_x_to_fraction(x_dip, r.left, r.right);
                                    rt.music_flyout_state.scrub_frac = frac;
                                    rt.music_flyout_state.hover_bar_frac = Some(frac);
                                    rt.dirty_music_flyout = true;
                                    sync_vsync_pacer(rt);
                                    return;
                                }
                                if !inside_card && rt.music_flyout_state.pressed_action.is_none() {
                                    let had_hov =
                                        rt.music_flyout_state.hovered_action.take().is_some();
                                    let had_frac =
                                        rt.music_flyout_state.hover_bar_frac.take().is_some();
                                    if had_hov || had_frac {
                                        rt.dirty_music_flyout = true;
                                        sync_vsync_pacer(rt);
                                    }
                                    return;
                                }
                                let hov = rt.music_flyout_state.hit_test(x_dip, y_dip);
                                let old_hov = rt.music_flyout_state.hovered_action;
                                let old_frac = rt.music_flyout_state.hover_bar_frac;
                                let new_frac = if hov == Some(MusicFlyoutAction::SeekBar) {
                                    let r = rt.music_flyout_state.progress_bar_rect;
                                    Some(bar_x_to_fraction(x_dip, r.left, r.right))
                                } else {
                                    None
                                };
                                let frac_changed = match (old_frac, new_frac) {
                                    (Some(a), Some(b)) => (a - b).abs() >= 0.004,
                                    (None, None) => false,
                                    _ => true,
                                };
                                if hov != old_hov || frac_changed {
                                    rt.music_flyout_state.hovered_action = hov;
                                    rt.music_flyout_state.hover_bar_frac = new_frac;
                                    rt.dirty_music_flyout = true;
                                    sync_vsync_pacer(rt);
                                }
                            }
                            WidgetKind::Weather => {
                                if rt.weather_flyout_state.dragging_hourly.is_some() {
                                    rt.weather_flyout_state.move_hourly_drag(x_dip, Instant::now());
                                    rt.weather_flyout_state.cursor_pos = Some((x_dip, y_dip));
                                    rt.dirty_weather_flyout = true;
                                    sync_vsync_pacer(rt);
                                    return;
                                }
                                if !inside_card && rt.weather_flyout_state.pressed_action.is_none() {
                                    let had_hov =
                                        rt.weather_flyout_state.hovered_action.take().is_some();
                                    let had_pos =
                                        rt.weather_flyout_state.cursor_pos.take().is_some();
                                    if had_hov || had_pos {
                                        rt.dirty_weather_flyout = true;
                                        sync_vsync_pacer(rt);
                                    }
                                    return;
                                }
                                let old_pos = rt.weather_flyout_state.cursor_pos;
                                let moved = match old_pos {
                                    Some((ox, oy)) => (ox - x_dip).hypot(oy - y_dip) >= 1.5,
                                    None => true,
                                };
                                rt.weather_flyout_state.cursor_pos = Some((x_dip, y_dip));
                                let hov = rt.weather_flyout_state.hit_test(x_dip, y_dip);
                                if hov != rt.weather_flyout_state.hovered_action || moved {
                                    rt.weather_flyout_state.hovered_action = hov;
                                    rt.dirty_weather_flyout = true;
                                    sync_vsync_pacer(rt);
                                }
                            }
                        }
                    }
                }
            });
            LRESULT(0)
        }

        WM_MOUSELEAVE => {
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        let kind = flyout_kind_from_hwnd(rt, hwnd);
                        match kind {
                            WidgetKind::Music => {
                                let had_hov = rt.music_flyout_state.hovered_action.take().is_some();
                                let had_press = rt.music_flyout_state.pressed_action.take().is_some();
                                let had_frac = rt.music_flyout_state.hover_bar_frac.take().is_some();
                                if had_hov || had_press || had_frac {
                                    rerender_flyout(rt, WidgetKind::Music);
                                    sync_vsync_pacer(rt);
                                }
                            }
                            WidgetKind::Weather => {
                                let had_hov = rt.weather_flyout_state.hovered_action.take().is_some();
                                let had_press = rt.weather_flyout_state.pressed_action.take().is_some();
                                let had_pos = rt.weather_flyout_state.cursor_pos.take().is_some();
                                if had_hov || had_press || had_pos {
                                    rerender_flyout(rt, WidgetKind::Weather);
                                    sync_vsync_pacer(rt);
                                }
                            }
                        }
                    }
                }
            });
            LRESULT(0)
        }

        WM_LBUTTONDOWN => {
            let (x_dip, y_dip) = flyout_point_in_card_dips(hwnd, lparam);
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        let kind = flyout_kind_from_hwnd(rt, hwnd);
                        let (card_w, card_h) = match kind {
                            WidgetKind::Music => (MUSIC_FLYOUT_W_DIP, MUSIC_FLYOUT_H_DIP),
                            WidgetKind::Weather => (WEATHER_FLYOUT_W_DIP, WEATHER_FLYOUT_H_DIP),
                        };
                        if x_dip < 0.0 || y_dip < 0.0 || x_dip > card_w || y_dip > card_h {
                            close_active_flyout(rt, true);
                            return;
                        }
                        match kind {
                            WidgetKind::Music => {
                                if rt.music_flyout_state.hit_test(x_dip, y_dip)
                                    == Some(MusicFlyoutAction::VolumeSlider)
                                {
                                    let r = rt.music_flyout_state.volume_bar_rect;
                                    let lvl = ((r.bottom - y_dip) / (r.bottom - r.top).max(1.0))
                                        .clamp(0.0, 1.0);
                                    rt.music_flyout_state.volume_scrubbing = true;
                                    rt.audio_viz.set_volume(lvl);
                                    SetCapture(hwnd);
                                    rt.dirty_music_flyout = true;
                                    sync_vsync_pacer(rt);
                                } else if rt.state.media.active
                                    && rt.state.media.timeline.end_ms
                                        > rt.state.media.timeline.start_ms
                                    && rt.music_flyout_state.hit_test(x_dip, y_dip)
                                        == Some(MusicFlyoutAction::SeekBar)
                                {
                                    let r = rt.music_flyout_state.progress_bar_rect;
                                    let frac = bar_x_to_fraction(x_dip, r.left, r.right);
                                    rt.music_flyout_state.scrubbing = true;
                                    rt.music_flyout_state.scrub_frac = frac;
                                    rt.music_flyout_state.hover_bar_frac = Some(frac);
                                    rt.music_flyout_state.hovered_action =
                                        Some(MusicFlyoutAction::SeekBar);
                                    SetCapture(hwnd);
                                    rt.dirty_music_flyout = true;
                                    sync_vsync_pacer(rt);
                                } else if let Some(act) = rt.music_flyout_state.hit_test(x_dip, y_dip) {
                                    rt.music_flyout_state.pressed_action = Some(act);
                                    SetCapture(hwnd);
                                    rt.dirty_music_flyout = true;
                                    sync_vsync_pacer(rt);
                                }
                            }
                            WidgetKind::Weather => {
                                if rt.weather_flyout_state.screen == WeatherScreen::Overview
                                    && !rt.weather_flyout_state.show_location_prompt
                                    && !rt.weather_flyout_state.editing_city
                                    && rt.weather_flyout_state.hourly_max_scroll > 1.0
                                    && rt.weather_flyout_state.is_point_in_hourly_strip(x_dip, y_dip)
                                    && !matches!(
                                        rt.weather_flyout_state.hit_test(x_dip, y_dip),
                                        Some(
                                            WeatherFlyoutAction::HourlyScrollLeft
                                                | WeatherFlyoutAction::HourlyScrollRight
                                        )
                                    )
                                {
                                    rt.weather_flyout_state.begin_hourly_drag(x_dip, Instant::now());
                                    SetCapture(hwnd);
                                } else if let Some(act) = rt.weather_flyout_state.hit_test(x_dip, y_dip) {
                                    rt.weather_flyout_state.pressed_action = Some(act);
                                    SetCapture(hwnd);
                                    rt.dirty_weather_flyout = true;
                                    sync_vsync_pacer(rt);
                                }
                            }
                        }
                    }
                }
            });
            LRESULT(0)
        }

        WM_CAPTURECHANGED => {
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        match flyout_kind_from_hwnd(rt, hwnd) {
                            WidgetKind::Music => {
                                rt.music_flyout_state.pressed_action = None;
                                if rt.music_flyout_state.volume_scrubbing {
                                    rt.music_flyout_state.volume_scrubbing = false;
                                    rt.dirty_music_flyout = true;
                                }
                                if rt.music_flyout_state.scrubbing {
                                    rt.music_flyout_state.scrubbing = false;
                                    rt.music_flyout_state.hover_bar_frac = None;
                                    rerender_flyout(rt, WidgetKind::Music);
                                }
                                sync_vsync_pacer(rt);
                            }
                            WidgetKind::Weather => {
                                rt.weather_flyout_state.pressed_action = None;
                                rt.weather_flyout_state.end_hourly_drag();
                                sync_vsync_pacer(rt);
                            }
                        }
                    }
                }
            });
            LRESULT(0)
        }

        WM_LBUTTONUP => {
            let (x_dip, y_dip) = flyout_point_in_card_dips(hwnd, lparam);
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        let kind = flyout_kind_from_hwnd(rt, hwnd);
                        match kind {
                            WidgetKind::Music => {
                                let pressed = rt.music_flyout_state.pressed_action.take();
                                if rt.music_flyout_state.volume_scrubbing {
                                    let r = rt.music_flyout_state.volume_bar_rect;
                                    let lvl = ((r.bottom - y_dip) / (r.bottom - r.top).max(1.0))
                                        .clamp(0.0, 1.0);
                                    rt.music_flyout_state.volume_scrubbing = false;
                                    let _ = ReleaseCapture();
                                    rt.audio_viz.set_volume(lvl);
                                    rt.dirty_music_flyout = true;
                                    sync_vsync_pacer(rt);
                                    return;
                                }
                                if rt.music_flyout_state.scrubbing {
                                    let r = rt.music_flyout_state.progress_bar_rect;
                                    let frac = bar_x_to_fraction(x_dip, r.left, r.right);
                                    rt.music_flyout_state.scrubbing = false;
                                    rt.music_flyout_state.scrub_frac = frac;
                                    rt.music_flyout_state.hover_bar_frac = Some(frac);
                                    let _ = ReleaseCapture();
                                    let start_ms = rt.state.media.timeline.start_ms;
                                    let end_ms = rt.state.media.timeline.end_ms;
                                    if rt.state.media.active && end_ms > start_ms {
                                        let target_ms = fraction_to_seek_ms(frac, start_ms, end_ms);
                                        perform_music_seek(rt, target_ms);
                                    } else {
                                        rt.dirty_music_flyout = true;
                                        sync_vsync_pacer(rt);
                                    }
                                    return;
                                }
                                if pressed.is_some() {
                                    let _ = ReleaseCapture();
                                }
                                let hit = rt.music_flyout_state.hit_test(x_dip, y_dip);
                                let action_to_run = match (pressed, hit) {
                                    (Some(p), Some(h)) if p == h => Some(p),
                                    (None, Some(h)) => Some(h),
                                    _ => None,
                                };
                                if let Some(action) = action_to_run {
                                    rt.music_flyout_state.trigger_click(action);
                                    match action {
                                        MusicFlyoutAction::Previous => rt.media_service.previous(),
                                        MusicFlyoutAction::TogglePlayPause => {
                                            rt.media_service.toggle_play_pause()
                                        }
                                        MusicFlyoutAction::Next => rt.media_service.next(),
                                        MusicFlyoutAction::ToggleTaskbarLyrics => {
                                            rt.state.config.music.show_lyrics_on_taskbar =
                                                !rt.state.config.music.show_lyrics_on_taskbar;
                                            if let Err(e) =
                                                rt.state.config.save_to(&rt.state.config_path)
                                            {
                                                warn!("Failed saving config: {e:#}");
                                            }
                                            rt.last_rendered_lyric_key = None;
                                            rerender_widget(rt, WidgetKind::Music);
                                            sync_lyrics_timer(rt);
                                        }
                                        MusicFlyoutAction::SeekBar => {
                                            let start_ms = rt.state.media.timeline.start_ms;
                                            let end_ms = rt.state.media.timeline.end_ms;
                                            if rt.state.media.active && end_ms > start_ms {
                                                let r = rt.music_flyout_state.progress_bar_rect;
                                                let frac = bar_x_to_fraction(x_dip, r.left, r.right);
                                                let target_ms =
                                                    fraction_to_seek_ms(frac, start_ms, end_ms);
                                                perform_music_seek(rt, target_ms);
                                            }
                                        }
                                        MusicFlyoutAction::SeekLyric { target_ms, .. } => {
                                            if rt.state.media.active {
                                                perform_music_seek(rt, target_ms);
                                            }
                                        }
                                        MusicFlyoutAction::VolumeSlider => {
                                            let r = rt.music_flyout_state.volume_bar_rect;
                                            let lvl = ((r.bottom - y_dip)
                                                / (r.bottom - r.top).max(1.0))
                                            .clamp(0.0, 1.0);
                                            rt.audio_viz.set_volume(lvl);
                                        }
                                        MusicFlyoutAction::ToggleMute => {
                                            rt.audio_viz.toggle_mute();
                                        }
                                    }
                                    rt.dirty_music_flyout = true;
                                    sync_vsync_pacer(rt);
                                } else if pressed.is_some() {
                                    rt.dirty_music_flyout = true;
                                    sync_vsync_pacer(rt);
                                }
                            }
                            WidgetKind::Weather => {
                                let pressed = rt.weather_flyout_state.pressed_action.take();
                                if rt.weather_flyout_state.end_hourly_drag() {
                                    let _ = ReleaseCapture();
                                    rt.weather_scroll_settling = true;
                                    sync_vsync_pacer(rt);
                                    return;
                                }
                                if pressed.is_some() {
                                    let _ = ReleaseCapture();
                                }
                                let hit = rt.weather_flyout_state.hit_test(x_dip, y_dip);
                                let action_to_run = match (pressed, hit) {
                                    (Some(p), Some(h)) if p == h => Some(p),
                                    (None, Some(h)) => Some(h),
                                    _ => None,
                                };
                                if let Some(action) = action_to_run {
                                    rt.weather_flyout_state.trigger_click(action);
                                    match action {
                                        WeatherFlyoutAction::ToggleCityEdit => {
                                            if rt.weather_flyout_state.editing_city {
                                                rt.weather_flyout_state.cancel_edit();
                                            } else {
                                                let city = rt.state.config.weather.city.clone();
                                                rt.weather_flyout_state.start_city_edit(&city);
                                            }
                                        }
                                        WeatherFlyoutAction::FocusCityInput => {}
                                        WeatherFlyoutAction::SelectCitySuggestion(idx) => {
                                            if let Some(sug) = rt.weather_flyout_state.city_suggestions.get(idx).cloned() {
                                                rt.state.config.weather.city = sug.name;
                                                rt.state.config.weather.latitude = Some(sug.latitude);
                                                rt.state.config.weather.longitude = Some(sug.longitude);
                                                rt.state.config.weather.auto_location = false;
                                                rt.weather_flyout_state.cancel_edit();
                                                apply_config_live(rt, true, true, false);
                                            }
                                        }
                                        WeatherFlyoutAction::RequestAutoLocation => {
                                            rt.weather_flyout_state.location_error = None;
                                            if rt.state.config.weather.location_consent_granted {
                                                rt.pending_location_enable_auto = true;
                                                rt.weather_flyout_state.locating = true;
                                                rt.weather_service.detect_location(rt.state.config.general.language);
                                            } else {
                                                rt.weather_flyout_state.show_location_prompt = true;
                                                rt.weather_flyout_state.hovered_action = None;
                                                rt.weather_flyout_state.pressed_action = None;
                                            }
                                        }
                                        WeatherFlyoutAction::DisableAutoLocation => {
                                            rt.pending_location_enable_auto = false;
                                            rt.weather_flyout_state.locating = false;
                                            rt.weather_flyout_state.location_error = None;
                                            rt.state.config.weather.auto_location = false;
                                            apply_config_live(rt, true, false, false);
                                        }
                                        WeatherFlyoutAction::ConfirmLocationConsent => {
                                            rt.weather_flyout_state.show_location_prompt = false;
                                            rt.weather_flyout_state.locating = true;
                                            rt.weather_flyout_state.location_error = None;
                                            rt.pending_location_enable_auto = true;
                                            rt.state.config.weather.location_consent_granted = true;
                                            rt.state.config.weather.auto_location = true;
                                            if let Err(e) = rt.state.config.save_to(&rt.state.config_path) {
                                                warn!("Failed saving config: {e:#}");
                                            }
                                            rt.weather_service.detect_location(rt.state.config.general.language);
                                            sync_settings_webview(rt);
                                        }
                                        WeatherFlyoutAction::DismissLocationConsent => {
                                            rt.weather_flyout_state.show_location_prompt = false;
                                            rt.weather_flyout_state.hovered_action = None;
                                            rt.weather_flyout_state.pressed_action = None;
                                        }
                                        WeatherFlyoutAction::ConsumeModalBody => {}
                                        WeatherFlyoutAction::OpenDetail(target) => {
                                            rt.weather_flyout_state.push_screen(target);
                                            rt.weather_scroll_settling = true;
                                        }
                                        WeatherFlyoutAction::NavigateBack => {
                                            if rt.weather_flyout_state.pop_screen() {
                                                rt.weather_scroll_settling = true;
                                            }
                                        }
                                        WeatherFlyoutAction::SelectDailyDay(idx) => {
                                            rt.weather_flyout_state.selected_day = idx;
                                        }
                                        WeatherFlyoutAction::HourlyScrollLeft => {
                                            rt.weather_flyout_state.scroll_hourly_by(-180.0);
                                            rt.weather_scroll_settling = true;
                                        }
                                        WeatherFlyoutAction::HourlyScrollRight => {
                                            rt.weather_flyout_state.scroll_hourly_by(180.0);
                                            rt.weather_scroll_settling = true;
                                        }
                                    }
                                    rt.dirty_weather_flyout = true;
                                    sync_vsync_pacer(rt);
                                } else if pressed.is_some() {
                                    rt.dirty_weather_flyout = true;
                                    sync_vsync_pacer(rt);
                                }
                            }
                        }
                    }
                }
            });
            LRESULT(0)
        }

        WM_XBUTTONUP => {
            let xbtn = (wparam.0 >> 16) & 0xFFFF;
            if xbtn == 1 {
                UI_RUNTIME.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(rt) = guard.as_mut() {
                            if flyout_kind_from_hwnd(rt, hwnd) == WidgetKind::Weather
                                && rt.weather_flyout_state.pop_screen()
                            {
                                rt.weather_scroll_settling = true;
                                rerender_flyout(rt, WidgetKind::Weather);
                                sync_vsync_pacer(rt);
                            }
                        }
                    }
                });
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }

        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
            let shift_held = (wparam.0 & 0x0004) != 0;
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        match flyout_kind_from_hwnd(rt, hwnd) {
                            WidgetKind::Music => {
                                let in_sound_wing = matches!(
                                    rt.music_flyout_state.hovered_action,
                                    Some(MusicFlyoutAction::VolumeSlider | MusicFlyoutAction::ToggleMute)
                                );
                                if in_sound_wing {
                                    let step = (delta as f32 / 120.0) * 0.05;
                                    let cur = rt.audio_viz.snapshot().volume;
                                    rt.audio_viz.set_volume((cur + step).clamp(0.0, 1.0));
                                    rt.dirty_music_flyout = true;
                                    sync_vsync_pacer(rt);
                                } else {
                                    rt.music_flyout_state.on_mouse_wheel(delta);
                                    rt.music_scroll_settling = true;
                                    sync_vsync_pacer(rt);
                                }
                            }
                            WidgetKind::Weather => {
                                if shift_held
                                    && rt.weather_flyout_state.screen == WeatherScreen::Overview
                                    && rt.weather_flyout_state.hourly_max_scroll > 1.0
                                {
                                    let step = -(delta as f32 / 120.0) * 100.0;
                                    rt.weather_flyout_state.scroll_hourly_by(step);
                                } else {
                                    rt.weather_flyout_state.on_mouse_wheel(delta);
                                }
                                rt.weather_scroll_settling = true;
                                sync_vsync_pacer(rt);
                            }
                        }
                    }
                }
            });
            LRESULT(0)
        }

        WM_MOUSEHWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        if flyout_kind_from_hwnd(rt, hwnd) == WidgetKind::Weather
                            && rt.weather_flyout_state.screen == WeatherScreen::Overview
                            && rt.weather_flyout_state.hourly_max_scroll > 1.0
                        {
                            let step = (delta as f32 / 120.0) * 100.0;
                            rt.weather_flyout_state.scroll_hourly_by(step);
                            rt.weather_scroll_settling = true;
                            sync_vsync_pacer(rt);
                        }
                    }
                }
            });
            LRESULT(0)
        }

        WM_KEYDOWN => {
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        let kind = flyout_kind_from_hwnd(rt, hwnd);
                        match wparam.0 {
                            VK_ESCAPE => {
                                if kind == WidgetKind::Weather
                                    && rt.weather_flyout_state.show_location_prompt
                                {
                                    rt.weather_flyout_state.show_location_prompt = false;
                                    rerender_flyout(rt, WidgetKind::Weather);
                                } else if kind == WidgetKind::Weather
                                    && rt.weather_flyout_state.editing_city
                                {
                                    rt.weather_flyout_state.cancel_edit();
                                    rerender_flyout(rt, WidgetKind::Weather);
                                } else if kind == WidgetKind::Weather
                                    && rt.weather_flyout_state.pop_screen()
                                {
                                    rt.weather_scroll_settling = true;
                                    rerender_flyout(rt, WidgetKind::Weather);
                                    sync_vsync_pacer(rt);
                                } else {
                                    close_active_flyout(rt, true);
                                }
                            }
                            VK_UP if kind == WidgetKind::Weather && rt.weather_flyout_state.editing_city => {
                                rt.weather_flyout_state.move_suggestion(-1);
                                rerender_flyout(rt, WidgetKind::Weather);
                            }
                            VK_DOWN if kind == WidgetKind::Weather && rt.weather_flyout_state.editing_city => {
                                rt.weather_flyout_state.move_suggestion(1);
                                rerender_flyout(rt, WidgetKind::Weather);
                            }
                            VK_RETURN if kind == WidgetKind::Weather => {
                                if let Some(idx) = rt.weather_flyout_state.selected_suggestion {
                                    if let Some(sug) = rt.weather_flyout_state.city_suggestions.get(idx).cloned() {
                                        rt.state.config.weather.city = sug.name;
                                        rt.state.config.weather.latitude = Some(sug.latitude);
                                        rt.state.config.weather.longitude = Some(sug.longitude);
                                        rt.state.config.weather.auto_location = false;
                                        rt.weather_flyout_state.cancel_edit();
                                        apply_config_live(rt, true, true, false);
                                        return;
                                    }
                                }
                                if let Some(new_city) =
                                    rt.weather_flyout_state.take_submitted_city()
                                {
                                    rt.state.config.weather.city = new_city;
                                    rt.state.config.weather.latitude = None;
                                    rt.state.config.weather.longitude = None;
                                    rt.state.config.weather.auto_location = false;
                                    apply_config_live(rt, true, true, false);
                                }
                            }
                            VK_BACK if kind == WidgetKind::Weather => {
                                if rt.weather_flyout_state.editing_city {
                                    rt.weather_flyout_state.backspace();
                                    let q = rt.weather_flyout_state.city_input.clone();
                                    if q.trim().chars().count() >= 2 {
                                        rt.weather_flyout_state.city_search_loading = true;
                                        rt.weather_service.search_cities(
                                            q,
                                            rt.state.config.general.language,
                                            CitySearchTarget::Flyout,
                                        );
                                    } else {
                                        rt.weather_flyout_state.city_search_loading = false;
                                        rt.weather_flyout_state.city_suggestions.clear();
                                    }
                                    rerender_flyout(rt, WidgetKind::Weather);
                                }
                            }
                            _ => {}
                        }
                    }
                }
            });
            LRESULT(0)
        }

        WM_CHAR => {
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        if flyout_kind_from_hwnd(rt, hwnd) == WidgetKind::Weather
                            && rt.weather_flyout_state.editing_city
                        {
                            if let Some(ch) = char::from_u32(wparam.0 as u32) {
                                if !ch.is_control() {
                                    rt.weather_flyout_state.push_char(ch);
                                    let q = rt.weather_flyout_state.city_input.clone();
                                    if q.trim().chars().count() >= 2 {
                                        rt.weather_flyout_state.city_search_loading = true;
                                        rt.weather_service.search_cities(
                                            q,
                                            rt.state.config.general.language,
                                            CitySearchTarget::Flyout,
                                        );
                                    } else {
                                        rt.weather_flyout_state.city_search_loading = false;
                                        rt.weather_flyout_state.city_suggestions.clear();
                                    }
                                    rerender_flyout(rt, WidgetKind::Weather);
                                }
                            }
                        }
                    }
                }
            });
            LRESULT(0)
        }

        WM_DPICHANGED => {
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        close_active_flyout(rt, false);
                    }
                }
            });
            LRESULT(0)
        }

        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => {
            let theme = UI_RUNTIME
                .with(|cell| {
                    cell.try_borrow()
                        .ok()
                        .and_then(|g| g.as_ref().map(|rt| rt.state.theme))
                })
                .unwrap_or(ResolvedTheme::Dark);
            let backdrop_supported = UI_RUNTIME
                .with(|cell| {
                    cell.try_borrow()
                        .ok()
                        .and_then(|g| {
                            g.as_ref()
                                .and_then(|rt| rt.settings_host.as_ref().map(|h| h.backdrop_supported))
                        })
                })
                .unwrap_or(false);
            paint_settings_bg(hwnd, HDC(wparam.0 as *mut _), theme, backdrop_supported);
            LRESULT(1)
        }

        WM_PAINT => {
            let _ = ValidateRect(hwnd, None);
            LRESULT(0)
        }

        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) != WA_INACTIVE as usize {
                let (cw, ch) = get_client_size(hwnd);
                UI_RUNTIME.with(|cell| {
                    if let Ok(guard) = cell.try_borrow() {
                        if let Some(rt) = guard.as_ref() {
                            if let Some(host) = rt.settings_host.as_ref() {
                                if host.hwnd == hwnd {
                                    host.resize(cw, ch);
                                }
                            }
                        }
                    }
                });
            }
            LRESULT(0)
        }

        WM_SIZE => {
            let (cw, ch) = get_client_size(hwnd);
            UI_RUNTIME.with(|cell| {
                if let Ok(guard) = cell.try_borrow() {
                    if let Some(rt) = guard.as_ref() {
                        if let Some(host) = rt.settings_host.as_ref() {
                            if host.hwnd == hwnd {
                                host.resize(cw, ch);
                            }
                        }
                    }
                }
            });
            LRESULT(0)
        }

        WM_GETMINMAXINFO => {
            let mmi = lparam.0 as *mut MINMAXINFO;
            if !mmi.is_null() {
                let dpi = GetDpiForWindow(hwnd).max(96) as f32;
                let scale = dpi / 96.0;
                (*mmi).ptMinTrackSize.x = (SETTINGS_MIN_W_DIP * scale).round() as i32;
                (*mmi).ptMinTrackSize.y = (SETTINGS_MIN_H_DIP * scale).round() as i32;
            }
            LRESULT(0)
        }

        WM_DPICHANGED => {
            let suggested = lparam.0 as *const windows::Win32::Foundation::RECT;
            if !suggested.is_null() {
                let rc = *suggested;
                let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowPos(
                    hwnd,
                    None,
                    rc.left,
                    rc.top,
                    rc.right - rc.left,
                    rc.bottom - rc.top,
                    windows::Win32::UI::WindowsAndMessaging::SWP_NOZORDER
                        | windows::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE,
                );
            }
            let (cw, ch) = get_client_size(hwnd);
            UI_RUNTIME.with(|cell| {
                if let Ok(guard) = cell.try_borrow() {
                    if let Some(rt) = guard.as_ref() {
                        if let Some(host) = rt.settings_host.as_ref() {
                            if host.hwnd == hwnd {
                                host.resize(cw, ch);
                            }
                        }
                    }
                }
            });
            LRESULT(0)
        }

        WM_CLOSE => {
            UI_RUNTIME.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(rt) = guard.as_mut() {
                        close_settings_window(rt);
                    }
                }
            });
            LRESULT(0)
        }

        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
