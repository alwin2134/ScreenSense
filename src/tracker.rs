use std::collections::HashSet;
use std::path::Path;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{
    AudioSessionStateActive, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
    MMDeviceEnumerator, eConsole, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowW, GWL_EXSTYLE, GWL_STYLE, GWLP_HWNDPARENT, GetForegroundWindow,
    GetWindowLongPtrW, GetWindowTextW, GetWindowThreadProcessId, HWND_BOTTOM, SPI_GETWORKAREA,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowLongPtrW, SetWindowPos,
    SystemParametersInfoW, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_MAXIMIZEBOX, WS_MINIMIZEBOX,
};
use windows::core::{BOOL, Interface, PWSTR, w};

#[derive(Debug, Clone)]
pub struct ActiveApp {
    pub exe_name: String,
    pub display_name: String,
}

/// Initializes COM for the current background thread (required for WASAPI).
pub fn init_com_for_thread() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

/// Returns milliseconds elapsed since the last keyboard or mouse input.
pub fn get_idle_duration_ms() -> u32 {
    unsafe {
        let mut info = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        if GetLastInputInfo(&mut info).as_bool() {
            let now = GetTickCount();
            now.wrapping_sub(info.dwTime)
        } else {
            0
        }
    }
}

fn app_from_pid(pid: u32) -> Option<ActiveApp> {
    if pid == 0 {
        return None;
    }

    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);

        if !ok || len == 0 {
            return None;
        }

        let full_path = String::from_utf16_lossy(&buf[..len as usize]);
        let exe_name = Path::new(&full_path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown.exe")
            .to_string();

        let display_name = friendly_app_name(&exe_name);
        Some(ActiveApp {
            exe_name,
            display_name,
        })
    }
}

/// Returns the currently focused foreground application's executable and friendly name.
pub fn get_foreground_app() -> Option<ActiveApp> {
    unsafe {
        let hwnd: HWND = GetForegroundWindow();
        if hwnd.is_invalid() || hwnd.0.is_null() {
            return None;
        }

        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        app_from_pid(pid)
    }
}

/// Returns deduplicated list of applications currently outputting audio via WASAPI.
pub fn get_active_audio_apps() -> Vec<ActiveApp> {
    unsafe { get_active_audio_apps_inner().unwrap_or_default() }
}

unsafe fn get_active_audio_apps_inner() -> windows::core::Result<Vec<ActiveApp>> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let session_enum = manager.GetSessionEnumerator()?;
        let count = session_enum.GetCount()?;

        let mut seen = HashSet::new();
        let mut apps = Vec::new();

        for i in 0..count {
            let Ok(control) = session_enum.GetSession(i) else {
                continue;
            };
            let Ok(state) = control.GetState() else {
                continue;
            };
            if state != AudioSessionStateActive {
                continue;
            }

            if let Ok(meter) = control.cast::<IAudioMeterInformation>() {
                let peak = meter.GetPeakValue().unwrap_or(0.0);
                if peak <= 0.0005 {
                    continue;
                }
            }

            let Ok(control2) = control.cast::<IAudioSessionControl2>() else {
                continue;
            };
            let Ok(pid) = control2.GetProcessId() else {
                continue;
            };
            if let Some(app) = app_from_pid(pid)
                && !is_ignored_app(&app.exe_name)
                && seen.insert(app.exe_name.to_ascii_lowercase())
            {
                apps.push(app);
            }
        }

        Ok(apps)
    }
}

struct EnumSearch {
    target_pid: u32,
    target_title: String,
    found: Option<HWND>,
}

unsafe extern "system" fn enum_own_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    unsafe {
        let state = &mut *(lparam.0 as *mut EnumSearch);
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != state.target_pid {
            return BOOL(1);
        }

        let mut buf = [0u16; 256];
        let len = GetWindowTextW(hwnd, &mut buf);
        if len > 0 {
            let title = String::from_utf16_lossy(&buf[..len as usize]);
            if title == state.target_title {
                state.found = Some(hwnd);
                return BOOL(0);
            }
        }
        BOOL(1)
    }
}

fn find_own_window_by_title(title: &str) -> Option<HWND> {
    unsafe {
        let mut search = EnumSearch {
            target_pid: std::process::id(),
            target_title: title.to_string(),
            found: None,
        };
        let _ = EnumWindows(
            Some(enum_own_window),
            LPARAM(&mut search as *mut EnumSearch as isize),
        );
        search.found
    }
}

/// Attaches the widget window owned by this process to the Windows desktop layer:
/// - Marks it as a tool window (hides from Alt+Tab and taskbar)
/// - Optionally sets Progman as owner so Win+D (Show Desktop) does not minimize it
/// - Places it at the bottom of the Z-order behind normal app windows unless pinned on top
pub fn attach_widget_to_desktop(title: &str, pin_on_top: bool) -> bool {
    let Some(hwnd) = find_own_window_by_title(title) else {
        return false;
    };

    unsafe {
        if hwnd.is_invalid() || hwnd.0.is_null() {
            return false;
        }

        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let new_style = style & !(WS_MINIMIZEBOX.0 as isize) & !(WS_MAXIMIZEBOX.0 as isize);
        SetWindowLongPtrW(hwnd, GWL_STYLE, new_style);

        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let new_ex_style = (ex_style | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex_style);

        if let Ok(progman) = FindWindowW(w!("Progman"), None)
            && !progman.is_invalid()
            && !progman.0.is_null()
        {
            SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, progman.0 as isize);
        }

        let z_insert = if pin_on_top { None } else { Some(HWND_BOTTOM) };
        let _ = SetWindowPos(
            hwnd,
            z_insert,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
        true
    }
}

/// Returns the default bottom-right anchor inside the primary monitor work area.
pub fn default_widget_position(width: f32, height: f32) -> (f32, f32) {
    unsafe {
        let mut work = RECT::default();
        if SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut work as *mut RECT as *mut _),
            Default::default(),
        )
        .is_ok()
        {
            let margin = 24.0;
            let x = (work.right as f32 - width - margin).max(work.left as f32 + margin);
            let y = (work.bottom as f32 - height - margin).max(work.top as f32 + margin);
            return (x, y);
        }
    }
    (48.0, 48.0)
}

/// Ensures a saved window coordinate stays visible within the nearest monitor's work area.
pub fn clamp_widget_position(x: f32, y: f32, width: f32, height: f32) -> (f32, f32) {
    if !x.is_finite() || !y.is_finite() {
        return default_widget_position(width, height);
    }

    unsafe {
        let pt = POINT {
            x: (x + width * 0.5).round() as i32,
            y: (y + height * 0.5).round() as i32,
        };
        let monitor = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            let work = info.rcWork;
            let min_x = work.left as f32;
            let max_x = (work.right as f32 - width).max(min_x);
            let min_y = work.top as f32;
            let max_y = (work.bottom as f32 - height).max(min_y);
            return (x.clamp(min_x, max_x), y.clamp(min_y, max_y));
        }
    }
    default_widget_position(width, height)
}

/// Returns true for system/self executables that should never be counted as screen time.
pub fn is_ignored_app(exe_name: &str) -> bool {
    let lower = exe_name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "screensense.exe"
            | "wellbeing-widget.exe"
            | "lockapp.exe"
            | "logonui.exe"
            | "idle.exe"
            | "screensaver"
    )
}

/// Maps common Windows executable names to clean, readable app names.
pub fn friendly_app_name(exe_name: &str) -> String {
    let lower = exe_name.to_ascii_lowercase();
    match lower.as_str() {
        "code.exe" => "VS Code".to_string(),
        "cursor.exe" => "Cursor".to_string(),
        "zed.exe" => "Zed".to_string(),
        "chrome.exe" => "Google Chrome".to_string(),
        "msedge.exe" => "Microsoft Edge".to_string(),
        "firefox.exe" => "Firefox".to_string(),
        "brave.exe" => "Brave".to_string(),
        "arc.exe" => "Arc".to_string(),
        "opera.exe" => "Opera".to_string(),
        "vivaldi.exe" => "Vivaldi".to_string(),
        "zen.exe" => "Zen Browser".to_string(),
        "windowsterminal.exe" | "wt.exe" => "Windows Terminal".to_string(),
        "wezterm-gui.exe" => "WezTerm".to_string(),
        "alacritty.exe" => "Alacritty".to_string(),
        "pwsh.exe" | "powershell.exe" => "PowerShell".to_string(),
        "cmd.exe" => "Command Prompt".to_string(),
        "explorer.exe" => "File Explorer".to_string(),
        "discord.exe" => "Discord".to_string(),
        "slack.exe" => "Slack".to_string(),
        "telegram.exe" => "Telegram".to_string(),
        "whatsapp.exe" => "WhatsApp".to_string(),
        "zoom.exe" => "Zoom".to_string(),
        "spotify.exe" => "Spotify".to_string(),
        "vlc.exe" => "VLC".to_string(),
        "mpv.exe" => "mpv".to_string(),
        "mpc-hc64.exe" => "MPC-HC".to_string(),
        "potplayermini64.exe" => "PotPlayer".to_string(),
        "applemusic.exe" => "Apple Music".to_string(),
        "musicbee.exe" => "MusicBee".to_string(),
        "foobar2000.exe" => "foobar2000".to_string(),
        "aimp.exe" => "AIMP".to_string(),
        "itunes.exe" => "iTunes".to_string(),
        "tidal.exe" => "TIDAL".to_string(),
        "ytmdesktop.exe" => "YouTube Music".to_string(),
        "teams.exe" | "ms-teams.exe" => "Microsoft Teams".to_string(),
        "notion.exe" => "Notion".to_string(),
        "obsidian.exe" => "Obsidian".to_string(),
        "figma.exe" => "Figma".to_string(),
        "blender.exe" => "Blender".to_string(),
        "photoshop.exe" => "Photoshop".to_string(),
        "winword.exe" => "Microsoft Word".to_string(),
        "excel.exe" => "Microsoft Excel".to_string(),
        "powerpnt.exe" => "PowerPoint".to_string(),
        "steam.exe" => "Steam".to_string(),
        "screensense.exe" | "wellbeing-widget.exe" => "ScreenSense".to_string(),
        _ => {
            let stem = Path::new(exe_name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(exe_name);
            let mut chars = stem.chars();
            match chars.next() {
                None => exe_name.to_string(),
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_self_and_lock_executables() {
        assert!(is_ignored_app("screensense.exe"));
        assert!(is_ignored_app("wellbeing-widget.exe"));
        assert!(is_ignored_app("LockApp.exe"));
        assert!(is_ignored_app("LogonUI.exe"));
        assert!(!is_ignored_app("Code.exe"));
    }

    #[test]
    fn maps_known_and_unknown_exes() {
        assert_eq!(friendly_app_name("Code.exe"), "VS Code");
        assert_eq!(friendly_app_name("chrome.exe"), "Google Chrome");
        assert_eq!(friendly_app_name("Figma.exe"), "Figma");
        assert_eq!(friendly_app_name("vlc.exe"), "VLC");
        assert_eq!(friendly_app_name("mytool.exe"), "Mytool");
    }

    #[test]
    fn clamps_non_finite_positions_to_valid_bounds() {
        let (x, y) = clamp_widget_position(f32::NAN, -99999.0, 360.0, 268.0);
        assert!(x.is_finite() && y.is_finite());
        assert!(x >= 0.0 && y >= 0.0);
    }
}
