//! Sample format conversion and channel mapping for Voicemeeter Insert Virtual ASIO.

pub const STRIP_COUNT: usize = 3;
pub const CHANNELS_PER_STRIP: usize = 2;
pub const TOTAL_HOST_CHANNELS: usize = STRIP_COUNT * CHANNELS_PER_STRIP;

pub const ASIO_ST_INT16_LSB: i32 = 16;
pub const ASIO_ST_INT24_LSB: i32 = 17;
pub const ASIO_ST_INT32_LSB: i32 = 18;
pub const ASIO_ST_FLOAT32_LSB: i32 = 19;
pub const ASIO_ST_FLOAT64_LSB: i32 = 20;

const INT32_SCALE: f32 = 2_147_483_648.0; // 2^31
const INT32_MAX_F: f32 = 2_147_483_647.0;
const INT32_MIN_F: f32 = -2_147_483_648.0;
const INT24_SCALE: f32 = 8_388_608.0; // 2^23
const INT16_SCALE: f32 = 32_768.0; // 2^15

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SampleFormat {
    Int16Lsb,
    Int24Lsb,
    Int32Lsb,
    Float32Lsb,
    Float64Lsb,
    Unsupported(i32),
}

impl SampleFormat {
    pub fn from_asio_type(asio_type: i32) -> Self {
        match asio_type {
            ASIO_ST_INT16_LSB => SampleFormat::Int16Lsb,
            ASIO_ST_INT24_LSB => SampleFormat::Int24Lsb,
            ASIO_ST_INT32_LSB => SampleFormat::Int32Lsb,
            ASIO_ST_FLOAT32_LSB => SampleFormat::Float32Lsb,
            ASIO_ST_FLOAT64_LSB => SampleFormat::Float64Lsb,
            other => SampleFormat::Unsupported(other),
        }
    }

    pub fn is_supported(self) -> bool {
        !matches!(self, SampleFormat::Unsupported(_))
    }

    pub fn name(self) -> &'static str {
        match self {
            SampleFormat::Int16Lsb => "Int16LSB",
            SampleFormat::Int24Lsb => "Int24LSB",
            SampleFormat::Int32Lsb => "Int32LSB",
            SampleFormat::Float32Lsb => "Float32LSB",
            SampleFormat::Float64Lsb => "Float64LSB",
            SampleFormat::Unsupported(_) => "Unsupported",
        }
    }
}

/// Maps `(strip_index, side)` where `side` is `0` (L) or `1` (R) to the
/// Voicemeeter Insert ASIO channel index (Strip 1 = 0..1, Strip 2 = 2..3, Strip 3 = 4..5).
#[inline]
pub const fn strip_channel_index(strip_index: usize, side: usize) -> Option<usize> {
    if strip_index < STRIP_COUNT && side < CHANNELS_PER_STRIP {
        Some(strip_index * CHANNELS_PER_STRIP + side)
    } else {
        None
    }
}

/// Maps a Voicemeeter Insert ASIO channel index back to `(strip_index, side)`.
#[inline]
pub const fn channel_to_strip(channel_index: usize) -> Option<(usize, usize)> {
    if channel_index < TOTAL_HOST_CHANNELS {
        Some((channel_index / CHANNELS_PER_STRIP, channel_index % CHANNELS_PER_STRIP))
    } else {
        None
    }
}

#[inline]
pub fn sanitize_f32(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

/// Reads `frames` samples from a raw ASIO input buffer into `dst`.
///
/// # Safety
/// `src` must point to a readable buffer containing at least `frames` elements
/// formatted according to `fmt`.
pub unsafe fn read_asio_buffer(src: *const u8, fmt: SampleFormat, dst: &mut [f32]) {
    let frames = dst.len();
    if src.is_null() {
        dst.fill(0.0);
        return;
    }
    match fmt {
        SampleFormat::Int32Lsb => {
            let p = src as *const i32;
            for (i, out) in dst.iter_mut().enumerate() {
                *out = (*p.add(i) as f32) / INT32_SCALE;
            }
        }
        SampleFormat::Float32Lsb => {
            let p = src as *const f32;
            for (i, out) in dst.iter_mut().enumerate() {
                *out = sanitize_f32(*p.add(i));
            }
        }
        SampleFormat::Int24Lsb => {
            for (i, out) in dst.iter_mut().enumerate().take(frames) {
                let b0 = *src.add(i * 3) as i32;
                let b1 = *src.add(i * 3 + 1) as i32;
                let b2 = *src.add(i * 3 + 2) as i32;
                let raw = ((b0 | (b1 << 8) | (b2 << 16)) << 8) >> 8;
                *out = (raw as f32) / INT24_SCALE;
            }
        }
        SampleFormat::Int16Lsb => {
            let p = src as *const i16;
            for (i, out) in dst.iter_mut().enumerate() {
                *out = (*p.add(i) as f32) / INT16_SCALE;
            }
        }
        SampleFormat::Float64Lsb => {
            let p = src as *const f64;
            for (i, out) in dst.iter_mut().enumerate() {
                *out = sanitize_f32(*p.add(i) as f32);
            }
        }
        SampleFormat::Unsupported(_) => dst.fill(0.0),
    }
}

/// Writes `src.len()` clamped samples into a raw ASIO output buffer.
///
/// # Safety
/// `dst` must point to a writable buffer with space for at least `src.len()`
/// elements formatted according to `fmt`.
pub unsafe fn write_asio_buffer(dst: *mut u8, fmt: SampleFormat, src: &[f32]) {
    if dst.is_null() {
        return;
    }
    match fmt {
        SampleFormat::Int32Lsb => {
            let p = dst as *mut i32;
            for (i, &s) in src.iter().enumerate() {
                let v = (sanitize_f32(s).clamp(-1.0, 1.0) * INT32_SCALE)
                    .clamp(INT32_MIN_F, INT32_MAX_F);
                *p.add(i) = v as i32;
            }
        }
        SampleFormat::Float32Lsb => {
            let p = dst as *mut f32;
            for (i, &s) in src.iter().enumerate() {
                *p.add(i) = sanitize_f32(s).clamp(-1.0, 1.0);
            }
        }
        SampleFormat::Int24Lsb => {
            for (i, &s) in src.iter().enumerate() {
                let v = (sanitize_f32(s).clamp(-1.0, 1.0) * INT24_SCALE)
                    .clamp(-8_388_608.0, 8_388_607.0) as i32;
                *dst.add(i * 3) = (v & 0xFF) as u8;
                *dst.add(i * 3 + 1) = ((v >> 8) & 0xFF) as u8;
                *dst.add(i * 3 + 2) = ((v >> 16) & 0xFF) as u8;
            }
        }
        SampleFormat::Int16Lsb => {
            let p = dst as *mut i16;
            for (i, &s) in src.iter().enumerate() {
                let v = (sanitize_f32(s).clamp(-1.0, 1.0) * INT16_SCALE)
                    .clamp(-32_768.0, 32_767.0);
                *p.add(i) = v as i16;
            }
        }
        SampleFormat::Float64Lsb => {
            let p = dst as *mut f64;
            for (i, &s) in src.iter().enumerate() {
                *p.add(i) = sanitize_f32(s).clamp(-1.0, 1.0) as f64;
            }
        }
        SampleFormat::Unsupported(_) => {}
    }
}
