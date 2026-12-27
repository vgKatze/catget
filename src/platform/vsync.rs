use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmFlush, DwmGetCompositionTimingInfo, DWM_TIMING_INFO};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

pub const WM_APP_VSYNC_TICK: u32 = 0x8000 + 29;

const PENDING_RECOVERY_TIMEOUT: Duration = Duration::from_millis(250);
const REFRESH_REQUERY_INTERVAL_FRAMES: u32 = 120;

/// Computes the integer VSync divider for a given monitor refresh rate (Hz).
/// - Up to 165Hz (60/75/120/144/165Hz): `1` (native monitor smoothness, zero beat judder).
/// - Above 165Hz (e.g. 240Hz -> `2`, 360Hz -> `3`): targets ~120Hz cleanly on integer VSyncs.
pub fn refresh_divider_for_hz(hz: f64) -> u32 {
    if !hz.is_finite() || hz < 24.0 || hz > 1000.0 {
        return 1;
    }
    if hz <= 165.0 {
        1
    } else {
        ((hz / 120.0).round() as u32).max(2)
    }
}

fn query_refresh_divider() -> u32 {
    let mut info = DWM_TIMING_INFO {
        cbSize: size_of::<DWM_TIMING_INFO>() as u32,
        ..Default::default()
    };
    let hz = if unsafe { DwmGetCompositionTimingInfo(HWND::default(), &mut info) }.is_ok() {
        let num = info.rateRefresh.uiNumerator as f64;
        let den = info.rateRefresh.uiDenominator.max(1) as f64;
        let computed = num / den;
        if (24.0..=1000.0).contains(&computed) {
            computed
        } else {
            60.0
        }
    } else {
        60.0
    };
    refresh_divider_for_hz(hz)
}

struct VsyncShared {
    active: bool,
    shutdown: bool,
}

/// On-demand hardware VSync frame pacer backed by `DwmFlush()`.
/// Uses an integer divider from `DwmGetCompositionTimingInfo` (zero beat judder)
/// and sleeps on a `Condvar` (0% CPU, 0 wakeups) whenever no animation is active.
pub struct VsyncPacer {
    shared: Arc<(Mutex<VsyncShared>, Condvar)>,
    tick_pending: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl VsyncPacer {
    pub fn spawn(target_hwnd: HWND) -> Self {
        let hwnd_raw = target_hwnd.0 as isize;
        let shared = Arc::new((
            Mutex::new(VsyncShared {
                active: false,
                shutdown: false,
            }),
            Condvar::new(),
        ));
        let tick_pending = Arc::new(AtomicBool::new(false));

        let shared_bg = shared.clone();
        let pending_bg = tick_pending.clone();
        let handle = thread::Builder::new()
            .name("vsync-pacer".to_string())
            .spawn(move || {
                let mut frame_skip = query_refresh_divider();
                let mut frame_counter: u32 = 0;
                let mut pending_since: Option<Instant> = None;

                loop {
                    {
                        let (lock, cv) = &*shared_bg;
                        let mut guard = match lock.lock() {
                            Ok(g) => g,
                            Err(p) => p.into_inner(),
                        };
                        let mut woke_from_idle = false;
                        while !guard.active && !guard.shutdown {
                            woke_from_idle = true;
                            guard = match cv.wait(guard) {
                                Ok(g) => g,
                                Err(p) => p.into_inner(),
                            };
                        }
                        if guard.shutdown {
                            break;
                        }
                        if woke_from_idle {
                            frame_skip = query_refresh_divider();
                            frame_counter = 0;
                        }
                    }

                    // Wait for the exact hardware DWM VSync (60/120/144/240Hz).
                    if unsafe { DwmFlush() }.is_err() {
                        thread::sleep(Duration::from_millis(8));
                    }

                    frame_counter = frame_counter.wrapping_add(1);
                    if frame_counter % REFRESH_REQUERY_INTERVAL_FRAMES == 0 {
                        frame_skip = query_refresh_divider();
                    }

                    if frame_counter % frame_skip.max(1) != 0 || hwnd_raw == 0 {
                        continue;
                    }

                    // Watchdog: recover automatically if a tick ack was ever lost so animations
                    // can never freeze permanently.
                    if pending_bg.load(Ordering::Acquire) {
                        let timed_out = pending_since
                            .map(|t| t.elapsed() >= PENDING_RECOVERY_TIMEOUT)
                            .unwrap_or(false);
                        if timed_out {
                            pending_bg.store(false, Ordering::Release);
                            pending_since = None;
                        } else {
                            continue;
                        }
                    }

                    if !pending_bg.swap(true, Ordering::AcqRel) {
                        let post_res = unsafe {
                            PostMessageW(
                                HWND(hwnd_raw as *mut _),
                                WM_APP_VSYNC_TICK,
                                WPARAM(0),
                                LPARAM(0),
                            )
                        };
                        if post_res.is_ok() {
                            pending_since = Some(Instant::now());
                        } else {
                            pending_bg.store(false, Ordering::Release);
                            pending_since = None;
                        }
                    }
                }
            })
            .ok();

        Self {
            shared,
            tick_pending,
            handle,
        }
    }

    pub fn tick_pending_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.tick_pending)
    }

    pub fn set_active(&self, active: bool) {
        let (lock, cv) = &*self.shared;
        let mut guard = match lock.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        if guard.active != active {
            guard.active = active;
            if active {
                cv.notify_one();
            }
        }
    }

    #[allow(dead_code)]
    pub fn ack_tick(&self) {
        self.tick_pending.store(false, Ordering::Release);
    }

    pub fn shutdown(&mut self) {
        {
            let (lock, cv) = &*self.shared;
            let mut guard = match lock.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            guard.shutdown = true;
            guard.active = false;
            cv.notify_all();
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for VsyncPacer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vsync_pacer_activates_acks_and_shuts_down_cleanly() {
        let mut pacer = VsyncPacer::spawn(HWND::default());
        pacer.set_active(false);
        pacer.ack_tick();
        pacer.set_active(true);
        std::thread::sleep(Duration::from_millis(20));
        pacer.set_active(false);
        pacer.ack_tick();
        pacer.shutdown();
    }

    #[test]
    fn refresh_divider_targets_native_or_integer_120hz() {
        assert_eq!(refresh_divider_for_hz(60.0), 1);
        assert_eq!(refresh_divider_for_hz(75.0), 1);
        assert_eq!(refresh_divider_for_hz(120.0), 1);
        assert_eq!(refresh_divider_for_hz(144.0), 1);
        assert_eq!(refresh_divider_for_hz(165.0), 1);
        assert_eq!(refresh_divider_for_hz(240.0), 2);
        assert_eq!(refresh_divider_for_hz(360.0), 3);
        assert_eq!(refresh_divider_for_hz(0.0), 1);
        assert_eq!(refresh_divider_for_hz(f64::NAN), 1);
    }
}
