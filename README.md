<p align="center">
  <img src="assets/app-icon.png" width="96" height="96" alt="Catget Icon" />
</p>

<h1 align="center">Catget</h1>

<p align="center">
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?logo=windows&logoColor=white" alt="Windows 10/11" />
  <img src="https://img.shields.io/badge/Version-v0.5.0-22C55E" alt="Version v0.5.0" />
  <a href="https://github.com/vgKatze/catget/releases/latest">
    <img src="https://img.shields.io/badge/Download-Latest%20Release-blue" alt="Download Latest Release" />
  </a>
</p>

<p align="center">
  <strong>Lightweight native weather and live synced-lyrics music widgets built right into your Windows 10 &amp; 11 taskbar.</strong>
</p>

---

## Features

### Weather Widget
- **Multiple Weather Providers:** Supports **Open-Meteo** (default, no API key needed), **MET Norway**, and **wttr.in**.
- **Auto-Location or City Search:** Automatically detect your location or search and pick any city manually.
- **Hybrid Atmospheric Sky Flyout:** High-resolution sky scenes paired with live Direct2D particle physics (sun rays, twinkling & shooting stars, drifting clouds/fog, slanted rain, bokeh snow, and branched lightning).
- **Real-Time Frosted Glass Cards & Smooth Scroll:** GPU Gaussian-blurred glass cards over the weather backdrop across both Overview and all 8 clickable detail screens, complete with smooth top/bottom scroll fades and card-edge rain splashes & snow accumulation.
- **Flexible Units & Outlook:** Quick `°C` / `°F` switching, feels-like temperature, humidity, wind, UV, air quality, hourly forecast, and a 6-day outlook.

### Music & Synced Lyrics Widget
- **Spotify & Custom Music Players:** Works seamlessly with Spotify out of the box—no account login required—and supports custom SMTC music players.
- **Live Synced Lyrics:** Fetches time-synced lyrics from **LRCLIB** with smooth scrolling lyrics right on your taskbar (`Lyrics` / `Şarkı Sözleri`) and plain-text fallback when synced lyrics aren't available.
- **Per-App Volume Control:** Adjust or mute the active music player's volume directly from the flyout without changing your system volume.
- **Configurable Audio Visualizer:** Live animated audio visualizer bars with a selectable audio source (System Audio, Active Player, running apps, or a custom executable).
- **Adaptive Artwork & Darker Mica Pills:** Displays album art, extracts matching accent colors, and renders wallpaper-tinted darker Mica pills for crisp readability on both Dark and Light taskbars.

### Native Windows 11 Settings (`WinUI 3` & `Mica`)
- **True Native Experience:** Built on Microsoft **WinUI 3 (`WindowsAppSDK`)** with seamless wallpaper-adaptive **Mica** backdrop—no WebView2 or browser engine overhead.
- **Collapsible Navigation & Instant Search:** Compact sidebar toggle paired with fast bilingual (`EN` / `TR`) setting search across every page.
- **Live Taskbar Preview:** See layout, opacity, and styling changes in real time before applying.
- **Themes & Background Opacity:** Choose **Light**, **Dark**, or **Auto** (matches Windows), and fine-tune background-only opacity from `0%` to `100%`.
- **One-Click Normal / Custom Presets:** Switch instantly between default styling and your saved custom preset.
- **Dual-Display & Edit Mode:** Show widgets on one monitor or both simultaneously, and drag/resize directly on the taskbar.
- **Smart Auto-Hide:** Automatically hides during fullscreen games and videos.

### Self-Contained Updates & Clean Upgrades
- **Automatic Update Checks:** Checks GitHub Releases automatically on launch (and anytime from the **About** page) with SHA-256 verification.
- **Automatic Stale-File Cleanup:** Updating removes obsolete files and legacy caches from older versions automatically while preserving your settings and preferences.
- **English & Turkish:** Full bilingual support across Settings, menus, taskbar pills, and flyouts.

---

## Installation

1. Download **`Catget-Setup.exe`** from the **[Releases](https://github.com/vgKatze/catget/releases/latest)** page.
2. Run the self-contained installer:
   - **No administrator privileges required.**
   - Installs both `catget.exe` and the native WinUI 3 `settings\` companion automatically.
   - Automatically adds a Start Menu shortcut and registers with Windows **Settings → Apps**.
   - Optionally enable **Start with Windows** and create a desktop shortcut during setup.
3. *(Optional)* Each release also includes **`SHA256SUMS.txt`** so you can verify your download checksum.

---

## Updating

Your settings and preferences are preserved across updates.

- **Automatic Update (Recommended):** Catget checks for new versions on GitHub automatically at launch and notifies you in the **About** page when an update is available. Click **Update** to download, verify SHA-256, remove old obsolete files, and install in place.
- **Manual Update:** Download and run the latest **`Catget-Setup.exe`** from the **[Releases](https://github.com/vgKatze/catget/releases/latest)** page—it safely closes running instances, deletes stale files from older versions, and upgrades in place.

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
| **Weather Flyout** | Click any card for detailed charts, search cities, switch `°C` / `°F`, or refresh |

---

## Privacy

- **Local settings only:** All preferences are stored locally on your device.
- **Location used strictly for weather:** If you enable auto-location, your location is only used to fetch your local weather forecast.
- **No tracking or analytics:** Catget does not collect telemetry, usage analytics, or personal data.
