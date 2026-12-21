use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use thiserror::Error;

#[cfg(windows)]
pub type NativeWindowHandle = windows_sys::Win32::Foundation::HWND;
#[cfg(not(windows))]
pub type NativeWindowHandle = *mut std::ffi::c_void;

pub const STRIP_COUNT: usize = 3;
pub const MAX_PROCESS_FRAMES: usize = 4096;

#[derive(Debug, Error)]
pub enum PluginError {
    #[error("Failed to load plugin library `{path}`: {msg}")]
    LoadLibrary { path: String, msg: String },
    #[error("Entry point symbol not found in `{0}`")]
    MissingEntryPoint(String),
    #[error("Invalid plugin or initialization failed: {0}")]
    InitFailed(String),
    #[error("Plugin has no graphical editor")]
    NoEditor,
    #[error("Failed to save/load plugin state: {0}")]
    StateError(String),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Invalid config format: {0}")]
    Config(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum PluginFormat {
    Vst2,
    Vst3,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginDescriptor {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub format: PluginFormat,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginSlotConfig {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub format: PluginFormat,
    pub path: String,
    pub bypassed: bool,
    /// Optional base64-encoded VST2 chunk / VST3 component state.
    #[serde(default)]
    pub state_b64: Option<String>,
    /// Optional base64-encoded VST3 controller state (separate from component state).
    #[serde(default)]
    pub controller_state_b64: Option<String>,
    /// Optional VST2 float parameter snapshot (when plugin has no chunk state).
    #[serde(default)]
    pub params: Option<Vec<f32>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StripConfig {
    pub index: usize,
    #[serde(default)]
    pub auto_sleep: bool,
    pub plugins: Vec<PluginSlotConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostConfig {
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub onboarding_done: bool,
    #[serde(default)]
    pub custom_scan_dirs: Vec<String>,
    #[serde(default)]
    pub bypass_all: bool,
    pub strips: [StripConfig; STRIP_COUNT],
}

impl Default for HostConfig {
    fn default() -> Self {
        Self {
            language: None,
            theme: None,
            onboarding_done: false,
            custom_scan_dirs: Vec::new(),
            bypass_all: false,
            strips: [
                StripConfig {
                    index: 0,
                    auto_sleep: false, // Mic strip always-on by default
                    plugins: Vec::new(),
                },
                StripConfig {
                    index: 1,
                    auto_sleep: true,
                    plugins: Vec::new(),
                },
                StripConfig {
                    index: 2,
                    auto_sleep: true,
                    plugins: Vec::new(),
                },
            ],
        }
    }
}

pub fn default_config_path() -> PathBuf {
    #[cfg(windows)]
    {
        let appdata = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        appdata.join("ThaaanHost").join("config.json")
    }
    #[cfg(not(windows))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            return PathBuf::from(xdg).join("thaaan-host").join("config.json");
        }
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        home.join(".config").join("thaaan-host").join("config.json")
    }
}

#[derive(Debug, Clone, Default)]
pub struct SavedPluginState {
    pub state_bytes: Option<Vec<u8>>,
    pub controller_state_bytes: Option<Vec<u8>>,
    pub params: Option<Vec<f32>>,
}

/// Abstract audio plugin instance hosted inside a rack strip.
pub trait HostedPlugin: Send {
    fn format(&self) -> PluginFormat;
    fn name(&self) -> &str;
    fn vendor(&self) -> &str;
    fn path(&self) -> &str;
    fn has_editor(&self) -> bool;

    /// Configures sample rate and maximum block size (called outside audio callback).
    fn prepare(&mut self, sample_rate: f64, max_frames: usize);

    /// Processes stereo audio from `in_l`/`in_r` into `out_l`/`out_r`.
    /// Must NOT allocate or block.
    fn process_stereo(
        &mut self,
        in_l: &[f32],
        in_r: &[f32],
        out_l: &mut [f32],
        out_r: &mut [f32],
    );

    /// Delivers any queued GUI parameter edits when audio is bypassed or before saving state.
    fn flush_pending_params(&mut self) {}

    fn save_state(&mut self) -> Result<SavedPluginState, PluginError>;
    fn load_state(&mut self, state: &SavedPluginState) -> Result<(), PluginError>;

    /// Returns editor dimensions `(width, height)` in pixels.
    fn editor_size(&mut self) -> Option<(i32, i32)>;

    /// Attaches the plugin editor view to a parent native window handle on the GUI thread.
    ///
    /// # Safety
    /// `hwnd` must be a valid window handle owned by the calling GUI thread.
    unsafe fn open_editor(&mut self, hwnd: NativeWindowHandle) -> Result<(i32, i32), PluginError>;

    /// Called periodically from the GUI thread timer (used by VST2 `effEditIdle`).
    unsafe fn editor_idle(&mut self) {}

    /// Detaches the plugin editor view before destroying the window.
    ///
    /// # Safety
    /// Must be called on the same GUI thread that called `open_editor`.
    unsafe fn close_editor(&mut self);
}
