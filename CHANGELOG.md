# Changelog

All notable user-facing changes to **Taskbar Widgets** are documented in this file.
This project follows [Semantic Versioning](https://semver.org/).

## [0.2.0] - 2026-12-27

### Added
- **Weather Widget:** Support for Open-Meteo (default), MET Norway, and wttr.in; permission-based auto-location and instant city search; atmospheric flyout with feels-like temperature, humidity, wind, hourly view, and 6-day forecast; `°C` / `°F` toggle.
- **Music & Synced Lyrics Widget:** Support for **Spotify** (no account login required) and **custom music players**; live time-synced lyrics from **LRCLIB**; album art display with adaptive color extraction; playback controls and scrollable flyout lyrics.
- **Per-App Volume Control:** Adjust or mute the active music player's volume directly from the music flyout without affecting other apps.
- **Selectable EQ Audio Visualizer:** Live equalizer bars in the music widget with a selectable audio visualizer source.
- **Modern Settings Studio:** Live taskbar preview, **Light / Dark / Auto** themes, **background-only opacity (`0–100%`)**, and a **one-click Normal / Custom preset toggle** for quick vs. advanced customization.
- **Dual-Display Mode & Default Left Placement:** Span widgets across dual displays and start with a clean default left-side taskbar placement.
- **Edit Mode:** Drag widgets directly on the taskbar to reposition them and drag their edges to resize.
- **Bilingual Interface:** Full English and Turkish support across Settings, menus, and flyouts.
- **Built-In GitHub Auto-Updater:** Automatic update check on launch and manual check in the **About** tab.
- **Easy Installer:** Single-file `TaskbarWidgets-Setup.exe` with no administrator privileges required, optional Start with Windows and desktop shortcut, Windows Apps uninstall support, and `SHA256SUMS.txt` checksums.

### Improved & Fixed
- **Redesigned Light Theme:** Polished Light theme contrast, readability, and surface styling across the Settings Studio and flyouts.
- **Right-Click Taskbar Stability:** Fixed an issue where right-clicking widgets on the taskbar could cause instability.
- **Settings Startup Visuals:** Resolved visual glitches when opening the Settings window on startup.
- **Weather Location Dialog:** Fixed the weather location permission and city selection dialog behavior.
