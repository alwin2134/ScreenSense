# Contributing

ScreenSense is a compact, single-binary Rust desktop app (`eframe` + Win32 + WASAPI + SQLite).

## Prerequisites

- Windows 10 or 11 (x64 or ARM64)
- Rust toolchain (`rustup`, MSVC target)
- Windows 10/11 SDK (`rc.exe` for embedding `assets/brand/screensense.ico`; builds still succeed if omitted)

## One-command local check

```powershell
cargo test
```

Run lints and release build:

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo build --release
```

Preview the UI without touching your local database:

```powershell
cargo run -- --demo --details
```

## Architecture

- `src/main.rs` — Entry point, background sampler thread, widget & tabbed Insights UI
- `src/ui.rs` — Theme tokens, antialiased ring chart, 7-day bar chart
- `src/storage.rs` — SQLite schema (`app_usage`, `audio_usage`, `widget_prefs`, `ignored_apps`), CSV export, demo fixture seeding
- `src/tracker.rs` — Win32 foreground window detection, idle time, WASAPI audio peak metering, PID-verified `Progman` attachment, monitor-safe placement
- `src/tray.rs` — Embedded 32×32 brand tray icon, live tooltip, menu actions
- `src/autostart.rs` — `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` management
- `src/cli.rs` — `--stats`, `--export-csv`, `--demo`, `--theme`, `--tab`, `--db`

## Pull Requests

1. Keep changes focused and small.
2. Add offline unit tests for new storage, formatting, or parsing logic (`cargo test` must pass without network or registry mutations).
3. Run `cargo fmt` and `cargo clippy --all-targets -- -D warnings` before opening a PR.
