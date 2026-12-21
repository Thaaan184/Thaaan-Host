//! Cross-platform audio insert backend:
//! - Windows (x64/x86): `Voicemeeter Insert Virtual ASIO` (`CLSID {368955AF-5482-4057-AB31-D094AF769772}`)
//! - Linux (x86_64): PipeWire / JACK (`libjack.so.0`)

pub mod convert;

#[cfg(windows)]
pub mod engine;
#[cfg(windows)]
pub mod raw;

#[cfg(target_os = "linux")]
pub mod linux_jack;

pub use convert::{
    channel_to_strip, strip_channel_index, SampleFormat, CHANNELS_PER_STRIP, STRIP_COUNT,
    TOTAL_HOST_CHANNELS,
};

#[cfg(windows)]
pub use engine::{
    AsioEngine, AsioError, AsioSharedState, AsioStatusSnapshot, ProcessCallback, StripAudioBlock,
};
#[cfg(windows)]
pub use raw::VOICEMEETER_INSERT_CLSID;

#[cfg(target_os = "linux")]
pub use linux_jack::{
    AsioEngine, AsioError, AsioSharedState, AsioStatusSnapshot, ProcessCallback, StripAudioBlock,
};

#[cfg(test)]
mod tests {
    use super::convert::*;

    #[test]
    fn channel_mapping_covers_three_stereo_strips() {
        assert_eq!(strip_channel_index(0, 0), Some(0));
        assert_eq!(strip_channel_index(0, 1), Some(1));
        assert_eq!(strip_channel_index(1, 0), Some(2));
        assert_eq!(strip_channel_index(1, 1), Some(3));
        assert_eq!(strip_channel_index(2, 0), Some(4));
        assert_eq!(strip_channel_index(2, 1), Some(5));
        assert_eq!(strip_channel_index(3, 0), None);
        assert_eq!(strip_channel_index(0, 2), None);

        for ch in 0..TOTAL_HOST_CHANNELS {
            let (strip, side) = channel_to_strip(ch).unwrap();
            assert_eq!(strip_channel_index(strip, side), Some(ch));
        }
        assert_eq!(channel_to_strip(6), None);
    }

    #[test]
    fn int32_roundtrip_and_clamping() {
        let src = [-1.5_f32, -1.0, -0.5, 0.0, 0.5, 0.999999, 2.0, f32::NAN, f32::INFINITY];
        let mut raw = vec![0i32; src.len()];
        let mut dst = vec![0.0_f32; src.len()];
        unsafe {
            write_asio_buffer(raw.as_mut_ptr() as *mut u8, SampleFormat::Int32Lsb, &src);
            read_asio_buffer(raw.as_ptr() as *const u8, SampleFormat::Int32Lsb, &mut dst);
        }
        assert!((dst[0] - (-1.0)).abs() < 1e-6);
        assert!((dst[1] - (-1.0)).abs() < 1e-6);
        assert!((dst[2] - (-0.5)).abs() < 1e-6);
        assert!(dst[3].abs() < 1e-7);
        assert!((dst[4] - 0.5).abs() < 1e-6);
        assert!((dst[5] - 1.0).abs() < 1e-5);
        assert!((dst[6] - 1.0).abs() < 1e-5);
        assert_eq!(dst[7], 0.0);
        assert_eq!(dst[8], 0.0);
    }

    #[test]
    fn float32_roundtrip_and_sanitization() {
        let src = [-2.0_f32, -0.25, 0.0, 0.75, 1.5, f32::NAN];
        let mut raw = vec![0.0_f32; src.len()];
        let mut dst = vec![0.0_f32; src.len()];
        unsafe {
            write_asio_buffer(raw.as_mut_ptr() as *mut u8, SampleFormat::Float32Lsb, &src);
            read_asio_buffer(raw.as_ptr() as *const u8, SampleFormat::Float32Lsb, &mut dst);
        }
        assert_eq!(dst, vec![-1.0, -0.25, 0.0, 0.75, 1.0, 0.0]);
    }
}
