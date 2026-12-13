# ScreenSense

A lightweight, privacy-first **Windows desktop digital wellbeing & screen time widget** written in Rust (`eframe`/`egui` + Win32 + WASAPI + SQLite).

## Features

- **Desktop Widget Layering**: Runs as a borderless `WS_EX_TOOLWINDOW` attached to the desktop (`Progman`), hidden from Alt+Tab and the taskbar, and protected from being minimized.
- **Active Screen Time Tracking**: Tracks foreground applications via Win32 (`GetForegroundWindow`, `QueryFullProcessImageNameW`) and pauses automatically when idle (`GetLastInputInfo`). Ignores itself (`screensense.exe`).
- **Background Music & Audio Tracking**: Uses Windows **WASAPI** (`IAudioSessionManager2`, `IAudioMeterInformation`) to track audio/music apps (Spotify, VLC, browsers, etc.) even when minimized—stored separately so screen time isn't double-counted.
- **Separate Details Window**: Click the widget to open the full activity window with:
  - Screen time & background audio summary cards
  - Scrollable per-app breakdown with percentages
  - Last 7 days bar chart
  - **4 built-in themes**: Midnight, Emerald, Sunset, Frost
  - **Lock position**, **Pin on top**, **Idle threshold** (`1m` / `2m` / `5m`), and **Start with Windows** (`HKCU\...\Run`) toggles
- **100% Local Storage**: All data is stored locally in SQLite (`%LOCALAPPDATA%\screensense\usage.db`).
- **System Tray**: Tray icon with **Open Details**, **Show / Hide Widget**, and **Quit**.

## Build & Run

Requires Rust (Windows target):

```powershell
cargo test
cargo run --release
```

The compiled binary will be at `target\release\screensense.exe`.

## Project Structure

- `src/main.rs` — `eframe`/`egui` widget, Details window, themes, and background tracker loop
- `src/tracker.rs` — Win32 foreground app detection, idle detection, WASAPI audio sessions, and desktop layering
- `src/storage.rs` — Local SQLite persistence (`app_usage` and `audio_usage` tables)
- `src/tray.rs` — System tray icon and menu events
- `src/autostart.rs` — Windows Registry `Run` key management

## License

MIT — see [LICENSE](LICENSE).
