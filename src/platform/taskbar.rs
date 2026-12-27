use crate::config::{Config, WidgetSlot};
use std::collections::HashMap;
use std::mem::size_of;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use tracing::{debug, info, warn};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, TreeScope_Descendants,
    UIA_ButtonControlTypeId, UIA_CheckBoxControlTypeId, UIA_EditControlTypeId,
    UIA_PaneControlTypeId, UIA_SplitButtonControlTypeId,
    UIA_TextControlTypeId,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Shell::{
    SHAppBarMessage, SHQueryUserNotificationState, ABM_GETSTATE, ABS_AUTOHIDE, APPBARDATA,
    QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GetClassNameW, GetForegroundWindow, GetParent, GetWindowRect,
    GetWindowThreadProcessId, IsWindowVisible,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(&self) -> i32 {
        (self.right - self.left).max(0)
    }

    pub fn height(&self) -> i32 {
        (self.bottom - self.top).max(0)
    }

    pub fn from_win32(r: RECT) -> Self {
        Self {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HorizontalSpan {
    pub left: i32,
    pub right: i32,
}

impl HorizontalSpan {
    pub fn new(left: i32, right: i32) -> Self {
        Self { left, right }
    }

    pub fn width(&self) -> i32 {
        (self.right - self.left).max(0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskbarAlignment {
    Left,
    Center,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct TaskbarSnapshot {
    pub hwnd_raw: isize,
    pub taskbar_rect: Rect,
    pub monitor_rect: Rect,
    pub dpi: u32,
    pub alignment: TaskbarAlignment,
    pub auto_hide_enabled: bool,
    pub is_auto_hidden: bool,
    pub is_fullscreen: bool,
    pub free_gaps: Vec<HorizontalSpan>,
    pub occupied_count: usize,
    pub used_fallback: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WidgetPlacement {
    pub visible: bool,
    pub rect: Rect,
    pub dpi: u32,
    pub anchor_is_right: bool,
    pub gap: HorizontalSpan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AdjacencySide {
    #[default]
    None,
    LeftNeighbor,
    RightNeighbor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LayoutResult {
    pub taskbar_hwnd: isize,
    pub weather: WidgetPlacement,
    pub music: WidgetPlacement,
    pub weather_adjacency: AdjacencySide,
    pub music_adjacency: AdjacencySide,
    pub widgets_adjacent: bool,
    pub auto_hide_enabled: bool,
    pub hidden_for_fullscreen: bool,
    pub hidden_for_autohide: bool,
}

impl LayoutResult {
    pub fn hidden() -> Self {
        Self::default()
    }
}

/// Computes sorted free horizontal gaps along the taskbar after merging occupied spans.
pub fn compute_free_gaps(
    taskbar_left: i32,
    taskbar_right: i32,
    occupied: &[HorizontalSpan],
    merge_gap_px: i32,
    edge_margin_px: i32,
) -> Vec<HorizontalSpan> {
    let min_x = taskbar_left + edge_margin_px;
    let max_x = taskbar_right - edge_margin_px;
    if max_x <= min_x {
        return Vec::new();
    }

    let mut spans: Vec<HorizontalSpan> = occupied
        .iter()
        .filter_map(|s| {
            let l = s.left.max(min_x);
            let r = s.right.min(max_x);
            if r > l {
                Some(HorizontalSpan::new(l, r))
            } else {
                None
            }
        })
        .collect();

    if spans.is_empty() {
        return vec![HorizontalSpan::new(min_x, max_x)];
    }

    spans.sort_by_key(|s| (s.left, s.right));

    let mut merged: Vec<HorizontalSpan> = Vec::with_capacity(spans.len());
    for span in spans {
        if let Some(last) = merged.last_mut() {
            if span.left <= last.right + merge_gap_px {
                last.right = last.right.max(span.right);
                continue;
            }
        }
        merged.push(span);
    }

    let mut free = Vec::new();
    let mut cursor = min_x;
    for span in merged {
        if span.left > cursor {
            free.push(HorizontalSpan::new(cursor, span.left));
        }
        cursor = cursor.max(span.right);
    }
    if max_x > cursor {
        free.push(HorizontalSpan::new(cursor, max_x));
    }

    free
}

/// Computes non-overlapping, DPI-scaled rects for both independent taskbar widgets.
pub fn solve_widget_placements(snapshot: &TaskbarSnapshot, config: &Config) -> LayoutResult {
    let mut result = LayoutResult {
        taskbar_hwnd: snapshot.hwnd_raw,
        weather: WidgetPlacement {
            visible: false,
            rect: Rect::default(),
            dpi: snapshot.dpi,
            anchor_is_right: false,
            gap: HorizontalSpan::default(),
        },
        music: WidgetPlacement {
            visible: false,
            rect: Rect::default(),
            dpi: snapshot.dpi,
            anchor_is_right: true,
            gap: HorizontalSpan::default(),
        },
        weather_adjacency: AdjacencySide::None,
        music_adjacency: AdjacencySide::None,
        widgets_adjacent: false,
        auto_hide_enabled: snapshot.auto_hide_enabled,
        hidden_for_fullscreen: snapshot.is_fullscreen,
        hidden_for_autohide: snapshot.is_auto_hidden,
    };

    if snapshot.is_fullscreen || snapshot.is_auto_hidden {
        return result;
    }

    // Ignore vertical-docked taskbars (left/right monitor edges) cleanly.
    if snapshot.taskbar_rect.height() > snapshot.taskbar_rect.width() {
        return result;
    }

    let scale = snapshot.dpi as f32 / 96.0;
    let tb_h = snapshot.taskbar_rect.height();
    if tb_h <= 0 {
        return result;
    }

    let v_inset = (4.0 * scale).round() as i32;
    let min_h = (24.0 * scale).round() as i32;
    // Uniform fixed height locked for both widgets (independent of config height / offset_y).
    let fixed_h = (tb_h - v_inset * 2).max(min_h).min(tb_h);
    let fixed_top = snapshot.taskbar_rect.top + (tb_h - fixed_h) / 2;
    let fixed_bot = fixed_top + fixed_h;

    let pad = (8.0 * scale).round() as i32;
    let gap_between = (3.0 * scale).round() as i32;
    let min_weather_w = (48.0 * scale).round() as i32;
    let min_music_w = (48.0 * scale).round() as i32;
    let substantial_min = (120.0 * scale).round() as i32;

    let weather_desired = (config.weather.max_width as f32 * scale).round() as i32;
    let music_desired = (config.music.max_width as f32 * scale).round() as i32;

    let weather_enabled = config.weather.enabled;
    let music_enabled = config.music.enabled;

    if !weather_enabled && !music_enabled {
        return result;
    }

    let substantial_gaps: Vec<HorizontalSpan> = snapshot
        .free_gaps
        .iter()
        .copied()
        .filter(|g| g.width() >= substantial_min)
        .collect();

    let weather_spec = WidgetSpec {
        is_weather: true,
        desired_w: weather_desired,
        min_w: min_weather_w,
        offset_x: (config.weather.offset_x as f32 * scale).round() as i32,
        top: fixed_top,
        bottom: fixed_bot,
    };
    let music_spec = WidgetSpec {
        is_weather: false,
        desired_w: music_desired,
        min_w: min_music_w,
        offset_x: (config.music.offset_x as f32 * scale).round() as i32,
        top: fixed_top,
        bottom: fixed_bot,
    };

    // If centered taskbar with distinct left and right substantial free gaps, place independently
    // on opposite sides according to each widget's configured slot.
    if snapshot.alignment == TaskbarAlignment::Center && substantial_gaps.len() >= 2 {
        let left_gap = substantial_gaps[0];
        let right_gap = substantial_gaps[substantial_gaps.len() - 1];

        let mut left_widgets: Vec<WidgetSpec> = Vec::new();
        let mut right_widgets: Vec<WidgetSpec> = Vec::new();

        if weather_enabled {
            match config.weather.slot {
                WidgetSlot::AutoLeft | WidgetSlot::Left => left_widgets.push(weather_spec),
                WidgetSlot::AutoRight | WidgetSlot::Right => right_widgets.push(weather_spec),
            }
        }
        if music_enabled {
            match config.music.slot {
                WidgetSlot::AutoLeft | WidgetSlot::Left => left_widgets.push(music_spec),
                WidgetSlot::AutoRight | WidgetSlot::Right => right_widgets.push(music_spec),
            }
        }

        // Pack left-side widgets left-to-right starting at left_gap.left + pad
        place_in_gap_left(left_gap, &left_widgets, pad, gap_between, snapshot.dpi, &mut result);
        // Pack right-side widgets right-to-left ending at right_gap.right - pad
        place_in_gap_right(right_gap, &right_widgets, pad, gap_between, snapshot.dpi, &mut result);
        compute_adjacency(&mut result, scale);

        return result;
    }

    // Left-aligned taskbar (Win10 classic or Win11 left-aligned) or single free gap:
    // choose the widest free gap and pack enabled widgets right-aligned next to the system tray.
    let Some(best_gap) = snapshot.free_gaps.iter().copied().max_by_key(|g| g.width()) else {
        return result;
    };

    let mut ordered: Vec<WidgetSpec> = Vec::new();
    // Order right-to-left inside the gap: weather closest to tray, music just left of weather
    if music_enabled {
        ordered.push(music_spec);
    }
    if weather_enabled {
        ordered.push(weather_spec);
    }

    place_in_gap_right(best_gap, &ordered, pad, gap_between, snapshot.dpi, &mut result);
    compute_adjacency(&mut result, scale);
    result
}

/// Detects when both Weather and Music widgets sit side-by-side within Dynamic Island coupling distance.
fn compute_adjacency(layout: &mut LayoutResult, scale: f32) {
    layout.weather_adjacency = AdjacencySide::None;
    layout.music_adjacency = AdjacencySide::None;
    layout.widgets_adjacent = false;

    if !layout.weather.visible || !layout.music.visible {
        return;
    }
    let w = layout.weather.rect;
    let m = layout.music.rect;
    let v_overlap = w.bottom.min(m.bottom) > w.top.max(m.top);
    if !v_overlap {
        return;
    }
    let threshold = (28.0 * scale).round() as i32;
    if w.right <= m.left + 2 && (m.left - w.right) <= threshold {
        layout.weather_adjacency = AdjacencySide::RightNeighbor;
        layout.music_adjacency = AdjacencySide::LeftNeighbor;
        layout.widgets_adjacent = true;
    } else if m.right <= w.left + 2 && (w.left - m.right) <= threshold {
        layout.music_adjacency = AdjacencySide::RightNeighbor;
        layout.weather_adjacency = AdjacencySide::LeftNeighbor;
        layout.widgets_adjacent = true;
    }
}

#[derive(Debug, Clone, Copy)]
struct WidgetSpec {
    is_weather: bool,
    desired_w: i32,
    min_w: i32,
    offset_x: i32,
    top: i32,
    bottom: i32,
}

/// Computes new `(width_dip, offset_x_dip)` when dragging a left or right resize handle
/// so the opposite edge stays anchored regardless of whether the widget is left- or right-anchored.
pub fn compute_edit_resize(
    orig_width_dip: u32,
    orig_offset_x: i32,
    dx_dip: i32,
    is_left_handle: bool,
    anchor_is_right: bool,
    min_w_dip: u32,
    max_w_dip: u32,
) -> (u32, i32) {
    if is_left_handle {
        let new_w = (orig_width_dip as i32 - dx_dip).clamp(min_w_dip as i32, max_w_dip as i32) as u32;
        let actual_dw = new_w as i32 - orig_width_dip as i32;
        let new_ox = if anchor_is_right {
            orig_offset_x
        } else {
            (orig_offset_x - actual_dw).clamp(-1600, 1600)
        };
        (new_w, new_ox)
    } else {
        let new_w = (orig_width_dip as i32 + dx_dip).clamp(min_w_dip as i32, max_w_dip as i32) as u32;
        let actual_dw = new_w as i32 - orig_width_dip as i32;
        let new_ox = if anchor_is_right {
            (orig_offset_x + actual_dw).clamp(-1600, 1600)
        } else {
            orig_offset_x
        };
        (new_w, new_ox)
    }
}

#[allow(clippy::too_many_arguments)]
fn place_in_gap_left(
    gap: HorizontalSpan,
    widgets: &[WidgetSpec],
    pad: i32,
    gap_between: i32,
    dpi: u32,
    out: &mut LayoutResult,
) {
    if widgets.is_empty() {
        return;
    }
    let inner_left = gap.left + pad;
    let inner_right = gap.right - pad;
    let avail = inner_right - inner_left;
    if avail <= 0 {
        return;
    }

    let widths = allocate_widths(widgets, avail, gap_between);
    let mut cursor = inner_left;
    let mut prev_rect: Option<Rect> = None;
    for (idx, spec) in widgets.iter().enumerate() {
        let w = widths[idx];
        if w <= 0 {
            continue;
        }
        let max_left = (inner_right - w).max(inner_left);
        let mut left = (cursor + spec.offset_x).clamp(inner_left, max_left);
        // Prevent horizontal overlap when two widgets share a gap and offset_x pushes them together.
        if let Some(pr) = prev_rect {
            if left < pr.right + gap_between && left + w > pr.left - gap_between {
                let pushed_right = pr.right + gap_between;
                if pushed_right + w <= inner_right {
                    left = pushed_right;
                } else {
                    let pushed_left = pr.left - gap_between - w;
                    if pushed_left >= inner_left {
                        left = pushed_left;
                    }
                }
            }
        }
        let rect = Rect {
            left,
            top: spec.top,
            right: left + w,
            bottom: spec.bottom,
        };
        let placement = WidgetPlacement {
            visible: true,
            rect,
            dpi,
            anchor_is_right: false,
            gap,
        };
        if spec.is_weather {
            out.weather = placement;
        } else {
            out.music = placement;
        }
        prev_rect = Some(rect);
        cursor = rect.right + gap_between;
    }
}

#[allow(clippy::too_many_arguments)]
fn place_in_gap_right(
    gap: HorizontalSpan,
    widgets: &[WidgetSpec],
    pad: i32,
    gap_between: i32,
    dpi: u32,
    out: &mut LayoutResult,
) {
    if widgets.is_empty() {
        return;
    }
    let inner_left = gap.left + pad;
    let inner_right = gap.right - pad;
    let avail = inner_right - inner_left;
    if avail <= 0 {
        return;
    }

    let widths = allocate_widths(widgets, avail, gap_between);
    let mut cursor_right = inner_right;
    let mut prev_rect: Option<Rect> = None;
    // Iterate in reverse so the last element sits rightmost (closest to the tray)
    for (idx, spec) in widgets.iter().enumerate().rev() {
        let w = widths[idx];
        if w <= 0 {
            continue;
        }
        let max_right = inner_right;
        let min_right = (inner_left + w).min(max_right);
        let mut right = (cursor_right + spec.offset_x).clamp(min_right, max_right);
        // Prevent horizontal overlap when two widgets share a gap and offset_x pushes them together.
        if let Some(pr) = prev_rect {
            if right > pr.left - gap_between && right - w < pr.right + gap_between {
                let pushed_left = pr.left - gap_between;
                if pushed_left - w >= inner_left {
                    right = pushed_left;
                } else {
                    let pushed_right = pr.right + gap_between + w;
                    if pushed_right <= inner_right {
                        right = pushed_right;
                    }
                }
            }
        }
        let rect = Rect {
            left: right - w,
            top: spec.top,
            right,
            bottom: spec.bottom,
        };
        let placement = WidgetPlacement {
            visible: true,
            rect,
            dpi,
            anchor_is_right: true,
            gap,
        };
        if spec.is_weather {
            out.weather = placement;
        } else {
            out.music = placement;
        }
        prev_rect = Some(rect);
        cursor_right = rect.left - gap_between;
    }
}

fn allocate_widths(widgets: &[WidgetSpec], avail: i32, gap_between: i32) -> Vec<i32> {
    let mut widths = vec![0; widgets.len()];
    let count = widgets.len();
    let total_gap = if count > 1 {
        gap_between * (count as i32 - 1)
    } else {
        0
    };
    let total_desired: i32 = widgets.iter().map(|w| w.desired_w).sum();

    if total_desired + total_gap <= avail {
        for (i, w) in widgets.iter().enumerate() {
            widths[i] = w.desired_w;
        }
        return widths;
    }

    // Try shrinking proportionally while keeping all enabled widgets >= min_w.
    let net_avail = avail - total_gap;
    let total_min: i32 = widgets.iter().map(|w| w.min_w).sum();
    if net_avail >= total_min && total_desired > 0 {
        let mut remaining = net_avail;
        for (i, w) in widgets.iter().enumerate() {
            let scaled = ((w.desired_w as f32 / total_desired as f32) * net_avail as f32).floor() as i32;
            let clamped = scaled.max(w.min_w).min(w.desired_w);
            widths[i] = clamped;
            remaining -= clamped;
        }
        // Distribute any leftover pixels
        for (i, w) in widgets.iter().enumerate() {
            if remaining <= 0 {
                break;
            }
            let room = w.desired_w - widths[i];
            let add = room.min(remaining);
            widths[i] += add;
            remaining -= add;
        }
        return widths;
    }

    // Too tight for both: keep the highest-priority widget that fits (prefer Weather if it fits,
    // otherwise whichever fits >= min_w).
    if let Some((idx, w)) = widgets.iter().enumerate().find(|(_, w)| w.is_weather && avail >= w.min_w) {
        widths[idx] = avail.min(w.desired_w);
    } else if let Some((idx, w)) = widgets.iter().enumerate().find(|(_, w)| avail >= w.min_w) {
        widths[idx] = avail.min(w.desired_w);
    }
    widths
}

#[derive(Debug)]
pub enum InspectorCommand {
    Refresh,
    UpdateConfig(Config),
    UpdateOwnHwnds(Vec<isize>),
    Shutdown,
}

pub struct TaskbarInspectorHandle {
    tx: Sender<InspectorCommand>,
}

impl TaskbarInspectorHandle {
    pub fn request_refresh(&self) {
        let _ = self.tx.send(InspectorCommand::Refresh);
    }

    pub fn update_config(&self, cfg: Config) {
        let _ = self.tx.send(InspectorCommand::UpdateConfig(cfg));
    }

    pub fn update_own_hwnds(&self, hwnds: Vec<isize>) {
        let _ = self.tx.send(InspectorCommand::UpdateOwnHwnds(hwnds));
    }

    pub fn shutdown(&self) {
        let _ = self.tx.send(InspectorCommand::Shutdown);
    }
}

pub struct InspectorOutput {
    pub snapshot: TaskbarSnapshot,
    pub layout: LayoutResult,
    pub secondary: Vec<(TaskbarSnapshot, LayoutResult)>,
}

pub fn spawn_inspector(
    initial_config: Config,
    on_result: Box<dyn Fn(InspectorOutput) + Send + 'static>,
) -> (TaskbarInspectorHandle, thread::JoinHandle<()>) {
    let (tx, rx) = mpsc::channel();
    let handle = thread::Builder::new()
        .name("taskbar-uia-inspector".to_string())
        .spawn(move || inspector_thread_main(initial_config, rx, on_result))
        .expect("failed to spawn taskbar inspector thread");
    (TaskbarInspectorHandle { tx }, handle)
}

fn inspector_thread_main(
    mut config: Config,
    rx: Receiver<InspectorCommand>,
    on_result: Box<dyn Fn(InspectorOutput) + Send + 'static>,
) {
    let com_hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let should_uninit = com_hr.is_ok();

    let uia: Option<IUIAutomation> = unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok() };
    if uia.is_none() {
        warn!("Failed to initialize IUIAutomation; falling back to Win32 child HWND bounds");
    }

    let mut own_hwnds: Vec<isize> = Vec::new();
    let mut last_state: Option<(LayoutResult, Vec<LayoutResult>)> = None;
    let mut cached_gaps_map: HashMap<isize, Vec<HorizontalSpan>> = HashMap::new();

    // Perform an initial inspection immediately.
    if let Some((snapshot, layout, secondary)) = inspect_all_targets(
        uia.as_ref(),
        &own_hwnds,
        &config,
        &mut cached_gaps_map,
    ) {
        let sec_layouts: Vec<LayoutResult> = secondary.iter().map(|(_, l)| *l).collect();
        last_state = Some((layout, sec_layouts));
        on_result(InspectorOutput {
            snapshot,
            layout,
            secondary,
        });
    }

    while let Ok(cmd) = rx.recv() {
        let mut do_refresh;
        match cmd {
            InspectorCommand::Refresh => do_refresh = true,
            InspectorCommand::UpdateConfig(new_cfg) => {
                config = new_cfg;
                do_refresh = true;
            }
            InspectorCommand::UpdateOwnHwnds(hwnds) => {
                own_hwnds = hwnds;
                do_refresh = true;
            }
            InspectorCommand::Shutdown => break,
        }

        // Drain any queued redundant refresh commands.
        while let Ok(next) = rx.try_recv() {
            match next {
                InspectorCommand::Refresh => do_refresh = true,
                InspectorCommand::UpdateConfig(new_cfg) => {
                    config = new_cfg;
                    do_refresh = true;
                }
                InspectorCommand::UpdateOwnHwnds(hwnds) => {
                    own_hwnds = hwnds;
                    do_refresh = true;
                }
                InspectorCommand::Shutdown => {
                    if should_uninit {
                        unsafe { CoUninitialize() };
                    }
                    return;
                }
            }
        }

        if do_refresh {
            if let Some((snapshot, layout, secondary)) = inspect_all_targets(
                uia.as_ref(),
                &own_hwnds,
                &config,
                &mut cached_gaps_map,
            ) {
                let sec_layouts: Vec<LayoutResult> = secondary.iter().map(|(_, l)| *l).collect();
                let next_state = (layout, sec_layouts);
                let changed = last_state.as_ref() != Some(&next_state);
                if changed {
                    last_state = Some(next_state);
                    on_result(InspectorOutput {
                        snapshot,
                        layout,
                        secondary,
                    });
                } else {
                    debug!("Taskbar layout unchanged");
                }
            }
        }
    }

    if should_uninit {
        unsafe { CoUninitialize() };
    }
}

pub fn enumerate_taskbar_hwnds() -> Vec<(HWND, bool)> {
    let mut out = Vec::new();
    if let Ok(primary) = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) } {
        if !primary.0.is_null() {
            out.push((primary, true));
        }
    }

    let mut secondary: Vec<(i32, i32, HWND)> = Vec::new();
    let mut prev = HWND::default();
    loop {
        let Ok(next) = (unsafe {
            FindWindowExW(HWND::default(), prev, w!("Shell_SecondaryTrayWnd"), PCWSTR::null())
        }) else {
            break;
        };
        if next.0.is_null() {
            break;
        }
        prev = next;
        if unsafe { IsWindowVisible(next) }.as_bool() {
            let mut r = RECT::default();
            if unsafe { GetWindowRect(next, &mut r) }.is_ok() {
                secondary.push((r.left, r.top, next));
            }
        }
    }
    secondary.sort_by_key(|&(l, t, _)| (l, t));
    for (_, _, h) in secondary {
        out.push((h, false));
    }
    out
}

fn select_taskbar_hwnd(monitor_selector: &str) -> Option<(HWND, bool)> {
    let list = enumerate_taskbar_hwnds();
    if list.is_empty() {
        return None;
    }
    let trimmed = monitor_selector.trim().to_ascii_lowercase();
    if trimmed.is_empty() || trimmed == "primary" || trimmed == "0" {
        return Some(list[0]);
    }
    if let Ok(idx) = trimmed.parse::<usize>() {
        if idx < list.len() {
            return Some(list[idx]);
        }
        warn!(
            requested_monitor = idx,
            available = list.len(),
            "Configured monitor taskbar not found; falling back to primary"
        );
    }
    Some(list[0])
}

pub fn find_primary_taskbar_hwnd() -> Option<HWND> {
    let tb = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) }.ok()?;
    if tb.0.is_null() {
        None
    } else {
        Some(tb)
    }
}

fn is_popup_or_context_menu_foreground() -> bool {
    let fg = unsafe { GetForegroundWindow() };
    if fg.0.is_null() {
        return false;
    }
    let mut cls_buf = [0u16; 128];
    let len = unsafe { GetClassNameW(fg, &mut cls_buf) };
    if len <= 0 {
        return false;
    }
    let cls = String::from_utf16_lossy(&cls_buf[..len as usize]);
    let lower = cls.to_ascii_lowercase();
    matches!(
        cls.as_str(),
        "#32768" | "Xaml_WindowedPopupClass" | "PopupHost"
    ) || lower.contains("menuflyout")
        || lower.contains("contextmenu")
}

/// Checks whether a UIA bounding rectangle is vertically contained within the taskbar
/// (rejects context menus / flyouts that protrude well above the taskbar).
#[inline]
pub fn is_vertically_contained_in_taskbar(br_top: i32, br_bottom: i32, tb_top: i32, tb_bottom: i32) -> bool {
    let tb_h = (tb_bottom - tb_top).max(0);
    let h = (br_bottom - br_top).max(0);
    if h <= 2 || tb_h <= 0 {
        return false;
    }
    br_top >= tb_top - 6 && br_bottom <= tb_bottom + 6 && h <= tb_h + 10
}

fn inspect_all_targets(
    uia: Option<&IUIAutomation>,
    own_hwnds: &[isize],
    config: &Config,
    cached_gaps_map: &mut HashMap<isize, Vec<HorizontalSpan>>,
) -> Option<(TaskbarSnapshot, LayoutResult, Vec<(TaskbarSnapshot, LayoutResult)>)> {
    let trimmed = config.general.monitor.trim();
    if trimmed.eq_ignore_ascii_case("all") {
        let list = enumerate_taskbar_hwnds();
        if list.is_empty() {
            return None;
        }
        let (prim_hwnd, prim_is_primary) = list[0];
        let prim_snap = inspect_single_taskbar_hwnd(
            uia,
            prim_hwnd,
            prim_is_primary,
            own_hwnds,
            cached_gaps_map,
        )?;
        let prim_layout = solve_widget_placements(&prim_snap, config);
        let mut secondary = Vec::new();
        for &(sec_hwnd, sec_is_primary) in list.iter().skip(1).take(3) {
            if let Some(sec_snap) = inspect_single_taskbar_hwnd(
                uia,
                sec_hwnd,
                sec_is_primary,
                own_hwnds,
                cached_gaps_map,
            ) {
                let sec_layout = solve_widget_placements(&sec_snap, config);
                secondary.push((sec_snap, sec_layout));
            }
        }
        return Some((prim_snap, prim_layout, secondary));
    }

    let (tb_hwnd, is_primary) = select_taskbar_hwnd(trimmed)?;
    let snapshot = inspect_single_taskbar_hwnd(uia, tb_hwnd, is_primary, own_hwnds, cached_gaps_map)?;
    let layout = solve_widget_placements(&snapshot, config);
    Some((snapshot, layout, Vec::new()))
}

pub fn inspect_single_taskbar_hwnd(
    uia: Option<&IUIAutomation>,
    tb_hwnd: HWND,
    is_primary: bool,
    own_hwnds: &[isize],
    cached_gaps_map: &mut HashMap<isize, Vec<HorizontalSpan>>,
) -> Option<TaskbarSnapshot> {
    if tb_hwnd.0.is_null() {
        return None;
    }

    let mut raw_rect = RECT::default();
    if unsafe { GetWindowRect(tb_hwnd, &mut raw_rect) }.is_err() {
        return None;
    }
    let taskbar_rect = Rect::from_win32(raw_rect);

    let monitor = unsafe { MonitorFromWindow(tb_hwnd, MONITOR_DEFAULTTOPRIMARY) };
    let mut mi = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let monitor_rect = if unsafe { GetMonitorInfoW(monitor, &mut mi) }.as_bool() {
        Rect::from_win32(mi.rcMonitor)
    } else {
        taskbar_rect
    };

    let dpi = unsafe {
        let d = GetDpiForWindow(tb_hwnd);
        if d == 0 { 96 } else { d }
    };
    let scale = dpi as f32 / 96.0;

    let (auto_hide_enabled, is_auto_hidden) =
        query_taskbar_auto_hide(tb_hwnd, taskbar_rect, monitor_rect);
    let alignment = detect_taskbar_alignment();
    let is_fullscreen = is_fullscreen_on_monitor(tb_hwnd, monitor_rect, own_hwnds, is_primary);

    let tb_key = tb_hwnd.0 as isize;
    let popup_open = is_popup_or_context_menu_foreground();

    let mut occupied = Vec::new();
    let mut used_fallback = false;

    let free_gaps = if popup_open {
        if let Some(cached) = cached_gaps_map.get(&tb_key).cloned() {
            debug!("Context menu/popup open; reusing cached free gaps for taskbar");
            used_fallback = true;
            cached
        } else {
            let merge_gap_px = (18.0 * scale).round() as i32;
            let edge_margin_px = (6.0 * scale).round() as i32;
            used_fallback = true;
            occupied = collect_occupied_via_win32(tb_hwnd, taskbar_rect);
            compute_free_gaps(
                taskbar_rect.left,
                taskbar_rect.right,
                &occupied,
                merge_gap_px,
                edge_margin_px,
            )
        }
    } else {
        if let Some(automation) = uia {
            occupied = collect_occupied_via_uia(automation, tb_hwnd, taskbar_rect, own_hwnds);
        }

        let merge_gap_px = (18.0 * scale).round() as i32;
        let edge_margin_px = (6.0 * scale).round() as i32;
        if !occupied.is_empty() {
            let gaps = compute_free_gaps(
                taskbar_rect.left,
                taskbar_rect.right,
                &occupied,
                merge_gap_px,
                edge_margin_px,
            );
            cached_gaps_map.insert(tb_key, gaps.clone());
            gaps
        } else if let Some(cached) = cached_gaps_map.get(&tb_key).cloned() {
            // Transient empty UIA tree during XAML flyout animations: keep last known good gaps.
            debug!("UIA transiently returned 0 taskbar controls; reusing cached free gaps");
            used_fallback = true;
            cached
        } else {
            used_fallback = true;
            occupied = collect_occupied_via_win32(tb_hwnd, taskbar_rect);
            compute_free_gaps(
                taskbar_rect.left,
                taskbar_rect.right,
                &occupied,
                merge_gap_px,
                edge_margin_px,
            )
        }
    };

    info!(
        taskbar = ?taskbar_rect,
        is_primary,
        dpi,
        ?alignment,
        auto_hide_enabled,
        is_auto_hidden,
        is_fullscreen,
        occupied_count = occupied.len(),
        used_fallback,
        free_gaps = ?free_gaps,
        "Inspected taskbar"
    );

    Some(TaskbarSnapshot {
        hwnd_raw: tb_key,
        taskbar_rect,
        monitor_rect,
        dpi,
        alignment,
        auto_hide_enabled,
        is_auto_hidden,
        is_fullscreen,
        free_gaps,
        occupied_count: occupied.len(),
        used_fallback,
    })
}

#[allow(dead_code)]
pub fn inspect_target_taskbar(
    uia: Option<&IUIAutomation>,
    own_hwnds: &[isize],
    monitor_selector: &str,
    last_uia_free_gaps: &mut Option<Vec<HorizontalSpan>>,
) -> Option<TaskbarSnapshot> {
    let (tb_hwnd, is_primary) = select_taskbar_hwnd(monitor_selector)?;
    let mut map = HashMap::new();
    if let Some(prev) = last_uia_free_gaps.take() {
        map.insert(tb_hwnd.0 as isize, prev);
    }
    let res = inspect_single_taskbar_hwnd(uia, tb_hwnd, is_primary, own_hwnds, &mut map);
    *last_uia_free_gaps = map.remove(&(tb_hwnd.0 as isize));
    res
}

fn collect_occupied_via_uia(
    uia: &IUIAutomation,
    tb_hwnd: HWND,
    taskbar_rect: Rect,
    own_hwnds: &[isize],
) -> Vec<HorizontalSpan> {
    let mut spans = Vec::new();
    let tb_width = taskbar_rect.width();
    if tb_width <= 0 {
        return spans;
    }

    let Ok(root) = (unsafe { uia.ElementFromHandle(tb_hwnd) }) else {
        return spans;
    };
    let Ok(cond) = (unsafe { uia.CreateTrueCondition() }) else {
        return spans;
    };
    let Ok(elements) = (unsafe { root.FindAll(TreeScope_Descendants, &cond) }) else {
        return spans;
    };
    let Ok(len) = (unsafe { elements.Length() }) else {
        return spans;
    };

    for i in 0..len {
        let Ok(el) = (unsafe { elements.GetElement(i) }) else {
            continue;
        };
        if let Ok(nh) = unsafe { el.CurrentNativeWindowHandle() } {
            if !nh.0.is_null() {
                if own_hwnds.contains(&(nh.0 as isize)) {
                    continue;
                }
                if nh != tb_hwnd {
                    let parent = unsafe { GetParent(nh).unwrap_or_default() };
                    if parent.0.is_null() {
                        // Top-level popup window (e.g., right-click context menu), not a taskbar child.
                        continue;
                    }
                }
            }
        }
        if let Ok(cls) = unsafe { el.CurrentClassName() } {
            let cls_s = cls.to_string();
            let lower = cls_s.to_ascii_lowercase();
            if cls_s == "Catget.WidgetWindow" || cls_s == "TaskbarWidgets.WidgetWindow"
                || lower.contains("menu")
                || lower.contains("popup")
                || lower.contains("flyout")
                || lower.contains("tooltip")
                || lower.contains("contextmenu")
            {
                continue;
            }
        }
        if let Ok(offscreen) = unsafe { el.CurrentIsOffscreen() } {
            if offscreen.as_bool() {
                continue;
            }
        }
        let Ok(ct) = (unsafe { el.CurrentControlType() }) else {
            continue;
        };
        let is_relevant_type = ct == UIA_ButtonControlTypeId
            || ct == UIA_SplitButtonControlTypeId
            || ct == UIA_CheckBoxControlTypeId
            || ct == UIA_EditControlTypeId
            || ct == UIA_TextControlTypeId
            || (ct == UIA_PaneControlTypeId && is_tray_pane(&el));

        if !is_relevant_type {
            continue;
        }

        let Ok(br) = (unsafe { el.CurrentBoundingRectangle() }) else {
            continue;
        };
        let w = br.right - br.left;
        if w <= 2 {
            continue;
        }
        // Ignore full-bar container panes/frames
        if w as f32 >= tb_width as f32 * 0.75 {
            continue;
        }
        // Strictly ignore context menus / popups protruding above or below the taskbar
        if !is_vertically_contained_in_taskbar(br.top, br.bottom, taskbar_rect.top, taskbar_rect.bottom) {
            continue;
        }

        spans.push(HorizontalSpan::new(br.left, br.right));
    }

    spans
}

fn is_tray_pane(el: &windows::Win32::UI::Accessibility::IUIAutomationElement) -> bool {
    if let Ok(class_name) = unsafe { el.CurrentClassName() } {
        let s = class_name.to_string();
        return s == "TrayNotifyWnd" || s == "SystemTray.NormalButton";
    }
    false
}

fn collect_occupied_via_win32(tb_hwnd: HWND, taskbar_rect: Rect) -> Vec<HorizontalSpan> {
    let mut spans = Vec::new();
    let tb_w = taskbar_rect.width();
    let classes = [
        w!("Start"),
        w!("TrayNotifyWnd"),
        w!("TrayDummySearchControl"),
        w!("Windows.UI.Core.CoreWindow"),
    ];

    for cls in classes {
        if let Ok(child) = unsafe { FindWindowExW(tb_hwnd, HWND::default(), cls, PCWSTR::null()) } {
            if !child.0.is_null() && unsafe { IsWindowVisible(child) }.as_bool() {
                let mut r = RECT::default();
                if unsafe { GetWindowRect(child, &mut r) }.is_ok() {
                    let w = r.right - r.left;
                    if w > 2 && (w as f32) < tb_w as f32 * 0.75 {
                        spans.push(HorizontalSpan::new(r.left, r.right));
                    }
                }
            }
        }
    }

    // Check ReBarWindow32 -> MSTaskSwWClass for Win10 classic icon strip
    if let Ok(rebar) = unsafe { FindWindowExW(tb_hwnd, HWND::default(), w!("ReBarWindow32"), PCWSTR::null()) } {
        if !rebar.0.is_null() {
            if let Ok(task_sw) = unsafe { FindWindowExW(rebar, HWND::default(), w!("MSTaskSwWClass"), PCWSTR::null()) } {
                if !task_sw.0.is_null() {
                    let mut r = RECT::default();
                    if unsafe { GetWindowRect(task_sw, &mut r) }.is_ok() && r.right > r.left {
                        spans.push(HorizontalSpan::new(r.left, r.right));
                    }
                }
            }
        }
    }

    spans
}

fn query_taskbar_auto_hide(tb_hwnd: HWND, taskbar_rect: Rect, monitor_rect: Rect) -> (bool, bool) {
    let mut abd = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: tb_hwnd,
        ..Default::default()
    };
    let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut abd) };
    let auto_hide_enabled = (state & ABS_AUTOHIDE as usize) != 0;
    if !auto_hide_enabled {
        return (false, false);
    }
    // Collapsed at bottom edge, top edge (Win10 top taskbar), or near-zero height.
    let collapsed = taskbar_rect.top >= monitor_rect.bottom - 6
        || taskbar_rect.bottom <= monitor_rect.top + 6
        || taskbar_rect.height() <= 6;
    (true, collapsed)
}

fn detect_taskbar_alignment() -> TaskbarAlignment {
    let build = windows_build_number();
    if build < 22000 {
        return TaskbarAlignment::Left;
    }

    let mut value: u32 = 1; // Windows 11 default is centered (1)
    let mut size: u32 = size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced"),
            w!("TaskbarAl"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut _),
            Some(&mut size),
        )
    };

    if status.is_ok() && value == 0 {
        TaskbarAlignment::Left
    } else {
        TaskbarAlignment::Center
    }
}

fn windows_build_number() -> u32 {
    let mut buf = [0u16; 32];
    let mut size = (buf.len() * size_of::<u16>()) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
            w!("CurrentBuildNumber"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        )
    };
    if status.is_err() {
        return 22000;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
        .trim()
        .parse::<u32>()
        .unwrap_or(22000)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellSurfaceKind {
    None,
    TaskbarOrDesktop,
    ShellOverlay,
    FullscreenShellView,
}

pub fn classify_shell_surface(
    class_name: &str,
    exe_name_lower: &str,
    is_explorer_pid: bool,
) -> ShellSurfaceKind {
    if class_name == "MultitaskingViewFrame" {
        return ShellSurfaceKind::FullscreenShellView;
    }

    if matches!(
        class_name,
        "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Progman" | "WorkerW"
    ) {
        return ShellSurfaceKind::TaskbarOrDesktop;
    }

    if matches!(
        class_name,
        "Windows.UI.Core.CoreWindow"
            | "TopLevelWindowForOverflowXamlIsland"
            | "NotifyIconOverflowWindow"
            | "XamlExplorerHostIslandWindow"
            | "Xaml_WindowedPopupClass"
            | "Shell_InputSwitchTopLevelWindow"
            | "ControlCenterWindow"
            | "ForegroundStaging"
            | "TaskListThumbnailWnd"
            | "TaskSwitcherWnd"
            | "LauncherTipWnd"
            | "Shell_Dialog"
            | "#32768"
    ) {
        return ShellSurfaceKind::ShellOverlay;
    }

    if matches!(
        exe_name_lower,
        "startmenuexperiencehost.exe"
            | "searchhost.exe"
            | "searchapp.exe"
            | "searchui.exe"
            | "shellexperiencehost.exe"
            | "shellhost.exe"
            | "widgets.exe"
            | "widgetboard.exe"
            | "textinputhost.exe"
            | "lockapp.exe"
            | "screenclippinghost.exe"
    ) {
        return ShellSurfaceKind::ShellOverlay;
    }

    if is_explorer_pid && class_name != "CabinetWClass" {
        return ShellSurfaceKind::ShellOverlay;
    }

    ShellSurfaceKind::None
}

fn get_process_basename_lower(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }
    let Ok(proc_handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
    else {
        return String::new();
    };
    let mut buf = [0u16; 260];
    let mut len = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(
            proc_handle,
            PROCESS_NAME_FORMAT(0),
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
    }
    .is_ok();
    unsafe {
        let _ = CloseHandle(proc_handle);
    }
    if !ok || len == 0 {
        return String::new();
    }
    let full = String::from_utf16_lossy(&buf[..len as usize]);
    full.rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

#[allow(dead_code)]
pub fn inspect_foreground_surface_kind(tb_hwnd: HWND, own_hwnds: &[isize]) -> ShellSurfaceKind {
    let fg = unsafe { GetForegroundWindow() };
    if fg.0.is_null() || own_hwnds.contains(&(fg.0 as isize)) {
        return ShellSurfaceKind::None;
    }
    let mut cls_buf = [0u16; 128];
    let len = unsafe { GetClassNameW(fg, &mut cls_buf) };
    let cls = if len > 0 {
        String::from_utf16_lossy(&cls_buf[..len as usize])
    } else {
        String::new()
    };
    let mut fg_pid: u32 = 0;
    let mut tb_pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(fg, Some(&mut fg_pid));
        if !tb_hwnd.0.is_null() {
            GetWindowThreadProcessId(tb_hwnd, Some(&mut tb_pid));
        }
    }
    let is_explorer_pid = tb_pid != 0 && fg_pid == tb_pid;
    let exe_lower = get_process_basename_lower(fg_pid);
    classify_shell_surface(&cls, &exe_lower, is_explorer_pid)
}

pub fn is_fullscreen_on_monitor(
    tb_hwnd: HWND,
    monitor_rect: Rect,
    own_hwnds: &[isize],
    is_primary: bool,
) -> bool {
    let fg = unsafe { GetForegroundWindow() };
    if fg.0.is_null() {
        return false;
    }
    let fg_raw = fg.0 as isize;
    if own_hwnds.contains(&fg_raw) {
        return false;
    }
    if !unsafe { IsWindowVisible(fg) }.as_bool() {
        return false;
    }

    // Ignore cloaked UWP/suspended windows.
    let mut cloaked: u32 = 0;
    let hr = unsafe {
        DwmGetWindowAttribute(
            fg,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut _,
            size_of::<u32>() as u32,
        )
    };
    if hr.is_ok() && cloaked != 0 {
        return false;
    }

    // Classify shell surfaces BEFORE checking QUNS or window rects so Start Menu, Search,
    // Quick Settings, Calendar, Hidden Icons ^, Widgets, and Alt+Tab never trigger fullscreen hide.
    let mut cls_buf = [0u16; 128];
    let len = unsafe { GetClassNameW(fg, &mut cls_buf) };
    let cls = if len > 0 {
        String::from_utf16_lossy(&cls_buf[..len as usize])
    } else {
        String::new()
    };
    let mut fg_pid: u32 = 0;
    let mut tb_pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(fg, Some(&mut fg_pid));
        if !tb_hwnd.0.is_null() {
            GetWindowThreadProcessId(tb_hwnd, Some(&mut tb_pid));
        }
    }
    let is_explorer_pid = tb_pid != 0 && fg_pid == tb_pid;
    let exe_lower = get_process_basename_lower(fg_pid);
    match classify_shell_surface(&cls, &exe_lower, is_explorer_pid) {
        ShellSurfaceKind::FullscreenShellView => return true,
        ShellSurfaceKind::TaskbarOrDesktop | ShellSurfaceKind::ShellOverlay => return false,
        ShellSurfaceKind::None => {}
    }

    if is_primary {
        if let Ok(state) = unsafe { SHQueryUserNotificationState() } {
            if state == QUNS_RUNNING_D3D_FULL_SCREEN {
                return true;
            }
        }
    }

    let mut r = RECT::default();
    if unsafe { GetWindowRect(fg, &mut r) }.is_err() {
        return false;
    }
    r.left <= monitor_rect.left
        && r.top <= monitor_rect.top
        && r.right >= monitor_rect.right
        && r.bottom >= monitor_rect.bottom
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_snapshot(alignment: TaskbarAlignment, width: i32, height: i32, dpi: u32, free_gaps: Vec<HorizontalSpan>) -> TaskbarSnapshot {
        TaskbarSnapshot {
            hwnd_raw: 1,
            taskbar_rect: Rect {
                left: 0,
                top: 1080 - height,
                right: width,
                bottom: 1080,
            },
            monitor_rect: Rect {
                left: 0,
                top: 0,
                right: width,
                bottom: 1080,
            },
            dpi,
            alignment,
            auto_hide_enabled: false,
            is_auto_hidden: false,
            is_fullscreen: false,
            free_gaps,
            occupied_count: 5,
            used_fallback: false,
        }
    }

    fn overlaps(a: Rect, b: Rect) -> bool {
        a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
    }

    #[test]
    fn compute_free_gaps_merges_close_and_overlapping_spans() {
        let occupied = vec![
            HorizontalSpan::new(10, 80),
            HorizontalSpan::new(60, 120),
            HorizontalSpan::new(130, 160), // within merge_gap 18
            HorizontalSpan::new(700, 1100),
            HorizontalSpan::new(1720, 1918),
        ];
        let gaps = compute_free_gaps(0, 1920, &occupied, 18, 6);
        assert_eq!(
            gaps,
            vec![
                HorizontalSpan::new(6, 10),
                HorizontalSpan::new(160, 700),
                HorizontalSpan::new(1100, 1720),
            ]
        );
    }

    #[test]
    fn centered_win11_100_dpi_default_places_both_on_left() {
        let cfg = Config::default();
        let gaps = vec![
            HorizontalSpan::new(160, 700),
            HorizontalSpan::new(1220, 1720),
        ];
        let snap = test_snapshot(TaskbarAlignment::Center, 1920, 48, 96, gaps.clone());
        let res = solve_widget_placements(&snap, &cfg);

        assert!(res.weather.visible);
        assert!(res.music.visible);
        assert!(res.weather.rect.left >= gaps[0].left && res.weather.rect.right <= gaps[0].right);
        assert!(res.music.rect.left >= gaps[0].left && res.music.rect.right <= gaps[0].right);
        assert!(!overlaps(res.weather.rect, res.music.rect));
        assert_eq!(res.weather.rect.height(), 40);
        assert_eq!(res.music.rect.height(), 40);
    }

    #[test]
    fn centered_win11_100_dpi_places_opposite_sides() {
        let mut cfg = Config::default();
        cfg.music.slot = WidgetSlot::AutoRight;
        let gaps = vec![
            HorizontalSpan::new(160, 700),
            HorizontalSpan::new(1220, 1720),
        ];
        let snap = test_snapshot(TaskbarAlignment::Center, 1920, 48, 96, gaps.clone());
        let res = solve_widget_placements(&snap, &cfg);

        assert!(res.weather.visible);
        assert!(res.music.visible);
        assert!(res.weather.rect.left >= gaps[0].left && res.weather.rect.right <= gaps[0].right);
        assert!(res.music.rect.left >= gaps[1].left && res.music.rect.right <= gaps[1].right);
        assert!(!overlaps(res.weather.rect, res.music.rect));
        assert_eq!(res.weather.rect.height(), 40);
        assert_eq!(res.music.rect.height(), 40);
    }

    #[test]
    fn centered_win11_150_dpi_scales_cleanly() {
        let mut cfg = Config::default();
        cfg.music.slot = WidgetSlot::AutoRight;
        let gaps = vec![
            HorizontalSpan::new(240, 1050),
            HorizontalSpan::new(1830, 2580),
        ];
        let snap = test_snapshot(TaskbarAlignment::Center, 2880, 72, 144, gaps.clone());
        let res = solve_widget_placements(&snap, &cfg);

        assert!(res.weather.visible);
        assert!(res.music.visible);
        assert_eq!(res.weather.rect.width(), (110.0 * 1.5) as i32);
        assert_eq!(res.music.rect.width(), (260.0 * 1.5) as i32);
        assert!(res.weather.rect.left >= gaps[0].left && res.weather.rect.right <= gaps[0].right);
        assert!(res.music.rect.left >= gaps[1].left && res.music.rect.right <= gaps[1].right);
    }

    #[test]
    fn left_aligned_places_side_by_side_before_tray() {
        let cfg = Config::default();
        let gaps = vec![HorizontalSpan::new(620, 1700)];
        let snap = test_snapshot(TaskbarAlignment::Left, 1920, 40, 96, gaps.clone());
        let res = solve_widget_placements(&snap, &cfg);

        assert!(res.weather.visible);
        assert!(res.music.visible);
        assert!(res.music.rect.right < res.weather.rect.left);
        assert!(res.music.rect.left >= gaps[0].left);
        assert!(res.weather.rect.right <= gaps[0].right);
        assert!(!overlaps(res.weather.rect, res.music.rect));
    }

    #[test]
    fn crowded_taskbar_hides_or_shrinks_gracefully() {
        let cfg = Config::default();
        // Gap fits only weather (min 64), not both (min 168)
        let gaps = vec![HorizontalSpan::new(1000, 1110)];
        let snap = test_snapshot(TaskbarAlignment::Left, 1920, 48, 96, gaps);
        let res = solve_widget_placements(&snap, &cfg);
        assert!(res.weather.visible);
        assert!(!res.music.visible);

        // Gap too tiny for anything
        let tiny_snap = test_snapshot(TaskbarAlignment::Left, 1920, 48, 96, vec![HorizontalSpan::new(1000, 1040)]);
        let tiny_res = solve_widget_placements(&tiny_snap, &cfg);
        assert!(!tiny_res.weather.visible);
        assert!(!tiny_res.music.visible);
    }

    #[test]
    fn both_widgets_left_corner_on_centered_win11() {
        let mut cfg = Config::default();
        cfg.weather.slot = WidgetSlot::Left;
        cfg.music.slot = WidgetSlot::Left;
        let gaps = vec![
            HorizontalSpan::new(6, 828),
            HorizontalSpan::new(1093, 1607),
        ];
        let snap = test_snapshot(TaskbarAlignment::Center, 1920, 48, 96, gaps.clone());
        let res = solve_widget_placements(&snap, &cfg);

        assert!(res.weather.visible);
        assert!(res.music.visible);
        assert!(res.weather.rect.left >= gaps[0].left);
        assert!(res.music.rect.right <= gaps[0].right);
        assert!(res.weather.rect.right < res.music.rect.left);
        assert!(!overlaps(res.weather.rect, res.music.rect));
    }

    #[test]
    fn vertical_containment_rejects_context_menu_popups() {
        // Normal taskbar bottom-docked: y = 1032..1080 (height 48)
        assert!(is_vertically_contained_in_taskbar(1036, 1076, 1032, 1080));
        assert!(is_vertically_contained_in_taskbar(1032, 1080, 1032, 1080));
        // Slight padding tolerance
        assert!(is_vertically_contained_in_taskbar(1028, 1082, 1032, 1080));

        // Context menu protruding above taskbar must be rejected
        assert!(!is_vertically_contained_in_taskbar(880, 1035, 1032, 1080));
        assert!(!is_vertically_contained_in_taskbar(940, 1070, 1032, 1080));
        // Tiny/empty height rejected
        assert!(!is_vertically_contained_in_taskbar(1050, 1051, 1032, 1080));
    }

    #[test]
    fn classifies_all_windows_shell_surfaces_accurately() {
        // Start Menu & Search
        assert_eq!(
            classify_shell_surface("Windows.UI.Core.CoreWindow", "startmenuexperiencehost.exe", false),
            ShellSurfaceKind::ShellOverlay
        );
        assert_eq!(
            classify_shell_surface("ApplicationFrameWindow", "searchhost.exe", false),
            ShellSurfaceKind::ShellOverlay
        );
        assert_eq!(
            classify_shell_surface("SomeHost", "searchapp.exe", false),
            ShellSurfaceKind::ShellOverlay
        );
        // Quick Settings / Action Center / Calendar / Notification Center
        assert_eq!(
            classify_shell_surface("ControlCenterWindow", "shellexperiencehost.exe", false),
            ShellSurfaceKind::ShellOverlay
        );
        assert_eq!(
            classify_shell_surface("SomeHost", "shellexperiencehost.exe", false),
            ShellSurfaceKind::ShellOverlay
        );
        // System Tray overflow ^
        assert_eq!(
            classify_shell_surface("TopLevelWindowForOverflowXamlIsland", "explorer.exe", true),
            ShellSurfaceKind::ShellOverlay
        );
        assert_eq!(
            classify_shell_surface("NotifyIconOverflowWindow", "explorer.exe", true),
            ShellSurfaceKind::ShellOverlay
        );
        // Widgets board
        assert_eq!(
            classify_shell_surface("WebViewHost", "widgets.exe", false),
            ShellSurfaceKind::ShellOverlay
        );
        assert_eq!(
            classify_shell_surface("WebViewHost", "widgetboard.exe", false),
            ShellSurfaceKind::ShellOverlay
        );
        // Alt+Tab
        assert_eq!(
            classify_shell_surface("TaskSwitcherWnd", "explorer.exe", true),
            ShellSurfaceKind::ShellOverlay
        );
        assert_eq!(
            classify_shell_surface("XamlExplorerHostIslandWindow", "explorer.exe", true),
            ShellSurfaceKind::ShellOverlay
        );
        // Task View (Win+Tab)
        assert_eq!(
            classify_shell_surface("MultitaskingViewFrame", "explorer.exe", true),
            ShellSurfaceKind::FullscreenShellView
        );
        // Taskbar & desktop
        assert_eq!(
            classify_shell_surface("Shell_TrayWnd", "explorer.exe", true),
            ShellSurfaceKind::TaskbarOrDesktop
        );
        assert_eq!(
            classify_shell_surface("Progman", "explorer.exe", true),
            ShellSurfaceKind::TaskbarOrDesktop
        );
        // Real apps/games (including F11 File Explorer) must NOT be ignored
        assert_eq!(
            classify_shell_surface("CabinetWClass", "explorer.exe", true),
            ShellSurfaceKind::None
        );
        assert_eq!(
            classify_shell_surface("UnrealWindow", "game.exe", false),
            ShellSurfaceKind::None
        );
        assert_eq!(
            classify_shell_surface("Chrome_WidgetWin_1", "chrome.exe", false),
            ShellSurfaceKind::None
        );
    }

    #[test]
    fn uniform_fixed_height_locks_both_widgets_regardless_of_config() {
        let snap = TaskbarSnapshot {
            hwnd_raw: 1,
            taskbar_rect: Rect { left: 0, top: 1032, right: 1920, bottom: 1080 },
            monitor_rect: Rect { left: 0, top: 0, right: 1920, bottom: 1080 },
            dpi: 96,
            alignment: TaskbarAlignment::Center,
            auto_hide_enabled: false,
            is_auto_hidden: false,
            is_fullscreen: false,
            occupied_count: 10,
            used_fallback: false,
            free_gaps: vec![
                HorizontalSpan::new(6, 700),
                HorizontalSpan::new(1100, 1650),
            ],
        };
        let mut cfg = Config::default();
        cfg.music.slot = WidgetSlot::AutoRight;
        cfg.weather.height = 30;
        cfg.weather.offset_y = -6;
        cfg.weather.scale = 1.2;
        cfg.music.height = 46;
        cfg.music.offset_y = 8;
        cfg.music.scale = 0.85;

        let layout = solve_widget_placements(&snap, &cfg);
        assert!(layout.weather.visible);
        assert!(layout.music.visible);
        // Both locked to taskbar fixed height: 48 - 4*2 = 40px, vertically centered at 1036
        assert_eq!(layout.weather.rect.height(), 40);
        assert_eq!(layout.music.rect.height(), 40);
        assert_eq!(layout.weather.rect.top, 1036);
        assert_eq!(layout.music.rect.top, 1036);
        // Widths map 1:1 in DIP without scale multiplication
        assert_eq!(layout.weather.rect.width(), 110);
        assert_eq!(layout.music.rect.width(), 260);
        assert!(!layout.weather.anchor_is_right);
        assert!(layout.music.anchor_is_right);
    }

    #[test]
    fn compute_edit_resize_anchors_opposite_edge_all_four_cases() {
        // 1. Left-anchored, drag right handle right (+30): grows width, offset_x unchanged
        assert_eq!(compute_edit_resize(120, 20, 30, false, false, 48, 280), (150, 20));
        // 2. Left-anchored, drag left handle left (-30): grows width, offset_x shifts left (-30)
        assert_eq!(compute_edit_resize(120, 20, -30, true, false, 48, 280), (150, -10));
        // 3. Right-anchored, drag left handle left (-30): grows width, offset_x unchanged
        assert_eq!(compute_edit_resize(200, -40, -30, true, true, 48, 520), (230, -40));
        // 4. Right-anchored, drag right handle right (+30): grows width, offset_x shifts right (+30)
        assert_eq!(compute_edit_resize(200, -40, 30, false, true, 48, 520), (230, -10));

        // Clamping at min/max keeps offset_x consistent with actual width delta
        assert_eq!(compute_edit_resize(60, 0, -50, false, false, 48, 280), (48, 0));
        assert_eq!(compute_edit_resize(60, 0, 50, true, false, 48, 280), (48, 12));
        assert_eq!(compute_edit_resize(260, 0, 100, false, true, 48, 280), (280, 20));
    }

    #[test]
    fn detects_adjacent_dynamic_island_coupling_and_separated_layouts() {
        let snap = TaskbarSnapshot {
            hwnd_raw: 1,
            taskbar_rect: Rect { left: 0, top: 1032, right: 1920, bottom: 1080 },
            monitor_rect: Rect { left: 0, top: 0, right: 1920, bottom: 1080 },
            dpi: 96,
            alignment: TaskbarAlignment::Center,
            auto_hide_enabled: false,
            is_auto_hidden: false,
            is_fullscreen: false,
            occupied_count: 10,
            used_fallback: false,
            free_gaps: vec![
                HorizontalSpan::new(6, 700),
                HorizontalSpan::new(1100, 1650),
            ],
        };

        // Opposite sides -> standalone
        let mut sep_cfg = Config::default();
        sep_cfg.music.slot = WidgetSlot::AutoRight;
        let sep_layout = solve_widget_placements(&snap, &sep_cfg);
        assert!(!sep_layout.widgets_adjacent);
        assert_eq!(sep_layout.weather_adjacency, AdjacencySide::None);
        assert_eq!(sep_layout.music_adjacency, AdjacencySide::None);

        // Both on right side -> tightly coupled 3px gap
        let mut adj_cfg = Config::default();
        adj_cfg.weather.slot = WidgetSlot::AutoRight;
        adj_cfg.music.slot = WidgetSlot::AutoRight;
        let adj_layout = solve_widget_placements(&snap, &adj_cfg);
        assert!(adj_layout.widgets_adjacent);
        assert_eq!(adj_layout.weather_adjacency, AdjacencySide::RightNeighbor);
        assert_eq!(adj_layout.music_adjacency, AdjacencySide::LeftNeighbor);
        assert_eq!(adj_layout.music.rect.left - adj_layout.weather.rect.right, 3);
    }
}
