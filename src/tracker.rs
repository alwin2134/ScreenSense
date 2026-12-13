use std::collections::HashSet;
use std::path::Path;
use windows::Win32::Foundation::{CloseHandle, HWND};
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
    FindWindowW, GWL_EXSTYLE, GWL_STYLE, GWLP_HWNDPARENT, GetForegroundWindow, GetWindowLongPtrW,
    GetWindowThreadProcessId, HWND_BOTTOM, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SetWindowLongPtrW, SetWindowPos, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    WS_MAXIMIZEBOX, WS_MINIMIZEBOX,
};
use windows::core::{Interface, PCWSTR, PWSTR, w};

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

            // Verify actual audio signal is playing (not just an open silent session)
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
            if let Some(app) = app_from_pid(pid) {
                if !is_ignored_app(&app.exe_name) && seen.insert(app.exe_name.to_ascii_lowercase())
                {
                    apps.push(app);
                }
            }
        }

        Ok(apps)
    }
}

/// Attaches the widget window to the Windows desktop layer:
/// - Marks it as a tool window (hides from Alt+Tab and taskbar)
/// - Sets Progman as owner so Win+D (Show Desktop) does not minimize it
/// - Places it at the bottom of the Z-order behind normal app windows
pub fn attach_widget_to_desktop(title: &str) -> bool {
    unsafe {
        let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        let Ok(hwnd) = FindWindowW(None, PCWSTR(wide.as_ptr())) else {
            return false;
        };
        if hwnd.is_invalid() || hwnd.0.is_null() {
            return false;
        }

        let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let new_style = style & !(WS_MINIMIZEBOX.0 as isize) & !(WS_MAXIMIZEBOX.0 as isize);
        SetWindowLongPtrW(hwnd, GWL_STYLE, new_style);

        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let new_ex_style =
            (ex_style | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex_style);

        if let Ok(progman) = FindWindowW(w!("Progman"), None) {
            if !progman.is_invalid() && !progman.0.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, progman.0 as isize);
            }
        }

        let _ = SetWindowPos(
            hwnd,
            Some(HWND_BOTTOM),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
        true
    }
}

/// Returns true for executables that should not be counted in screen time (e.g. the widget itself).
pub fn is_ignored_app(exe_name: &str) -> bool {
    exe_name.eq_ignore_ascii_case("screensense.exe")
        || exe_name.eq_ignore_ascii_case("wellbeing-widget.exe")
}

/// Maps common Windows executable names to clean, readable app names.
pub fn friendly_app_name(exe_name: &str) -> String {
    let lower = exe_name.to_ascii_lowercase();
    match lower.as_str() {
        "code.exe" => "VS Code".to_string(),
        "chrome.exe" => "Google Chrome".to_string(),
        "msedge.exe" => "Microsoft Edge".to_string(),
        "firefox.exe" => "Firefox".to_string(),
        "brave.exe" => "Brave".to_string(),
        "windowsterminal.exe" | "wt.exe" => "Windows Terminal".to_string(),
        "pwsh.exe" | "powershell.exe" => "PowerShell".to_string(),
        "cmd.exe" => "Command Prompt".to_string(),
        "explorer.exe" => "File Explorer".to_string(),
        "discord.exe" => "Discord".to_string(),
        "slack.exe" => "Slack".to_string(),
        "spotify.exe" => "Spotify".to_string(),
        "vlc.exe" => "VLC".to_string(),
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
    use super::friendly_app_name;

    #[test]
    fn ignores_self_executable() {
        assert!(super::is_ignored_app("screensense.exe"));
        assert!(super::is_ignored_app("wellbeing-widget.exe"));
        assert!(super::is_ignored_app("WELLBEING-WIDGET.EXE"));
        assert!(!super::is_ignored_app("Code.exe"));
    }

    #[test]
    fn maps_known_and_unknown_exes() {
        assert_eq!(friendly_app_name("Code.exe"), "VS Code");
        assert_eq!(friendly_app_name("chrome.exe"), "Google Chrome");
        assert_eq!(friendly_app_name("vlc.exe"), "VLC");
        assert_eq!(friendly_app_name("mytool.exe"), "Mytool");
    }
}
