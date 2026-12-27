use std::f32::consts::PI;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::Serialize;
use tracing::warn;
use windows::core::{implement, Interface, GUID, HRESULT, PROPVARIANT};
use windows::Win32::Foundation::{CloseHandle, BOOL, RPC_E_CHANGED_MODE};
use windows::Win32::Media::Audio::{
    eConsole, eMultimedia, eRender, ActivateAudioInterfaceAsync, AudioSessionStateActive,
    IActivateAudioInterfaceAsyncOperation, IActivateAudioInterfaceCompletionHandler,
    IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient, IAudioClient,
    IAudioSessionControl2, IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator,
    ISimpleAudioVolume, MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDIOCLIENT_ACTIVATION_PARAMS,
    AUDIOCLIENT_ACTIVATION_PARAMS_0, AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
    AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS, PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
    VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, WAVEFORMATEX, WAVEFORMATEXTENSIBLE, WAVE_FORMAT_PCM,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, BLOB, CLSCTX_ALL,
    COINIT_MULTITHREADED,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::System::Variant::VT_BLOB;

pub const AUDIO_VIZ_BANDS: usize = 8;

/// Logarithmic frequency band edges (Hz) for the 8 perceptual spectrum bands.
const BAND_EDGES_HZ: [(f32, f32); AUDIO_VIZ_BANDS] = [
    (25.0, 75.0),
    (75.0, 160.0),
    (160.0, 340.0),
    (340.0, 720.0),
    (720.0, 1500.0),
    (1500.0, 3200.0),
    (3200.0, 6800.0),
    (6800.0, 15000.0),
];

/// Gentle perceptual pink-noise tilt compensation so treble dances alongside bass.
const BAND_GAINS: [f32; AUDIO_VIZ_BANDS] = [1.0, 1.15, 1.30, 1.48, 1.65, 1.88, 2.20, 2.55];

const RING_LEN: usize = 1024;
const FFT_BITS: u32 = 10; // 2^10 = 1024
const NO_PENDING_VOLUME: u32 = u32::MAX;

const WAVE_FORMAT_IEEE_FLOAT: u16 = 0x0003;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;

const KSDATAFORMAT_SUBTYPE_PCM: GUID =
    GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);
const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT: GUID =
    GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);

const ATTACK_COEFF: f32 = 0.62;
const RELEASE_COEFF: f32 = 0.20;
const PEAK_RELEASE_COEFF: f32 = 0.14;
const SILENCE_RMS_THRESHOLD: f32 = 0.00015;
const AGC_ATTACK: f32 = 1.0;
const AGC_DECAY: f32 = 0.988;
const AGC_FLOOR: f32 = 0.012;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AudioAppInfo {
    pub exe_name: String,
    pub display_name: String,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct AudioVizSnapshot {
    /// 8 perceptual frequency bands in `[0.0, 1.0]`:
    /// 0: sub-bass, 1: bass, 2: low-mid, 3: warm-mid, 4: vocal, 5: upper-mid, 6: presence, 7: treble
    pub bands: [f32; AUDIO_VIZ_BANDS],
    /// Combined punchy bass energy in `[0.0, 1.0]` for subtle bass-reactive glow/pulse.
    pub bass: f32,
    /// Overall peak loudness in `[0.0, 1.0]`.
    #[allow(dead_code)]
    pub peak: f32,
    /// Current target music app session volume in `[0.0, 1.0]`.
    pub volume: f32,
    /// Current target music app session mute state.
    pub muted: bool,
    /// `true` when at least one matching audio session exists for the target music app.
    pub volume_available: bool,
    /// `true` when WASAPI loopback is capturing active non-silent audio.
    pub active: bool,
}

#[derive(Default)]
struct WakeState {
    active: bool,
    shutdown: bool,
    eq_source_dirty: bool,
    apps_refresh_requested: bool,
}

struct SharedState {
    bands: [AtomicU32; AUDIO_VIZ_BANDS],
    bass: AtomicU32,
    peak: AtomicU32,
    volume: AtomicU32,
    muted: AtomicBool,
    volume_available: AtomicBool,
    active: AtomicBool,
    pending_volume: AtomicU32,
    pending_toggle_mute: AtomicBool,
    volume_target_exe: Mutex<String>,
    eq_source: Mutex<String>,
    available_apps: Mutex<Vec<AudioAppInfo>>,
    wake_lock: Mutex<WakeState>,
    wake_cv: Condvar,
}

impl SharedState {
    fn new() -> Self {
        Self {
            bands: std::array::from_fn(|_| AtomicU32::new(0.0f32.to_bits())),
            bass: AtomicU32::new(0.0f32.to_bits()),
            peak: AtomicU32::new(0.0f32.to_bits()),
            volume: AtomicU32::new(0.0f32.to_bits()),
            muted: AtomicBool::new(false),
            volume_available: AtomicBool::new(false),
            active: AtomicBool::new(false),
            pending_volume: AtomicU32::new(NO_PENDING_VOLUME),
            pending_toggle_mute: AtomicBool::new(false),
            volume_target_exe: Mutex::new("spotify.exe".to_string()),
            eq_source: Mutex::new("system".to_string()),
            available_apps: Mutex::new(Vec::new()),
            wake_lock: Mutex::new(WakeState::default()),
            wake_cv: Condvar::new(),
        }
    }

    fn store_levels(&self, bands: &[f32; AUDIO_VIZ_BANDS], bass: f32, peak: f32, active: bool) {
        for (dst, &val) in self.bands.iter().zip(bands.iter()) {
            dst.store(val.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        }
        self.bass.store(bass.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        self.peak.store(peak.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        self.active.store(active, Ordering::Relaxed);
    }

    fn store_app_volume(&self, volume: f32, muted: bool, available: bool) {
        self.volume
            .store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        self.muted.store(muted, Ordering::Relaxed);
        self.volume_available.store(available, Ordering::Relaxed);
    }

    fn has_pending_control(&self) -> bool {
        self.pending_volume.load(Ordering::Relaxed) != NO_PENDING_VOLUME
            || self.pending_toggle_mute.load(Ordering::Relaxed)
    }
}

pub struct AudioVizService {
    shared: Arc<SharedState>,
    worker: Option<JoinHandle<()>>,
}

impl AudioVizService {
    pub fn spawn() -> Self {
        let shared = Arc::new(SharedState::new());
        let worker_shared = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name("tw-audio-viz".to_string())
            .spawn(move || worker_main(worker_shared))
            .ok();
        Self { shared, worker }
    }

    pub fn set_active(&self, active: bool) {
        if let Ok(mut state) = self.shared.wake_lock.lock() {
            if state.active != active {
                state.active = active;
                self.shared.wake_cv.notify_all();
            }
        }
    }

    pub fn set_volume_target_exe(&self, exe_lower: Option<String>) {
        let target = exe_lower
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "spotify.exe".to_string());
        if let Ok(mut cur) = self.shared.volume_target_exe.lock() {
            if *cur != target {
                *cur = target;
                if let Ok(mut st) = self.shared.wake_lock.lock() {
                    st.eq_source_dirty = true;
                }
                self.shared.wake_cv.notify_all();
            }
        }
    }

    pub fn set_eq_source(&self, source: String) {
        let trimmed = source.trim().to_string();
        let next = if trimmed.is_empty() {
            "system".to_string()
        } else {
            trimmed
        };
        if let Ok(mut cur) = self.shared.eq_source.lock() {
            if *cur != next {
                *cur = next;
                if let Ok(mut st) = self.shared.wake_lock.lock() {
                    st.eq_source_dirty = true;
                }
                self.shared.wake_cv.notify_all();
            }
        }
    }

    pub fn refresh_audio_apps(&self) {
        if let Ok(mut st) = self.shared.wake_lock.lock() {
            st.apps_refresh_requested = true;
            self.shared.wake_cv.notify_all();
        }
    }

    pub fn available_audio_apps(&self) -> Vec<AudioAppInfo> {
        self.shared
            .available_apps
            .lock()
            .map(|v| v.clone())
            .unwrap_or_default()
    }

    pub fn snapshot(&self) -> AudioVizSnapshot {
        let bands = std::array::from_fn(|i| {
            f32::from_bits(self.shared.bands[i].load(Ordering::Relaxed)).clamp(0.0, 1.0)
        });
        AudioVizSnapshot {
            bands,
            bass: f32::from_bits(self.shared.bass.load(Ordering::Relaxed)).clamp(0.0, 1.0),
            peak: f32::from_bits(self.shared.peak.load(Ordering::Relaxed)).clamp(0.0, 1.0),
            volume: f32::from_bits(self.shared.volume.load(Ordering::Relaxed)).clamp(0.0, 1.0),
            muted: self.shared.muted.load(Ordering::Relaxed),
            volume_available: self.shared.volume_available.load(Ordering::Relaxed),
            active: self.shared.active.load(Ordering::Relaxed),
        }
    }

    pub fn set_volume(&self, level: f32) {
        let clamped = level.clamp(0.0, 1.0);
        self.shared
            .pending_volume
            .store(clamped.to_bits(), Ordering::Release);
        self.shared.wake_cv.notify_all();
    }

    pub fn toggle_mute(&self) {
        self.shared.pending_toggle_mute.store(true, Ordering::Release);
        self.shared.wake_cv.notify_all();
    }

    pub fn shutdown(&mut self) {
        if let Ok(mut state) = self.shared.wake_lock.lock() {
            state.shutdown = true;
            state.active = false;
            self.shared.wake_cv.notify_all();
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for AudioVizService {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Asymmetric attack/release smoothing: snappy rise, silky fall.
pub(crate) fn smooth_level(current: f32, target: f32, attack: f32, release: f32) -> f32 {
    let cur = current.clamp(0.0, 1.0);
    let tgt = target.clamp(0.0, 1.0);
    let alpha = if tgt > cur {
        attack.clamp(0.0, 1.0)
    } else {
        release.clamp(0.0, 1.0)
    };
    (cur + (tgt - cur) * alpha).clamp(0.0, 1.0)
}

/// Zero-allocation in-place 1024-point radix-2 Cooley-Tukey FFT spectrum analyzer
/// with precomputed Hann window, twiddle factors, and adaptive AGC.
struct SpectrumAnalyzer {
    window: [f32; RING_LEN],
    twiddle_cos: [f32; RING_LEN / 2],
    twiddle_sin: [f32; RING_LEN / 2],
    band_bins: [(usize, usize); AUDIO_VIZ_BANDS],
    ring: [f32; RING_LEN],
    fft_re: [f32; RING_LEN],
    fft_im: [f32; RING_LEN],
    write_pos: usize,
    sample_rate: u32,
    agc_peak: f32,
}

impl SpectrumAnalyzer {
    fn new(sample_rate: u32) -> Self {
        let mut window = [0.0f32; RING_LEN];
        let denom = (RING_LEN - 1) as f32;
        for (i, w) in window.iter_mut().enumerate() {
            *w = 0.5 * (1.0 - (2.0 * PI * (i as f32) / denom).cos());
        }
        let mut twiddle_cos = [0.0f32; RING_LEN / 2];
        let mut twiddle_sin = [0.0f32; RING_LEN / 2];
        for k in 0..(RING_LEN / 2) {
            let angle = -2.0 * PI * (k as f32) / (RING_LEN as f32);
            twiddle_cos[k] = angle.cos();
            twiddle_sin[k] = angle.sin();
        }
        let mut analyzer = Self {
            window,
            twiddle_cos,
            twiddle_sin,
            band_bins: [(1, 2); AUDIO_VIZ_BANDS],
            ring: [0.0; RING_LEN],
            fft_re: [0.0; RING_LEN],
            fft_im: [0.0; RING_LEN],
            write_pos: 0,
            sample_rate: 0,
            agc_peak: AGC_FLOOR,
        };
        analyzer.set_sample_rate(sample_rate.max(8_000));
        analyzer
    }

    fn set_sample_rate(&mut self, sample_rate: u32) {
        let sr = sample_rate.max(8_000);
        if self.sample_rate == sr {
            return;
        }
        self.sample_rate = sr;
        let bin_hz = (sr as f32) / (RING_LEN as f32);
        let max_bin = (RING_LEN / 2) - 1;
        for (i, &(f_lo, f_hi)) in BAND_EDGES_HZ.iter().enumerate() {
            let b0 = ((f_lo / bin_hz).floor() as usize).clamp(1, max_bin);
            let b1 = ((f_hi / bin_hz).ceil() as usize).clamp(b0 + 1, RING_LEN / 2);
            self.band_bins[i] = (b0, b1);
        }
    }

    fn push_sample(&mut self, sample: f32) {
        self.ring[self.write_pos] = sample;
        self.write_pos = (self.write_pos + 1) & (RING_LEN - 1);
    }

    fn clear(&mut self) {
        self.ring.fill(0.0);
        self.write_pos = 0;
        self.agc_peak = AGC_FLOOR;
    }

    fn fft_in_place(&mut self) {
        // Bit-reversal permutation
        for i in 0..RING_LEN {
            let j = i.reverse_bits() >> (usize::BITS - FFT_BITS);
            if i < j {
                self.fft_re.swap(i, j);
                self.fft_im.swap(i, j);
            }
        }
        // Iterative butterfly stages
        let mut size = 2usize;
        while size <= RING_LEN {
            let half = size >> 1;
            let step = RING_LEN / size;
            let mut base = 0usize;
            while base < RING_LEN {
                for k in 0..half {
                    let tw_idx = k * step;
                    let wr = self.twiddle_cos[tw_idx];
                    let wi = self.twiddle_sin[tw_idx];
                    let i1 = base + k;
                    let i2 = i1 + half;
                    let tr = wr * self.fft_re[i2] - wi * self.fft_im[i2];
                    let ti = wr * self.fft_im[i2] + wi * self.fft_re[i2];
                    self.fft_re[i2] = self.fft_re[i1] - tr;
                    self.fft_im[i2] = self.fft_im[i1] - ti;
                    self.fft_re[i1] += tr;
                    self.fft_im[i1] += ti;
                }
                base += size;
            }
            size <<= 1;
        }
    }

    /// Computes AGC-normalized 8-band magnitudes `[0.0, 1.0]` plus frame RMS and peak.
    fn analyze(&mut self) -> ([f32; AUDIO_VIZ_BANDS], f32, f32) {
        let mut sum_sq = 0.0f32;
        let mut peak = 0.0f32;
        for i in 0..RING_LEN {
            let s = self.ring[(self.write_pos + i) & (RING_LEN - 1)];
            sum_sq += s * s;
            let a = s.abs();
            if a > peak {
                peak = a;
            }
            self.fft_re[i] = s * self.window[i];
            self.fft_im[i] = 0.0;
        }
        let rms = (sum_sq / RING_LEN as f32).sqrt();
        if rms < SILENCE_RMS_THRESHOLD {
            self.agc_peak = (self.agc_peak * AGC_DECAY).max(AGC_FLOOR);
            return ([0.0; AUDIO_VIZ_BANDS], rms, peak);
        }

        self.fft_in_place();

        let norm = (RING_LEN as f32) * 0.25;
        let mut raw_bands = [0.0f32; AUDIO_VIZ_BANDS];
        let mut max_band = 0.0f32;
        for (idx, &(b0, b1)) in self.band_bins.iter().enumerate() {
            let mut band_sq = 0.0f32;
            let count = (b1 - b0).max(1) as f32;
            for b in b0..b1 {
                let re = self.fft_re[b];
                let im = self.fft_im[b];
                let mag = (re * re + im * im).sqrt() / norm;
                band_sq += mag * mag;
            }
            let val = (band_sq / count).sqrt() * BAND_GAINS[idx];
            raw_bands[idx] = val;
            if val > max_band {
                max_band = val;
            }
        }

        // Adaptive Automatic Gain Control so quiet or loud tracks dance vibrantly.
        if max_band > self.agc_peak {
            self.agc_peak += (max_band - self.agc_peak) * AGC_ATTACK;
        } else {
            self.agc_peak = (self.agc_peak * AGC_DECAY).max(AGC_FLOOR);
        }
        let denom = self.agc_peak.max(AGC_FLOOR);

        let mut out = [0.0f32; AUDIO_VIZ_BANDS];
        for i in 0..AUDIO_VIZ_BANDS {
            let normalized = (raw_bands[i] / denom).clamp(0.0, 1.0);
            out[i] = normalized.powf(0.68);
        }
        (out, rms, peak.clamp(0.0, 1.0))
    }
}

#[derive(Clone, Copy)]
enum SampleFormat {
    Float32,
    Pcm16,
    Pcm24Packed,
    Pcm32,
}

#[derive(Clone, Copy)]
struct CaptureFormat {
    format: SampleFormat,
    channels: usize,
    sample_rate: u32,
    block_align: usize,
}

fn parse_wave_format(pwfx: *const WAVEFORMATEX) -> Option<CaptureFormat> {
    if pwfx.is_null() {
        return None;
    }
    unsafe {
        let tag = std::ptr::addr_of!((*pwfx).wFormatTag).read_unaligned();
        let channels = std::ptr::addr_of!((*pwfx).nChannels).read_unaligned() as usize;
        let sample_rate = std::ptr::addr_of!((*pwfx).nSamplesPerSec).read_unaligned();
        let bits = std::ptr::addr_of!((*pwfx).wBitsPerSample).read_unaligned();
        let block_align = std::ptr::addr_of!((*pwfx).nBlockAlign).read_unaligned() as usize;
        if channels == 0 || sample_rate == 0 || block_align == 0 {
            return None;
        }

        const WAVE_FORMAT_PCM_U16: u16 = WAVE_FORMAT_PCM as u16;
        let format = match tag {
            WAVE_FORMAT_IEEE_FLOAT if bits == 32 => SampleFormat::Float32,
            WAVE_FORMAT_PCM_U16 if bits == 16 => SampleFormat::Pcm16,
            WAVE_FORMAT_PCM_U16 if bits == 24 => SampleFormat::Pcm24Packed,
            WAVE_FORMAT_PCM_U16 if bits == 32 => SampleFormat::Pcm32,
            WAVE_FORMAT_EXTENSIBLE => {
                let ext = pwfx as *const WAVEFORMATEXTENSIBLE;
                let sub = std::ptr::addr_of!((*ext).SubFormat).read_unaligned();
                if sub == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT && bits == 32 {
                    SampleFormat::Float32
                } else if sub == KSDATAFORMAT_SUBTYPE_PCM {
                    match bits {
                        16 => SampleFormat::Pcm16,
                        24 => SampleFormat::Pcm24Packed,
                        32 => SampleFormat::Pcm32,
                        _ => return None,
                    }
                } else {
                    return None;
                }
            }
            _ => return None,
        };

        Some(CaptureFormat {
            format,
            channels,
            sample_rate,
            block_align,
        })
    }
}

struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn init_mta() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let should_uninit = hr.is_ok() && hr != RPC_E_CHANGED_MODE;
        Self { should_uninit }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

fn default_render_device() -> Option<IMMDevice> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .or_else(|_| enumerator.GetDefaultAudioEndpoint(eRender, eConsole))
            .ok()
    }
}

fn device_id_string(device: &IMMDevice) -> Option<String> {
    unsafe {
        let pwstr = device.GetId().ok()?;
        let s = pwstr.to_string().ok();
        CoTaskMemFree(Some(pwstr.0 as *const _));
        s
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum EqCaptureTarget {
    SystemLoopback,
    ProcessLoopback(u32),
    MissingApp,
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct ActivationCompletionHandler {
    tx: mpsc::SyncSender<()>,
}

impl IActivateAudioInterfaceCompletionHandler_Impl for ActivationCompletionHandler_Impl {
    fn ActivateCompleted(
        &self,
        _activateoperation: Option<&IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        let _ = self.tx.try_send(());
        Ok(())
    }
}

fn process_exe_basename_lower(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 260];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if !ok || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        let base = full.rsplit(['\\', '/']).next()?.to_ascii_lowercase();
        (!base.is_empty()).then_some(base)
    }
}

fn friendly_exe_display_name(exe_lower: &str, session_display: &str) -> String {
    let trimmed = session_display.trim();
    if !trimmed.is_empty() && !trimmed.starts_with('@') && trimmed.len() <= 36 {
        return trimmed.to_string();
    }
    match exe_lower {
        "spotify.exe" => "Spotify".to_string(),
        "chrome.exe" => "Chrome".to_string(),
        "msedge.exe" => "Edge".to_string(),
        "firefox.exe" => "Firefox".to_string(),
        "brave.exe" => "Brave".to_string(),
        "opera.exe" => "Opera".to_string(),
        "vlc.exe" => "VLC".to_string(),
        "discord.exe" => "Discord".to_string(),
        "spotube.exe" => "Spotube".to_string(),
        "tidal.exe" => "TIDAL".to_string(),
        "deezer.exe" => "Deezer".to_string(),
        "foobar2000.exe" => "foobar2000".to_string(),
        "applemusic.exe" => "Apple Music".to_string(),
        _ => {
            let stem = exe_lower.strip_suffix(".exe").unwrap_or(exe_lower);
            let mut chars = stem.chars();
            match chars.next() {
                Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
                None => exe_lower.to_string(),
            }
        }
    }
}

struct SessionEntry {
    pid: u32,
    exe_lower: String,
    display_name: String,
    is_active: bool,
    volume: Option<ISimpleAudioVolume>,
}

fn exe_matches(exe_lower: &str, target_lower: &str) -> bool {
    let t = target_lower.trim().to_ascii_lowercase();
    if t.is_empty() {
        return false;
    }
    let e_stem = exe_lower.strip_suffix(".exe").unwrap_or(exe_lower);
    let t_stem = t.strip_suffix(".exe").unwrap_or(&t);
    exe_lower == t || e_stem == t_stem
}

fn enumerate_audio_sessions(device: &IMMDevice) -> Vec<SessionEntry> {
    let mut entries = Vec::new();
    let Ok(mgr) = (unsafe { device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) }) else {
        return entries;
    };
    let Ok(enumerator) = (unsafe { mgr.GetSessionEnumerator() }) else {
        return entries;
    };
    let count = unsafe { enumerator.GetCount().unwrap_or(0) };
    for i in 0..count {
        let Ok(ctrl) = (unsafe { enumerator.GetSession(i) }) else {
            continue;
        };
        let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
            continue;
        };
        let pid = unsafe { ctrl2.GetProcessId().unwrap_or(0) };
        if pid == 0 {
            continue;
        }
        let Some(exe_lower) = process_exe_basename_lower(pid) else {
            continue;
        };
        let raw_display = unsafe {
            ctrl.GetDisplayName()
                .ok()
                .map(|pw| {
                    let s = pw.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(pw.0 as *const _));
                    s
                })
                .unwrap_or_default()
        };
        let is_active = unsafe { ctrl.GetState().ok() == Some(AudioSessionStateActive) };
        let volume = ctrl.cast::<ISimpleAudioVolume>().ok();
        let display_name = friendly_exe_display_name(&exe_lower, &raw_display);
        entries.push(SessionEntry {
            pid,
            exe_lower,
            display_name,
            is_active,
            volume,
        });
    }
    entries
}

fn update_available_apps_cache(entries: &[SessionEntry], shared: &SharedState) {
    let mut apps: Vec<AudioAppInfo> = Vec::new();
    for e in entries {
        if !apps.iter().any(|a| a.exe_name == e.exe_lower) {
            apps.push(AudioAppInfo {
                exe_name: e.exe_lower.clone(),
                display_name: e.display_name.clone(),
            });
        }
    }
    apps.sort_by(|a, b| {
        a.display_name
            .to_ascii_lowercase()
            .cmp(&b.display_name.to_ascii_lowercase())
    });
    if let Ok(mut guard) = shared.available_apps.lock() {
        *guard = apps;
    }
}

fn find_root_pid_for_exe(target_exe_lower: &str) -> Option<u32> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut matches: Vec<(u32, u32)> = Vec::new(); // (pid, ppid)
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_ascii_lowercase();
                if exe_matches(&name, target_exe_lower) {
                    matches.push((entry.th32ProcessID, entry.th32ParentProcessID));
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
        if matches.is_empty() {
            return None;
        }
        // Prefer the root process whose parent is NOT another process of the same exe
        // so PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE covers all child workers.
        let pids: Vec<u32> = matches.iter().map(|&(p, _)| p).collect();
        matches
            .iter()
            .find(|&&(_, ppid)| !pids.contains(&ppid))
            .map(|&(p, _)| p)
            .or_else(|| Some(matches[0].0))
    }
}

fn resolve_eq_target(
    entries: &[SessionEntry],
    eq_source: &str,
    active_player_exe: &str,
) -> EqCaptureTarget {
    let trimmed = eq_source.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("system") {
        return EqCaptureTarget::SystemLoopback;
    }
    let target_exe = if trimmed.eq_ignore_ascii_case("active_player") {
        active_player_exe
    } else if let Some(rest) = trimmed.strip_prefix("app:") {
        rest.trim()
    } else {
        trimmed
    };
    if target_exe.is_empty() {
        return EqCaptureTarget::MissingApp;
    }
    // Prefer root PID from process snapshot for tree loopback; fall back to active audio session PID.
    if let Some(root_pid) = find_root_pid_for_exe(target_exe) {
        return EqCaptureTarget::ProcessLoopback(root_pid);
    }
    if let Some(active) = entries
        .iter()
        .find(|e| e.is_active && exe_matches(&e.exe_lower, target_exe))
    {
        return EqCaptureTarget::ProcessLoopback(active.pid);
    }
    if let Some(any) = entries.iter().find(|e| exe_matches(&e.exe_lower, target_exe)) {
        return EqCaptureTarget::ProcessLoopback(any.pid);
    }
    EqCaptureTarget::MissingApp
}

/// Applies pending volume/mute changes strictly to audio sessions matching `target_exe_lower`.
/// NEVER modifies the system master endpoint volume.
fn apply_pending_to_app_sessions(
    entries: &[SessionEntry],
    target_exe_lower: &str,
    shared: &SharedState,
) {
    let pending_vol = shared
        .pending_volume
        .swap(NO_PENDING_VOLUME, Ordering::AcqRel);
    let pending_mute = shared.pending_toggle_mute.swap(false, Ordering::AcqRel);

    let matched: Vec<&SessionEntry> = entries
        .iter()
        .filter(|e| e.volume.is_some() && exe_matches(&e.exe_lower, target_exe_lower))
        .collect();

    if matched.is_empty() {
        shared.store_app_volume(0.0, false, false);
        return;
    }

    if pending_vol != NO_PENDING_VOLUME {
        let level = f32::from_bits(pending_vol).clamp(0.0, 1.0);
        for entry in &matched {
            if let Some(ref vol) = entry.volume {
                unsafe {
                    let _ = vol.SetMasterVolume(level, std::ptr::null());
                    if level > 0.0 {
                        if let Ok(muted) = vol.GetMute() {
                            if muted.as_bool() {
                                let _ = vol.SetMute(BOOL::from(false), std::ptr::null());
                            }
                        }
                    }
                }
            }
        }
    }

    let primary = matched
        .iter()
        .find(|e| e.is_active)
        .copied()
        .unwrap_or(matched[0]);

    if pending_mute {
        if let Some(ref pvol) = primary.volume {
            let cur_mute = unsafe { pvol.GetMute().map(|b| b.as_bool()).unwrap_or(false) };
            let next_mute = !cur_mute;
            for entry in &matched {
                if let Some(ref vol) = entry.volume {
                    unsafe {
                        let _ = vol.SetMute(BOOL::from(next_mute), std::ptr::null());
                    }
                }
            }
        }
    }

    if let Some(ref pvol) = primary.volume {
        unsafe {
            let v = pvol.GetMasterVolume().unwrap_or(1.0);
            let m = pvol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
            shared.store_app_volume(v, m, true);
        }
    } else {
        shared.store_app_volume(0.0, false, false);
    }
}

struct CaptureSession {
    audio_client: IAudioClient,
    capture_client: IAudioCaptureClient,
    device_id: Option<String>,
    target: EqCaptureTarget,
    format: CaptureFormat,
}

impl CaptureSession {
    fn open_system_loopback() -> Option<Self> {
        unsafe {
            let device = default_render_device()?;
            let device_id = device_id_string(&device);

            let audio_client: IAudioClient = device.Activate(CLSCTX_ALL, None).ok()?;
            let pwfx = audio_client.GetMixFormat().ok()?;
            let parsed = parse_wave_format(pwfx);

            let result = (|| {
                let format = parsed?;
                // 100ms shared-mode loopback buffer (100-nanosecond units)
                audio_client
                    .Initialize(
                        AUDCLNT_SHAREMODE_SHARED,
                        AUDCLNT_STREAMFLAGS_LOOPBACK,
                        1_000_000,
                        0,
                        pwfx,
                        None,
                    )
                    .ok()?;
                let capture_client: IAudioCaptureClient = audio_client.GetService().ok()?;
                audio_client.Start().ok()?;
                Some(Self {
                    audio_client,
                    capture_client,
                    device_id,
                    target: EqCaptureTarget::SystemLoopback,
                    format,
                })
            })();

            CoTaskMemFree(Some(pwfx as *const _));
            result
        }
    }

    fn open_process_loopback(target_pid: u32) -> Result<Self, HRESULT> {
        unsafe {
            let mut params = AUDIOCLIENT_ACTIVATION_PARAMS {
                ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
                Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
                    ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                        TargetProcessId: target_pid,
                        ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
                    },
                },
            };

            // Exact Win32 PROPVARIANT layout for VT_BLOB so Drop never frees stack `params`.
            #[repr(C)]
            struct RawBlobPropVariant {
                vt: u16,
                reserved1: u16,
                reserved2: u16,
                reserved3: u16,
                blob: BLOB,
            }
            let pv_raw = RawBlobPropVariant {
                vt: VT_BLOB.0,
                reserved1: 0,
                reserved2: 0,
                reserved3: 0,
                blob: BLOB {
                    cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
                    pBlobData: (&mut params as *mut AUDIOCLIENT_ACTIVATION_PARAMS) as *mut u8,
                },
            };
            let pv_ptr = (&pv_raw as *const RawBlobPropVariant) as *const PROPVARIANT;

            let (tx, rx) = mpsc::sync_channel::<()>(1);
            let handler: IActivateAudioInterfaceCompletionHandler =
                ActivationCompletionHandler { tx }.into();

            let op = ActivateAudioInterfaceAsync(
                VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
                &IAudioClient::IID,
                Some(pv_ptr),
                &handler,
            )
            .map_err(|e| e.code())?;

            if rx.recv_timeout(Duration::from_millis(1500)).is_err() {
                return Err(HRESULT(-1));
            }

            let mut activate_hr = HRESULT(0);
            let mut unk = None;
            op.GetActivateResult(&mut activate_hr, &mut unk)
                .map_err(|e| e.code())?;
            if activate_hr.is_err() {
                return Err(activate_hr);
            }
            let audio_client: IAudioClient = unk
                .ok_or(HRESULT(-1))?
                .cast()
                .map_err(|e| e.code())?;

            // Process loopback IAudioClient does NOT support GetMixFormat(); initialize directly
            // with 48 kHz stereo IEEE float32 and let WASAPI auto-convert.
            let wfx = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
                nChannels: 2,
                nSamplesPerSec: 48_000,
                nAvgBytesPerSec: 48_000 * 2 * 4,
                nBlockAlign: 8,
                wBitsPerSample: 32,
                cbSize: 0,
            };
            let flags = AUDCLNT_STREAMFLAGS_LOOPBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            audio_client
                .Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 1_000_000, 0, &wfx, None)
                .map_err(|e| e.code())?;
            let capture_client: IAudioCaptureClient = audio_client
                .GetService()
                .map_err(|e| e.code())?;
            audio_client.Start().map_err(|e| e.code())?;

            Ok(Self {
                audio_client,
                capture_client,
                device_id: None,
                target: EqCaptureTarget::ProcessLoopback(target_pid),
                format: CaptureFormat {
                    format: SampleFormat::Float32,
                    channels: 2,
                    sample_rate: 48_000,
                    block_align: 8,
                },
            })
        }
    }

    /// Reads available loopback packets. Returns `Err(())` if the device was invalidated.
    fn read_packets(&self, analyzer: &mut SpectrumAnalyzer) -> Result<bool, ()> {
        let mut got_audio = false;
        let fmt = self.format;
        let frame_bytes = fmt.block_align;

        loop {
            let packet_frames = unsafe {
                match self.capture_client.GetNextPacketSize() {
                    Ok(n) => n,
                    Err(_) => return Err(()),
                }
            };
            if packet_frames == 0 {
                break;
            }

            let mut data_ptr: *mut u8 = std::ptr::null_mut();
            let mut frames_read: u32 = 0;
            let mut flags: u32 = 0;
            let res = unsafe {
                self.capture_client
                    .GetBuffer(&mut data_ptr, &mut frames_read, &mut flags, None, None)
            };
            if res.is_err() {
                return Err(());
            }

            let is_silent = (flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)) != 0;
            if is_silent || data_ptr.is_null() {
                let count = (frames_read as usize).min(RING_LEN);
                for _ in 0..count {
                    analyzer.push_sample(0.0);
                }
            } else {
                got_audio = true;
                let total_frames = frames_read as usize;
                let inv_ch = 1.0 / (fmt.channels as f32);
                unsafe {
                    for f in 0..total_frames {
                        let base = data_ptr.add(f * frame_bytes);
                        let mut mono = 0.0f32;
                        match fmt.format {
                            SampleFormat::Float32 => {
                                let ptr = base as *const f32;
                                for c in 0..fmt.channels {
                                    let s = ptr.add(c).read_unaligned();
                                    if s.is_finite() {
                                        mono += s;
                                    }
                                }
                            }
                            SampleFormat::Pcm16 => {
                                let ptr = base as *const i16;
                                for c in 0..fmt.channels {
                                    mono += (ptr.add(c).read_unaligned() as f32) / 32768.0;
                                }
                            }
                            SampleFormat::Pcm24Packed => {
                                for c in 0..fmt.channels {
                                    let p = base.add(c * 3);
                                    let raw = (p.read() as i32)
                                        | ((p.add(1).read() as i32) << 8)
                                        | ((p.add(2).read() as i8 as i32) << 16);
                                    mono += (raw as f32) / 8_388_608.0;
                                }
                            }
                            SampleFormat::Pcm32 => {
                                let ptr = base as *const i32;
                                for c in 0..fmt.channels {
                                    mono += (ptr.add(c).read_unaligned() as f32) / 2_147_483_648.0;
                                }
                            }
                        }
                        analyzer.push_sample((mono * inv_ch).clamp(-1.0, 1.0));
                    }
                }
            }

            let _ = unsafe { self.capture_client.ReleaseBuffer(frames_read) };
        }

        Ok(got_audio)
    }
}

impl Drop for CaptureSession {
    fn drop(&mut self) {
        let _ = unsafe { self.audio_client.Stop() };
    }
}

fn worker_main(shared: Arc<SharedState>) {
    let _com = ComGuard::init_mta();
    let mut analyzer = SpectrumAnalyzer::new(48_000);
    let mut smooth_bands = [0.0f32; AUDIO_VIZ_BANDS];
    let mut smooth_peak = 0.0f32;
    let mut session: Option<CaptureSession> = None;
    let mut last_session_poll = Instant::now() - Duration::from_secs(10);
    let mut last_device_check = Instant::now() - Duration::from_secs(10);
    let mut last_open_attempt = Instant::now() - Duration::from_secs(10);
    let mut process_loopback_unsupported = false;

    loop {
        let (active, shutdown, eq_dirty, apps_refresh) = {
            let mut guard = match shared.wake_lock.lock() {
                Ok(g) => g,
                Err(_) => break,
            };
            while !guard.active
                && !guard.shutdown
                && !shared.has_pending_control()
                && !guard.apps_refresh_requested
                && !guard.eq_source_dirty
            {
                if session.is_some() {
                    drop(session.take());
                    analyzer.clear();
                    smooth_bands.fill(0.0);
                    smooth_peak = 0.0;
                    shared.store_levels(&smooth_bands, 0.0, 0.0, false);
                }
                guard = match shared.wake_cv.wait(guard) {
                    Ok(g) => g,
                    Err(_) => return,
                };
            }
            let eq_d = std::mem::take(&mut guard.eq_source_dirty);
            let apps_r = std::mem::take(&mut guard.apps_refresh_requested);
            (guard.active, guard.shutdown, eq_d, apps_r)
        };

        if shutdown {
            break;
        }

        let target_exe = shared
            .volume_target_exe
            .lock()
            .map(|s| s.clone())
            .unwrap_or_else(|_| "spotify.exe".to_string());
        let eq_source = shared
            .eq_source
            .lock()
            .map(|s| s.clone())
            .unwrap_or_else(|_| "system".to_string());

        if !active {
            if let Some(dev) = default_render_device() {
                let entries = enumerate_audio_sessions(&dev);
                update_available_apps_cache(&entries, &shared);
                apply_pending_to_app_sessions(&entries, &target_exe, &shared);
            } else {
                shared
                    .pending_volume
                    .store(NO_PENDING_VOLUME, Ordering::Release);
                shared.pending_toggle_mute.store(false, Ordering::Release);
                shared.store_app_volume(0.0, false, false);
            }
            continue;
        }

        // Periodically refresh audio sessions (for per-app volume, app list, and EQ PID changes).
        let need_poll = eq_dirty
            || apps_refresh
            || shared.has_pending_control()
            || last_session_poll.elapsed() >= Duration::from_millis(220);

        let mut desired_target = session
            .as_ref()
            .map(|s| s.target.clone())
            .unwrap_or(EqCaptureTarget::SystemLoopback);

        if need_poll {
            last_session_poll = Instant::now();
            if let Some(dev) = default_render_device() {
                let entries = enumerate_audio_sessions(&dev);
                update_available_apps_cache(&entries, &shared);
                apply_pending_to_app_sessions(&entries, &target_exe, &shared);
                desired_target = resolve_eq_target(&entries, &eq_source, &target_exe);
            } else {
                shared.store_app_volume(0.0, false, false);
                desired_target = EqCaptureTarget::MissingApp;
            }
        }

        // Detect default output device switches (for system loopback) every ~1.5s.
        if matches!(
            session.as_ref().map(|s| &s.target),
            Some(EqCaptureTarget::SystemLoopback)
        ) && last_device_check.elapsed() >= Duration::from_millis(1500)
        {
            last_device_check = Instant::now();
            if let Some(cur_dev) = default_render_device() {
                let cur_id = device_id_string(&cur_dev);
                if cur_id != session.as_ref().and_then(|s| s.device_id.clone()) {
                    drop(session.take());
                    analyzer.clear();
                    last_open_attempt = Instant::now() - Duration::from_secs(10);
                }
            }
        }

        // Close current capture stream if EQ target changed.
        if let Some(ref s) = session {
            if eq_dirty || (need_poll && s.target != desired_target) {
                drop(session.take());
                analyzer.clear();
                last_open_attempt = Instant::now() - Duration::from_secs(10);
            }
        }

        if session.is_none()
            && desired_target != EqCaptureTarget::MissingApp
            && last_open_attempt.elapsed() >= Duration::from_millis(450)
        {
            last_open_attempt = Instant::now();
            session = match desired_target {
                EqCaptureTarget::SystemLoopback => CaptureSession::open_system_loopback(),
                EqCaptureTarget::ProcessLoopback(pid) => {
                    if process_loopback_unsupported {
                        CaptureSession::open_system_loopback()
                    } else {
                        match CaptureSession::open_process_loopback(pid) {
                            Ok(s) => Some(s),
                            Err(hr) => {
                                warn!(
                                    pid,
                                    ?hr,
                                    "Process loopback unavailable; falling back to system loopback"
                                );
                                process_loopback_unsupported = true;
                                CaptureSession::open_system_loopback()
                            }
                        }
                    }
                }
                EqCaptureTarget::MissingApp => None,
            };
            if let Some(ref s) = session {
                analyzer.set_sample_rate(s.format.sample_rate);
                analyzer.clear();
                last_device_check = Instant::now();
            }
        }

        let mut device_invalidated = false;
        if let Some(ref s) = session {
            if s.read_packets(&mut analyzer).is_err() {
                device_invalidated = true;
            } else {
                let (raw_bands, rms, raw_peak) = analyzer.analyze();

                for i in 0..AUDIO_VIZ_BANDS {
                    smooth_bands[i] =
                        smooth_level(smooth_bands[i], raw_bands[i], ATTACK_COEFF, RELEASE_COEFF);
                }
                let bass = (smooth_bands[0] * 0.55 + smooth_bands[1] * 0.65).clamp(0.0, 1.0);
                smooth_peak = smooth_level(smooth_peak, raw_peak, ATTACK_COEFF, PEAK_RELEASE_COEFF);
                let is_live = rms >= SILENCE_RMS_THRESHOLD || smooth_peak > 0.005;
                shared.store_levels(&smooth_bands, bass, smooth_peak, is_live);
            }
        } else {
            for b in &mut smooth_bands {
                *b = smooth_level(*b, 0.0, ATTACK_COEFF, RELEASE_COEFF);
            }
            smooth_peak = smooth_level(smooth_peak, 0.0, ATTACK_COEFF, PEAK_RELEASE_COEFF);
            let bass = (smooth_bands[0] * 0.55 + smooth_bands[1] * 0.65).clamp(0.0, 1.0);
            shared.store_levels(&smooth_bands, bass, smooth_peak, false);
        }

        if device_invalidated {
            drop(session.take());
            analyzer.clear();
            last_open_attempt = Instant::now() - Duration::from_secs(10);
            continue;
        }

        let wait_dur = if session.is_some() {
            Duration::from_millis(16)
        } else {
            Duration::from_millis(250)
        };
        if let Ok(guard) = shared.wake_lock.lock() {
            if guard.active
                && !guard.shutdown
                && !shared.has_pending_control()
                && !guard.eq_source_dirty
                && !guard.apps_refresh_requested
            {
                let _ = shared.wake_cv.wait_timeout(guard, wait_dur);
            }
        }
    }

    drop(session);
    shared.store_levels(&[0.0; AUDIO_VIZ_BANDS], 0.0, 0.0, false);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dominant_band_for_sine(
        freq_hz: f32,
        amp: f32,
        sample_rate: u32,
    ) -> (usize, [f32; AUDIO_VIZ_BANDS], f32) {
        let mut analyzer = SpectrumAnalyzer::new(sample_rate);
        for i in 0..RING_LEN {
            let t = (i as f32) / (sample_rate as f32);
            let sample = (2.0 * PI * freq_hz * t).sin() * amp;
            analyzer.push_sample(sample);
        }
        let (bands, rms, _) = analyzer.analyze();
        let max_idx = bands
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
            .map(|(i, _)| i)
            .unwrap();
        (max_idx, bands, rms)
    }

    #[test]
    fn fft_frequency_selectivity_and_quiet_agc() {
        let (bass_idx, bass_bands, bass_rms) = dominant_band_for_sine(95.0, 0.5, 48_000);
        assert!(bass_rms > 0.2);
        assert_eq!(bass_idx, 1, "expected 95Hz to peak in band 1, got {bass_bands:?}");

        let (pres_idx, pres_bands, _) = dominant_band_for_sine(4500.0, 0.5, 48_000);
        assert_eq!(
            pres_idx, 6,
            "expected 4500Hz to peak in band 6, got {pres_bands:?}"
        );

        // Quiet signal (amp=0.02, e.g. 15% system volume) should still reach vivid peak via AGC.
        let (quiet_idx, quiet_bands, quiet_rms) = dominant_band_for_sine(190.0, 0.02, 48_000);
        assert!(quiet_rms > SILENCE_RMS_THRESHOLD);
        assert_eq!(quiet_idx, 2, "expected 190Hz in band 2, got {quiet_bands:?}");
        assert!(
            quiet_bands[quiet_idx] > 0.75,
            "expected AGC to normalize quiet signal peak > 0.75, got {}",
            quiet_bands[quiet_idx]
        );
    }

    #[test]
    fn asymmetric_smoothing_is_monotonic_and_clamped() {
        let mut v = 0.0;
        let step_up = smooth_level(v, 1.0, ATTACK_COEFF, RELEASE_COEFF);
        assert!(step_up > v && step_up <= 1.0);
        assert!((step_up - ATTACK_COEFF).abs() < 1e-5);

        v = 1.0;
        let step_down = smooth_level(v, 0.0, ATTACK_COEFF, RELEASE_COEFF);
        assert!(step_down < v && step_down >= 0.0);
        let drop_amount = 1.0 - step_down;
        assert!(drop_amount < step_up, "release should be slower than attack");

        assert_eq!(smooth_level(0.5, 5.0, 1.0, 0.1), 1.0);
        assert_eq!(smooth_level(0.5, -2.0, 0.5, 1.0), 0.0);
    }

    #[test]
    fn default_snapshot_is_clean_zeros() {
        let snap = AudioVizSnapshot::default();
        assert_eq!(snap.bands, [0.0; AUDIO_VIZ_BANDS]);
        assert_eq!(snap.bass, 0.0);
        assert_eq!(snap.peak, 0.0);
        assert_eq!(snap.volume, 0.0);
        assert!(!snap.muted);
        assert!(!snap.active);
    }
}
