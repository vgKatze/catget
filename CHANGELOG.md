# Changelog

All notable user-facing changes to **Catget** (formerly Taskbar Widgets) are documented in this file.
This project follows [Semantic Versioning](https://semver.org/).

## [0.5.0] - 2026-12-29

### Added
- **Native Windows 11 WinUI 3 Settings App:** Completely replaced the WebView2 + React settings app with a native **WinUI 3 (`Microsoft.WindowsAppSDK`)** companion (`catget-settings.exe`) featuring seamless wallpaper-adaptive **Mica** backdrop, unified Windows 11 Settings styling, and instant loopback IPC syncing.
- **Collapsible Navigation & Bilingual Search:** Added a compact title-bar navigation toggle aligned beside an instant **EN / TR** settings search bar with smooth collapse/expand animations.
- **Branded Catget App Icon:** Updated the application icon across `catget.exe`, `catget-settings.exe`, `Catget-Setup.exe`, system tray, Settings About page, and GitHub README.
- **Hybrid Atmospheric Weather Flyout & Frosted Detail Cards:** Upgraded the Weather flyout with high-resolution atmospheric sky scenes, live Direct2D weather particle physics (sun rays, twinkling/shooting stars, clouds/fog, 2-layer slanted rain, bokeh snow, and branched lightning), real-time GPU Gaussian-blurred frosted glass cards, and card-edge rain splashes & snow accumulation across **Overview** and all **8 clickable detail screens**.
- **Self-Contained Installer & Automatic Stale-File Cleanup:** `Catget-Setup.exe` now embeds both `catget.exe` and the native WinUI 3 `settings\` runtime so standalone downloads and `v0.4.0` in-app updates work seamlessly. During every install/update, obsolete files (`WebView2Loader.dll`, legacy executables, old `settings\` DLLs, and `%LOCALAPPDATA%\catget\webview2`) are automatically removed while preserving user configuration and lyrics cache.

### Improved & Fixed
- **Darker Wallpaper-Tinted Mica Widgets:** Taskbar pills and flyouts now blend wallpaper/accent tones with a darker readability scrim for crisp contrast on both Dark and Light desktops.
- **Weather Scroll & Layout Polish:** Fixed `"KONUMUM"` / `"MY LOCATION"` hero alignment, tightened horizontal page margins, and replaced hard scroll clipping with smooth top/bottom gradient opacity fades.
- **Music & Visualizer Labels:** Standardized equalizer labels to **Visualizer**, localized `"Paused"` / `"Duraklatıldı"` on taskbar pills, and simplified synced lyrics titles to **Lyrics** / **Şarkı Sözleri**.
- **Weather Settings Controls:** Moved **Refresh** into the top-right action bar (matching **Resync** in Music) and replaced the duplicate **Provider** icon with a globe symbol.
- **About Page Full Changelog Link:** Made **Full Changelog** a clickable link opening the GitHub Releases page directly.
- **Dead Code & WebView2 Removal:** Removed `settings-ui/`, `wry`, `raw-window-handle`, unused legacy helpers, and obsolete CI/script steps for a leaner, cleaner codebase.

## [0.4.0] - 2026-12-27

### Added
- **Catget Rebrand:** Renamed the application, binaries (`catget.exe`, `Catget-Setup.exe`), registry keys, and GitHub repository (`vgKatze/catget`, public) with automatic one-time migration from legacy `taskbar-widgets` configuration.
- **Live GPU Frosted Weather Cards:** Atmospheric sky gradients and animated rain/snow particles rendered behind a half-res Gaussian blur pass across Overview and all 8 detail screens.

### Improved & Fixed
- **Weather Click & Transition Border Bug:** Fixed oversized pill-shaped click ripples and unclipped static outlines during card presses and screen transitions.
- **Hourly Precipitation Probability:** Switched MET Norway to the `complete` endpoint, added calibrated rainfall/WMO probability fallback, and centered hourly droplet indicators cleanly.
- **GitHub Auto-Updater HTTP 404 Fix:** Made `vgKatze/catget` public and updated updater asset resolution so in-app update checks work without authentication.

## [0.2.0] - 2026-12-27

### Added
- **Weather Widget:** Support for Open-Meteo (default), MET Norway, and wttr.in; permission-based auto-location and instant city search; atmospheric flyout with feels-like temperature, humidity, wind, hourly view, and 6-day forecast; `°C` / `°F` toggle.
- **Music & Synced Lyrics Widget:** Spotify playback controls, live time-synced lyrics from **LRCLIB**, album art display with adaptive color extraction, and scrollable flyout lyrics.
- **Bilingual Interface:** Full English and Turkish support across Settings, menus, and flyouts.
- **Easy Installer:** Single-file setup with no administrator privileges required, optional Start with Windows and desktop shortcut, Windows Apps uninstall support, and `SHA256SUMS.txt` checksums.
