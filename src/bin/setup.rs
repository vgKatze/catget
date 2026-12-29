#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use anyhow::{anyhow, Context, Result};
use std::cell::RefCell;
use std::fs;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use windows::core::{w, Interface, PCWSTR};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_FILE_NOT_FOUND, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Device, ID2D1DeviceContext, ID2D1Factory1, ID2D1SolidColorBrush,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
    D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_MAINWINDOW,
    DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIFactory2, IDXGISurface, IDXGISwapChain1, DXGI_PRESENT,
    DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, ValidateRect, HBRUSH, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows::core::PROPVARIANT;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemAlloc, CoTaskMemFree, CoUninitialize, IPersistFile,
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Variant::VT_LPWSTR;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegDeleteValueW, RegGetValueW, RegOpenKeyExW,
    RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, KEY_WRITE, REG_DWORD,
    REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
};
use windows::Win32::System::Threading::{
    OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, GetDpiForWindow, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, PROPERTYKEY};
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, IShellLinkW, SHChangeNotify, ShellExecuteW, ShellLink,
    FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SHCNE_ASSOCCHANGED, SHCNE_UPDATEDIR, SHCNF_IDLIST,
    SHCNF_PATHW, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GetMessageW,
    KillTimer, LoadCursorW, LoadIconW, PostMessageW, PostQuitMessage, RegisterClassW, SetCursor,
    SetForegroundWindow, SetTimer, ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW,
    IDC_ARROW, IDC_HAND, MSG, SW_SHOWNORMAL, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_PAINT, WM_SETCURSOR, WM_TIMER, WNDCLASSW, WS_CAPTION,
    WS_EX_NOREDIRECTIONBITMAP, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
};

#[cfg(has_embedded_payload)]
const EMBEDDED_APP_EXE: Option<&[u8]> = Some(include_bytes!(env!("EMBEDDED_APP_EXE")));
#[cfg(has_embedded_payload)]
const EMBEDDED_APP_SHA256: Option<&str> = Some(env!("EMBEDDED_APP_SHA256"));
#[cfg(not(has_embedded_payload))]
const EMBEDDED_APP_EXE: Option<&[u8]> = None;
#[cfg(not(has_embedded_payload))]
const EMBEDDED_APP_SHA256: Option<&str> = None;

#[cfg(has_embedded_settings_zip)]
const EMBEDDED_SETTINGS_ZIP: Option<&[u8]> = Some(include_bytes!(env!("EMBEDDED_SETTINGS_ZIP")));
#[cfg(has_embedded_settings_zip)]
const EMBEDDED_SETTINGS_SHA256: Option<&str> = Some(env!("EMBEDDED_SETTINGS_SHA256"));
#[cfg(not(has_embedded_settings_zip))]
const EMBEDDED_SETTINGS_ZIP: Option<&[u8]> = None;
#[cfg(not(has_embedded_settings_zip))]
const EMBEDDED_SETTINGS_SHA256: Option<&str> = None;

const APP_USER_MODEL_ID: &str = "vgKatze.Catget";

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const APP_NAME: &str = "Catget";
const APP_PUBLISHER: &str = "vgKatze";
const APP_EXE_NAME: &str = "catget.exe";
const SETTINGS_DIR_NAME: &str = "settings";
const SETTINGS_EXE_NAME: &str = "catget-settings.exe";
const MANAGED_PROCESS_NAMES: &[&str] = &[
    APP_EXE_NAME,
    SETTINGS_EXE_NAME,
    "taskbar-widgets.exe",
    "TaskbarWidgets.exe",
];
const SETUP_CLASS_NAME: PCWSTR = w!("Catget.SetupWindow");
const HOST_CLASS_NAME: PCWSTR = w!("Catget.HostWindow");
const WM_APP_QUIT_CLEAN: u32 = 0x8000 + 36;
const WM_APP_PROGRESS: u32 = 0x8000 + 50;
const WM_APP_DONE: u32 = 0x8000 + 51;
const TIMER_SMOKE_EXIT: usize = 1;
const WM_MOUSELEAVE: u32 = 0x02A3;

const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "Catget";
const APP_PATHS_SUBKEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\App Paths\catget.exe";
const UNINSTALL_SUBKEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Catget";

const SETUP_W_DIP: f32 = 540.0;
const SETUP_H_DIP: f32 = 430.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lang {
    En,
    Tr,
}

impl Lang {
    fn detect_system() -> Self {
        let lang_id = unsafe { GetUserDefaultUILanguage() };
        if (lang_id & 0x3FF) == 0x1F {
            Lang::Tr
        } else {
            Lang::En
        }
    }

    fn pick<'a>(self, en: &'a str, tr: &'a str) -> &'a str {
        match self {
            Lang::En => en,
            Lang::Tr => tr,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CliArgs {
    smoke_test: bool,
    install_mode: bool,
    uninstall_mode: bool,
    silent: bool,
    dir: Option<PathBuf>,
    enable_startup: bool,
    desktop_shortcut: bool,
    launch_after_install: bool,
    purge_data: bool,
}

fn parse_cli_args(args: &[String]) -> CliArgs {
    let mut out = CliArgs {
        smoke_test: false,
        install_mode: false,
        uninstall_mode: false,
        silent: false,
        dir: None,
        enable_startup: true,
        desktop_shortcut: false,
        launch_after_install: true,
        purge_data: false,
    };
    let mut i = 1usize;
    while i < args.len() {
        match args[i].as_str() {
            "--smoke-test" => out.smoke_test = true,
            "--install" => out.install_mode = true,
            "--uninstall" => out.uninstall_mode = true,
            "--silent" => out.silent = true,
            "--no-startup" => out.enable_startup = false,
            "--desktop" => out.desktop_shortcut = true,
            "--no-launch" => out.launch_after_install = false,
            "--purge-data" => out.purge_data = true,
            "--dir" => {
                if let Some(next) = args.get(i + 1) {
                    out.dir = Some(PathBuf::from(next));
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    out
}

fn default_install_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        PathBuf::from(local).join("Programs").join("Catget")
    } else {
        PathBuf::from(r"C:\Program Files\Catget")
    }
}

fn start_menu_shortcut_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|appdata| {
        PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Catget.lnk")
    })
}

fn desktop_shortcut_path() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .map(|home| PathBuf::from(home).join("Desktop").join("Catget.lnk"))
}

fn format_run_command(exe: &Path) -> String {
    format!("\"{}\" --startup", exe.display())
}

fn format_uninstall_command(uninstall_exe: &Path, silent: bool) -> String {
    if silent {
        format!("\"{}\" --uninstall --silent", uninstall_exe.display())
    } else {
        format!("\"{}\" --uninstall", uninstall_exe.display())
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn reg_read_string(subkey: &str, value_name: Option<&str>) -> Option<String> {
    let sub_w = to_wide(subkey);
    let val_w = value_name.map(to_wide);
    let val_ptr = val_w
        .as_ref()
        .map(|v| PCWSTR(v.as_ptr()))
        .unwrap_or(PCWSTR::null());

    let mut size: u32 = 0;
    let st = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(sub_w.as_ptr()),
            val_ptr,
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
    };
    if st.is_err() || size < 2 {
        return None;
    }
    let mut buf = vec![0u16; (size as usize + 1) / 2];
    let st2 = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(sub_w.as_ptr()),
            val_ptr,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        )
    };
    if st2.is_err() {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let s = String::from_utf16_lossy(&buf[..end]).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

fn reg_write_string(subkey: &str, value_name: Option<&str>, data: &str) -> Result<()> {
    let sub_w = to_wide(subkey);
    let mut key = HKEY::default();
    let err = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(sub_w.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        )
    };
    if err.is_err() {
        return Err(anyhow!("RegCreateKeyExW failed for {subkey}: {err:?}"));
    }

    let val_w = value_name.map(to_wide);
    let val_ptr = val_w
        .as_ref()
        .map(|v| PCWSTR(v.as_ptr()))
        .unwrap_or(PCWSTR::null());
    let data_w = to_wide(data);
    let bytes = unsafe { std::slice::from_raw_parts(data_w.as_ptr() as *const u8, data_w.len() * 2) };
    let res = unsafe { RegSetValueExW(key, val_ptr, 0, REG_SZ, Some(bytes)) };
    unsafe {
        let _ = RegCloseKey(key);
    }
    if res.is_err() {
        return Err(anyhow!("RegSetValueExW failed for {subkey}: {res:?}"));
    }
    Ok(())
}

fn reg_write_dword(subkey: &str, value_name: &str, value: u32) -> Result<()> {
    let sub_w = to_wide(subkey);
    let mut key = HKEY::default();
    let err = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(sub_w.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        )
    };
    if err.is_err() {
        return Err(anyhow!("RegCreateKeyExW failed for {subkey}: {err:?}"));
    }
    let val_w = to_wide(value_name);
    let bytes = value.to_le_bytes();
    let res = unsafe { RegSetValueExW(key, PCWSTR(val_w.as_ptr()), 0, REG_DWORD, Some(&bytes)) };
    unsafe {
        let _ = RegCloseKey(key);
    }
    if res.is_err() {
        return Err(anyhow!("RegSetValueExW(DWORD) failed for {subkey}: {res:?}"));
    }
    Ok(())
}

fn reg_delete_value(subkey: &str, value_name: &str) {
    let sub_w = to_wide(subkey);
    let mut key = HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(sub_w.as_ptr()), 0, KEY_SET_VALUE, &mut key) }
        .is_ok()
    {
        let val_w = to_wide(value_name);
        let err = unsafe { RegDeleteValueW(key, PCWSTR(val_w.as_ptr())) };
        let _ = err == ERROR_FILE_NOT_FOUND;
        unsafe {
            let _ = RegCloseKey(key);
        }
    }
}

fn reg_delete_key(subkey: &str) {
    let sub_w = to_wide(subkey);
    unsafe {
        let _ = RegDeleteKeyW(HKEY_CURRENT_USER, PCWSTR(sub_w.as_ptr()));
    }
}

fn detect_existing_install() -> Option<PathBuf> {
    if let Some(loc) = reg_read_string(UNINSTALL_SUBKEY, Some("InstallLocation")) {
        let p = PathBuf::from(loc);
        if p.join(APP_EXE_NAME).is_file() {
            return Some(p);
        }
    }
    let def = default_install_dir();
    if def.join(APP_EXE_NAME).is_file() {
        return Some(def);
    }
    None
}

fn detect_dark_mode() -> bool {
    let sub_w = to_wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let val_w = to_wide("AppsUseLightTheme");
    let mut val: u32 = 0;
    let mut size: u32 = size_of::<u32>() as u32;
    let st = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(sub_w.as_ptr()),
            PCWSTR(val_w.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut val as *mut u32 as *mut _),
            Some(&mut size),
        )
    };
    if st.is_ok() {
        val == 0
    } else {
        true
    }
}

fn detect_windows_accent() -> (f32, f32, f32) {
    let sub_w = to_wide(r"Software\Microsoft\Windows\DWM");
    let val_w = to_wide("AccentColor");
    let mut abgr: u32 = 0;
    let mut size: u32 = size_of::<u32>() as u32;
    let st = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(sub_w.as_ptr()),
            PCWSTR(val_w.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut abgr as *mut u32 as *mut _),
            Some(&mut size),
        )
    };
    if st.is_ok() && abgr != 0 {
        let r = (abgr & 0xFF) as f32 / 255.0;
        let g = ((abgr >> 8) & 0xFF) as f32 / 255.0;
        let b = ((abgr >> 16) & 0xFF) as f32 / 255.0;
        return (r, g, b);
    }
    (0.0, 0.47, 0.83)
}

fn is_access_denied(err: &std::io::Error) -> bool {
    err.kind() == std::io::ErrorKind::PermissionDenied || err.raw_os_error() == Some(5)
}

fn setup_log(msg: &str) {
    use std::io::Write;
    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        return;
    };
    let dir = PathBuf::from(local).join("catget");
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("setup.log");
    let truncate = fs::metadata(&path).map(|m| m.len() > 256 * 1024).unwrap_or(false);
    if let Ok(mut f) = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(truncate)
        .append(!truncate)
        .open(&path)
    {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(f, "[unix={ts} pid={}] {msg}", std::process::id());
    }
}

fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 64];
    for chunk in msg.chunks_exact(64) {
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write;
        let _ = write!(&mut out, "{word:08x}");
    }
    out
}

/// Writes `bytes` atomically to `dest` via a sibling staging file and rename with `.old` swap fallback.
fn write_file_atomic(dest: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let file_name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("payload");
    let parent = dest.parent().unwrap_or_else(|| Path::new("."));
    let tmp = parent.join(format!("{file_name}.tmp.{}", std::process::id()));
    let old = parent.join(format!("{file_name}.old.{}", std::process::id()));

    let _ = fs::remove_file(&tmp);
    fs::write(&tmp, bytes)?;

    let mut last_err = None;
    for attempt in 0..8 {
        match fs::rename(&tmp, dest) {
            Ok(()) => return Ok(()),
            Err(e) => {
                // On Windows, replacing an existing file can fail with EEXIST/EACCES; swap via .old.
                let _ = fs::remove_file(&old);
                if dest.exists() && fs::rename(dest, &old).is_ok() {
                    if let Ok(()) = fs::rename(&tmp, dest) {
                        let _ = fs::remove_file(&old);
                        return Ok(());
                    }
                    let _ = fs::rename(&old, dest);
                }
                last_err = Some(e);
                if attempt < 7 {
                    thread::sleep(Duration::from_millis(120 + attempt * 80));
                }
            }
        }
    }
    let _ = fs::remove_file(&tmp);
    Err(last_err.unwrap_or_else(|| std::io::Error::new(std::io::ErrorKind::Other, "atomic replace failed")))
}

fn wait_until_file_unlocked(path: &Path, timeout: Duration) {
    if !path.is_file() {
        return;
    }
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if fs::OpenOptions::new().read(true).write(true).open(path).is_ok() {
            return;
        }
        thread::sleep(Duration::from_millis(80));
    }
}

fn verify_written_file(path: &Path, expected: &[u8], expected_sha256: Option<&str>) -> Result<()> {
    let actual = fs::read(path)
        .with_context(|| format!("Failed to read back {}", path.display()))?;
    if actual.len() != expected.len() {
        return Err(anyhow!(
            "Size mismatch for {}: expected {} bytes, got {} bytes",
            path.display(),
            expected.len(),
            actual.len()
        ));
    }
    let got_hash = sha256_hex(&actual);
    let want_hash = expected_sha256
        .map(|s| s.to_string())
        .unwrap_or_else(|| sha256_hex(expected));
    if !got_hash.eq_ignore_ascii_case(&want_hash) {
        return Err(anyhow!(
            "SHA-256 mismatch for {}: expected {want_hash}, got {got_hash}",
            path.display()
        ));
    }
    Ok(())
}

fn resolve_app_payload() -> Result<Vec<u8>> {
    if let Some(bytes) = EMBEDDED_APP_EXE {
        return Ok(bytes.to_vec());
    }
    let current = std::env::current_exe().unwrap_or_default();
    let parent = current.parent().unwrap_or_else(|| Path::new("."));
    let candidates = [
        parent.join(APP_EXE_NAME),
        parent.join("target").join("release").join(APP_EXE_NAME),
        PathBuf::from("target").join("release").join(APP_EXE_NAME),
    ];
    for c in candidates {
        if c.is_file() {
            return fs::read(&c)
                .with_context(|| format!("Failed to read payload from {}", c.display()));
        }
    }
    Err(anyhow!(
        "Embedded catget.exe payload missing and no adjacent binary found"
    ))
}

fn is_managed_process_name(name: &str) -> bool {
    MANAGED_PROCESS_NAMES
        .iter()
        .any(|target| name.eq_ignore_ascii_case(target))
}

fn stop_running_app() {
    // 1. Ask running host window to exit gracefully so tray icon cleans up cleanly.
    if let Ok(hwnd) = unsafe { FindWindowW(HOST_CLASS_NAME, w!("Catget Host")) } {
        if !hwnd.0.is_null() {
            unsafe {
                let _ = PostMessageW(hwnd, WM_APP_QUIT_CLEAN, WPARAM(0), LPARAM(0));
            }
            let deadline = Instant::now() + Duration::from_millis(2000);
            while Instant::now() < deadline {
                if !is_app_process_running() {
                    return;
                }
                thread::sleep(Duration::from_millis(80));
            }
        }
    }

    // 2. Terminate any remaining Catget / Settings / legacy processes so DLLs are unlocked.
    let my_pid = std::process::id();
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return;
    };
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    if unsafe { Process32FirstW(snap, &mut entry) }.is_ok() {
        loop {
            let end = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
            if entry.th32ProcessID != my_pid && is_managed_process_name(&name) {
                if let Ok(proc_h) = unsafe {
                    OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, entry.th32ProcessID)
                } {
                    unsafe {
                        let _ = TerminateProcess(proc_h, 0);
                        let _ = WaitForSingleObject(proc_h, 2500);
                        let _ = CloseHandle(proc_h);
                    }
                }
            }
            if unsafe { Process32NextW(snap, &mut entry) }.is_err() {
                break;
            }
        }
    }
    unsafe {
        let _ = CloseHandle(snap);
    }
    thread::sleep(Duration::from_millis(200));
}

fn is_app_process_running() -> bool {
    let my_pid = std::process::id();
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return false;
    };
    let mut found = false;
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    if unsafe { Process32FirstW(snap, &mut entry) }.is_ok() {
        loop {
            let end = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
            if entry.th32ProcessID != my_pid && is_managed_process_name(&name) {
                found = true;
                break;
            }
            if unsafe { Process32NextW(snap, &mut entry) }.is_err() {
                break;
            }
        }
    }
    unsafe {
        let _ = CloseHandle(snap);
    }
    found
}

fn dir_size_bytes(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            total += dir_size_bytes(&p);
        } else if let Ok(meta) = entry.metadata() {
            total += meta.len();
        }
    }
    total
}

/// Removes obsolete/stale files and old settings runtime inside `install_dir`
/// while preserving `catget.exe` and `uninstall.exe` for atomic replacement,
/// and removes legacy WebView2 cache directories without touching user config or lyrics cache.
fn clean_stale_install_files(install_dir: &Path) -> std::io::Result<usize> {
    let mut removed = 0usize;
    if install_dir.is_dir() {
        for entry in fs::read_dir(install_dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().to_string();
            let keep = name.eq_ignore_ascii_case(APP_EXE_NAME)
                || name.eq_ignore_ascii_case("uninstall.exe");
            if keep {
                continue;
            }
            let path = entry.path();
            let res = if path.is_dir() {
                fs::remove_dir_all(&path)
            } else {
                fs::remove_file(&path)
            };
            match res {
                Ok(()) => removed += 1,
                Err(e) if is_access_denied(&e) => return Err(e),
                Err(e) => {
                    setup_log(&format!("warn: failed to remove stale {}: {e}", path.display()));
                }
            }
        }
    }

    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let local_root = PathBuf::from(local);
        for obsolete in [
            local_root.join("catget").join("webview2"),
            local_root.join("taskbar-widgets").join("webview2"),
        ] {
            if obsolete.is_dir() {
                if fs::remove_dir_all(&obsolete).is_ok() {
                    removed += 1;
                    setup_log(&format!("removed obsolete cache {}", obsolete.display()));
                }
            }
        }
    }

    setup_log(&format!(
        "clean_stale_install_files removed {removed} obsolete entries from {}",
        install_dir.display()
    ));
    Ok(removed)
}

fn resolve_settings_zip() -> Result<Option<(Vec<u8>, Option<&'static str>)>> {
    if let Some(bytes) = EMBEDDED_SETTINGS_ZIP {
        return Ok(Some((bytes.to_vec(), EMBEDDED_SETTINGS_SHA256)));
    }
    let current = std::env::current_exe().unwrap_or_default();
    let parent = current.parent().unwrap_or_else(|| Path::new("."));
    let candidates = [
        parent.join("settings-payload.zip"),
        parent.join("target").join("release").join("settings-payload.zip"),
        PathBuf::from("target").join("release").join("settings-payload.zip"),
    ];
    for c in candidates {
        if c.is_file() {
            let bytes = fs::read(&c)
                .with_context(|| format!("Failed to read settings payload from {}", c.display()))?;
            return Ok(Some((bytes, None)));
        }
    }
    if EMBEDDED_APP_EXE.is_some() {
        return Err(anyhow!(
            "Embedded settings payload missing from Catget-Setup.exe"
        ));
    }
    Ok(None)
}

fn extract_zip_archive(zip_path: &Path, dest_dir: &Path) -> Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fs::create_dir_all(dest_dir)
        .with_context(|| format!("Failed to create {}", dest_dir.display()))?;

    let tar_path = Path::new(r"C:\Windows\System32\tar.exe");
    if tar_path.is_file() {
        let status = Command::new(tar_path)
            .args(["-xf"])
            .arg(zip_path)
            .arg("-C")
            .arg(dest_dir)
            .creation_flags(CREATE_NO_WINDOW)
            .status();
        if let Ok(st) = status {
            if st.success() {
                return Ok(());
            }
            setup_log(&format!("warn: tar.exe exited with {st}; falling back to Expand-Archive"));
        }
    }

    let zip_escaped = zip_path.to_string_lossy().replace('\'', "''");
    let dest_escaped = dest_dir.to_string_lossy().replace('\'', "''");
    let ps_cmd = format!(
        "Expand-Archive -LiteralPath '{zip_escaped}' -DestinationPath '{dest_escaped}' -Force"
    );
    let status = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &ps_cmd])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .context("Failed to spawn PowerShell Expand-Archive")?;
    if !status.success() {
        return Err(anyhow!("Expand-Archive failed with exit status {status}"));
    }
    Ok(())
}

fn extract_settings_payload(install_dir: &Path) -> Result<u64> {
    let Some((zip_bytes, expected_sha)) = resolve_settings_zip()? else {
        setup_log("warn: no settings payload available in dev build; skipping settings extraction");
        return Ok(0);
    };

    if let Some(want) = expected_sha {
        let got = sha256_hex(&zip_bytes);
        if !got.eq_ignore_ascii_case(want) {
            return Err(anyhow!(
                "Embedded settings payload SHA-256 mismatch: expected {want}, got {got}"
            ));
        }
    }

    let temp_zip = install_dir.join(format!("settings-staging-{}.zip", std::process::id()));
    let _ = fs::remove_file(&temp_zip);
    fs::write(&temp_zip, &zip_bytes)
        .with_context(|| format!("Failed to stage settings archive at {}", temp_zip.display()))?;

    let settings_dir = install_dir.join(SETTINGS_DIR_NAME);
    let extract_res = extract_zip_archive(&temp_zip, &settings_dir);
    let _ = fs::remove_file(&temp_zip);
    extract_res?;

    let settings_exe = settings_dir.join(SETTINGS_EXE_NAME);
    if !settings_exe.is_file() {
        return Err(anyhow!(
            "Extracted settings payload is missing {}",
            settings_exe.display()
        ));
    }

    let bytes = dir_size_bytes(&settings_dir);
    setup_log(&format!(
        "extracted settings runtime into {} ({bytes} bytes)",
        settings_dir.display()
    ));
    Ok(bytes)
}

fn set_shortcut_aumid(link: &IShellLinkW, aumid: &str) -> Result<()> {
    // PKEY_AppUserModel_ID = {9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3}, 5
    const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
        fmtid: windows::core::GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3),
        pid: 5,
    };
    let store: IPropertyStore = link.cast().context("IShellLinkW -> IPropertyStore cast failed")?;
    let wide: Vec<u16> = aumid.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_len = wide.len() * size_of::<u16>();

    unsafe {
        let mem = CoTaskMemAlloc(byte_len) as *mut u16;
        if mem.is_null() {
            return Err(anyhow!("CoTaskMemAlloc failed for AppUserModelID"));
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), mem, wide.len());

        let mut pv = PROPVARIANT::default();
        let pv_ptr = (&mut pv as *mut PROPVARIANT) as *mut u8;
        // PROPVARIANT layout: vt (u16 at offset 0), reserved (6 bytes), pwszVal (*mut u16 at offset 8).
        std::ptr::write_unaligned(pv_ptr as *mut u16, VT_LPWSTR.0);
        std::ptr::write_unaligned(pv_ptr.add(8) as *mut *mut u16, mem);

        let res = store.SetValue(&PKEY_APP_USER_MODEL_ID, &pv);
        let commit_res = if res.is_ok() { store.Commit() } else { Ok(()) };

        // Free pwszVal directly and reset vt to VT_EMPTY to avoid any missing propsys/ole32 link issues.
        CoTaskMemFree(Some(mem as *const _));
        std::ptr::write_unaligned(pv_ptr as *mut u16, 0u16);
        std::ptr::write_unaligned(pv_ptr.add(8) as *mut usize, 0usize);

        res.context("IPropertyStore::SetValue(AppUserModelID) failed")?;
        commit_res.context("IPropertyStore::Commit failed")?;
    }
    Ok(())
}

fn create_shortcut_com(
    shortcut_path: &Path,
    target_exe: &Path,
    working_dir: &Path,
    description: &str,
) -> Result<()> {
    if let Some(parent) = shortcut_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let uninit = hr.is_ok();

    let res = (|| -> Result<()> {
        let link: IShellLinkW = unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)? };
        let target_w = to_wide(&target_exe.to_string_lossy());
        let dir_w = to_wide(&working_dir.to_string_lossy());
        let desc_w = to_wide(description);
        let empty_w = to_wide("");
        let path_w = to_wide(&shortcut_path.to_string_lossy());

        unsafe {
            link.SetPath(PCWSTR(target_w.as_ptr()))?;
            link.SetWorkingDirectory(PCWSTR(dir_w.as_ptr()))?;
            link.SetArguments(PCWSTR(empty_w.as_ptr()))?;
            link.SetDescription(PCWSTR(desc_w.as_ptr()))?;
            link.SetIconLocation(PCWSTR(target_w.as_ptr()), 0)?;
        }

        if let Err(e) = set_shortcut_aumid(&link, APP_USER_MODEL_ID) {
            setup_log(&format!("warn: failed to set AppUserModelID on shortcut: {e:#}"));
        }

        let persist: IPersistFile = link.cast()?;
        unsafe {
            persist.Save(PCWSTR(path_w.as_ptr()), true)?;
        }
        Ok(())
    })();

    if uninit {
        unsafe { CoUninitialize() };
    }
    res
}

fn cleanup_legacy_shortcuts() {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let programs = PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs");
        let _ = fs::remove_file(programs.join("TaskbarWidgets.lnk"));
        let _ = fs::remove_file(programs.join("Taskbar Widgets.lnk"));
        let _ = fs::remove_dir_all(programs.join("Taskbar Widgets"));
    }
}

fn cleanup_stale_start_tiles() {
    let mut keys = vec![
        r"Software\Microsoft\Windows\CurrentVersion\Start\TileProperties\W~Avenox.TaskbarWidgets".to_string(),
    ];
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        keys.push(format!(
            r"Software\Microsoft\Windows\CurrentVersion\Start\TileProperties\W~{local}\Programs\TaskbarWidgets\TaskbarWidgets.exe"
        ));
    }
    for subkey in keys {
        reg_delete_key(&subkey);
    }
}

fn notify_shell_changed() {
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
        if let Some(programs_dir) = start_menu_shortcut_path()
            .and_then(|p| p.parent().map(|par| par.to_path_buf()))
        {
            let dir_w = to_wide(&programs_dir.to_string_lossy());
            SHChangeNotify(
                SHCNE_UPDATEDIR,
                SHCNF_PATHW,
                Some(dir_w.as_ptr() as *const _),
                None,
            );
        }
    }
}

#[derive(Debug, Clone)]
struct InstallOptions {
    install_dir: PathBuf,
    enable_startup: bool,
    desktop_shortcut: bool,
    launch_after_install: bool,
}

#[derive(Debug)]
enum OpError {
    NeedsElevation(String),
    Other(String),
}

fn install_app(opts: &InstallOptions, lang: Lang, progress: &mut dyn FnMut(f32, &str)) -> std::result::Result<(), OpError> {
    setup_log(&format!(
        "install_app start dir={} startup={} desktop={} launch={} embedded_app={}",
        opts.install_dir.display(),
        opts.enable_startup,
        opts.desktop_shortcut,
        opts.launch_after_install,
        EMBEDDED_APP_EXE.is_some()
    ));

    progress(0.10, lang.pick("Stopping running instance...", "Çalışan uygulama kapatılıyor..."));
    stop_running_app();

    progress(0.25, lang.pick("Preparing installation folder...", "Kurulum klasörü hazırlanıyor..."));
    if let Err(e) = fs::create_dir_all(&opts.install_dir) {
        if is_access_denied(&e) {
            return Err(OpError::NeedsElevation(e.to_string()));
        }
        return Err(OpError::Other(format!("Failed to create folder: {e}")));
    }

    // Probe write permission before extracting payload.
    let probe_path = opts.install_dir.join(".write_probe");
    if let Err(e) = fs::write(&probe_path, b"ok") {
        if is_access_denied(&e) {
            return Err(OpError::NeedsElevation(e.to_string()));
        }
        return Err(OpError::Other(format!("Folder is not writable: {e}")));
    }
    let _ = fs::remove_file(&probe_path);

    let dest_exe = opts.install_dir.join(APP_EXE_NAME);
    wait_until_file_unlocked(&dest_exe, Duration::from_millis(2000));

    progress(0.32, lang.pick("Cleaning old files...", "Eski dosyalar temizleniyor..."));
    if let Err(e) = clean_stale_install_files(&opts.install_dir) {
        if is_access_denied(&e) {
            return Err(OpError::NeedsElevation(e.to_string()));
        }
        return Err(OpError::Other(format!("Failed to clean stale files: {e}")));
    }

    progress(0.45, lang.pick("Extracting application files...", "Uygulama dosyaları çıkarılıyor..."));
    let payload = resolve_app_payload().map_err(|e| OpError::Other(e.to_string()))?;

    write_file_atomic(&dest_exe, &payload).map_err(|e| {
        if is_access_denied(&e) {
            OpError::NeedsElevation(e.to_string())
        } else {
            OpError::Other(format!("Failed to write {APP_EXE_NAME}: {e}"))
        }
    })?;
    verify_written_file(&dest_exe, &payload, EMBEDDED_APP_SHA256)
        .map_err(|e| OpError::Other(e.to_string()))?;

    setup_log(&format!(
        "verified installed binary: exe={} bytes",
        payload.len()
    ));

    progress(0.58, lang.pick("Extracting settings runtime...", "Ayarlar bileşenleri çıkarılıyor..."));
    let settings_bytes = extract_settings_payload(&opts.install_dir)
        .map_err(|e| OpError::Other(e.to_string()))?;

    let uninstall_exe = opts.install_dir.join("uninstall.exe");
    if let Ok(self_exe) = std::env::current_exe() {
        let same = fs::canonicalize(&self_exe)
            .ok()
            .zip(fs::canonicalize(&uninstall_exe).ok())
            .map(|(a, b)| a == b)
            .unwrap_or(false);
        if !same {
            fs::copy(&self_exe, &uninstall_exe)
                .map_err(|e| OpError::Other(format!("Failed to copy uninstaller: {e}")))?;
        }
    }

    progress(0.68, lang.pick("Creating Start Menu shortcut...", "Başlat Menüsü kısayolu oluşturuluyor..."));
    cleanup_legacy_shortcuts();
    cleanup_stale_start_tiles();
    if let Some(lnk) = start_menu_shortcut_path() {
        let _ = fs::remove_file(&lnk);
        create_shortcut_com(
            &lnk,
            &dest_exe,
            &opts.install_dir,
            "Lightweight Windows 10/11 taskbar widgets for Weather and Music with synced lyrics",
        )
        .map_err(|e| OpError::Other(format!("Failed to create Start Menu shortcut: {e}")))?;
        let lnk_len = fs::metadata(&lnk).map(|m| m.len()).unwrap_or(0);
        if lnk_len == 0 {
            return Err(OpError::Other(format!(
                "Created Start Menu shortcut is missing or empty: {}",
                lnk.display()
            )));
        }
        setup_log(&format!(
            "created Start Menu shortcut {} ({lnk_len} bytes)",
            lnk.display()
        ));
    }
    if opts.desktop_shortcut {
        if let Some(d_lnk) = desktop_shortcut_path() {
            let _ = create_shortcut_com(
                &d_lnk,
                &dest_exe,
                &opts.install_dir,
                "Catget",
            );
        }
    }

    progress(0.84, lang.pick("Registering Windows Search & uninstall...", "Windows Arama ve kaldırma kaydediliyor..."));
    let exe_str = dest_exe.to_string_lossy().to_string();
    let dir_str = opts.install_dir.to_string_lossy().to_string();
    let uninst_str = format_uninstall_command(&uninstall_exe, false);
    let quiet_uninst_str = format_uninstall_command(&uninstall_exe, true);
    let uninstall_bytes = fs::metadata(&uninstall_exe).map(|m| m.len()).unwrap_or(0);
    let size_kb = (((payload.len() as u64) + uninstall_bytes + settings_bytes) / 1024).max(1024) as u32;

    reg_write_string(APP_PATHS_SUBKEY, None, &exe_str)
        .map_err(|e| OpError::Other(e.to_string()))?;
    reg_write_string(APP_PATHS_SUBKEY, Some("Path"), &dir_str)
        .map_err(|e| OpError::Other(e.to_string()))?;

    reg_write_string(UNINSTALL_SUBKEY, Some("DisplayName"), APP_NAME)
        .map_err(|e| OpError::Other(e.to_string()))?;
    reg_write_string(UNINSTALL_SUBKEY, Some("DisplayVersion"), APP_VERSION)
        .map_err(|e| OpError::Other(e.to_string()))?;
    reg_write_string(UNINSTALL_SUBKEY, Some("Publisher"), APP_PUBLISHER)
        .map_err(|e| OpError::Other(e.to_string()))?;
    reg_write_string(UNINSTALL_SUBKEY, Some("InstallLocation"), &dir_str)
        .map_err(|e| OpError::Other(e.to_string()))?;
    reg_write_string(UNINSTALL_SUBKEY, Some("DisplayIcon"), &format!("{exe_str},0"))
        .map_err(|e| OpError::Other(e.to_string()))?;
    reg_write_string(UNINSTALL_SUBKEY, Some("UninstallString"), &uninst_str)
        .map_err(|e| OpError::Other(e.to_string()))?;
    reg_write_string(UNINSTALL_SUBKEY, Some("QuietUninstallString"), &quiet_uninst_str)
        .map_err(|e| OpError::Other(e.to_string()))?;
    let _ = reg_write_dword(UNINSTALL_SUBKEY, "EstimatedSize", size_kb);
    let _ = reg_write_dword(UNINSTALL_SUBKEY, "NoModify", 1);
    let _ = reg_write_dword(UNINSTALL_SUBKEY, "NoRepair", 1);

    if opts.enable_startup {
        reg_write_string(RUN_SUBKEY, Some(RUN_VALUE), &format_run_command(&dest_exe))
            .map_err(|e| OpError::Other(e.to_string()))?;
    } else {
        reg_delete_value(RUN_SUBKEY, RUN_VALUE);
    }

    notify_shell_changed();

    if opts.launch_after_install {
        progress(0.96, lang.pick("Launching Catget...", "Catget başlatılıyor..."));
        let exe_w = to_wide(&dest_exe.to_string_lossy());
        let dir_w = to_wide(&opts.install_dir.to_string_lossy());
        unsafe {
            let _ = ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(exe_w.as_ptr()),
                w!("--startup"),
                PCWSTR(dir_w.as_ptr()),
                SW_SHOWNORMAL,
            );
        }
    }

    setup_log("install_app completed successfully");
    progress(1.0, lang.pick("Done!", "Tamamlandı!"));
    Ok(())
}

fn uninstall_app(
    install_dir: &Path,
    purge_data: bool,
    lang: Lang,
    progress: &mut dyn FnMut(f32, &str),
) -> std::result::Result<(), OpError> {
    progress(0.15, lang.pick("Stopping Catget...", "Catget durduruluyor..."));
    stop_running_app();

    progress(0.45, lang.pick("Removing shortcuts and registry entries...", "Kısayollar ve kayıtlar temizleniyor..."));
    if let Some(lnk) = start_menu_shortcut_path() {
        let _ = fs::remove_file(lnk);
    }
    if let Some(d_lnk) = desktop_shortcut_path() {
        let _ = fs::remove_file(d_lnk);
    }
    reg_delete_value(RUN_SUBKEY, RUN_VALUE);
    reg_delete_key(APP_PATHS_SUBKEY);
    reg_delete_key(UNINSTALL_SUBKEY);
    cleanup_legacy_shortcuts();
    cleanup_stale_start_tiles();

    progress(0.75, lang.pick("Removing application files...", "Uygulama dosyaları siliniyor..."));
    let settings_dir = install_dir.join(SETTINGS_DIR_NAME);
    if settings_dir.is_dir() {
        if let Err(e) = fs::remove_dir_all(&settings_dir) {
            if is_access_denied(&e) {
                return Err(OpError::NeedsElevation(e.to_string()));
            }
        }
    }
    if install_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(install_dir) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.eq_ignore_ascii_case("uninstall.exe") {
                    continue;
                }
                let p = entry.path();
                let res = if p.is_dir() {
                    fs::remove_dir_all(&p)
                } else {
                    fs::remove_file(&p)
                };
                if let Err(e) = res {
                    if is_access_denied(&e) {
                        return Err(OpError::NeedsElevation(e.to_string()));
                    }
                }
            }
        }
    }

    if purge_data {
        for var in ["APPDATA", "LOCALAPPDATA"] {
            if let Ok(base) = std::env::var(var) {
                let d = PathBuf::from(base).join("catget");
                if d.is_dir() {
                    let _ = fs::remove_dir_all(&d);
                }
            }
        }
    }

    let running_from_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|par| par.to_path_buf()))
        .and_then(|par| fs::canonicalize(par).ok())
        .zip(fs::canonicalize(install_dir).ok())
        .map(|(a, b)| a == b)
        .unwrap_or(false);

    if running_from_dir {
        // Schedule self-delete of uninstall.exe + install directory after exit.
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let cmd_str = format!(
            "ping 127.0.0.1 -n 2 >nul & rmdir /S /Q \"{}\"",
            install_dir.display()
        );
        let _ = Command::new("cmd.exe")
            .args(["/C", &cmd_str])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    } else if install_dir.is_dir() {
        let _ = fs::remove_dir_all(install_dir);
    }

    notify_shell_changed();
    progress(1.0, lang.pick("Uninstall complete.", "Kaldırma tamamlandı."));
    Ok(())
}

fn browse_for_folder(owner: HWND, initial: &Path, title: &str) -> Option<PathBuf> {
    let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let uninit = hr.is_ok();
    let result = (|| -> Option<PathBuf> {
        let dialog: IFileOpenDialog =
            unsafe { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()? };
        let title_w = to_wide(title);
        unsafe {
            let mut opts = dialog.GetOptions().ok()?;
            opts |= FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM;
            dialog.SetOptions(opts).ok()?;
            let _ = dialog.SetTitle(PCWSTR(title_w.as_ptr()));
            let _ = initial;
            dialog.Show(owner).ok()?;
            let item = dialog.GetResult().ok()?;
            let pwstr = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let s = pwstr.to_string().ok();
            CoTaskMemFree(Some(pwstr.0 as *const _));
            s.map(PathBuf::from)
        }
    })();
    if uninit {
        unsafe { CoUninitialize() };
    }
    result
}

fn relaunch_elevated(args: &[String]) {
    if let Ok(exe) = std::env::current_exe() {
        let exe_w = to_wide(&exe.to_string_lossy());
        let joined = args
            .iter()
            .skip(1)
            .map(|a| {
                if a.contains(' ') {
                    format!("\"{a}\"")
                } else {
                    a.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        let params_w = to_wide(&joined);
        unsafe {
            let _ = ShellExecuteW(
                None,
                w!("runas"),
                PCWSTR(exe_w.as_ptr()),
                PCWSTR(params_w.as_ptr()),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
    }
}

// --- Direct2D / DirectComposition Setup GUI ---

struct SetupGfx {
    d3d: ID3D11Device,
    dxgi_factory: IDXGIFactory2,
    d2d_device: ID2D1Device,
    dwrite: IDWriteFactory,
    dcomp: IDCompositionDevice,
}

impl SetupGfx {
    fn new() -> Result<Self> {
        let mut device: Option<ID3D11Device> = None;
        let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
        let ok = unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                None,
                flags,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )
            .is_ok()
        };
        if !ok {
            device = None;
            unsafe {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_WARP,
                    None,
                    flags,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    None,
                )?;
            }
        }
        let d3d = device.context("D3D11CreateDevice returned null")?;
        let dxgi_dev: IDXGIDevice = d3d.cast()?;
        let adapter = unsafe { dxgi_dev.GetAdapter()? };
        let dxgi_factory: IDXGIFactory2 = unsafe { adapter.GetParent()? };
        let d2d_factory: ID2D1Factory1 =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let d2d_device = unsafe { d2d_factory.CreateDevice(&dxgi_dev)? };
        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let dcomp: IDCompositionDevice = unsafe { DCompositionCreateDevice(&dxgi_dev)? };
        Ok(Self {
            d3d,
            dxgi_factory,
            d2d_device,
            dwrite,
            dcomp,
        })
    }

    fn text_fmt(
        &self,
        size: f32,
        weight: DWRITE_FONT_WEIGHT,
        align: DWRITE_TEXT_ALIGNMENT,
        wrap: bool,
    ) -> Result<IDWriteTextFormat> {
        let fmt = unsafe {
            self.dwrite.CreateTextFormat(
                w!("Segoe UI Variable Text"),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("en-us"),
            )
            .or_else(|_| {
                self.dwrite.CreateTextFormat(
                    w!("Segoe UI"),
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("en-us"),
                )
            })?
        };
        unsafe {
            let _ = fmt.SetTextAlignment(align);
            let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let _ = fmt.SetWordWrapping(if wrap {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            });
            if !wrap {
                if let Ok(ellipsis) = self.dwrite.CreateEllipsisTrimmingSign(&fmt) {
                    let trimming = DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        delimiter: 0,
                        delimiterCount: 0,
                    };
                    let _ = fmt.SetTrimming(&trimming, &ellipsis);
                }
            }
        }
        Ok(fmt)
    }
}

struct SetupSurface {
    ctx: ID2D1DeviceContext,
    swap_chain: IDXGISwapChain1,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
    width_px: u32,
    height_px: u32,
    dpi: u32,
}

impl SetupSurface {
    fn new(gfx: &SetupGfx, hwnd: HWND, width_px: u32, height_px: u32, dpi: u32) -> Result<Self> {
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: width_px.max(1),
            Height: height_px.max(1),
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: false.into(),
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            Flags: 0,
        };
        let swap_chain =
            unsafe { gfx.dxgi_factory.CreateSwapChainForComposition(&gfx.d3d, &desc, None)? };
        let target = unsafe { gfx.dcomp.CreateTargetForHwnd(hwnd, true)? };
        let visual = unsafe { gfx.dcomp.CreateVisual()? };
        unsafe {
            visual.SetContent(&swap_chain)?;
            target.SetRoot(&visual)?;
            gfx.dcomp.Commit()?;
        }
        let ctx = unsafe { gfx.d2d_device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)? };
        let surface: IDXGISurface = unsafe { swap_chain.GetBuffer(0)? };
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: dpi as f32,
            dpiY: dpi as f32,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };
        let bmp = unsafe { ctx.CreateBitmapFromDxgiSurface(&surface, Some(&props))? };
        unsafe {
            ctx.SetTarget(&bmp);
            ctx.SetDpi(dpi as f32, dpi as f32);
        }
        Ok(Self {
            ctx,
            swap_chain,
            _target: target,
            _visual: visual,
            width_px,
            height_px,
            dpi,
        })
    }

    fn size_dip(&self) -> (f32, f32) {
        let s = self.dpi.max(96) as f32 / 96.0;
        (self.width_px as f32 / s, self.height_px as f32 / s)
    }

    fn present(&self, gfx: &SetupGfx) -> Result<()> {
        unsafe {
            self.swap_chain.Present(0, DXGI_PRESENT(0)).ok()?;
            gfx.dcomp.Commit()?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Install,
    Uninstall,
    Progress,
    Complete,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    ToggleLang,
    BrowseDir,
    ToggleStartup,
    ToggleDesktop,
    ToggleLaunch,
    TogglePurgeData,
    StartInstall,
    GoUninstall,
    ConfirmUninstall,
    CancelToInstall,
    RetryElevated,
    Finish,
}

struct ProgressPayload {
    frac: f32,
    text: String,
}

struct DonePayload {
    is_uninstall: bool,
    result: std::result::Result<(), OpError>,
}

static PENDING_PROGRESS: OnceLock<Mutex<Option<ProgressPayload>>> = OnceLock::new();
static PENDING_DONE: OnceLock<Mutex<Option<DonePayload>>> = OnceLock::new();

struct SetupApp {
    gfx: SetupGfx,
    surface: SetupSurface,
    dark: bool,
    mica_ok: bool,
    accent: (f32, f32, f32),
    lang: Lang,
    page: Page,
    existing_dir: Option<PathBuf>,
    install_dir: PathBuf,
    enable_startup: bool,
    desktop_shortcut: bool,
    launch_after_install: bool,
    purge_data: bool,
    progress_frac: f32,
    progress_text: String,
    last_done_uninstall: bool,
    last_error: Option<String>,
    needs_elevation: bool,
    hovered: Option<Action>,
    hits: Vec<(D2D_RECT_F, Action)>,
    smoke_test: bool,
}

thread_local! {
    static SETUP_APP: RefCell<Option<SetupApp>> = const { RefCell::new(None) };
}

fn apply_mica(hwnd: HWND, dark: bool) -> bool {
    unsafe {
        let dark_val: i32 = if dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_val as *const i32 as *const _,
            size_of::<i32>() as u32,
        );
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            size_of::<i32>() as u32,
        );
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        let acrylic = DWMSBT_TRANSIENTWINDOW;
        if DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &acrylic as *const _ as *const _,
            size_of::<i32>() as u32,
        )
        .is_ok()
        {
            return true;
        }
        let backdrop = DWMSBT_MAINWINDOW;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &backdrop as *const _ as *const _,
            size_of::<i32>() as u32,
        )
        .is_ok()
    }
}

fn draw_app_badge(ctx: &ID2D1DeviceContext, rect: D2D_RECT_F) {
    use windows::Win32::Graphics::Direct2D::{
        ID2D1BitmapBrush1, D2D1_BITMAP_BRUSH_PROPERTIES1, D2D1_BRUSH_PROPERTIES,
        D2D1_EXTEND_MODE_CLAMP, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
    };
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
        WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnLoad,
    };

    const APP_ICON_PNG: &[u8] = include_bytes!("../../assets/app-icon.png");

    let w = rect.right - rect.left;
    let h = rect.bottom - rect.top;
    let r = w * 0.22;
    let rr = D2D1_ROUNDED_RECT { rect, radiusX: r, radiusY: r };

    let decoded: Option<(u32, u32, Vec<u8>)> = (|| unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let uninit = hr.is_ok();
        let out = (|| -> Option<(u32, u32, Vec<u8>)> {
            let factory: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
            let stream = factory.CreateStream().ok()?;
            stream.InitializeFromMemory(APP_ICON_PNG).ok()?;
            let decoder = factory
                .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)
                .ok()?;
            let frame = decoder.GetFrame(0).ok()?;
            let conv = factory.CreateFormatConverter().ok()?;
            conv.Initialize(
                &frame,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .ok()?;
            let mut pw = 0u32;
            let mut ph = 0u32;
            conv.GetSize(&mut pw, &mut ph).ok()?;
            if pw == 0 || ph == 0 {
                return None;
            }
            let stride = pw.checked_mul(4)?;
            let mut buf = vec![0u8; (stride as usize).checked_mul(ph as usize)?];
            conv.CopyPixels(std::ptr::null(), stride, &mut buf).ok()?;
            Some((pw, ph, buf))
        })();
        if uninit {
            CoUninitialize();
        }
        out
    })();

    if let Some((pw, ph, pixels)) = decoded {
        let bmp_props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: windows::Win32::Graphics::Direct2D::D2D1_BITMAP_OPTIONS_NONE,
            ..Default::default()
        };
        let size = windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U {
            width: pw,
            height: ph,
        };
        if let Ok(bmp) = unsafe { ctx.CreateBitmap(size, Some(pixels.as_ptr() as *const _), pw * 4, &bmp_props) } {
            let bprops = D2D1_BITMAP_BRUSH_PROPERTIES1 {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
            };
            let brush_props = D2D1_BRUSH_PROPERTIES {
                opacity: 1.0,
                transform: Matrix3x2 {
                    M11: w / pw as f32,
                    M12: 0.0,
                    M21: 0.0,
                    M22: h / ph as f32,
                    M31: rect.left,
                    M32: rect.top,
                },
            };
            if let Ok(brush) = unsafe { ctx.CreateBitmapBrush(&bmp, Some(&bprops), Some(&brush_props)) } {
                let brush1: ID2D1BitmapBrush1 = brush;
                unsafe {
                    ctx.FillRoundedRectangle(&rr, &brush1);
                }
                if let Ok(rim) = unsafe {
                    ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.16 }, None)
                } {
                    unsafe {
                        ctx.DrawRoundedRectangle(&rr, &rim, 1.0, None);
                    }
                }
                return;
            }
        }
    }

    // Fallback slate-blue badge if WIC decode ever fails.
    if let Ok(fb) = unsafe {
        ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: 0.325, g: 0.514, b: 0.651, a: 1.0 }, None)
    } {
        unsafe { ctx.FillRoundedRectangle(&rr, &fb) };
    }
}

fn draw_text(
    ctx: &ID2D1DeviceContext,
    text: &str,
    fmt: &IDWriteTextFormat,
    rect: D2D_RECT_F,
    brush: &ID2D1SolidColorBrush,
) {
    let u16s: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        ctx.DrawText(
            &u16s,
            fmt,
            &rect,
            brush,
            D2D1_DRAW_TEXT_OPTIONS_CLIP,
            DWRITE_MEASURING_MODE_NATURAL,
        );
    }
}

fn render_setup(app: &mut SetupApp) -> Result<()> {
    app.hits.clear();
    let ctx = &app.surface.ctx;
    let (w, h) = app.surface.size_dip();
    let lang = app.lang;
    let (ar, ag, ab) = app.accent;

    let (shell_c, card_c, border_c, pri_c, sec_c, btn_c, btn_hov_c) = if app.dark {
        (
            D2D1_COLOR_F { r: 0.051, g: 0.063, b: 0.090, a: if app.mica_ok { 0.42 } else { 1.0 } },
            D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.065 },
            D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.14 },
            D2D1_COLOR_F { r: 0.96, g: 0.97, b: 0.99, a: 1.0 },
            D2D1_COLOR_F { r: 0.78, g: 0.81, b: 0.88, a: 0.76 },
            D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.09 },
            D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.16 },
        )
    } else {
        (
            D2D1_COLOR_F { r: 0.929, g: 0.945, b: 0.965, a: if app.mica_ok { 0.42 } else { 1.0 } },
            D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.78 },
            D2D1_COLOR_F { r: 0.06, g: 0.09, b: 0.16, a: 0.08 },
            D2D1_COLOR_F { r: 0.07, g: 0.08, b: 0.10, a: 1.0 },
            D2D1_COLOR_F { r: 0.32, g: 0.35, b: 0.40, a: 1.0 },
            D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.72 },
            D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.94 },
        )
    };
    let accent_c = D2D1_COLOR_F { r: ar, g: ag, b: ab, a: 1.0 };
    let accent_hov_c = D2D1_COLOR_F {
        r: (ar * 0.85 + 0.15).min(1.0),
        g: (ag * 0.85 + 0.15).min(1.0),
        b: (ab * 0.85 + 0.15).min(1.0),
        a: 1.0,
    };
    let danger_c = D2D1_COLOR_F { r: 0.82, g: 0.24, b: 0.22, a: 1.0 };
    let white_c = D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };

    unsafe {
        ctx.BeginDraw();
        ctx.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        ctx.SetTransform(&Matrix3x2::identity());
        ctx.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
    }

    let b_shell = unsafe { ctx.CreateSolidColorBrush(&shell_c, None)? };
    let b_card = unsafe { ctx.CreateSolidColorBrush(&card_c, None)? };
    let b_border = unsafe { ctx.CreateSolidColorBrush(&border_c, None)? };
    let b_pri = unsafe { ctx.CreateSolidColorBrush(&pri_c, None)? };
    let b_sec = unsafe { ctx.CreateSolidColorBrush(&sec_c, None)? };
    let b_btn = unsafe { ctx.CreateSolidColorBrush(&btn_c, None)? };
    let b_btn_hov = unsafe { ctx.CreateSolidColorBrush(&btn_hov_c, None)? };
    let b_accent = unsafe { ctx.CreateSolidColorBrush(&accent_c, None)? };
    let b_accent_hov = unsafe { ctx.CreateSolidColorBrush(&accent_hov_c, None)? };
    let b_danger = unsafe { ctx.CreateSolidColorBrush(&danger_c, None)? };
    let b_white = unsafe { ctx.CreateSolidColorBrush(&white_c, None)? };

    let f_title = app.gfx.text_fmt(21.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, false)?;
    let f_sub = app.gfx.text_fmt(12.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING, true)?;
    let f_body = app.gfx.text_fmt(12.5, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING, false)?;
    let f_label = app.gfx.text_fmt(12.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING, false)?;
    let f_btn = app.gfx.text_fmt(12.5, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, false)?;
    let f_small = app.gfx.text_fmt(11.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_LEADING, true)?;

    // Shell background
    unsafe {
        ctx.FillRectangle(&D2D_RECT_F { left: 0.0, top: 0.0, right: w, bottom: h }, &b_shell);
    }

    // Header badge + title + version + language pill
    draw_app_badge(ctx, D2D_RECT_F { left: 26.0, top: 22.0, right: 70.0, bottom: 66.0 });
    draw_text(ctx, APP_NAME, &f_title, D2D_RECT_F { left: 84.0, top: 18.0, right: w - 110.0, bottom: 48.0 }, &b_pri);
    draw_text(
        ctx,
        &format!("v{APP_VERSION}"),
        &f_body,
        D2D_RECT_F { left: 84.0, top: 44.0, right: w - 110.0, bottom: 66.0 },
        &b_sec,
    );

    let lang_rect = D2D_RECT_F { left: w - 82.0, top: 28.0, right: w - 26.0, bottom: 54.0 };
    let lang_hov = app.hovered == Some(Action::ToggleLang);
    unsafe {
        ctx.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT { rect: lang_rect, radiusX: 13.0, radiusY: 13.0 },
            if lang_hov { &b_btn_hov } else { &b_btn },
        );
        ctx.DrawRoundedRectangle(
            &D2D1_ROUNDED_RECT { rect: lang_rect, radiusX: 13.0, radiusY: 13.0 },
            &b_border,
            1.0,
            None,
        );
    }
    draw_text(ctx, if lang == Lang::Tr { "TR / EN" } else { "EN / TR" }, &f_btn, lang_rect, &b_pri);
    app.hits.push((lang_rect, Action::ToggleLang));

    // Main frosted squircle card container
    let card_rect = D2D_RECT_F { left: 26.0, top: 84.0, right: w - 26.0, bottom: h - 78.0 };
    unsafe {
        ctx.FillRoundedRectangle(
            &D2D1_ROUNDED_RECT { rect: card_rect, radiusX: 24.0, radiusY: 24.0 },
            &b_card,
        );
        ctx.DrawRoundedRectangle(
            &D2D1_ROUNDED_RECT { rect: card_rect, radiusX: 24.0, radiusY: 24.0 },
            &b_border,
            1.0,
            None,
        );
    }

    let cl = card_rect.left + 20.0;
    let cr = card_rect.right - 20.0;

    let draw_checkbox = |y: f32, checked: bool, label: &str, action: Action, hits: &mut Vec<(D2D_RECT_F, Action)>| {
        let row_r = D2D_RECT_F { left: cl, top: y, right: cr, bottom: y + 28.0 };
        let box_r = D2D_RECT_F { left: cl, top: y + 5.0, right: cl + 18.0, bottom: y + 23.0 };
        let hov = app.hovered == Some(action);
        unsafe {
            ctx.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT { rect: box_r, radiusX: 4.5, radiusY: 4.5 },
                if checked {
                    if hov { &b_accent_hov } else { &b_accent }
                } else if hov {
                    &b_btn_hov
                } else {
                    &b_btn
                },
            );
            if !checked {
                ctx.DrawRoundedRectangle(
                    &D2D1_ROUNDED_RECT { rect: box_r, radiusX: 4.5, radiusY: 4.5 },
                    &b_border,
                    1.0,
                    None,
                );
            } else {
                ctx.DrawLine(
                    D2D_POINT_2F { x: box_r.left + 4.5, y: box_r.top + 9.2 },
                    D2D_POINT_2F { x: box_r.left + 7.6, y: box_r.top + 12.4 },
                    &b_white,
                    2.0,
                    None,
                );
                ctx.DrawLine(
                    D2D_POINT_2F { x: box_r.left + 7.6, y: box_r.top + 12.4 },
                    D2D_POINT_2F { x: box_r.left + 13.6, y: box_r.top + 5.8 },
                    &b_white,
                    2.0,
                    None,
                );
            }
        }
        draw_text(ctx, label, &f_body, D2D_RECT_F { left: cl + 28.0, ..row_r }, &b_pri);
        hits.push((row_r, action));
    };

    let draw_button = |rect: D2D_RECT_F,
                       label: &str,
                       primary: bool,
                       danger: bool,
                       action: Action,
                       hits: &mut Vec<(D2D_RECT_F, Action)>| {
        let hov = app.hovered == Some(action);
        let fill = if danger {
            &b_danger
        } else if primary {
            if hov { &b_accent_hov } else { &b_accent }
        } else if hov {
            &b_btn_hov
        } else {
            &b_btn
        };
        unsafe {
            ctx.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT { rect, radiusX: 14.0, radiusY: 14.0 },
                fill,
            );
            if !primary && !danger {
                ctx.DrawRoundedRectangle(
                    &D2D1_ROUNDED_RECT { rect, radiusX: 14.0, radiusY: 14.0 },
                    &b_border,
                    1.0,
                    None,
                );
            }
        }
        draw_text(ctx, label, &f_btn, rect, if primary || danger { &b_white } else { &b_pri });
        hits.push((rect, action));
    };

    match app.page {
        Page::Install => {
            let desc = if app.existing_dir.is_some() {
                lang.pick("Update ready.", "Güncelleme hazır.")
            } else {
                lang.pick("Ready to install.", "Kuruluma hazır.")
            };
            draw_text(ctx, desc, &f_sub, D2D_RECT_F { left: cl, top: card_rect.top + 20.0, right: cr, bottom: card_rect.top + 46.0 }, &b_sec);

            draw_text(
                ctx,
                lang.pick("Folder", "Klasör"),
                &f_label,
                D2D_RECT_F { left: cl, top: card_rect.top + 60.0, right: cr, bottom: card_rect.top + 80.0 },
                &b_pri,
            );

            let path_r = D2D_RECT_F { left: cl, top: card_rect.top + 86.0, right: cr - 96.0, bottom: card_rect.top + 120.0 };
            let browse_r = D2D_RECT_F { left: cr - 88.0, top: card_rect.top + 86.0, right: cr, bottom: card_rect.top + 120.0 };
            unsafe {
                ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: path_r, radiusX: 12.0, radiusY: 12.0 }, &b_btn);
                ctx.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: path_r, radiusX: 12.0, radiusY: 12.0 }, &b_border, 1.0, None);
            }
            let dir_str = app.install_dir.to_string_lossy().to_string();
            draw_text(ctx, &dir_str, &f_body, D2D_RECT_F { left: path_r.left + 12.0, right: path_r.right - 12.0, ..path_r }, &b_pri);
            draw_button(browse_r, lang.pick("Browse", "Gözat"), false, false, Action::BrowseDir, &mut app.hits);

            let y0 = card_rect.top + 140.0;
            draw_checkbox(y0, app.enable_startup, lang.pick("Start with Windows", "Windows ile başlat"), Action::ToggleStartup, &mut app.hits);
            draw_checkbox(y0 + 34.0, app.desktop_shortcut, lang.pick("Desktop shortcut", "Masaüstü kısayolu"), Action::ToggleDesktop, &mut app.hits);
            draw_checkbox(y0 + 68.0, app.launch_after_install, lang.pick("Launch after setup", "Kurulumdan sonra başlat"), Action::ToggleLaunch, &mut app.hits);

            // Footer buttons
            if app.existing_dir.is_some() {
                draw_button(
                    D2D_RECT_F { left: 26.0, top: h - 56.0, right: 132.0, bottom: h - 22.0 },
                    lang.pick("Uninstall", "Kaldır"),
                    false,
                    false,
                    Action::GoUninstall,
                    &mut app.hits,
                );
            }
            let primary_lbl = if app.existing_dir.is_some() {
                lang.pick("Update", "Güncelle")
            } else {
                lang.pick("Install", "Kur")
            };
            draw_button(
                D2D_RECT_F { left: w - 156.0, top: h - 56.0, right: w - 26.0, bottom: h - 22.0 },
                primary_lbl,
                true,
                false,
                Action::StartInstall,
                &mut app.hits,
            );
        }
        Page::Uninstall => {
            draw_text(
                ctx,
                lang.pick("Uninstall Catget", "Catget'i Kaldır"),
                &f_label,
                D2D_RECT_F { left: cl, top: card_rect.top + 22.0, right: cr, bottom: card_rect.top + 46.0 },
                &b_pri,
            );
            let msg = format!(
                "{}\n{}",
                lang.pick("The application will be removed from:", "Uygulama şu klasörden kaldırılacak:"),
                app.install_dir.to_string_lossy()
            );
            draw_text(ctx, &msg, &f_sub, D2D_RECT_F { left: cl, top: card_rect.top + 52.0, right: cr, bottom: card_rect.top + 104.0 }, &b_sec);

            draw_checkbox(
                card_rect.top + 124.0,
                app.purge_data,
                lang.pick("Also delete settings & lyrics cache", "Ayarları ve şarkı sözü önbelleğini de sil"),
                Action::TogglePurgeData,
                &mut app.hits,
            );

            draw_button(
                D2D_RECT_F { left: w - 284.0, top: h - 56.0, right: w - 166.0, bottom: h - 22.0 },
                lang.pick("Cancel", "İptal"),
                false,
                false,
                Action::CancelToInstall,
                &mut app.hits,
            );
            draw_button(
                D2D_RECT_F { left: w - 156.0, top: h - 56.0, right: w - 26.0, bottom: h - 22.0 },
                lang.pick("Uninstall", "Kaldır"),
                false,
                true,
                Action::ConfirmUninstall,
                &mut app.hits,
            );
        }
        Page::Progress => {
            draw_text(
                ctx,
                &app.progress_text,
                &f_label,
                D2D_RECT_F { left: cl, top: card_rect.top + 96.0, right: cr, bottom: card_rect.top + 122.0 },
                &b_pri,
            );
            let bar_r = D2D_RECT_F { left: cl, top: card_rect.top + 132.0, right: cr, bottom: card_rect.top + 142.0 };
            let fill_w = ((bar_r.right - bar_r.left) * app.progress_frac.clamp(0.04, 1.0)).max(8.0);
            unsafe {
                ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: bar_r, radiusX: 5.0, radiusY: 5.0 }, &b_btn);
                ctx.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { right: bar_r.left + fill_w, ..bar_r },
                        radiusX: 5.0,
                        radiusY: 5.0,
                    },
                    &b_accent,
                );
            }
            let pct_lbl = format!("{}%", (app.progress_frac.clamp(0.0, 1.0) * 100.0).round() as i32);
            draw_text(ctx, &pct_lbl, &f_small, D2D_RECT_F { left: cl, top: card_rect.top + 150.0, right: cr, bottom: card_rect.top + 172.0 }, &b_sec);
        }
        Page::Complete => {
            let cx = w * 0.5;
            let cy = card_rect.top + 68.0;
            let circle_b = if app.last_error.is_some() { &b_danger } else { &b_accent };
            unsafe {
                ctx.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: 28.0, radiusY: 28.0 }, circle_b);
                if app.last_error.is_none() {
                    ctx.DrawLine(D2D_POINT_2F { x: cx - 11.0, y: cy + 1.0 }, D2D_POINT_2F { x: cx - 3.0, y: cy + 9.0 }, &b_white, 3.0, None);
                    ctx.DrawLine(D2D_POINT_2F { x: cx - 3.0, y: cy + 9.0 }, D2D_POINT_2F { x: cx + 12.0, y: cy - 8.0 }, &b_white, 3.0, None);
                } else {
                    ctx.DrawLine(D2D_POINT_2F { x: cx - 9.0, y: cy - 9.0 }, D2D_POINT_2F { x: cx + 9.0, y: cy + 9.0 }, &b_white, 3.0, None);
                    ctx.DrawLine(D2D_POINT_2F { x: cx + 9.0, y: cy - 9.0 }, D2D_POINT_2F { x: cx - 9.0, y: cy + 9.0 }, &b_white, 3.0, None);
                }
            }

            let f_center_title = app.gfx.text_fmt(17.0, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, false)?;
            let f_center_sub = app.gfx.text_fmt(12.0, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_TEXT_ALIGNMENT_CENTER, true)?;
            let (title_s, sub_s) = if let Some(err) = app.last_error.as_deref() {
                (lang.pick("Failed", "Başarısız"), err.to_string())
            } else if app.last_done_uninstall {
                (
                    lang.pick("Removed", "Kaldırıldı"),
                    String::new(),
                )
            } else {
                (
                    lang.pick("Done", "Tamamlandı"),
                    String::new(),
                )
            };
            draw_text(ctx, title_s, &f_center_title, D2D_RECT_F { left: cl, top: card_rect.top + 114.0, right: cr, bottom: card_rect.top + 144.0 }, &b_pri);
            draw_text(ctx, &sub_s, &f_center_sub, D2D_RECT_F { left: cl + 12.0, top: card_rect.top + 150.0, right: cr - 12.0, bottom: card_rect.top + 220.0 }, &b_sec);

            if app.needs_elevation {
                draw_button(
                    D2D_RECT_F { left: w - 344.0, top: h - 56.0, right: w - 166.0, bottom: h - 22.0 },
                    lang.pick("Retry as Admin", "Yönetici olarak dene"),
                    false,
                    false,
                    Action::RetryElevated,
                    &mut app.hits,
                );
            }
            draw_button(
                D2D_RECT_F { left: w - 156.0, top: h - 56.0, right: w - 26.0, bottom: h - 22.0 },
                lang.pick("Finish", "Bitir"),
                true,
                false,
                Action::Finish,
                &mut app.hits,
            );
        }
    }

    unsafe { ctx.EndDraw(None, None)? };
    app.surface.present(&app.gfx)
}

fn spawn_install_worker(hwnd: HWND, opts: InstallOptions, lang: Lang) {
    let hwnd_raw = hwnd.0 as isize;
    thread::spawn(move || {
        let mut cb = |frac: f32, msg: &str| {
            if let Some(slot) = PENDING_PROGRESS.get() {
                if let Ok(mut g) = slot.lock() {
                    *g = Some(ProgressPayload {
                        frac,
                        text: msg.to_string(),
                    });
                }
            }
            unsafe {
                let _ = PostMessageW(HWND(hwnd_raw as *mut _), WM_APP_PROGRESS, WPARAM(0), LPARAM(0));
            }
        };
        let result = install_app(&opts, lang, &mut cb);
        if let Some(slot) = PENDING_DONE.get() {
            if let Ok(mut g) = slot.lock() {
                *g = Some(DonePayload {
                    is_uninstall: false,
                    result,
                });
            }
        }
        unsafe {
            let _ = PostMessageW(HWND(hwnd_raw as *mut _), WM_APP_DONE, WPARAM(0), LPARAM(0));
        }
    });
}

fn spawn_uninstall_worker(hwnd: HWND, dir: PathBuf, purge: bool, lang: Lang) {
    let hwnd_raw = hwnd.0 as isize;
    thread::spawn(move || {
        let mut cb = |frac: f32, msg: &str| {
            if let Some(slot) = PENDING_PROGRESS.get() {
                if let Ok(mut g) = slot.lock() {
                    *g = Some(ProgressPayload {
                        frac,
                        text: msg.to_string(),
                    });
                }
            }
            unsafe {
                let _ = PostMessageW(HWND(hwnd_raw as *mut _), WM_APP_PROGRESS, WPARAM(0), LPARAM(0));
            }
        };
        let result = uninstall_app(&dir, purge, lang, &mut cb);
        if let Some(slot) = PENDING_DONE.get() {
            if let Ok(mut g) = slot.lock() {
                *g = Some(DonePayload {
                    is_uninstall: true,
                    result,
                });
            }
        }
        unsafe {
            let _ = PostMessageW(HWND(hwnd_raw as *mut _), WM_APP_DONE, WPARAM(0), LPARAM(0));
        }
    });
}

fn point_in_dips(hwnd: HWND, lparam: LPARAM) -> (f32, f32) {
    let x = (lparam.0 & 0xFFFF) as i16 as f32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
    let dpi = unsafe { GetDpiForWindow(hwnd).max(96) };
    let scale = dpi as f32 / 96.0;
    (x / scale, y / scale)
}

unsafe extern "system" fn setup_wnd_proc(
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
        WM_CLOSE | WM_DESTROY => {
            if msg == WM_CLOSE {
                let _ = DestroyWindow(hwnd);
            } else {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            if (lparam.0 & 0xFFFF) == 1 {
                let hand = SETUP_APP.with(|c| {
                    c.try_borrow()
                        .ok()
                        .and_then(|g| g.as_ref().map(|a| a.hovered.is_some()))
                        .unwrap_or(false)
                });
                if let Ok(cur) = LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }) {
                    let _ = SetCursor(cur);
                    return LRESULT(1);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEMOVE => {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut tme);
            let (x, y) = point_in_dips(hwnd, lparam);
            SETUP_APP.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() {
                    if let Some(app) = g.as_mut() {
                        let hov = app
                            .hits
                            .iter()
                            .rev()
                            .find(|(r, _)| x >= r.left && x <= r.right && y >= r.top && y <= r.bottom)
                            .map(|(_, a)| *a);
                        if hov != app.hovered {
                            app.hovered = hov;
                            let _ = render_setup(app);
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            SETUP_APP.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() {
                    if let Some(app) = g.as_mut() {
                        if app.hovered.take().is_some() {
                            let _ = render_setup(app);
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (x, y) = point_in_dips(hwnd, lparam);
            SETUP_APP.with(|c| {
                if let Ok(mut g) = c.try_borrow_mut() {
                    if let Some(app) = g.as_mut() {
                        let action = app
                            .hits
                            .iter()
                            .rev()
                            .find(|(r, _)| x >= r.left && x <= r.right && y >= r.top && y <= r.bottom)
                            .map(|(_, a)| *a);
                        if let Some(act) = action {
                            match act {
                                Action::ToggleLang => {
                                    app.lang = match app.lang {
                                        Lang::En => Lang::Tr,
                                        Lang::Tr => Lang::En,
                                    };
                                }
                                Action::BrowseDir => {
                                    if let Some(chosen) = browse_for_folder(
                                        hwnd,
                                        &app.install_dir,
                                        app.lang.pick(
                                            "Select Installation Folder",
                                            "Kurulum Klasörünü Seç",
                                        ),
                                    ) {
                                        app.install_dir = chosen;
                                    }
                                }
                                Action::ToggleStartup => app.enable_startup = !app.enable_startup,
                                Action::ToggleDesktop => app.desktop_shortcut = !app.desktop_shortcut,
                                Action::ToggleLaunch => {
                                    app.launch_after_install = !app.launch_after_install
                                }
                                Action::TogglePurgeData => app.purge_data = !app.purge_data,
                                Action::GoUninstall => app.page = Page::Uninstall,
                                Action::CancelToInstall => app.page = Page::Install,
                                Action::StartInstall => {
                                    app.page = Page::Progress;
                                    app.progress_frac = 0.05;
                                    app.progress_text = app
                                        .lang
                                        .pick("Starting installation...", "Kurulum başlatılıyor...")
                                        .to_string();
                                    app.last_error = None;
                                    app.needs_elevation = false;
                                    let opts = InstallOptions {
                                        install_dir: app.install_dir.clone(),
                                        enable_startup: app.enable_startup,
                                        desktop_shortcut: app.desktop_shortcut,
                                        launch_after_install: app.launch_after_install,
                                    };
                                    spawn_install_worker(hwnd, opts, app.lang);
                                }
                                Action::ConfirmUninstall => {
                                    app.page = Page::Progress;
                                    app.progress_frac = 0.05;
                                    app.progress_text = app
                                        .lang
                                        .pick("Uninstalling...", "Kaldırılıyor...")
                                        .to_string();
                                    app.last_error = None;
                                    app.needs_elevation = false;
                                    spawn_uninstall_worker(
                                        hwnd,
                                        app.install_dir.clone(),
                                        app.purge_data,
                                        app.lang,
                                    );
                                }
                                Action::RetryElevated => {
                                    let args: Vec<String> = std::env::args().collect();
                                    relaunch_elevated(&args);
                                    let _ = DestroyWindow(hwnd);
                                    return;
                                }
                                Action::Finish => {
                                    let _ = DestroyWindow(hwnd);
                                    return;
                                }
                            }
                            let _ = render_setup(app);
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_APP_PROGRESS => {
            let pending = PENDING_PROGRESS
                .get()
                .and_then(|m| m.lock().ok().and_then(|mut g| g.take()));
            if let Some(p) = pending {
                SETUP_APP.with(|c| {
                    if let Ok(mut g) = c.try_borrow_mut() {
                        if let Some(app) = g.as_mut() {
                            app.progress_frac = p.frac;
                            app.progress_text = p.text;
                            let _ = render_setup(app);
                        }
                    }
                });
            }
            LRESULT(0)
        }
        WM_APP_DONE => {
            let pending = PENDING_DONE
                .get()
                .and_then(|m| m.lock().ok().and_then(|mut g| g.take()));
            if let Some(done) = pending {
                SETUP_APP.with(|c| {
                    if let Ok(mut g) = c.try_borrow_mut() {
                        if let Some(app) = g.as_mut() {
                            app.page = Page::Complete;
                            app.last_done_uninstall = done.is_uninstall;
                            match done.result {
                                Ok(()) => {
                                    app.last_error = None;
                                    app.needs_elevation = false;
                                }
                                Err(OpError::NeedsElevation(msg)) => {
                                    app.last_error = Some(msg);
                                    app.needs_elevation = true;
                                }
                                Err(OpError::Other(msg)) => {
                                    app.last_error = Some(msg);
                                    app.needs_elevation = false;
                                }
                            }
                            let _ = render_setup(app);
                        }
                    }
                });
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_SMOKE_EXIT {
                let _ = KillTimer(hwnd, TIMER_SMOKE_EXIT);
                SETUP_APP.with(|c| {
                    if let Ok(mut g) = c.try_borrow_mut() {
                        if let Some(app) = g.as_mut() {
                            if app.smoke_test {
                                for p in [Page::Install, Page::Progress, Page::Complete, Page::Uninstall] {
                                    app.page = p;
                                    app.progress_frac = 0.65;
                                    app.progress_text = "Testing...".to_string();
                                    let _ = render_setup(app);
                                }
                                // Test COM shortcut creation into a temp dir and remove it.
                                let temp = std::env::temp_dir().join("tbw_setup_smoke_test");
                                let _ = fs::remove_dir_all(&temp);
                                let lnk = temp.join("Catget.lnk");
                                let exe = std::env::current_exe().unwrap_or_default();
                                let lnk_ok = create_shortcut_com(&lnk, &exe, &temp, "Smoke test").is_ok()
                                    && lnk.is_file();
                                let _ = fs::remove_dir_all(&temp);
                                println!(
                                    "SETUP_SMOKE_TEST=PASS mica_ok={} shortcut_ok={} payload_embedded={}",
                                    app.mica_ok,
                                    lnk_ok,
                                    EMBEDDED_APP_EXE.is_some()
                                );
                            }
                        }
                    }
                });
                let _ = DestroyWindow(hwnd);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn main() -> Result<()> {
    let raw_args: Vec<String> = std::env::args().collect();
    let cli = parse_cli_args(&raw_args);
    let lang = Lang::detect_system();
    let existing = detect_existing_install();

    // Headless CLI silent install
    if cli.silent && !cli.uninstall_mode {
        let dir = cli.dir.unwrap_or_else(|| existing.clone().unwrap_or_else(default_install_dir));
        let opts = InstallOptions {
            install_dir: dir,
            enable_startup: cli.enable_startup,
            desktop_shortcut: cli.desktop_shortcut,
            launch_after_install: cli.launch_after_install,
        };
        let mut cb = |frac: f32, msg: &str| {
            let _ = (frac, msg);
        };
        match install_app(&opts, lang, &mut cb) {
            Ok(()) => return Ok(()),
            Err(OpError::NeedsElevation(e)) => {
                return Err(anyhow!("Administrator privileges required: {e}"));
            }
            Err(OpError::Other(e)) => return Err(anyhow!(e)),
        }
    }

    // Headless CLI silent uninstall
    if cli.silent && cli.uninstall_mode {
        let dir = cli.dir.unwrap_or_else(|| existing.unwrap_or_else(default_install_dir));
        let mut cb = |frac: f32, msg: &str| {
            let _ = (frac, msg);
        };
        match uninstall_app(&dir, cli.purge_data, lang, &mut cb) {
            Ok(()) => return Ok(()),
            Err(OpError::NeedsElevation(e)) => {
                return Err(anyhow!("Administrator privileges required: {e}"));
            }
            Err(OpError::Other(e)) => return Err(anyhow!(e)),
        }
    }

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    PENDING_PROGRESS.get_or_init(|| Mutex::new(None));
    PENDING_DONE.get_or_init(|| Mutex::new(None));

    let hinst = unsafe { GetModuleHandleW(None)? };
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW)? };
    let icon = unsafe { LoadIconW(hinst, PCWSTR(1 as *const u16)).unwrap_or_default() };
    let wc = WNDCLASSW {
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(setup_wnd_proc),
        hInstance: hinst.into(),
        hIcon: icon,
        hCursor: cursor,
        hbrBackground: HBRUSH::default(),
        lpszClassName: SETUP_CLASS_NAME,
        ..Default::default()
    };
    if unsafe { RegisterClassW(&wc) } == 0 {
        return Err(anyhow!("RegisterClassW failed for SetupWindow"));
    }

    let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    let ex_style = WS_EX_NOREDIRECTIONBITMAP;
    let monitor = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    let mut mi = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mx, my, mw, mh) = if unsafe { GetMonitorInfoW(monitor, &mut mi) }.as_bool() {
        (
            mi.rcWork.left,
            mi.rcWork.top,
            mi.rcWork.right - mi.rcWork.left,
            mi.rcWork.bottom - mi.rcWork.top,
        )
    } else {
        (0, 0, 1920, 1080)
    };

    let mut rc = RECT {
        left: 0,
        top: 0,
        right: SETUP_W_DIP as i32,
        bottom: SETUP_H_DIP as i32,
    };
    unsafe {
        let _ = AdjustWindowRectExForDpi(&mut rc, style, false, ex_style, 96);
    }
    let ow = (rc.right - rc.left).max(320);
    let oh = (rc.bottom - rc.top).max(240);
    let x = mx + (mw - ow) / 2;
    let y = my + (mh - oh) / 2;

    let title_w = to_wide(lang.pick("Catget Setup", "Catget Kurulum"));
    let hwnd = unsafe {
        CreateWindowExW(
            ex_style,
            SETUP_CLASS_NAME,
            PCWSTR(title_w.as_ptr()),
            style,
            x,
            y,
            ow,
            oh,
            None,
            None,
            hinst,
            None,
        )?
    };

    let dpi = unsafe { GetDpiForWindow(hwnd).max(96) };
    let scale = dpi as f32 / 96.0;
    let cw = (SETUP_W_DIP * scale).round() as u32;
    let ch = (SETUP_H_DIP * scale).round() as u32;

    let dark = detect_dark_mode();
    let mica_ok = apply_mica(hwnd, dark);
    let gfx = SetupGfx::new()?;
    let surface = SetupSurface::new(&gfx, hwnd, cw, ch, dpi)?;

    let install_dir = cli
        .dir
        .unwrap_or_else(|| existing.clone().unwrap_or_else(default_install_dir));
    let initial_page = if cli.uninstall_mode {
        Page::Uninstall
    } else {
        Page::Install
    };

    let mut app = SetupApp {
        gfx,
        surface,
        dark,
        mica_ok,
        accent: detect_windows_accent(),
        lang,
        page: initial_page,
        existing_dir: existing,
        install_dir,
        enable_startup: cli.enable_startup,
        desktop_shortcut: cli.desktop_shortcut,
        launch_after_install: cli.launch_after_install,
        purge_data: cli.purge_data,
        progress_frac: 0.0,
        progress_text: String::new(),
        last_done_uninstall: false,
        last_error: None,
        needs_elevation: false,
        hovered: None,
        hits: Vec::new(),
        smoke_test: cli.smoke_test,
    };

    render_setup(&mut app)?;
    SETUP_APP.with(|c| {
        *c.borrow_mut() = Some(app);
    });

    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(hwnd);
        if cli.smoke_test {
            let _ = SetTimer(hwnd, TIMER_SMOKE_EXIT, 120, None);
        }
    }

    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    SETUP_APP.with(|c| {
        let _ = c.borrow_mut().take();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_silent_install_and_uninstall_flags() {
        let a = vec![
            "setup.exe".into(),
            "--install".into(),
            "--silent".into(),
            "--dir".into(),
            r"C:\Apps\TBW".into(),
            "--no-startup".into(),
            "--desktop".into(),
            "--no-launch".into(),
        ];
        let parsed = parse_cli_args(&a);
        assert!(parsed.install_mode);
        assert!(parsed.silent);
        assert_eq!(parsed.dir, Some(PathBuf::from(r"C:\Apps\TBW")));
        assert!(!parsed.enable_startup);
        assert!(parsed.desktop_shortcut);
        assert!(!parsed.launch_after_install);

        let b = vec![
            "uninstall.exe".into(),
            "--uninstall".into(),
            "--silent".into(),
            "--purge-data".into(),
        ];
        let pu = parse_cli_args(&b);
        assert!(pu.uninstall_mode);
        assert!(pu.silent);
        assert!(pu.purge_data);
    }

    #[test]
    fn formats_registry_commands_with_quotes_and_flags() {
        let exe = Path::new(r"C:\Users\Ege\AppData\Local\Programs\Catget\catget.exe");
        assert_eq!(
            format_run_command(exe),
            r#""C:\Users\Ege\AppData\Local\Programs\Catget\catget.exe" --startup"#
        );

        let uninst = Path::new(r"C:\Users\Ege\AppData\Local\Programs\Catget\uninstall.exe");
        assert_eq!(
            format_uninstall_command(uninst, false),
            r#""C:\Users\Ege\AppData\Local\Programs\Catget\uninstall.exe" --uninstall"#
        );
        assert_eq!(
            format_uninstall_command(uninst, true),
            r#""C:\Users\Ege\AppData\Local\Programs\Catget\uninstall.exe" --uninstall --silent"#
        );
    }

    #[test]
    fn sha256_matches_known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn atomic_write_creates_replaces_and_verifies() {
        let dir = std::env::temp_dir().join("tbw_atomic_write_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join("sample.bin");

        let v1 = b"first payload version";
        write_file_atomic(&target, v1).unwrap();
        verify_written_file(&target, v1, Some(&sha256_hex(v1))).unwrap();

        let v2 = b"second longer payload version 12345";
        write_file_atomic(&target, v2).unwrap();
        verify_written_file(&target, v2, Some(&sha256_hex(v2))).unwrap();

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn clean_stale_install_files_removes_legacy_files_and_old_settings() {
        let dir = std::env::temp_dir().join("catget_stale_cleanup_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(SETTINGS_DIR_NAME)).unwrap();

        fs::write(dir.join(APP_EXE_NAME), b"keep-app").unwrap();
        fs::write(dir.join("uninstall.exe"), b"keep-uninst").unwrap();
        fs::write(dir.join("WebView2Loader.dll"), b"stale-wv2").unwrap();
        fs::write(dir.join("old_junk.dll"), b"stale-dll").unwrap();
        fs::write(dir.join(SETTINGS_DIR_NAME).join("stale.dll"), b"stale-settings").unwrap();

        let removed = clean_stale_install_files(&dir).unwrap();
        assert!(removed >= 3);
        assert!(dir.join(APP_EXE_NAME).is_file());
        assert!(dir.join("uninstall.exe").is_file());
        assert!(!dir.join("WebView2Loader.dll").exists());
        assert!(!dir.join("old_junk.dll").exists());
        assert!(!dir.join(SETTINGS_DIR_NAME).exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
