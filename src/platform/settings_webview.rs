use crate::platform::settings_ipc::SettingsServerMessage;
use crate::platform::settings_win::get_client_size;
use crate::platform::theme::ResolvedTheme;
use anyhow::{Context, Result};
use directories::ProjectDirs;
use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle};
use std::num::NonZeroIsize;
use std::path::PathBuf;
use windows::Win32::Foundation::HWND;
use wry::dpi::{LogicalPosition, PhysicalSize};
use wry::{Rect as WryRect, WebContext, WebView, WebViewBuilder};

const SETTINGS_HTML: &str = include_str!("../../settings-ui/dist/index.html");

struct HwndWrapper(HWND);

impl HasWindowHandle for HwndWrapper {
    fn window_handle(&self) -> std::result::Result<WindowHandle<'_>, HandleError> {
        let raw = self.0 .0 as isize;
        let nz = NonZeroIsize::new(raw).expect("settings HWND must be non-null");
        let handle = Win32WindowHandle::new(nz);
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(handle)) })
    }
}

pub fn webview2_user_data_dir() -> PathBuf {
    if let Some(proj) = ProjectDirs::from("", "", "catget") {
        let p = proj.data_local_dir().join("webview2");
        let _ = std::fs::create_dir_all(&p);
        return p;
    }
    let fallback = std::env::temp_dir().join("catget-webview2");
    let _ = std::fs::create_dir_all(&fallback);
    fallback
}

fn theme_bg_rgba(theme: ResolvedTheme, backdrop_supported: bool) -> (u8, u8, u8, u8) {
    if backdrop_supported {
        return (0, 0, 0, 0);
    }
    match theme {
        ResolvedTheme::Dark => (14, 17, 24, 255),     // #0E1118
        ResolvedTheme::Light => (236, 240, 248, 255), // #ECF0F8
    }
}

fn prepare_settings_html(
    theme: ResolvedTheme,
    backdrop_supported: bool,
    initial_state_json: &str,
) -> String {
    let (theme_attr, bg_css, scheme) = match (theme, backdrop_supported) {
        (ResolvedTheme::Dark, true) => ("dark", "transparent", "dark"),
        (ResolvedTheme::Light, true) => ("light", "transparent", "light"),
        (ResolvedTheme::Dark, false) => ("dark", "#0e1118", "dark"),
        (ResolvedTheme::Light, false) => ("light", "#ecf0f8", "light"),
    };
    let backdrop_attr = if backdrop_supported { "acrylic" } else { "solid" };
    let safe_json = initial_state_json.replace("</script", "<\\/script");
    let head_inject = format!(
        r#"<style>html,body,#root{{background:{bg_css};color-scheme:{scheme};margin:0;padding:0;}}</style><script>window.__TW_INITIAL_STATE__ = {safe_json};</script>"#
    );
    let html = SETTINGS_HTML.replace(
        r#"<html lang="en">"#,
        &format!(r#"<html lang="en" data-theme="{theme_attr}" data-backdrop="{backdrop_attr}">"#),
    );
    if let Some(pos) = html.find("</head>") {
        let mut out = String::with_capacity(html.len() + head_inject.len());
        out.push_str(&html[..pos]);
        out.push_str(&head_inject);
        out.push_str(&html[pos..]);
        out
    } else {
        html
    }
}

/// Owns the lazily-created WebView2 Settings instance.
/// Dropping this struct tears down WebView2 completely (0 MB idle RAM).
pub struct SettingsWebViewHost {
    pub hwnd: HWND,
    pub shown: bool,
    pub backdrop_supported: bool,
    webview_visible: bool,
    webview: WebView,
    _web_context: WebContext,
}

impl SettingsWebViewHost {
    pub fn open<F>(
        hwnd: HWND,
        theme: ResolvedTheme,
        backdrop_supported: bool,
        initial_state_json: &str,
        on_ipc: F,
    ) -> Result<Self>
    where
        F: Fn(String) + 'static,
    {
        let (cw, ch) = get_client_size(hwnd);
        let data_dir = webview2_user_data_dir();
        let mut web_context = WebContext::new(Some(data_dir));
        let wrapper = HwndWrapper(hwnd);
        let prepared_html = prepare_settings_html(theme, backdrop_supported, initial_state_json);

        let webview = WebViewBuilder::with_web_context(&mut web_context)
            .with_html(prepared_html)
            .with_transparent(backdrop_supported)
            .with_background_color(theme_bg_rgba(theme, backdrop_supported))
            .with_visible(false)
            .with_devtools(cfg!(debug_assertions))
            .with_hotkeys_zoom(false)
            .with_bounds(WryRect {
                position: LogicalPosition::new(0.0, 0.0).into(),
                size: PhysicalSize::new(cw.max(1), ch.max(1)).into(),
            })
            .with_ipc_handler(move |req| {
                on_ipc(req.into_body());
            })
            .build_as_child(&wrapper)
            .context("Failed to initialize WebView2 Settings window")?;

        Ok(Self {
            hwnd,
            shown: false,
            backdrop_supported,
            webview_visible: false,
            webview,
            _web_context: web_context,
        })
    }

    pub fn reveal_and_resize(&mut self, width: u32, height: u32) {
        let _ = self.webview.set_bounds(WryRect {
            position: LogicalPosition::new(0.0, 0.0).into(),
            size: PhysicalSize::new(width.max(1), height.max(1)).into(),
        });
        if !self.webview_visible {
            let _ = self.webview.set_visible(true);
            self.webview_visible = true;
        }
    }

    pub fn resize(&self, width: u32, height: u32) {
        let _ = self.webview.set_bounds(WryRect {
            position: LogicalPosition::new(0.0, 0.0).into(),
            size: PhysicalSize::new(width.max(1), height.max(1)).into(),
        });
    }

    #[allow(dead_code)]
    pub fn push_message(&self, msg: &SettingsServerMessage) {
        if let Ok(json) = serde_json::to_string(msg) {
            self.push_raw_json(&json);
        }
    }

    pub fn push_raw_json(&self, json: &str) {
        let script = format!("if (window.__TW_RECEIVE__) window.__TW_RECEIVE__({json});");
        let _ = self.webview.evaluate_script(&script);
    }

    pub fn set_background_theme(&self, theme: ResolvedTheme) {
        let _ = self
            .webview
            .set_background_color(theme_bg_rgba(theme, self.backdrop_supported));
    }
}
