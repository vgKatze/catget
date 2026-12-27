# Catget

![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?logo=windows&logoColor=white)
![Version](https://img.shields.io/badge/Version-v0.3.0-22C55E)
[![Download](https://img.shields.io/badge/Download-Latest%20Release-blue)](https://github.com/vgKatze/catget/releases/latest)

**Lightweight weather and live synced-lyrics music widgets built right into your Windows 10 & 11 taskbar.**

---

## Features

### Weather Widget
- **Multiple Weather Providers:** Supports **Open-Meteo** (default, no API key needed), **MET Norway**, and **wttr.in**.
- **Auto-Location or City Search:** Automatically detect your location or search and pick any city manually.
- **Rich Forecast Flyout:** Atmospheric weather backgrounds, feels-like temperature, humidity, wind speed, hourly forecast, and a 6-day outlook.
- **Flexible Units & Style:** Quick `°C` / `°F` switching and customizable appearance.

### Music & Synced Lyrics Widget
- **Spotify & Custom Music Players:** Works seamlessly with Spotify out of the box—no account login required—and supports custom music players.
- **Live Synced Lyrics:** Fetches time-synced lyrics from **LRCLIB** with smooth scrolling lyrics right on your taskbar and plain-text fallback when synced lyrics aren't available.
- **Per-App Volume Control:** Adjust or mute the active music player's volume directly from the flyout without changing your system volume.
- **Selectable EQ Audio Visualizer:** Live animated equalizer bars with a selectable audio visualizer source.
- **Adaptive Artwork & Controls:** Displays album art, extracts matching accent colors, and offers quick playback controls plus mouse-wheel lyric scrolling.

### Modern Settings Studio
- **Live Taskbar Preview:** See changes to layout, colors, and typography in real time before applying.
- **Themes & Background Opacity:** Choose between **Light**, **Dark**, or **Auto** (matches Windows), and fine-tune background-only opacity from `0%` to `100%`.
- **One-Click Normal / Custom Presets:** Instantly switch between a clean ready-to-go preset and full custom styling.
- **Dual-Display & Multi-Monitor Support:** Display widgets on a single monitor or enable **Dual-Display Mode** across screens.
- **Edit Mode:** Drag widgets directly along your taskbar to reposition them and drag their edges to resize.
- **Smart Auto-Hide:** Automatically hides during fullscreen games and videos so it never gets in your way.

### Built-In Updates & Bilingual UI
- **Automatic Update Checks:** Checks GitHub Releases automatically on launch (and anytime from the **About** tab) so you never miss a release.
- **English & Turkish:** Full support for both English and Turkish across the Settings Studio, menus, and flyouts.

---

## Installation

1. Download **`Catget-Setup.exe`** from the **[Releases](https://github.com/vgKatze/catget/releases/latest)** page.
2. Run the installer:
   - **No administrator privileges required.**
   - Automatically adds a Start Menu shortcut and registers with Windows **Settings → Apps**.
   - Optionally enable **Start with Windows** and create a desktop shortcut during setup.
3. *(Optional)* Each release also includes **`SHA256SUMS.txt`** so you can verify your download checksum.

---

## Updating

Your settings and preferences are preserved across updates.

- **Automatic Check:** Catget checks for new versions on GitHub automatically at launch and lets you know when an update is available. You can also check manually from the **About** tab in Settings.
- **Manual Update:** Download and run the latest **`Catget-Setup.exe`** from the **[Releases](https://github.com/vgKatze/catget/releases/latest)** page—it safely closes the running app and installs the update in place.

---

## Uninstalling

1. Open Windows **Settings → Apps → Installed apps** (or **Apps & features** on Windows 10).
2. Find **Catget** and click **Uninstall**.

---

## Quick Controls & Tips

| Action | What It Does |
| --- | --- |
| **Left-click** a widget | Opens or closes the Weather or Music flyout |
| **Right-click** a widget or tray icon | Opens quick menu (Settings, Edit Mode, Refresh, Startup, Exit) |
| **Edit Mode** | Drag widgets directly on the taskbar to move, or drag edges to resize |
| **Music Flyout — Volume / Mute** | Adjusts or mutes only the active music app's volume |
| **Music Flyout — Scroll wheel** | Scrolls through lyrics manually (auto-resumes sync after a few seconds) |
| **Weather Flyout** | Search cities, switch between `°C` / `°F`, or refresh the forecast |

---

## Privacy

- **Local settings only:** All preferences are stored locally on your device.
- **Location used strictly for weather:** If you enable auto-location, your location is only used to fetch your local weather forecast.
- **No tracking or analytics:** Catget does not collect telemetry, usage analytics, or personal data.
