# Changelog

All notable user-facing changes to **Taskbar Widgets** are documented in this file.
This project follows [Semantic Versioning](https://semver.org/).

## [0.3.0] - 2026-12-27

### Added
- **Per-App Volume Control:** Adjust or mute the active music player's volume directly from the music flyout without affecting system master volume.
- **Selectable EQ Audio Visualizer:** Choose which audio source feeds the equalizer (System Audio, Active Player, running apps, or a custom executable).
- **Custom Music Player Support:** Choose between **Spotify**, **Any App**, or a **Custom** player filter in Settings.
- **Dual-Display Mode:** Display widgets simultaneously on both primary and secondary monitors (`Display: Both`).
- **One-Click Normal / Custom Presets:** Toggle between default and saved custom advanced settings in one click.
- **Built-In GitHub Auto-Updater:** Automatically checks GitHub Releases on launch with in-app **Updates** section and SHA-256 verification inside the **About** tab.

### Improved & Fixed
- **Default Left Placement:** Both widgets now default to the left side of the taskbar on fresh installs.
- **Background-Only Opacity (`0–100%`):** Opacity now adjusts only the widget background fill while keeping text, icons, EQ bars, and album art crisp.
- **Redesigned Light Theme:** Polished contrast, borders, buttons, seekbar thumb, and volume label readability across Settings and flyouts.
- **Right-Click Taskbar Stability:** Fixed an issue where right-clicking an empty area of the taskbar caused widgets to jump or teleport.
- **Settings Startup Visuals:** Fixed black-screen and initial white-flash issues when opening Settings.
- **Weather Location Dialog:** Fixed the location permission dialog buttons, added a quick Turn Off button for automatic location, and improved fallback reliability.
- **Public English Documentation:** Rewrote README and Changelog in clean end-user English.

## [0.2.0] - 2026-12-27

### Added
- **Weather Widget:** Support for Open-Meteo (default), MET Norway, and wttr.in; permission-based auto-location and instant city search; atmospheric flyout with feels-like temperature, humidity, wind, hourly view, and 6-day forecast; `°C` / `°F` toggle.
- **Music & Synced Lyrics Widget:** Spotify playback controls, live time-synced lyrics from **LRCLIB**, album art display with adaptive color extraction, and scrollable flyout lyrics.
- **Modern Settings Studio:** Live taskbar preview, theme selection, and Edit Mode drag-to-move / edge-to-resize directly on the taskbar.
- **Bilingual Interface:** Full English and Turkish support across Settings, menus, and flyouts.
- **Easy Installer:** Single-file `TaskbarWidgets-Setup.exe` with no administrator privileges required, optional Start with Windows and desktop shortcut, Windows Apps uninstall support, and `SHA256SUMS.txt` checksums.
