//! Cross-platform mixer bridge:
//! - Windows (x64/x86): `VoicemeeterRemote64.dll` / `VoicemeeterRemote.dll`
//! - Linux: PipeWire `pw-link` graph adapter

use serde::Serialize;
use thiserror::Error;

pub const VM_STRIP_COUNT: usize = 3;

#[cfg(all(windows, target_pointer_width = "64"))]
pub const DEFAULT_VM_DLL: &str = r"C:\Program Files (x86)\VB\Voicemeeter\VoicemeeterRemote64.dll";

#[cfg(all(windows, target_pointer_width = "32"))]
pub const DEFAULT_VM_DLL: &str = r"C:\Program Files (x86)\VB\Voicemeeter\VoicemeeterRemote.dll";

#[cfg(not(windows))]
pub const DEFAULT_VM_DLL: &str = "pipewire";

#[derive(Debug, Error)]
pub enum VmError {
    #[error("VoicemeeterRemote DLL not found at `{0}`")]
    DllNotFound(String),
    #[error("Failed to load VoicemeeterRemote DLL: {0}")]
    LoadFailed(String),
    #[error("Symbol `{0}` missing in VoicemeeterRemote DLL")]
    MissingSymbol(&'static str),
    #[error("Voicemeeter is not connected (code={0})")]
    NotConnected(i32),
    #[error("Failed to read/write parameter `{param}` (code={code})")]
    ParamFailed { param: String, code: i32 },
    #[error("{0}")]
    UnsupportedVersion(String),
}

#[derive(Debug, Clone, Serialize)]
pub struct VmStripState {
    pub index: usize,
    pub label: String,
    pub device_name: String,
    pub insert_on: bool,
    pub mono: bool,
    pub mute: bool,
    pub a1: bool,
    pub b1: bool,
    pub gain_db: f32,
}

impl VmStripState {
    pub fn placeholder(index: usize) -> Self {
        Self {
            index,
            label: format!("Input {}", index + 1),
            device_name: String::new(),
            insert_on: false,
            mono: false,
            mute: false,
            a1: false,
            b1: false,
            gain_db: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct VmStatusSnapshot {
    pub connected: bool,
    pub vm_type: String,
    pub error: Option<String>,
    pub strips: [VmStripState; VM_STRIP_COUNT],
}

impl Default for VmStatusSnapshot {
    fn default() -> Self {
        Self {
            connected: false,
            vm_type: String::new(),
            error: None,
            strips: [
                VmStripState::placeholder(0),
                VmStripState::placeholder(1),
                VmStripState::placeholder(2),
            ],
        }
    }
}

#[cfg(windows)]
mod win_vm {
    use super::*;
    use libloading::Library;
    use std::ffi::{c_char, CString};
    use std::path::Path;

    type FnLogin = unsafe extern "C" fn() -> i32;
    type FnLogout = unsafe extern "C" fn() -> i32;
    type FnIsDirty = unsafe extern "C" fn() -> i32;
    type FnGetType = unsafe extern "C" fn(*mut i32) -> i32;
    type FnGetFloat = unsafe extern "C" fn(*const c_char, *mut f32) -> i32;
    type FnSetFloat = unsafe extern "C" fn(*const c_char, f32) -> i32;
    type FnGetStringA = unsafe extern "C" fn(*const c_char, *mut c_char) -> i32;

    const PATCH_INS_PARAMS: [&[u8]; 6] = [
        b"Patch.Insert[0]\0",
        b"Patch.Insert[1]\0",
        b"Patch.Insert[2]\0",
        b"Patch.Insert[3]\0",
        b"Patch.Insert[4]\0",
        b"Patch.Insert[5]\0",
    ];

    struct VmApi {
        _lib: Library,
        login: FnLogin,
        logout: FnLogout,
        is_dirty: FnIsDirty,
        get_type: FnGetType,
        get_float: FnGetFloat,
        set_float: FnSetFloat,
        get_string_a: FnGetStringA,
    }

    // SAFETY: Access is always serialized behind a Mutex in the caller.
    unsafe impl Send for VmApi {}

    pub struct VmBridge {
        dll_path: String,
        api: Option<VmApi>,
        logged_in: bool,
    }

    impl Default for VmBridge {
        fn default() -> Self {
            Self::new(DEFAULT_VM_DLL)
        }
    }

    impl VmBridge {
        pub fn new(dll_path: impl Into<String>) -> Self {
            Self {
                dll_path: dll_path.into(),
                api: None,
                logged_in: false,
            }
        }

        fn ensure_loaded(&mut self) -> Result<(), VmError> {
            if self.api.is_some() {
                return Ok(());
            }
            if !Path::new(&self.dll_path).is_file() {
                return Err(VmError::DllNotFound(self.dll_path.clone()));
            }
            unsafe {
                let lib =
                    Library::new(&self.dll_path).map_err(|e| VmError::LoadFailed(e.to_string()))?;
                let load_sym = |name: &'static str| -> Result<*const (), VmError> {
                    let mut bytes = name.as_bytes().to_vec();
                    bytes.push(0);
                    lib.get::<*const ()>(&bytes)
                        .map(|s| *s)
                        .map_err(|_| VmError::MissingSymbol(name))
                };
                let login: FnLogin = std::mem::transmute(load_sym("VBVMR_Login")?);
                let logout: FnLogout = std::mem::transmute(load_sym("VBVMR_Logout")?);
                let is_dirty: FnIsDirty = std::mem::transmute(load_sym("VBVMR_IsParametersDirty")?);
                let get_type: FnGetType = std::mem::transmute(load_sym("VBVMR_GetVoicemeeterType")?);
                let get_float: FnGetFloat = std::mem::transmute(load_sym("VBVMR_GetParameterFloat")?);
                let set_float: FnSetFloat = std::mem::transmute(load_sym("VBVMR_SetParameterFloat")?);
                let get_string_a: FnGetStringA =
                    std::mem::transmute(load_sym("VBVMR_GetParameterStringA")?);

                self.api = Some(VmApi {
                    _lib: lib,
                    login,
                    logout,
                    is_dirty,
                    get_type,
                    get_float,
                    set_float,
                    get_string_a,
                });
            }
            Ok(())
        }

        pub fn is_dll_installed(&self) -> bool {
            Path::new(&self.dll_path).is_file()
        }

        pub fn try_connect(&mut self) -> Result<(), VmError> {
            self.ensure_loaded()?;
            let api = self.api.as_ref().unwrap();
            if !self.logged_in {
                let rc = unsafe { (api.login)() };
                if rc == 0 {
                    self.logged_in = true;
                    return Ok(());
                } else if rc == 1 {
                    self.logged_in = true;
                    return Err(VmError::NotConnected(rc));
                } else {
                    return Err(VmError::NotConnected(rc));
                }
            }
            Ok(())
        }

        fn get_float(&self, name: &str) -> Result<f32, VmError> {
            let api = self.api.as_ref().ok_or(VmError::NotConnected(-1))?;
            let c = CString::new(name).map_err(|_| VmError::ParamFailed {
                param: name.to_string(),
                code: -1,
            })?;
            let mut val = 0.0f32;
            let rc = unsafe { (api.get_float)(c.as_ptr(), &mut val) };
            if rc == 0 {
                Ok(val)
            } else {
                Err(VmError::ParamFailed {
                    param: name.to_string(),
                    code: rc,
                })
            }
        }

        fn set_float(&self, name: &str, value: f32) -> Result<(), VmError> {
            let api = self.api.as_ref().ok_or(VmError::NotConnected(-1))?;
            let c = CString::new(name).map_err(|_| VmError::ParamFailed {
                param: name.to_string(),
                code: -1,
            })?;
            let rc = unsafe { (api.set_float)(c.as_ptr(), value) };
            if rc == 0 {
                Ok(())
            } else {
                Err(VmError::ParamFailed {
                    param: name.to_string(),
                    code: rc,
                })
            }
        }

        fn get_string(&self, name: &str) -> String {
            let Some(api) = self.api.as_ref() else {
                return String::new();
            };
            let Ok(c) = CString::new(name) else {
                return String::new();
            };
            let mut buf = [0u8; 512];
            let rc = unsafe { (api.get_string_a)(c.as_ptr(), buf.as_mut_ptr() as *mut c_char) };
            if rc != 0 {
                return String::new();
            }
            let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
            String::from_utf8_lossy(&buf[..end]).trim().to_string()
        }

        /// Zero-allocation tray watchdog poll returning `(connected, insert_mask_bits, vm_type_code)`.
        pub fn poll_lightweight(&mut self) -> (bool, u8, i32) {
            if self.try_connect().is_err() {
                return (false, 0, 0);
            }
            let api = self.api.as_ref().unwrap();
            let _ = unsafe { (api.is_dirty)() };
            let mut vm_type_code = 0i32;
            if unsafe { (api.get_type)(&mut vm_type_code) } != 0 {
                return (false, 0, 0);
            }
            let mut mask = 0u8;
            for i in 0..VM_STRIP_COUNT {
                let mut l = 0.0f32;
                let mut r = 0.0f32;
                unsafe {
                    let _ = (api.get_float)(PATCH_INS_PARAMS[i * 2].as_ptr() as *const c_char, &mut l);
                    let _ = (api.get_float)(
                        PATCH_INS_PARAMS[i * 2 + 1].as_ptr() as *const c_char,
                        &mut r,
                    );
                }
                if l > 0.5 && r > 0.5 {
                    mask |= 1 << i;
                }
            }
            (true, mask, vm_type_code)
        }

        pub fn poll_snapshot(&mut self) -> VmStatusSnapshot {
            let mut snap = VmStatusSnapshot::default();
            if let Err(e) = self.try_connect() {
                snap.error = Some(e.to_string());
                return snap;
            }
            let api = self.api.as_ref().unwrap();
            let _ = unsafe { (api.is_dirty)() };

            let mut vm_type_code = 0i32;
            let rc = unsafe { (api.get_type)(&mut vm_type_code) };
            if rc != 0 {
                snap.error = Some("Voicemeeter is not running".to_string());
                return snap;
            }

            snap.connected = true;
            snap.vm_type = match vm_type_code {
                1 => "Standard",
                2 => "Banana",
                3 => "Potato",
                _ => "Voicemeeter",
            }
            .to_string();

            for i in 0..VM_STRIP_COUNT {
                let label_raw = self.get_string(&format!("Strip[{i}].Label"));
                let label = if label_raw.is_empty() {
                    format!("Input {}", i + 1)
                } else {
                    label_raw
                };
                let dev_raw = self.get_string(&format!("Strip[{i}].device.name"));
                let device_name = if dev_raw == "-" { String::new() } else { dev_raw };
                let ins_l = self.get_float(&format!("Patch.Insert[{}]", i * 2)).unwrap_or(0.0);
                let ins_r = self
                    .get_float(&format!("Patch.Insert[{}]", i * 2 + 1))
                    .unwrap_or(0.0);
                snap.strips[i] = VmStripState {
                    index: i,
                    label,
                    device_name,
                    insert_on: ins_l > 0.5 && ins_r > 0.5,
                    mono: self.get_float(&format!("Strip[{i}].Mono")).unwrap_or(0.0) > 0.5,
                    mute: self.get_float(&format!("Strip[{i}].Mute")).unwrap_or(0.0) > 0.5,
                    a1: self.get_float(&format!("Strip[{i}].A1")).unwrap_or(0.0) > 0.5,
                    b1: self.get_float(&format!("Strip[{i}].B1")).unwrap_or(0.0) > 0.5,
                    gain_db: self.get_float(&format!("Strip[{i}].Gain")).unwrap_or(0.0),
                };
            }
            snap
        }

        pub fn set_strip_insert(&mut self, strip_index: usize, on: bool) -> Result<(), VmError> {
            if strip_index >= VM_STRIP_COUNT {
                return Err(VmError::ParamFailed {
                    param: format!("Patch.Insert[{strip_index}]"),
                    code: -1,
                });
            }
            self.try_connect()?;
            let val = if on { 1.0 } else { 0.0 };
            self.set_float(&format!("Patch.Insert[{}]", strip_index * 2), val)?;
            self.set_float(&format!("Patch.Insert[{}]", strip_index * 2 + 1), val)?;
            Ok(())
        }

        /// Updates ONLY `Patch.Insert[0..5]` lines without touching EQ, Gain, Comp, Gate, Mono, Mute, or bus routing.
        pub fn set_patch_inserts_only(
            &mut self,
            desired: [bool; VM_STRIP_COUNT],
        ) -> Result<[bool; VM_STRIP_COUNT], VmError> {
            self.try_connect()?;
            let api = self.api.as_ref().unwrap();
            let mut vm_type_code = 0i32;
            let rc = unsafe { (api.get_type)(&mut vm_type_code) };
            if rc != 0 {
                return Err(VmError::NotConnected(rc));
            }
            if vm_type_code == 1 {
                return Err(VmError::UnsupportedVersion(
                    "Voicemeeter Standard does not include Insert Virtual ASIO. Install Voicemeeter Banana or Potato.".to_string(),
                ));
            }

            for (i, &on) in desired.iter().enumerate() {
                let val = if on { 1.0 } else { 0.0 };
                self.set_float(&format!("Patch.Insert[{}]", i * 2), val)?;
                self.set_float(&format!("Patch.Insert[{}]", i * 2 + 1), val)?;
            }

            std::thread::sleep(std::time::Duration::from_millis(50));
            let mut actual = [false; VM_STRIP_COUNT];
            for attempt in 0..6 {
                let api = self.api.as_ref().unwrap();
                let _ = unsafe { (api.is_dirty)() };
                for (i, slot) in actual.iter_mut().enumerate() {
                    let l = self.get_float(&format!("Patch.Insert[{}]", i * 2)).unwrap_or(0.0);
                    let r = self
                        .get_float(&format!("Patch.Insert[{}]", i * 2 + 1))
                        .unwrap_or(0.0);
                    *slot = l > 0.5 && r > 0.5;
                }
                if actual == desired || attempt == 5 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
            Ok(actual)
        }

        pub fn set_strip_toggle(
            &mut self,
            strip_index: usize,
            field: &str,
            on: bool,
        ) -> Result<(), VmError> {
            if strip_index >= VM_STRIP_COUNT {
                return Err(VmError::ParamFailed {
                    param: format!("Strip[{strip_index}].{field}"),
                    code: -1,
                });
            }
            match field {
                "insert" => self.set_strip_insert(strip_index, on),
                "mono" | "Mono" => {
                    self.try_connect()?;
                    self.set_float(&format!("Strip[{strip_index}].Mono"), if on { 1.0 } else { 0.0 })
                }
                "mute" | "Mute" => {
                    self.try_connect()?;
                    self.set_float(&format!("Strip[{strip_index}].Mute"), if on { 1.0 } else { 0.0 })
                }
                "a1" | "A1" => {
                    self.try_connect()?;
                    self.set_float(&format!("Strip[{strip_index}].A1"), if on { 1.0 } else { 0.0 })
                }
                "b1" | "B1" => {
                    self.try_connect()?;
                    self.set_float(&format!("Strip[{strip_index}].B1"), if on { 1.0 } else { 0.0 })
                }
                other => Err(VmError::ParamFailed {
                    param: other.to_string(),
                    code: -2,
                }),
            }
        }

        pub fn set_strip_gain(&mut self, strip_index: usize, gain_db: f32) -> Result<(), VmError> {
            if strip_index >= VM_STRIP_COUNT {
                return Err(VmError::ParamFailed {
                    param: format!("Strip[{strip_index}].Gain"),
                    code: -1,
                });
            }
            self.try_connect()?;
            self.set_float(&format!("Strip[{strip_index}].Gain"), gain_db.clamp(-60.0, 12.0))
        }
    }

    impl Drop for VmBridge {
        fn drop(&mut self) {
            if self.logged_in {
                if let Some(api) = self.api.as_ref() {
                    let _ = unsafe { (api.logout)() };
                }
                self.logged_in = false;
            }
        }
    }
}

#[cfg(windows)]
pub use win_vm::VmBridge;

#[cfg(target_os = "linux")]
mod linux_pw;
#[cfg(target_os = "linux")]
pub use linux_pw::VmBridge;

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn missing_dll_returns_disconnected_gracefully() {
        let mut vm = VmBridge::new(r"C:\nonexistent\VoicemeeterRemote64.dll");
        let snap = vm.poll_snapshot();
        assert!(!snap.connected);
        assert!(snap.error.is_some());
        assert_eq!(snap.strips[0].label, "Input 1");
    }

    #[cfg(windows)]
    #[test]
    fn set_patch_inserts_missing_dll_returns_err() {
        let mut vm = VmBridge::new(r"C:\nonexistent\VoicemeeterRemote64.dll");
        let err = vm.set_patch_inserts_only([true, false, false]).unwrap_err();
        assert!(matches!(err, VmError::DllNotFound(_)));
    }

    #[test]
    fn live_readonly_poll_does_not_panic() {
        let mut vm = VmBridge::default();
        let snap = vm.poll_snapshot();
        if snap.connected {
            assert!(!snap.vm_type.is_empty());
            let (conn, _mask, code) = vm.poll_lightweight();
            assert!(conn);
            assert!(code > 0);
        }
    }
}
