//! Linux PipeWire adapter using `pw-link` to detect hardware capture nodes and route inserts.

use super::{VmError, VmStatusSnapshot, VmStripState, VM_STRIP_COUNT};
use std::process::Command;

pub struct VmBridge {
    insert_state: [bool; VM_STRIP_COUNT],
    cached_sources: Vec<(String, String)>, // (node_prefix, display_name)
}

impl Default for VmBridge {
    fn default() -> Self {
        Self::new("pipewire")
    }
}

impl VmBridge {
    pub fn new(_path: impl Into<String>) -> Self {
        Self {
            insert_state: [true, true, false],
            cached_sources: Vec::new(),
        }
    }

    pub fn is_dll_installed(&self) -> bool {
        Command::new("pw-link")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    pub fn try_connect(&mut self) -> Result<(), VmError> {
        if self.is_dll_installed() {
            Ok(())
        } else {
            Err(VmError::NotConnected(-1))
        }
    }

    fn list_capture_pairs() -> Vec<(String, String)> {
        let Ok(out) = Command::new("pw-link").arg("-o").output() else {
            return Vec::new();
        };
        if !out.status.success() {
            return Vec::new();
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut seen = Vec::<String>::new();
        let mut pairs = Vec::new();
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("ThaaanHost:") || trimmed.is_empty() {
                continue;
            }
            if !trimmed.contains("capture") && !trimmed.contains("alsa_input") {
                continue;
            }
            if let Some((node, _port)) = trimmed.split_once(':') {
                if !seen.iter().any(|s| s == node) {
                    seen.push(node.to_string());
                    let label = node
                        .split('.')
                        .last()
                        .unwrap_or(node)
                        .replace('_', " ");
                    pairs.push((node.to_string(), label));
                }
            }
            if pairs.len() >= VM_STRIP_COUNT {
                break;
            }
        }
        pairs
    }

    pub fn poll_lightweight(&mut self) -> (bool, u8, i32) {
        let ok = self.is_dll_installed();
        if !ok {
            return (false, 0, 0);
        }
        let mut mask = 0u8;
        for i in 0..VM_STRIP_COUNT {
            if self.insert_state[i] {
                mask |= 1 << i;
            }
        }
        (true, mask, 2)
    }

    pub fn poll_snapshot(&mut self) -> VmStatusSnapshot {
        let mut snap = VmStatusSnapshot::default();
        if !self.is_dll_installed() {
            snap.error = Some("PipeWire (pw-link) not found".to_string());
            return snap;
        }
        snap.connected = true;
        snap.vm_type = "PipeWire".to_string();
        self.cached_sources = Self::list_capture_pairs();

        for i in 0..VM_STRIP_COUNT {
            let (dev, lbl) = self
                .cached_sources
                .get(i)
                .cloned()
                .unwrap_or_else(|| (String::new(), format!("Input {}", i + 1)));
            snap.strips[i] = VmStripState {
                index: i,
                label: lbl,
                device_name: dev,
                insert_on: self.insert_state[i],
                mono: false,
                mute: false,
                a1: true,
                b1: true,
                gain_db: 0.0,
            };
        }
        snap
    }

    pub fn set_strip_insert(&mut self, strip_index: usize, on: bool) -> Result<(), VmError> {
        if strip_index >= VM_STRIP_COUNT {
            return Err(VmError::ParamFailed {
                param: format!("insert[{strip_index}]"),
                code: -1,
            });
        }
        self.insert_state[strip_index] = on;
        let _ = self.apply_pw_links(strip_index, on);
        Ok(())
    }

    fn apply_pw_links(&self, strip_index: usize, on: bool) -> Result<(), VmError> {
        let Some((node, _)) = self.cached_sources.get(strip_index) else {
            return Ok(());
        };
        let flag = if on { "" } else { "-d" };
        for (side_pw, side_th) in [("FL", "L"), ("FR", "R")] {
            let src = format!("{node}:capture_{side_pw}");
            let dst = format!("ThaaanHost:strip{}_in_{side_th}", strip_index + 1);
            let mut cmd = Command::new("pw-link");
            if !flag.is_empty() {
                cmd.arg(flag);
            }
            let _ = cmd.arg(&src).arg(&dst).output();
        }
        Ok(())
    }

    pub fn set_patch_inserts_only(
        &mut self,
        desired: [bool; VM_STRIP_COUNT],
    ) -> Result<[bool; VM_STRIP_COUNT], VmError> {
        self.try_connect()?;
        self.cached_sources = Self::list_capture_pairs();
        for (i, &on) in desired.iter().enumerate() {
            self.insert_state[i] = on;
            let _ = self.apply_pw_links(i, on);
        }
        Ok(self.insert_state)
    }

    pub fn set_strip_toggle(
        &mut self,
        strip_index: usize,
        field: &str,
        on: bool,
    ) -> Result<(), VmError> {
        if field.eq_ignore_ascii_case("insert") {
            self.set_strip_insert(strip_index, on)
        } else {
            Ok(())
        }
    }

    pub fn set_strip_gain(&mut self, _strip_index: usize, _gain_db: f32) -> Result<(), VmError> {
        Ok(())
    }
}
