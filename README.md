<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-wordmark-dark.svg">
    <img src="assets/brand/logo-wordmark-light.svg" alt="ScreenSense — Calm screen time and eye-break widget for Windows" width="460">
  </picture>
</p>

<p align="center">
  <a href="https://github.com/alwin2134/ScreenSense/actions/workflows/ci.yml"><img src="https://github.com/alwin2134/ScreenSense/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/alwin2134/ScreenSense/releases"><img src="https://img.shields.io/github/v/release/alwin2134/ScreenSense?display_name=tag" alt="Release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="MIT License"></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%2F%2011-0078D4" alt="Windows 10/11">
</p>

**ScreenSense** is a local-first Windows desktop screen time and 20-20-20 eye-break widget written in Rust (`eframe` + Win32 + WASAPI + SQLite).

- **7 Rust files, 6 Cargo dependencies, 7.2 MiB binary** (`7,546,880` bytes on `x86_64-pc-windows-msvc`, `cargo build --release`), zero WebView or Electron runtime, zero outbound network sockets.
- **One-command interactive demo** (isolated in-memory SQLite, leaves `%LOCALAPPDATA%\screensense\usage.db` untouched):

```powershell
cargo run --release -- --demo --details
```

<p align="center">
  <img src="assets/media/hero-desktop.png" alt="ScreenSense Insights window and desktop widget in Midnight theme" width="820">
</p>

## Why ScreenSense

Most Windows time trackers either run a local web server and browser dashboard or require an 85–160 MiB Electron/.NET runtime. ScreenSense ships as one native executable that lives directly on your desktop wallpaper and keeps your data in a single local SQLite file.

| Capability | Details |
|---|---|
| **Wallpaper-layer widget** | Attaches to `Progman` via PID-verified `EnumWindows` as a `WS_EX_TOOLWINDOW` (hidden from Alt+Tab and taskbar, survives `Win+D`) or pins on top. |
| **Active screen vs. audio split** | Tracks foreground window executables (`GetForegroundWindow`, `QueryFullProcessImageNameW`) and pauses on input idle (`GetLastInputInfo`). Tracks active audio apps (Spotify, YouTube Music, VLC, browsers) separately via WASAPI peak metering (`IAudioMeterInformation`) so listening never inflates screen hours. |
| **20-20-20 eye-break pacing** | Counts unbroken active focus stretches (resets on idle or system sleep/wake) and surfaces a non-blocking break strip (`Done` / `+5m` snooze) at `20m`, `45m`, `60m`, or `Off`. |
| **Tabbed Insights window** | **Today**: daily screen goal (`4h`/`6h`/`8h`/`Off`), stretch timer, per-app breakdown with one-click ignore, live audio. **History**: browse any past date, 7-day trend & daily average, RFC-4180 CSV export, two-step history clear. **Settings**: 4 themes, startup toggle, widget lock/reset, ignored-app restore. |
| **CLI & automation** | `--stats`, `--date YYYY-MM-DD`, `--json`, `--export-csv <path>`, `--demo`, `--db <path>`. |

<p align="center">
  <img src="assets/media/demo.gif" alt="ScreenSense animated tour across desktop themes and Today, History, Settings tabs" width="760">
</p>

## Themes & Insights

<p align="center">
  <img src="assets/media/widget-themes.png" alt="ScreenSense desktop widget in Midnight, Emerald, Sunset, and Frost themes" width="820">
</p>

<p align="center">
  <img src="assets/media/insights-tabs.png" alt="ScreenSense Today, History, and Settings tabs" width="820">
</p>

## Install

Download `ScreenSense-v0.2.0-windows-x64-setup.exe` or `ScreenSense-v0.2.0-windows-x64-portable.zip` from [Releases](https://github.com/alwin2134/ScreenSense/releases), or build from source with Rust (MSVC toolchain):

```powershell
git clone https://github.com/alwin2134/ScreenSense.git
cd ScreenSense
cargo test
cargo build --release
.\target\release\screensense.exe
```

Verify the 9 offline tests (completes in `< 1s` after initial build):

```powershell
cargo test
```

## CLI

Because `screensense.exe` uses the Windows GUI subsystem (no console window flash on launch), pipe output in PowerShell to inspect stdout:

```powershell
.\target\release\screensense.exe --demo --stats | Out-Host
```

```text
ScreenSense (2026-12-17)
  Screen time: 3h 31m
  Audio time:  1h 25m

Top apps:
  VS Code                1h 34m
  Google Chrome          53m 00s
  Windows Terminal       27m 00s
```

Export all local history to CSV:

```powershell
.\target\release\screensense.exe --export-csv .\screensense-history.csv
```

## Privacy & Limits

- **100% offline**: Zero network sockets, zero accounts, zero telemetry. See [PRIVACY.md](PRIVACY.md).
- **Executable-level only**: Records process executable names (never keystrokes, window titles, or URLs).
- **Windows-only**: Built directly on Win32, Registry (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`), and WASAPI; macOS and Linux are not targeted.
- **SQLite path**: `%LOCALAPPDATA%\screensense\usage.db` (migrates automatically from legacy `wellbeing-widget\usage.db` if present).

## Repository Layout

- `src/main.rs` — Tracker loop, desktop widget, and tabbed Insights UI
- `src/ui.rs` — Theme tokens (`Midnight`, `Emerald`, `Sunset`, `Frost`), donut & weekly charts
- `src/storage.rs` — Local SQLite schema, transactional preferences, ignored apps, CSV export
- `src/tracker.rs` — Win32 foreground & idle detection, WASAPI metering, PID-verified `Progman` layering, monitor bounds clamping
- `src/tray.rs` — System tray icon, live tooltip, menu actions
- `src/autostart.rs` — Windows startup Registry entry
- `src/cli.rs` — Command-line flags (`--stats`, `--export-csv`, `--demo`, `--db`)
- `assets/` — Brand SVGs, Windows `.ico`, GitHub social card (`1280×640`), and showcase media
- `packaging/` — Inno Setup script and Winget manifest template

## Contributing & License

See [CONTRIBUTING.md](CONTRIBUTING.md) and [CHANGELOG.md](CHANGELOG.md). Licensed under MIT — see [LICENSE](LICENSE).
