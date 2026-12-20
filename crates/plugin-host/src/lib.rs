//! VST2 and VST3 plugin scanner, loader, editor host, and multi-strip rack.

pub mod editor_window;
pub mod rack;
pub mod scanner;
pub mod types;
pub mod vst2;
pub mod vst3;

pub use rack::{instantiate_plugin, AudioRack};
pub use scanner::{default_scan_dirs, is_vst2_pe64_dll, pe64_exports_vst2, scan_plugins};
pub use types::{
    default_config_path, HostConfig, HostedPlugin, PluginDescriptor, PluginError, PluginFormat,
    PluginSlotConfig, SavedPluginState, StripConfig, STRIP_COUNT,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn loads_rnnoise_vst2_and_thaaan_amp_vst3_simultaneously_with_state_roundtrip() {
        let rnnoise_path =
            r"D:\App\Light Host 1.2.1 Win64\Plugin\win-rnnoise\vst\rnnoise_stereo.dll";
        let amp_path = r"C:\Program Files\Common Files\VST3\ThaaanAmp.vst3\Contents\x86_64-win\ThaaanAmp.vst3";

        if !Path::new(rnnoise_path).is_file() || !Path::new(amp_path).is_file() {
            panic!("Required local test plugins missing: {rnnoise_path} / {amp_path}");
        }

        // Verify PE64 export pre-check passes for rnnoise_stereo.dll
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

        // Feed a 512-sample guitar-like sine burst through both strips.
        let frames = 512;
        let in_sig: Vec<f32> = (0..frames)
            .map(|i| 0.25 * (2.0 * std::f32::consts::PI * 220.0 * (i as f32) / 48_000.0).sin())
            .collect();
        let mut out_l0 = vec![0.0f32; frames];
        let mut out_r0 = vec![0.0f32; frames];
        let mut out_l1 = vec![0.0f32; frames];
        let mut out_r1 = vec![0.0f32; frames];

        for _ in 0..4 {
            rack.process_strip(0, 48_000.0, &in_sig, &in_sig, &mut out_l0, &mut out_r0);
            rack.process_strip(1, 48_000.0, &in_sig, &in_sig, &mut out_l1, &mut out_r1);
        }

        assert!(out_l0.iter().chain(out_r0.iter()).all(|x| x.is_finite()));
        assert!(out_l1.iter().chain(out_r1.iter()).all(|x| x.is_finite()));
        let amp_peak = out_l1
            .iter()
            .chain(out_r1.iter())
            .fold(0.0f32, |m, &x| m.max(x.abs()));
        assert!(amp_peak > 1e-4, "ThaaanAmp output was silent: peak={amp_peak}");

        // State save & reload round-trip.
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

    #[test]
    fn scanner_discovers_thaaan_amp_and_reaplugs() {
        let found = scan_plugins(&[r"D:\App\Light Host 1.2.1 Win64\Plugin".to_string()]);
        assert!(
            found.iter().any(|p| p.name.eq_ignore_ascii_case("ThaaanAmp") && p.format == PluginFormat::Vst3),
            "ThaaanAmp.vst3 not found in scan: {found:?}"
        );
        assert!(
            found.iter().any(|p| p.name.eq_ignore_ascii_case("rnnoise_stereo") && p.format == PluginFormat::Vst2),
            "rnnoise_stereo.dll not found in scan: {found:?}"
        );
    }

    #[test]
    fn vst3_perform_edit_reaches_thaaan_amp_and_changes_audio_and_state() {
        let amp_path =
            r"C:\Program Files\Common Files\VST3\ThaaanAmp.vst3\Contents\x86_64-win\ThaaanAmp.vst3";
        let mut amp = vst3::Vst3Plugin::load(amp_path, 48_000.0, 4096).unwrap();

        let id_ch = amp.debug_find_param_id("Amp Channel").expect("Amp Channel param");
        let id_od_bp = amp
            .debug_find_param_id("Overdrive Bypass")
            .expect("Overdrive Bypass param");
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

        // Simulate user clicking Metal channel, OD ON, Reverb Mix 85%, Gain 95% via VST3 GUI handler
        amp.debug_simulate_perform_edit(id_ch, 1.0); // Metal (3/3)
        amp.debug_simulate_perform_edit(id_od_bp, 0.0); // OD ON (not bypassed)
        amp.debug_simulate_perform_edit(id_rev, 0.85);
        amp.debug_simulate_perform_edit(id_gain, 0.95);

        let mut metal_l = vec![0.0f32; frames];
        let mut metal_r = vec![0.0f32; frames];
        for _ in 0..6 {
            amp.process_stereo(&in_sig, &in_sig, &mut metal_l, &mut metal_r);
        }

        assert!(
            amp.debug_get_param_normalized(id_ch) > 0.9,
            "Amp Channel did not update: {}",
            amp.debug_get_param_normalized(id_ch)
        );
        assert!(
            amp.debug_get_param_normalized(id_od_bp) < 0.1,
            "Overdrive Bypass did not turn off: {}",
            amp.debug_get_param_normalized(id_od_bp)
        );
        assert!(
            (amp.debug_get_param_normalized(id_rev) - 0.85).abs() < 0.02,
            "Reverb Mix did not update: {}",
            amp.debug_get_param_normalized(id_rev)
        );

        let diff: f32 = clean_l
            .iter()
            .zip(metal_l.iter())
            .map(|(a, b)| (a - b).abs())
            .sum::<f32>()
            / frames as f32;
        assert!(diff > 0.01, "Audio output did not change after param edits: diff={diff}");

        let state = amp.save_state().unwrap();
        let json_bytes = state.state_bytes.expect("VST3 state bytes");
        let json_str = String::from_utf8_lossy(&json_bytes);
        assert!(json_str.contains("\"amp_channel\":{\"i32\":3}"), "state={json_str}");
        assert!(json_str.contains("\"od_bypass\":{\"bool\":false}"), "state={json_str}");
    }
}
