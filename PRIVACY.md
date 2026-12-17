# Privacy Policy

ScreenSense runs entirely on your Windows device.

- **No network connections.** ScreenSense opens zero outbound or inbound sockets and performs no update checks, analytics, crash uploads, or telemetry.
- **No accounts.** No registration, sign-in, or license server is used.
- **No keylogging or screenshots.** ScreenSense reads only the active foreground window's process executable name (`QueryFullProcessImageNameW`), idle duration since last input (`GetLastInputInfo`), and active WASAPI audio session process names (`IAudioMeterInformation`). It never records keystrokes, window titles, URLs, clipboard text, or audio samples.
- **Local SQLite storage.** All data is stored at `%LOCALAPPDATA%\screensense\usage.db`.
- **Full user control.** Ignore any app from the Today view, export your full history as CSV from History, or wipe all usage records in two clicks (`Clear History`) or by deleting `%LOCALAPPDATA%\screensense\usage.db`.
