//! Cross-platform autostart shortcut management:
//! - Windows: `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup\Thaaan Host.lnk` (`--tray`)
//! - Linux: `~/.config/autostart/thaaan-host.desktop` (`--tray`)

#[cfg(windows)]
mod win_startup {
    use std::ffi::c_void;
    use std::path::{Path, PathBuf};
    use std::ptr;
    use windows_sys::core::GUID;
    use windows_sys::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
    use winreg::RegKey;

    const RUN_KEY_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const RUN_VALUE_NAME: &str = "ThaaanHost";
    const SHORTCUT_NAME: &str = "Thaaan Host.lnk";

    const CLSID_SHELL_LINK: GUID = GUID {
        data1: 0x0002_1401,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    const IID_ISHELL_LINK_W: GUID = GUID {
        data1: 0x0002_14F9,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    const IID_IPERSIST_FILE: GUID = GUID {
        data1: 0x0000_010B,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };

    #[inline]
    unsafe fn vtbl_fn<T: Copy>(obj: *mut c_void, index: usize) -> T {
        let vtbl = *(obj as *const *const *const c_void);
        let slot = *vtbl.add(index);
        std::mem::transmute_copy(&slot)
    }

    unsafe fn com_release(obj: *mut c_void) {
        if !obj.is_null() {
            let release: unsafe extern "system" fn(*mut c_void) -> u32 = vtbl_fn(obj, 2);
            release(obj);
        }
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn startup_lnk_path() -> PathBuf {
        let appdata = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        appdata
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup")
            .join(SHORTCUT_NAME)
    }

    fn legacy_run_key_exists() -> bool {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let Ok(key) = hkcu.open_subkey_with_flags(RUN_KEY_PATH, KEY_READ) else {
            return false;
        };
        key.get_value::<String, _>(RUN_VALUE_NAME)
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false)
    }

    fn remove_legacy_run_key() {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(key) = hkcu.open_subkey_with_flags(RUN_KEY_PATH, KEY_READ | KEY_WRITE) {
            let _ = key.delete_value(RUN_VALUE_NAME);
        }
    }

    pub fn create_startup_shortcut(
        lnk_path: &Path,
        exe_path: &Path,
        args: &str,
        work_dir: &Path,
        description: &str,
    ) -> Result<(), String> {
        if let Some(parent) = lnk_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create Startup folder: {e}"))?;
        }
        unsafe {
            let hr_com = CoInitializeEx(ptr::null_mut(), COINIT_APARTMENTTHREADED as u32);
            let com_ok = hr_com >= 0;
            let result = (|| -> Result<(), String> {
                let mut shell_link: *mut c_void = ptr::null_mut();
                let hr = CoCreateInstance(
                    &CLSID_SHELL_LINK,
                    ptr::null_mut(),
                    CLSCTX_INPROC_SERVER,
                    &IID_ISHELL_LINK_W,
                    &mut shell_link,
                );
                if hr < 0 || shell_link.is_null() {
                    return Err(format!("CoCreateInstance(IShellLinkW) failed: 0x{hr:08X}"));
                }

                let set_path: unsafe extern "system" fn(*mut c_void, *const u16) -> i32 =
                    vtbl_fn(shell_link, 20);
                let set_args: unsafe extern "system" fn(*mut c_void, *const u16) -> i32 =
                    vtbl_fn(shell_link, 11);
                let set_workdir: unsafe extern "system" fn(*mut c_void, *const u16) -> i32 =
                    vtbl_fn(shell_link, 9);
                let set_desc: unsafe extern "system" fn(*mut c_void, *const u16) -> i32 =
                    vtbl_fn(shell_link, 7);
                let set_icon: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32 =
                    vtbl_fn(shell_link, 17);

                let exe_w = to_wide(&exe_path.to_string_lossy());
                let args_w = to_wide(args);
                let dir_w = to_wide(&work_dir.to_string_lossy());
                let desc_w = to_wide(description);

                let hr_p = set_path(shell_link, exe_w.as_ptr());
                if hr_p < 0 {
                    com_release(shell_link);
                    return Err(format!("SetPath failed: 0x{hr_p:08X}"));
                }
                let _ = set_args(shell_link, args_w.as_ptr());
                let _ = set_workdir(shell_link, dir_w.as_ptr());
                let _ = set_desc(shell_link, desc_w.as_ptr());
                let _ = set_icon(shell_link, exe_w.as_ptr(), 0);

                let qi: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32 =
                    vtbl_fn(shell_link, 0);
                let mut persist_file: *mut c_void = ptr::null_mut();
                let hr_qi = qi(shell_link, &IID_IPERSIST_FILE, &mut persist_file);
                if hr_qi < 0 || persist_file.is_null() {
                    com_release(shell_link);
                    return Err(format!("QI(IPersistFile) failed: 0x{hr_qi:08X}"));
                }

                let save: unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32 =
                    vtbl_fn(persist_file, 6);
                let lnk_w = to_wide(&lnk_path.to_string_lossy());
                let hr_save = save(persist_file, lnk_w.as_ptr(), 1);
                com_release(persist_file);
                com_release(shell_link);

                if hr_save < 0 {
                    return Err(format!("IPersistFile::Save failed: 0x{hr_save:08X}"));
                }
                Ok(())
            })();
            if com_ok {
                CoUninitialize();
            }
            result
        }
    }

    pub fn is_autostart_enabled() -> bool {
        startup_lnk_path().is_file()
    }

    pub fn set_autostart_enabled(enabled: bool) -> Result<bool, String> {
        remove_legacy_run_key();
        let lnk = startup_lnk_path();
        if enabled {
            let exe = std::env::current_exe()
                .map_err(|e| format!("Failed to read executable path: {e}"))?;
            let work_dir = exe.parent().unwrap_or_else(|| Path::new("."));
            create_startup_shortcut(
                &lnk,
                &exe,
                "--tray",
                work_dir,
                "Thaaan Host (Voicemeeter Insert Rack)",
            )?;
        } else if lnk.exists() {
            std::fs::remove_file(&lnk)
                .map_err(|e| format!("Failed to remove startup shortcut: {e}"))?;
        }
        Ok(is_autostart_enabled())
    }

    pub fn migrate_legacy_run_key() {
        if legacy_run_key_exists() && !is_autostart_enabled() {
            let _ = set_autostart_enabled(true);
        } else if legacy_run_key_exists() && is_autostart_enabled() {
            remove_legacy_run_key();
        }
    }
}

#[cfg(windows)]
pub use win_startup::{is_autostart_enabled, migrate_legacy_run_key, set_autostart_enabled};

#[cfg(target_os = "linux")]
mod linux_startup {
    use std::path::PathBuf;

    fn desktop_path() -> PathBuf {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join(".config")
            });
        base.join("autostart").join("thaaan-host.desktop")
    }

    pub fn is_autostart_enabled() -> bool {
        desktop_path().is_file()
    }

    pub fn set_autostart_enabled(enabled: bool) -> Result<bool, String> {
        let p = desktop_path();
        if enabled {
            if let Some(parent) = p.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let content = format!(
                "[Desktop Entry]\nType=Application\nName=Thaaan Host\nExec=\"{}\" --tray\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
                exe.display()
            );
            std::fs::write(&p, content).map_err(|e| e.to_string())?;
        } else if p.exists() {
            std::fs::remove_file(&p).map_err(|e| e.to_string())?;
        }
        Ok(is_autostart_enabled())
    }

    pub fn migrate_legacy_run_key() {}
}

#[cfg(target_os = "linux")]
pub use linux_startup::{is_autostart_enabled, migrate_legacy_run_key, set_autostart_enabled};

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn creates_and_removes_temp_lnk_shortcut() {
        let tmp_lnk = std::env::temp_dir().join("thaaan_host_test_shortcut.lnk");
        let _ = std::fs::remove_file(&tmp_lnk);
        let exe = std::env::current_exe().unwrap();
        let dir = exe.parent().unwrap();
        win_startup::create_startup_shortcut(&tmp_lnk, &exe, "--tray", dir, "Thaaan Host Test")
            .unwrap();
        let meta = std::fs::metadata(&tmp_lnk).expect(".lnk file should exist");
        assert!(meta.len() > 100);
        let _ = std::fs::remove_file(&tmp_lnk);
    }
}
