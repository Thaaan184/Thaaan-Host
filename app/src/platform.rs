//! Cross-platform OS helpers: driver detection, process conflict check, clipboard, dark titlebar, and working-set trim.

use std::path::Path;
use std::process::Command;

#[cfg(all(windows, target_pointer_width = "64"))]
pub const DEFAULT_VST3_DIR: &str = r"C:\Program Files\Common Files\VST3";

#[cfg(all(windows, target_pointer_width = "32"))]
pub const DEFAULT_VST3_DIR: &str = r"C:\Program Files (x86)\Common Files\VST3";

#[cfg(target_os = "linux")]
pub const DEFAULT_VST3_DIR: &str = "/usr/lib/vst3";

#[cfg(windows)]
const VM_CANDIDATES: &[&str] = &[
    r"C:\Program Files (x86)\VB\Voicemeeter\voicemeeterpro_x64.exe",
    r"C:\Program Files (x86)\VB\Voicemeeter\voicemeeterpro.exe",
    r"C:\Program Files (x86)\VB\Voicemeeter\voicemeeter8x64.exe",
    r"C:\Program Files (x86)\VB\Voicemeeter\voicemeeter8.exe",
    r"C:\Program Files (x86)\VB\Voicemeeter\voicemeeter.exe",
];

#[cfg(windows)]
pub fn is_audio_driver_registered() -> bool {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    use winreg::RegKey;
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\ASIO\Voicemeeter Insert Virtual ASIO")
        .is_ok()
        || RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey(r"SOFTWARE\WOW6432Node\ASIO\Voicemeeter Insert Virtual ASIO")
            .is_ok()
}

#[cfg(target_os = "linux")]
pub fn is_audio_driver_registered() -> bool {
    Command::new("pw-link")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[cfg(windows)]
pub fn detect_conflicting_host() -> Option<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    const CONFLICTS: &[(&str, &str)] = &[
        ("light host.exe", "Light Host"),
        ("cantabile.exe", "Cantabile"),
        ("carla.exe", "Carla"),
        ("element.exe", "Element"),
        ("savihost.exe", "SAVIHost"),
        ("liveprofessor.exe", "LiveProfessor"),
    ];
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return None;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = None;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let exe = String::from_utf16_lossy(&entry.szExeFile[..len]).to_ascii_lowercase();
                if let Some(&(_, name)) = CONFLICTS.iter().find(|(p, _)| *p == exe) {
                    found = Some(name.to_string());
                    break;
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        found
    }
}

#[cfg(target_os = "linux")]
pub fn detect_conflicting_host() -> Option<String> {
    None
}

pub fn has_thaaan_amp() -> bool {
    #[cfg(windows)]
    {
        Path::new(DEFAULT_VST3_DIR).join("ThaaanAmp.vst3").exists()
            || Path::new(r"C:\Program Files\Common Files\VST3\ThaaanAmp.vst3").exists()
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from) {
            if home.join(".vst3").join("ThaaanAmp.vst3").exists() {
                return true;
            }
        }
        Path::new(DEFAULT_VST3_DIR).join("ThaaanAmp.vst3").exists()
    }
}

pub fn launch_audio_backend() -> Result<(), String> {
    #[cfg(windows)]
    {
        for exe in VM_CANDIDATES {
            let p = Path::new(exe);
            if p.is_file() {
                Command::new(p)
                    .spawn()
                    .map_err(|e| format!("Failed to start Voicemeeter: {e}"))?;
                return Ok(());
            }
        }
        Err("Voicemeeter executable not found".to_string())
    }
    #[cfg(target_os = "linux")]
    {
        Command::new("qpwgraph")
            .spawn()
            .map(|_| ())
            .map_err(|_| "PipeWire active. Install qpwgraph if you want a visual patchbay.".to_string())
    }
}

pub fn open_vst3_folder() -> Result<(), String> {
    #[cfg(windows)]
    {
        let target = if Path::new(DEFAULT_VST3_DIR).is_dir() {
            DEFAULT_VST3_DIR
        } else {
            r"C:\Program Files\Common Files"
        };
        Command::new("explorer.exe")
            .arg(target)
            .spawn()
            .map_err(|e| format!("Failed to open VST3 folder: {e}"))?;
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        let home_vst3 = std::env::var_os("HOME")
            .map(|h| std::path::PathBuf::from(h).join(".vst3"));
        let target = home_vst3
            .as_deref()
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| Path::new(DEFAULT_VST3_DIR));
        Command::new("xdg-open")
            .arg(target)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open VST3 folder: {e}"))
    }
}

#[cfg(windows)]
pub fn read_clipboard_text() -> Option<String> {
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let mut out = None;
        let handle = GetClipboardData(CF_UNICODETEXT);
        if !handle.is_null() {
            let ptr = GlobalLock(handle) as *const u16;
            if !ptr.is_null() {
                let mut len = 0usize;
                while len < 4096 && *ptr.add(len) != 0 {
                    len += 1;
                }
                let s = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
                out = Some(s.replace(['\r', '\n'], ""));
                let _ = GlobalUnlock(handle);
            }
        }
        let _ = CloseClipboard();
        out
    }
}

#[cfg(target_os = "linux")]
pub fn read_clipboard_text() -> Option<String> {
    for (cmd, args) in [
        ("wl-paste", &["--no-newline"][..]),
        ("xclip", &["-selection", "clipboard", "-o"][..]),
    ] {
        if let Ok(out) = Command::new(cmd).args(args).output() {
            if out.status.success() {
                return Some(String::from_utf8_lossy(&out.stdout).replace(['\r', '\n'], ""));
            }
        }
    }
    None
}

/// Drops unused paged memory right after destroying the UI window when hiding to the tray.
#[cfg(windows)]
pub fn trim_working_set() {
    use windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    unsafe {
        let _ = K32EmptyWorkingSet(GetCurrentProcess());
    }
}

#[cfg(not(windows))]
pub fn trim_working_set() {}

#[cfg(windows)]
pub fn set_titlebar_theme(hwnd: isize, dark: bool) {
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_CAPTION_COLOR: u32 = 35;
    unsafe {
        let dark_val: i32 = if dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd as *mut _,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_val as *const i32 as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        // COLORREF is 0x00BBGGRR: Dark #09090B, Light #F4F5F8
        let caption_color: u32 = if dark { 0x000B_0909 } else { 0x00F8_F5F4 };
        let _ = DwmSetWindowAttribute(
            hwnd as *mut _,
            DWMWA_CAPTION_COLOR,
            &caption_color as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

#[cfg(not(windows))]
pub fn set_titlebar_theme(_hwnd: isize, _dark: bool) {}

/// Single-instance guard. Returns `None` if another instance is already running (focusing it on Windows).
#[cfg(windows)]
pub fn acquire_single_instance() -> Option<*mut std::ffi::c_void> {
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };
    let wide_mutex: Vec<u16> = "Local\\ThaaanHostSingleInstance\0".encode_utf16().collect();
    unsafe {
        let handle = CreateMutexW(std::ptr::null(), 1, wide_mutex.as_ptr());
        if handle.is_null() {
            return None;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let title: Vec<u16> = "Thaaan Host\0".encode_utf16().collect();
            let hwnd = FindWindowW(std::ptr::null(), title.as_ptr());
            if !hwnd.is_null() {
                ShowWindow(hwnd, SW_SHOW);
                ShowWindow(hwnd, SW_RESTORE);
                SetForegroundWindow(hwnd);
            }
            CloseHandle(handle);
            return None;
        }
        Some(handle)
    }
}

#[cfg(not(windows))]
pub fn acquire_single_instance() -> Option<*mut std::ffi::c_void> {
    Some(std::ptr::null_mut())
}

#[cfg(windows)]
pub fn release_single_instance(handle: *mut std::ffi::c_void) {
    if !handle.is_null() {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(handle);
        }
    }
}

#[cfg(not(windows))]
pub fn release_single_instance(_handle: *mut std::ffi::c_void) {}
