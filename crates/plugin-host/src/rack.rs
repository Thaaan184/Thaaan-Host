//! Multi-strip real-time plugin rack with per-strip Auto-Sleep DSP, zero-copy 1-plugin fast path, and JSON persistence.

use crate::editor_window::EditorWindowManager;
use crate::types::{
    default_config_path, HostConfig, HostedPlugin, PluginDescriptor, PluginError, PluginFormat,
    PluginSlotConfig, SavedPluginState, MAX_PROCESS_FRAMES, STRIP_COUNT,
};
use crate::vst2::Vst2Plugin;
use crate::vst3::Vst3Plugin;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use parking_lot::Mutex;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

static NEXT_SLOT_SEQ: AtomicU64 = AtomicU64::new(1);

/// ~`-96.5 dBFS` threshold below which audio is treated as silence for Auto-Sleep DSP.
const SILENCE_THRESHOLD: f32 = 1.5e-5;
const AUTO_SLEEP_SECONDS: f32 = 3.0;

pub struct LoadedSlot {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub format: PluginFormat,
    pub path: String,
    pub bypassed: AtomicBool,
    pub plugin: Arc<Mutex<Box<dyn HostedPlugin>>>,
}

pub struct StripRack {
    pub slots: Vec<Arc<LoadedSlot>>,
}

struct ScratchPair {
    l_a: [f32; MAX_PROCESS_FRAMES],
    r_a: [f32; MAX_PROCESS_FRAMES],
    l_b: [f32; MAX_PROCESS_FRAMES],
    r_b: [f32; MAX_PROCESS_FRAMES],
}

impl ScratchPair {
    fn new() -> Self {
        Self {
            l_a: [0.0; MAX_PROCESS_FRAMES],
            r_a: [0.0; MAX_PROCESS_FRAMES],
            l_b: [0.0; MAX_PROCESS_FRAMES],
            r_b: [0.0; MAX_PROCESS_FRAMES],
        }
    }
}

pub struct AudioRack {
    strips: [Mutex<StripRack>; STRIP_COUNT],
    scratch: [Mutex<ScratchPair>; STRIP_COUNT],
    strip_auto_sleep: [AtomicBool; STRIP_COUNT],
    strip_sleeping: [AtomicBool; STRIP_COUNT],
    strip_silent_samples: [AtomicU32; STRIP_COUNT],
    bypass_all: AtomicBool,
    language: Mutex<Option<String>>,
    theme: Mutex<Option<String>>,
    onboarding_done: AtomicBool,
    custom_scan_dirs: Mutex<Vec<String>>,
    sample_rate: Mutex<f64>,
    config_path: PathBuf,
    editors: EditorWindowManager,
}

pub fn instantiate_plugin(
    format: PluginFormat,
    path: &str,
    sample_rate: f64,
    max_frames: usize,
) -> Result<Box<dyn HostedPlugin>, PluginError> {
    match format {
        PluginFormat::Vst2 => Ok(Box::new(Vst2Plugin::load(path, sample_rate, max_frames)?)),
        PluginFormat::Vst3 => Ok(Box::new(Vst3Plugin::load(path, sample_rate, max_frames)?)),
    }
}

#[inline]
fn buffer_peak(l: &[f32], r: &[f32]) -> f32 {
    let mut peak = 0.0f32;
    for &x in l {
        let a = x.abs();
        if a > peak {
            peak = a;
        }
    }
    for &x in r {
        let a = x.abs();
        if a > peak {
            peak = a;
        }
    }
    peak
}

impl AudioRack {
    pub fn new(config_path: Option<PathBuf>, sample_rate: f64) -> Self {
        let defaults = HostConfig::default();
        Self {
            strips: [
                Mutex::new(StripRack { slots: Vec::new() }),
                Mutex::new(StripRack { slots: Vec::new() }),
                Mutex::new(StripRack { slots: Vec::new() }),
            ],
            scratch: [
                Mutex::new(ScratchPair::new()),
                Mutex::new(ScratchPair::new()),
                Mutex::new(ScratchPair::new()),
            ],
            strip_auto_sleep: [
                AtomicBool::new(defaults.strips[0].auto_sleep),
                AtomicBool::new(defaults.strips[1].auto_sleep),
                AtomicBool::new(defaults.strips[2].auto_sleep),
            ],
            strip_sleeping: [
                AtomicBool::new(false),
                AtomicBool::new(false),
                AtomicBool::new(false),
            ],
            strip_silent_samples: [
                AtomicU32::new(0),
                AtomicU32::new(0),
                AtomicU32::new(0),
            ],
            bypass_all: AtomicBool::new(false),
            language: Mutex::new(defaults.language),
            theme: Mutex::new(defaults.theme),
            onboarding_done: AtomicBool::new(defaults.onboarding_done),
            custom_scan_dirs: Mutex::new(defaults.custom_scan_dirs),
            sample_rate: Mutex::new(sample_rate.max(8_000.0)),
            config_path: config_path.unwrap_or_else(default_config_path),
            editors: EditorWindowManager::new(None),
        }
    }

    pub fn set_on_editor_closed(&self, cb: crate::editor_window::OnEditorClosedCallback) {
        self.editors.set_on_closed(cb);
    }

    pub fn config_path(&self) -> &Path {
        &self.config_path
    }

    pub fn language(&self) -> Option<String> {
        self.language.lock().clone()
    }

    pub fn set_language(&self, lang: Option<String>) {
        *self.language.lock() = lang;
        let _ = self.save_config();
    }

    pub fn theme(&self) -> Option<String> {
        self.theme.lock().clone()
    }

    pub fn set_theme(&self, theme: Option<String>) {
        *self.theme.lock() = theme;
        let _ = self.save_config();
    }

    pub fn onboarding_done(&self) -> bool {
        self.onboarding_done.load(Ordering::Acquire)
    }

    pub fn set_onboarding_done(&self, done: bool) {
        self.onboarding_done.store(done, Ordering::Release);
        let _ = self.save_config();
    }

    pub fn custom_scan_dirs(&self) -> Vec<String> {
        self.custom_scan_dirs.lock().clone()
    }

    pub fn set_custom_scan_dirs(&self, dirs: Vec<String>) {
        *self.custom_scan_dirs.lock() = dirs;
        let _ = self.save_config();
    }

    pub fn bypass_all(&self) -> bool {
        self.bypass_all.load(Ordering::Acquire)
    }

    pub fn set_bypass_all(&self, bypass: bool) {
        self.bypass_all.store(bypass, Ordering::Release);
        let _ = self.save_config();
    }

    pub fn strip_auto_sleep(&self, strip_index: usize) -> bool {
        if strip_index >= STRIP_COUNT {
            return false;
        }
        self.strip_auto_sleep[strip_index].load(Ordering::Acquire)
    }

    pub fn set_strip_auto_sleep(&self, strip_index: usize, enabled: bool) {
        if strip_index >= STRIP_COUNT {
            return;
        }
        self.strip_auto_sleep[strip_index].store(enabled, Ordering::Release);
        if !enabled {
            self.strip_silent_samples[strip_index].store(0, Ordering::Release);
            self.strip_sleeping[strip_index].store(false, Ordering::Release);
        }
        let _ = self.save_config();
    }

    pub fn strip_sleeping_states(&self) -> [bool; STRIP_COUNT] {
        [
            self.strip_sleeping[0].load(Ordering::Relaxed),
            self.strip_sleeping[1].load(Ordering::Relaxed),
            self.strip_sleeping[2].load(Ordering::Relaxed),
        ]
    }

    pub fn add_plugin(
        &self,
        strip_index: usize,
        desc: &PluginDescriptor,
        saved_state: Option<&SavedPluginState>,
        bypassed: bool,
        custom_id: Option<String>,
    ) -> Result<PluginSlotConfig, PluginError> {
        if strip_index >= STRIP_COUNT {
            return Err(PluginError::InitFailed(format!(
                "Strip index out of range: {strip_index}"
            )));
        }
        let sr = *self.sample_rate.lock();
        let mut instance = instantiate_plugin(desc.format, &desc.path, sr, MAX_PROCESS_FRAMES)?;
        if let Some(st) = saved_state {
            let _ = instance.load_state(st);
        }

        let seq = NEXT_SLOT_SEQ.fetch_add(1, Ordering::Relaxed);
        let slot_id = custom_id.unwrap_or_else(|| format!("s{strip_index}-{seq}"));
        let slot_cfg = PluginSlotConfig {
            id: slot_id.clone(),
            name: instance.name().to_string(),
            vendor: instance.vendor().to_string(),
            format: instance.format(),
            path: instance.path().to_string(),
            bypassed,
            state_b64: None,
            controller_state_b64: None,
            params: None,
        };

        let slot = Arc::new(LoadedSlot {
            id: slot_id,
            name: slot_cfg.name.clone(),
            vendor: slot_cfg.vendor.clone(),
            format: slot_cfg.format,
            path: slot_cfg.path.clone(),
            bypassed: AtomicBool::new(bypassed),
            plugin: Arc::new(Mutex::new(instance)),
        });
        self.strips[strip_index].lock().slots.push(slot);
        self.strip_silent_samples[strip_index].store(0, Ordering::Release);
        self.strip_sleeping[strip_index].store(false, Ordering::Release);
        let _ = self.save_config();
        Ok(slot_cfg)
    }

    pub fn remove_plugin(&self, strip_index: usize, slot_id: &str) -> bool {
        if strip_index >= STRIP_COUNT {
            return false;
        }
        self.editors.close_editor(slot_id);
        let mut strip = self.strips[strip_index].lock();
        let before = strip.slots.len();
        strip.slots.retain(|s| s.id != slot_id);
        let removed = strip.slots.len() != before;
        drop(strip);
        if removed {
            let _ = self.save_config();
        }
        removed
    }

    pub fn set_slot_bypass(&self, strip_index: usize, slot_id: &str, bypassed: bool) -> bool {
        if strip_index >= STRIP_COUNT {
            return false;
        }
        let found = {
            let strip = self.strips[strip_index].lock();
            if let Some(slot) = strip.slots.iter().find(|s| s.id == slot_id) {
                slot.bypassed.store(bypassed, Ordering::Release);
                true
            } else {
                false
            }
        };
        if found {
            self.strip_silent_samples[strip_index].store(0, Ordering::Release);
            self.strip_sleeping[strip_index].store(false, Ordering::Release);
            let _ = self.save_config();
        }
        found
    }

    pub fn move_plugin(&self, strip_index: usize, slot_id: &str, delta: i32) -> bool {
        if strip_index >= STRIP_COUNT || delta == 0 {
            return false;
        }
        let moved = {
            let mut strip = self.strips[strip_index].lock();
            let Some(pos) = strip.slots.iter().position(|s| s.id == slot_id) else {
                return false;
            };
            let target = (pos as i32 + delta).clamp(0, strip.slots.len() as i32 - 1) as usize;
            if target != pos {
                let item = strip.slots.remove(pos);
                strip.slots.insert(target, item);
                true
            } else {
                false
            }
        };
        if moved {
            let _ = self.save_config();
        }
        moved
    }

    pub fn open_plugin_editor(&self, strip_index: usize, slot_id: &str) -> Result<(), PluginError> {
        if strip_index >= STRIP_COUNT {
            return Err(PluginError::InitFailed("Invalid strip index".to_string()));
        }
        let (title, plugin) = {
            let strip = self.strips[strip_index].lock();
            let Some(slot) = strip.slots.iter().find(|s| s.id == slot_id) else {
                return Err(PluginError::InitFailed("Plugin slot not found".to_string()));
            };
            (
                format!("Strip {} - {}", strip_index + 1, slot.name),
                slot.plugin.clone(),
            )
        };
        self.editors.open_editor(slot_id.to_string(), title, plugin)
    }

    /// Processes a single strip block using `try_lock()` so the real-time callback never blocks.
    /// Skips DSP completely when `insert_active == false` or when per-strip Auto-Sleep is engaged.
    #[allow(clippy::too_many_arguments)]
    pub fn process_strip(
        &self,
        strip_index: usize,
        sample_rate: f32,
        insert_active: bool,
        in_l: &[f32],
        in_r: &[f32],
        out_l: &mut [f32],
        out_r: &mut [f32],
    ) {
        let frames = in_l
            .len()
            .min(in_r.len())
            .min(out_l.len())
            .min(out_r.len())
            .min(MAX_PROCESS_FRAMES);
        if frames == 0 || strip_index >= STRIP_COUNT {
            return;
        }

        if !insert_active {
            self.strip_sleeping[strip_index].store(true, Ordering::Relaxed);
            out_l[..frames].copy_from_slice(&in_l[..frames]);
            out_r[..frames].copy_from_slice(&in_r[..frames]);
            return;
        }

        if self.bypass_all.load(Ordering::Acquire) {
            self.strip_sleeping[strip_index].store(false, Ordering::Relaxed);
            out_l[..frames].copy_from_slice(&in_l[..frames]);
            out_r[..frames].copy_from_slice(&in_r[..frames]);
            return;
        }

        let Some(strip) = self.strips[strip_index].try_lock() else {
            out_l[..frames].copy_from_slice(&in_l[..frames]);
            out_r[..frames].copy_from_slice(&in_r[..frames]);
            return;
        };

        if strip.slots.is_empty() {
            self.strip_sleeping[strip_index].store(false, Ordering::Relaxed);
            out_l[..frames].copy_from_slice(&in_l[..frames]);
            out_r[..frames].copy_from_slice(&in_r[..frames]);
            return;
        }

        let auto_sleep = self.strip_auto_sleep[strip_index].load(Ordering::Relaxed);
        let in_peak = if auto_sleep {
            buffer_peak(&in_l[..frames], &in_r[..frames])
        } else {
            1.0
        };

        if auto_sleep {
            if in_peak > SILENCE_THRESHOLD {
                self.strip_silent_samples[strip_index].store(0, Ordering::Relaxed);
                self.strip_sleeping[strip_index].store(false, Ordering::Relaxed);
            } else if self.strip_sleeping[strip_index].load(Ordering::Relaxed) {
                out_l[..frames].copy_from_slice(&in_l[..frames]);
                out_r[..frames].copy_from_slice(&in_r[..frames]);
                return;
            }
        }

        // Count active (non-bypassed) slots for zero-copy single-plugin fast path.
        let mut active_count = 0usize;
        let mut single_idx = 0usize;
        for (i, slot) in strip.slots.iter().enumerate() {
            if !slot.bypassed.load(Ordering::Acquire) {
                active_count += 1;
                single_idx = i;
            } else if let Some(mut plugin) = slot.plugin.try_lock() {
                plugin.flush_pending_params();
            }
        }

        if active_count == 0 {
            self.strip_sleeping[strip_index].store(false, Ordering::Relaxed);
            out_l[..frames].copy_from_slice(&in_l[..frames]);
            out_r[..frames].copy_from_slice(&in_r[..frames]);
            return;
        }

        if active_count == 1 {
            if let Some(mut plugin) = strip.slots[single_idx].plugin.try_lock() {
                plugin.process_stereo(
                    &in_l[..frames],
                    &in_r[..frames],
                    &mut out_l[..frames],
                    &mut out_r[..frames],
                );
            } else {
                out_l[..frames].copy_from_slice(&in_l[..frames]);
                out_r[..frames].copy_from_slice(&in_r[..frames]);
                return;
            }
        } else {
            let Some(mut sc) = self.scratch[strip_index].try_lock() else {
                out_l[..frames].copy_from_slice(&in_l[..frames]);
                out_r[..frames].copy_from_slice(&in_r[..frames]);
                return;
            };

            sc.l_a[..frames].copy_from_slice(&in_l[..frames]);
            sc.r_a[..frames].copy_from_slice(&in_r[..frames]);
            let mut read_a = true;

            for slot in &strip.slots {
                if slot.bypassed.load(Ordering::Acquire) {
                    continue;
                }
                let Some(mut plugin) = slot.plugin.try_lock() else {
                    continue;
                };
                let s = &mut *sc;
                if read_a {
                    plugin.process_stereo(
                        &s.l_a[..frames],
                        &s.r_a[..frames],
                        &mut s.l_b[..frames],
                        &mut s.r_b[..frames],
                    );
                } else {
                    plugin.process_stereo(
                        &s.l_b[..frames],
                        &s.r_b[..frames],
                        &mut s.l_a[..frames],
                        &mut s.r_a[..frames],
                    );
                }
                read_a = !read_a;
            }

            if read_a {
                out_l[..frames].copy_from_slice(&sc.l_a[..frames]);
                out_r[..frames].copy_from_slice(&sc.r_a[..frames]);
            } else {
                out_l[..frames].copy_from_slice(&sc.l_b[..frames]);
                out_r[..frames].copy_from_slice(&sc.r_b[..frames]);
            }
        }

        if auto_sleep && in_peak <= SILENCE_THRESHOLD {
            let out_peak = buffer_peak(&out_l[..frames], &out_r[..frames]);
            if out_peak <= SILENCE_THRESHOLD {
                let threshold_samples = (sample_rate.max(8_000.0) * AUTO_SLEEP_SECONDS) as u32;
                let prev = self.strip_silent_samples[strip_index]
                    .fetch_add(frames as u32, Ordering::Relaxed);
                if prev.saturating_add(frames as u32) >= threshold_samples {
                    self.strip_sleeping[strip_index].store(true, Ordering::Relaxed);
                }
            } else {
                // Keep DSP awake while reverb/delay tails are still audible.
                self.strip_silent_samples[strip_index].store(0, Ordering::Relaxed);
            }
        }
    }

    pub fn snapshot_config(&self) -> HostConfig {
        let mut strips = [
            crate::types::StripConfig {
                index: 0,
                auto_sleep: self.strip_auto_sleep[0].load(Ordering::Acquire),
                plugins: Vec::new(),
            },
            crate::types::StripConfig {
                index: 1,
                auto_sleep: self.strip_auto_sleep[1].load(Ordering::Acquire),
                plugins: Vec::new(),
            },
            crate::types::StripConfig {
                index: 2,
                auto_sleep: self.strip_auto_sleep[2].load(Ordering::Acquire),
                plugins: Vec::new(),
            },
        ];

        for (idx, strip_cfg) in strips.iter_mut().enumerate() {
            let strip = self.strips[idx].lock();
            for slot in &strip.slots {
                let saved = slot.plugin.lock().save_state().unwrap_or_default();
                strip_cfg.plugins.push(PluginSlotConfig {
                    id: slot.id.clone(),
                    name: slot.name.clone(),
                    vendor: slot.vendor.clone(),
                    format: slot.format,
                    path: slot.path.clone(),
                    bypassed: slot.bypassed.load(Ordering::Acquire),
                    state_b64: saved.state_bytes.as_deref().map(|b| B64.encode(b)),
                    controller_state_b64: saved
                        .controller_state_bytes
                        .as_deref()
                        .map(|b| B64.encode(b)),
                    params: saved.params,
                });
            }
        }

        HostConfig {
            language: self.language.lock().clone(),
            theme: self.theme.lock().clone(),
            onboarding_done: self.onboarding_done.load(Ordering::Acquire),
            custom_scan_dirs: self.custom_scan_dirs.lock().clone(),
            bypass_all: self.bypass_all.load(Ordering::Acquire),
            strips,
        }
    }

    pub fn snapshot_ui_state(&self) -> HostConfig {
        let mut strips = [
            crate::types::StripConfig {
                index: 0,
                auto_sleep: self.strip_auto_sleep[0].load(Ordering::Acquire),
                plugins: Vec::new(),
            },
            crate::types::StripConfig {
                index: 1,
                auto_sleep: self.strip_auto_sleep[1].load(Ordering::Acquire),
                plugins: Vec::new(),
            },
            crate::types::StripConfig {
                index: 2,
                auto_sleep: self.strip_auto_sleep[2].load(Ordering::Acquire),
                plugins: Vec::new(),
            },
        ];

        for (idx, strip_cfg) in strips.iter_mut().enumerate() {
            let strip = self.strips[idx].lock();
            for slot in &strip.slots {
                strip_cfg.plugins.push(PluginSlotConfig {
                    id: slot.id.clone(),
                    name: slot.name.clone(),
                    vendor: slot.vendor.clone(),
                    format: slot.format,
                    path: slot.path.clone(),
                    bypassed: slot.bypassed.load(Ordering::Acquire),
                    state_b64: None,
                    controller_state_b64: None,
                    params: None,
                });
            }
        }

        HostConfig {
            language: self.language.lock().clone(),
            theme: self.theme.lock().clone(),
            onboarding_done: self.onboarding_done.load(Ordering::Acquire),
            custom_scan_dirs: self.custom_scan_dirs.lock().clone(),
            bypass_all: self.bypass_all.load(Ordering::Acquire),
            strips,
        }
    }

    pub fn save_config(&self) -> Result<(), PluginError> {
        let cfg = self.snapshot_config();
        if let Some(parent) = self.config_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(&cfg)?;
        fs::write(&self.config_path, json)?;
        Ok(())
    }

    pub fn load_config_if_exists(&self) -> Result<Vec<String>, PluginError> {
        let mut warnings = Vec::new();
        if !self.config_path.is_file() {
            return Ok(warnings);
        }
        let text = fs::read_to_string(&self.config_path)?;
        let cfg: HostConfig = serde_json::from_str(&text)?;
        *self.language.lock() = cfg.language;
        *self.theme.lock() = cfg.theme;
        let has_existing_plugins = cfg.strips.iter().any(|s| !s.plugins.is_empty());
        let done = cfg.onboarding_done || has_existing_plugins;
        self.onboarding_done.store(done, Ordering::Release);
        *self.custom_scan_dirs.lock() = cfg.custom_scan_dirs;
        self.bypass_all.store(cfg.bypass_all, Ordering::Release);

        let sr = *self.sample_rate.lock();
        for (idx, strip_cfg) in cfg.strips.iter().enumerate() {
            self.strip_auto_sleep[idx].store(strip_cfg.auto_sleep, Ordering::Release);
            for slot_cfg in &strip_cfg.plugins {
                let state = SavedPluginState {
                    state_bytes: slot_cfg
                        .state_b64
                        .as_deref()
                        .and_then(|s| B64.decode(s).ok()),
                    controller_state_bytes: slot_cfg
                        .controller_state_b64
                        .as_deref()
                        .and_then(|s| B64.decode(s).ok()),
                    params: slot_cfg.params.clone(),
                };
                match instantiate_plugin(
                    slot_cfg.format,
                    &slot_cfg.path,
                    sr,
                    MAX_PROCESS_FRAMES,
                ) {
                    Ok(mut instance) => {
                        let _ = instance.load_state(&state);
                        let slot = Arc::new(LoadedSlot {
                            id: slot_cfg.id.clone(),
                            name: instance.name().to_string(),
                            vendor: instance.vendor().to_string(),
                            format: instance.format(),
                            path: instance.path().to_string(),
                            bypassed: AtomicBool::new(slot_cfg.bypassed),
                            plugin: Arc::new(Mutex::new(instance)),
                        });
                        self.strips[idx].lock().slots.push(slot);
                    }
                    Err(e) => {
                        warnings.push(format!("Strip {}: {e}", idx + 1));
                    }
                }
            }
        }
        Ok(warnings)
    }

    #[cfg(test)]
    pub(crate) fn strips_mut_for_test(&self, strip_index: usize, slot: Arc<LoadedSlot>) {
        self.strips[strip_index].lock().slots.push(slot);
    }

    pub fn shutdown(&self) {
        let _ = self.save_config();
        for idx in 0..STRIP_COUNT {
            let ids: Vec<String> = self.strips[idx]
                .lock()
                .slots
                .iter()
                .map(|s| s.id.clone())
                .collect();
            for id in ids {
                self.editors.close_editor(&id);
            }
        }
    }
}
