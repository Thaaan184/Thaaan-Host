//! VST2 and VST3 plugin scanner, loader, editor host, and multi-strip rack.

pub mod editor_window;
pub mod rack;
pub mod scanner;
pub mod types;
pub mod vst2;
pub mod vst3;

pub use rack::{instantiate_plugin, AudioRack};
pub use scanner::{
    default_scan_dirs, is_vst2_pe64_dll, pe32_exports_vst2, pe64_exports_vst2, scan_plugins,
};
pub use types::{
    default_config_path, HostConfig, HostedPlugin, NativeWindowHandle, PluginDescriptor,
    PluginError, PluginFormat, PluginSlotConfig, SavedPluginState, StripConfig, STRIP_COUNT,
};

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(all(windows, target_pointer_width = "64"))]
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    struct DummyPlugin {
        calls: Arc<AtomicUsize>,
    }

    impl HostedPlugin for DummyPlugin {
        fn format(&self) -> PluginFormat {
            PluginFormat::Vst3
        }
        fn name(&self) -> &str {
            "Dummy"
        }
        fn vendor(&self) -> &str {
            "Test"
        }
        fn path(&self) -> &str {
            "dummy"
        }
        fn has_editor(&self) -> bool {
            false
        }
        fn prepare(&mut self, _sr: f64, _mf: usize) {}
        fn process_stereo(&mut self, in_l: &[f32], in_r: &[f32], out_l: &mut [f32], out_r: &mut [f32]) {
            self.calls.fetch_add(1, Ordering::Relaxed);
            out_l.copy_from_slice(in_l);
            out_r.copy_from_slice(in_r);
        }
        fn save_state(&mut self) -> Result<SavedPluginState, PluginError> {
            Ok(SavedPluginState::default())
        }
        fn load_state(&mut self, _state: &SavedPluginState) -> Result<(), PluginError> {
            Ok(())
        }
        fn editor_size(&mut self) -> Option<(i32, i32)> {
            None
        }
        unsafe fn open_editor(&mut self, _hwnd: NativeWindowHandle) -> Result<(i32, i32), PluginError> {
            Err(PluginError::NoEditor)
        }
        unsafe fn close_editor(&mut self) {}
    }

    #[test]
    fn pe32_and_pe64_magic_mismatch_rejected() {
        let mut fake_pe64 = vec![0u8; 256];
        fake_pe64[0..2].copy_from_slice(b"MZ");
        fake_pe64[0x3C..0x40].copy_from_slice(&0x40u32.to_le_bytes());
        fake_pe64[0x40..0x44].copy_from_slice(b"PE\0\0");
        // COFF header: 0 sections, opt size 0xF0
        fake_pe64[0x54..0x56].copy_from_slice(&0xF0u16.to_le_bytes());
        // PE32+ magic = 0x020B
        fake_pe64[0x58..0x5A].copy_from_slice(&0x020Bu16.to_le_bytes());
        assert!(!pe32_exports_vst2(&fake_pe64));
        assert!(!pe64_exports_vst2(&fake_pe64));
    }

    #[test]
    fn auto_sleep_and_inactive_insert_skip_dsp_and_wake_immediately() {
        let rack = AudioRack::new(Some(std::env::temp_dir().join("thaaan_sleep_test.json")), 48_000.0);
        rack.set_strip_auto_sleep(1, true);
        let calls = Arc::new(AtomicUsize::new(0));
        {
            let _slot = rack.add_plugin_dummy_for_test(1, calls.clone());
        }
        let frames = 1024;
        let silence = vec![0.0f32; frames];
        let loud = vec![0.2f32; frames];
        let mut out_l = vec![0.0f32; frames];
        let mut out_r = vec![0.0f32; frames];

        // 1. Inactive insert skips DSP completely.
        rack.process_strip(1, 48_000.0, false, &loud, &loud, &mut out_l, &mut out_r);
        assert_eq!(calls.load(Ordering::Relaxed), 0);
        assert_eq!(out_l[0], 0.2);
        assert!(rack.strip_sleeping_states()[1]);

        // 2. Active insert with silence sleeps after > 3 seconds (144,000 samples).
        for _ in 0..150 {
            rack.process_strip(1, 48_000.0, true, &silence, &silence, &mut out_l, &mut out_r);
        }
        let calls_after_sleep = calls.load(Ordering::Relaxed);
        assert!(rack.strip_sleeping_states()[1], "Strip should be sleeping after >3s silence");
        assert!(calls_after_sleep <= 145, "Expected sleep before 150 blocks, got {calls_after_sleep}");

        // Additional silence blocks execute 0 DSP calls.
        for _ in 0..10 {
            rack.process_strip(1, 48_000.0, true, &silence, &silence, &mut out_l, &mut out_r);
        }
        assert_eq!(calls.load(Ordering::Relaxed), calls_after_sleep);

        // 3. First loud sample wakes DSP immediately on that exact block.
        rack.process_strip(1, 48_000.0, true, &loud, &loud, &mut out_l, &mut out_r);
        assert!(!rack.strip_sleeping_states()[1]);
        assert_eq!(calls.load(Ordering::Relaxed), calls_after_sleep + 1);
    }

    #[cfg(all(windows, target_pointer_width = "64"))]
    #[test]
    fn loads_rnnoise_vst2_and_thaaan_amp_vst3_simultaneously_with_state_roundtrip() {
        let rnnoise_path =
            r"D:\App\Light Host 1.2.1 Win64\Plugin\win-rnnoise\vst\rnnoise_stereo.dll";
        let amp_path = r"C:\Program Files\Common Files\VST3\ThaaanAmp.vst3\Contents\x86_64-win\ThaaanAmp.vst3";

        if !Path::new(rnnoise_path).is_file() || !Path::new(amp_path).is_file() {
            return;
        }

        assert!(is_vst2_pe64_dll(Path::new(rnnoise_path)));

        let tmp_cfg = std::env::temp_dir().join("thaaan_host_integration_test.json");
        let _ = std::fs::remove_file(&tmp_cfg);

        let rack = AudioRack::new(Some(tmp_cfg.clone()), 48_000.0);
        let rn_desc = PluginDescriptor {
            id: "vst2:rnnoise".to_string(),
            name: "rnnoise_stereo".to_string(),
            vendor: "werman".to_string(),
            format: PluginFormat::Vst2,
            path: rnnoise_path.to_string(),
        };
        let amp_desc = PluginDescriptor {
            id: "vst3:thaaanamp".to_string(),
            name: "Thaaan Amp".to_string(),
            vendor: "Thaaan".to_string(),
            format: PluginFormat::Vst3,
            path: amp_path.to_string(),
        };

        let s0 = rack.add_plugin(0, &rn_desc, None, false, Some("rn-1".to_string())).unwrap();
        let s1 = rack.add_plugin(1, &amp_desc, None, false, Some("amp-1".to_string())).unwrap();
        assert_eq!(s0.format, PluginFormat::Vst2);
        assert_eq!(s1.format, PluginFormat::Vst3);
        assert_eq!(s1.name, "Thaaan Amp");

        let frames = 512;
        let in_sig: Vec<f32> = (0..frames)
            .map(|i| 0.25 * (2.0 * std::f32::consts::PI * 220.0 * (i as f32) / 48_000.0).sin())
            .collect();
        let mut out_l0 = vec![0.0f32; frames];
        let mut out_r0 = vec![0.0f32; frames];
        let mut out_l1 = vec![0.0f32; frames];
        let mut out_r1 = vec![0.0f32; frames];

        for _ in 0..4 {
            rack.process_strip(0, 48_000.0, true, &in_sig, &in_sig, &mut out_l0, &mut out_r0);
            rack.process_strip(1, 48_000.0, true, &in_sig, &in_sig, &mut out_l1, &mut out_r1);
        }

        assert!(out_l0.iter().chain(out_r0.iter()).all(|x| x.is_finite()));
        assert!(out_l1.iter().chain(out_r1.iter()).all(|x| x.is_finite()));
        let amp_peak = out_l1
            .iter()
            .chain(out_r1.iter())
            .fold(0.0f32, |m, &x| m.max(x.abs()));
        assert!(amp_peak > 1e-4, "ThaaanAmp output was silent: peak={amp_peak}");

        rack.save_config().unwrap();
        drop(rack);

        let rack2 = AudioRack::new(Some(tmp_cfg.clone()), 48_000.0);
        let warnings = rack2.load_config_if_exists().unwrap();
        assert!(warnings.is_empty(), "Unexpected reload warnings: {warnings:?}");
        let ui_cfg = rack2.snapshot_ui_state();
        assert_eq!(ui_cfg.strips[0].plugins.len(), 1);
        assert_eq!(ui_cfg.strips[1].plugins.len(), 1);
        rack2.shutdown();
        let _ = std::fs::remove_file(&tmp_cfg);
    }

    #[cfg(all(windows, target_pointer_width = "64"))]
    #[test]
    fn scanner_discovers_thaaan_amp_and_reaplugs() {
        if !Path::new(r"C:\Program Files\Common Files\VST3\ThaaanAmp.vst3").exists() {
            return;
        }
        let found = scan_plugins(&[r"D:\App\Light Host 1.2.1 Win64\Plugin".to_string()]);
        assert!(
            found.iter().any(|p| p.name.eq_ignore_ascii_case("ThaaanAmp") && p.format == PluginFormat::Vst3),
            "ThaaanAmp.vst3 not found in scan: {found:?}"
        );
    }

    #[cfg(all(windows, target_pointer_width = "64"))]
    #[test]
    fn vst3_perform_edit_reaches_thaaan_amp_and_changes_audio_and_state() {
        let amp_path =
            r"C:\Program Files\Common Files\VST3\ThaaanAmp.vst3\Contents\x86_64-win\ThaaanAmp.vst3";
        if !Path::new(amp_path).is_file() {
            return;
        }
        let mut amp = vst3::Vst3Plugin::load(amp_path, 48_000.0, 4096).unwrap();

        let id_ch = amp.debug_find_param_id("Amp Channel").expect("Amp Channel param");
        let id_od_bp = amp.debug_find_param_id("Overdrive Bypass").expect("Overdrive Bypass param");
        let id_rev = amp.debug_find_param_id("Reverb Mix").expect("Reverb Mix param");
        let id_gain = amp.debug_find_param_id("Amp Gain").expect("Amp Gain param");

        let frames = 512;
        let in_sig: Vec<f32> = (0..frames)
            .map(|i| 0.22 * (2.0 * std::f32::consts::PI * 196.0 * (i as f32) / 48_000.0).sin())
            .collect();
        let mut clean_l = vec![0.0f32; frames];
        let mut clean_r = vec![0.0f32; frames];
        for _ in 0..4 {
            amp.process_stereo(&in_sig, &in_sig, &mut clean_l, &mut clean_r);
        }

        amp.debug_simulate_perform_edit(id_ch, 1.0);
        amp.debug_simulate_perform_edit(id_od_bp, 0.0);
        amp.debug_simulate_perform_edit(id_rev, 0.85);
        amp.debug_simulate_perform_edit(id_gain, 0.95);

        let mut metal_l = vec![0.0f32; frames];
        let mut metal_r = vec![0.0f32; frames];
        for _ in 0..6 {
            amp.process_stereo(&in_sig, &in_sig, &mut metal_l, &mut metal_r);
        }

        assert!(amp.debug_get_param_normalized(id_ch) > 0.9);
        assert!(amp.debug_get_param_normalized(id_od_bp) < 0.1);
        assert!((amp.debug_get_param_normalized(id_rev) - 0.85).abs() < 0.02);

        let diff: f32 = clean_l
            .iter()
            .zip(metal_l.iter())
            .map(|(a, b)| (a - b).abs())
            .sum::<f32>()
            / frames as f32;
        assert!(diff > 0.01);

        let state = amp.save_state().unwrap();
        let json_str = String::from_utf8_lossy(state.state_bytes.as_ref().unwrap());
        assert!(json_str.contains("\"amp_channel\":{\"i32\":3}"));
        assert!(json_str.contains("\"od_bypass\":{\"bool\":false}"));
    }

    #[cfg(all(windows, target_pointer_width = "64"))]
    #[test]
    fn removing_one_of_two_vst3_instances_and_rnnoise_does_not_crash() {
        let rnnoise_path =
            r"D:\App\Light Host 1.2.1 Win64\Plugin\win-rnnoise\vst\rnnoise_stereo.dll";
        let amp_path =
            r"C:\Program Files\Common Files\VST3\ThaaanAmp.vst3\Contents\x86_64-win\ThaaanAmp.vst3";
        if !Path::new(rnnoise_path).is_file() || !Path::new(amp_path).is_file() {
            return;
        }

        let tmp_cfg = std::env::temp_dir().join("thaaan_host_unload_test.json");
        let _ = std::fs::remove_file(&tmp_cfg);
        let rack = AudioRack::new(Some(tmp_cfg.clone()), 48_000.0);
        let rn = PluginDescriptor {
            id: "vst2:rnnoise".to_string(),
            name: "rnnoise_stereo".to_string(),
            vendor: "werman".to_string(),
            format: PluginFormat::Vst2,
            path: rnnoise_path.to_string(),
        };
        let amp = PluginDescriptor {
            id: "vst3:thaaanamp".to_string(),
            name: "Thaaan Amp".to_string(),
            vendor: "Thaaan".to_string(),
            format: PluginFormat::Vst3,
            path: amp_path.to_string(),
        };

        rack.add_plugin(0, &rn, None, false, Some("t-rn".to_string())).unwrap();
        rack.add_plugin(0, &amp, None, false, Some("t-amp0".to_string())).unwrap();
        rack.add_plugin(1, &amp, None, false, Some("t-amp1".to_string())).unwrap();

        assert!(rack.remove_plugin(0, "t-amp0"));

        let frames = 512;
        let in_sig = vec![0.15f32; frames];
        let mut out_l = vec![0.0f32; frames];
        let mut out_r = vec![0.0f32; frames];
        rack.process_strip(0, 48_000.0, true, &in_sig, &in_sig, &mut out_l, &mut out_r);
        rack.process_strip(1, 48_000.0, true, &in_sig, &in_sig, &mut out_l, &mut out_r);
        assert!(out_l.iter().all(|x| x.is_finite()));

        assert!(rack.remove_plugin(0, "t-rn"));
        rack.process_strip(1, 48_000.0, true, &in_sig, &in_sig, &mut out_l, &mut out_r);
        assert!(out_l.iter().all(|x| x.is_finite()));

        rack.shutdown();
        let _ = std::fs::remove_file(&tmp_cfg);
    }

    impl AudioRack {
        fn add_plugin_dummy_for_test(&self, strip_index: usize, calls: Arc<AtomicUsize>) {
            let slot = Arc::new(rack::LoadedSlot {
                id: "dummy".to_string(),
                name: "Dummy".to_string(),
                vendor: "Test".to_string(),
                format: PluginFormat::Vst3,
                path: "dummy".to_string(),
                bypassed: std::sync::atomic::AtomicBool::new(false),
                plugin: Arc::new(parking_lot::Mutex::new(Box::new(DummyPlugin { calls }))),
            });
            self.strips_mut_for_test(strip_index, slot);
        }
    }
}
