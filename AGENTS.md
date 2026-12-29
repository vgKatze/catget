# Catget — AI Agent Codebase Map

> Purpose: Give AI agents an instant, accurate map of active code and build commands in **Catget** (`v0.5.0`, repo folder: `taskbar-widgets`) so they never need to scan the whole repository.

## Quick Architecture

Catget is a native Windows 10/11 taskbar widget app (Weather + Music with synced lyrics) styled in **Windows 11 Fluent 2 (Mica)** with two Rust binaries and one native WinUI 3 companion Settings app:

- **`catget` (`src/main.rs`)**: Rust + Win32 + Direct2D + DirectComposition taskbar widgets and flyouts using native Windows 11 DWM **Mica** (`DWMSBT_MAINWINDOW` / fallback) with darker readability scrims and WinRT `HostBackdropBrush` fallback for Windows 10.
- **`catget-setup` (`src/bin/setup.rs`)**: Self-contained Rust installer/uninstaller embedding both `catget.exe` and `settings-payload.zip` (WinUI 3 companion), with automatic stale/legacy file cleanup on update and 0 dead-code warnings.
- **`settings-winui/` (`catget-settings.exe`)**: Native **WinUI 3 (`Microsoft.WindowsAppSDK`)** Settings companion app on Windows 11 `MicaBackdrop`, communicating with `catget.exe` over an authenticated loopback TCP NDJSON IPC channel (`src/platform/settings_host.rs`).

**Rule for agents — DO NOT scan these folders:** `target/`, `settings-winui/bin/`, `settings-winui/obj/`, `settings-winui/publish/`, `dist/`, `.git/`, `Cargo.lock`.

---

## Task → File Cheat Sheet

| If you need to change… | Open directly |
| --- | --- |
| Config schema, defaults, presets | `src/config/mod.rs` |
| Backend i18n strings (EN/TR) | `src/i18n.rs` |
| Settings UI i18n strings (EN/TR) | `settings-winui/Services/Strings.cs` |
| Settings UI ↔ Rust IPC contract | `src/platform/settings_ipc.rs` + `src/platform/settings_host.rs` + `settings-winui/Models/SettingsModels.cs` + `settings-winui/Services/SettingsBridge.cs` |
| Settings UI pages | `settings-winui/Pages/{GeneralPage,WeatherPage,MusicPage,AboutPage}.xaml(.cs)` |
| Settings UI shell / Mica / search / live preview | `settings-winui/MainWindow.xaml(.cs)`, `settings-winui/Controls/{SettingsCard,SettingsSliderCard,LiveWidgetPreviewCard}.xaml(.cs)` |
| Taskbar widget layout & rendering | `src/ui/taskbar_view.rs`, `src/platform/taskbar.rs` |
| Weather flyout, atmospheric FX & detail screens | `src/ui/weather_backdrop.rs`, `src/ui/weather_flyout.rs`, `src/ui/weather_details.rs` |
| Weather sky assets | `assets/weather/{clear_day,clear_night,cloudy,fog,partly_cloudy_day,partly_cloudy_night,rain,snow,thunderstorm}.jpg` |
| Weather API providers & location | `src/weather/{mod,open_meteo,met_norway,wttr,location,types}.rs` |
| Music flyout & lyrics seek | `src/ui/music_flyout.rs` |
| Spotify / SMTC / artwork / Audio Visualizer | `src/media/{smtc,timeline,artwork,audio_viz}.rs` |
| LRCLIB & LRC parser | `src/lyrics/{lrclib,lrc}.rs` |
| Fluent 2 surface / backdrop rendering | `src/ui/{fluent_surface,frost_backdrop,renderer}.rs` |
| Branded app icon | `assets/app-icon.png`, `assets/app-icon.ico`, `settings-winui/Assets/` |
| Icons (Fluent / D2D vector) | `src/ui/icons.rs` |
| Animations & springs | `src/ui/animation.rs` |
| Dynamic album/weather color extraction | `src/ui/color_extract.rs` |
| Flyout windowing, tray, startup, updater | `src/platform/{flyout,window,tray,startup,updater,theme,vsync,hooks}.rs` |
| Self-contained installer / stale-file cleanup | `src/bin/setup.rs`, `build.rs` |
| Build / release / update scripts | `scripts/{build-setup,release,install,uninstall,update}.ps1` |

---

## Native WinUI 3 Settings (`settings-winui/`)

| File | Role |
| --- | --- |
| `Catget.Settings.csproj` | `net8.0-windows10.0.22621.0`, `win-x64`, `Microsoft.WindowsAppSDK 1.7.250401001`, unpackaged `WindowsAppSDKSelfContained=true`. |
| `App.xaml(.cs)` | Fluent WinUI 3 resources and startup. |
| `MainWindow.xaml(.cs)` | `MicaBackdrop` shell, compact 34px title bar, always-visible `PaneToggleBtn` left of `SearchBox`, EN/TR search index, `NavigationView`. |
| `Models/SettingsModels.cs` | C# mirrors of `SettingsStatePayload`, `Config`, and IPC models. |
| `Services/SettingsBridge.cs` | Authenticated loopback TCP NDJSON client connecting to `catget.exe`. |
| `Services/Strings.cs` | Bilingual EN/TR string dictionary. |
| `Controls/SettingsCard.xaml(.cs)` | Windows 11 Settings style grouped card row. |
| `Controls/SettingsSliderCard.xaml(.cs)` | Slider card control. |
| `Controls/LiveWidgetPreviewCard.xaml(.cs)` | Live taskbar widget preview. |
| `Pages/{GeneralPage,WeatherPage,MusicPage,AboutPage}.xaml(.cs)` | Settings tabs. |

---

## Build, Check & Test Commands

```powershell
# Publish native WinUI 3 Settings
dotnet publish settings-winui\Catget.Settings.csproj -c Release -r win-x64 --no-self-contained -o settings-winui\publish

# Rust check & unit tests
cargo check --all-targets
cargo test
cargo rustc --bin catget -- --force-warn dead_code
cargo rustc --bin catget-setup -- --force-warn dead_code

# Full self-contained setup installer (dist\Catget-Setup.exe + dist\SHA256SUMS.txt)
.\scripts\build-setup.ps1
```
