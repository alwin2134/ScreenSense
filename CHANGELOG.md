# Changelog

All notable changes to ScreenSense are documented in this file.

## [0.2.1] - 2026-12-17

### Fixed
- Avoid self-hashing `dist/SHA256SUMS.txt` while computing release checksums in `.github/workflows/release.yml`.

## [0.2.0] - 2026-12-17

### Added
- Tabbed Insights window (`Today`, `History`, `Settings`) with daily screen-goal progress bar, unbroken focus stretch tracking, and per-app ignore controls.
- Optional non-blocking 20-20-20 eye-break nudge on the desktop widget (`Done` / `+5m` snooze) with intervals of `20m`, `45m`, `60m`, or `Off`.
- History date navigator (`Prev` / `Next` / `Today`), 7-day totals & daily average, CSV export, data folder shortcut, and two-step `Clear History`.
- CLI flags (`--stats`, `--date`, `--json`, `--export-csv`, `--demo`, `--details`, `--theme`, `--tab`, `--db`, `--help`, `--version`).
- Embedded multi-resolution Windows `.ico` resource (`build.rs` + `assets/brand/screensense.ico`), crisp 64×64 window icon, and 32×32 system tray icon with live daily tooltip.
- GitHub CI, tag-triggered Release workflow (portable `.zip`, Inno Setup installer, `SHA256SUMS.txt`), and Winget manifest template.

### Fixed
- Match desktop widget window handle by process ID via `EnumWindows` instead of global `FindWindowW` title lookup.
- Validate restored widget coordinates against connected monitor work areas (`MonitorFromPoint` / `GetMonitorInfoW`).
- Debounce window-drag position persistence and wrap preference writes in a single SQLite transaction.
- Exclude Windows lock screen executables (`LockApp.exe`, `LogonUI.exe`) and reset continuous stretch after system sleep/wake.
- Surface startup registry and file export feedback inline in the UI instead of writing to stderr in GUI mode.

## [0.1.0] - 2026-12-13

- Initial release: desktop-layered `eframe`/`egui` widget, Win32 foreground & idle tracking, WASAPI background audio metering, SQLite storage, 4 built-in themes, and system tray controls.
