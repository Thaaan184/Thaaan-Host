//! Raw Windows COM vtable definitions for Steinberg IASIO (x64 `C` and x86 `thiscall`).

use std::ffi::{c_char, c_void};
use windows_sys::core::GUID;

/// CLSID and IID for `Voicemeeter Insert Virtual ASIO`.
pub const VOICEMEETER_INSERT_CLSID: GUID = GUID {
    data1: 0x3689_55AF,
    data2: 0x5482,
    data3: 0x4057,
    data4: [0xAB, 0x31, 0xD0, 0x94, 0xAF, 0x76, 0x97, 0x72],
};

pub const ASE_OK: i32 = 0;
pub const ASE_SUCCESS: i32 = 0x3f48_47a0;
pub const ASIO_TRUE: i32 = 1;

pub const K_ASIO_SELECTOR_SUPPORTED: i32 = 1;
pub const K_ASIO_ENGINE_VERSION: i32 = 2;
pub const K_ASIO_RESET_REQUEST: i32 = 3;
pub const K_ASIO_BUFFER_SIZE_CHANGE: i32 = 4;
pub const K_ASIO_RESYNC_REQUEST: i32 = 5;
pub const K_ASIO_LATENCIES_CHANGED: i32 = 6;
pub const K_ASIO_SUPPORTS_TIME_INFO: i32 = 7;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AsioChannelInfo {
    pub channel: i32,
    pub is_input: i32,
    pub is_active: i32,
    pub channel_group: i32,
    pub sample_type: i32,
    pub name: [u8; 32],
}

impl Default for AsioChannelInfo {
    fn default() -> Self {
        Self {
            channel: 0,
            is_input: 0,
            is_active: 0,
            channel_group: 0,
            sample_type: 0,
            name: [0u8; 32],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AsioBufferInfo {
    pub is_input: i32,
    pub channel_num: i32,
    pub buffers: [*mut c_void; 2],
}

impl Default for AsioBufferInfo {
    fn default() -> Self {
        Self {
            is_input: 0,
            channel_num: 0,
            buffers: [std::ptr::null_mut(), std::ptr::null_mut()],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AsioCallbacks {
    pub buffer_switch: unsafe extern "C" fn(double_buffer_index: i32, direct_process: i32),
    pub sample_rate_did_change: unsafe extern "C" fn(s_rate: f64),
    pub asio_message:
        unsafe extern "C" fn(selector: i32, value: i32, message: *mut c_void, opt: *mut f64) -> i32,
    pub buffer_switch_time_info: unsafe extern "C" fn(
        params: *mut c_void,
        double_buffer_index: i32,
        direct_process: i32,
    ) -> *mut c_void,
}

#[repr(C)]
pub struct IAsio {
    pub vtbl: *const IAsioVtbl,
}

/// Exact Steinberg ASIO SDK `IASIO` vtable ordering (`IUnknown` + 21 methods).
/// On 32-bit Windows (`x86`), Steinberg IASIO methods use `thiscall`.
#[cfg(target_arch = "x86")]
#[repr(C)]
pub struct IAsioVtbl {
    pub query_interface:
        unsafe extern "system" fn(*mut IAsio, *const GUID, *mut *mut c_void) -> i32,
    pub add_ref: unsafe extern "system" fn(*mut IAsio) -> u32,
    pub release: unsafe extern "system" fn(*mut IAsio) -> u32,
    pub init: unsafe extern "thiscall" fn(*mut IAsio, sys_handle: *mut c_void) -> i32,
    pub get_driver_name: unsafe extern "thiscall" fn(*mut IAsio, name: *mut c_char),
    pub get_driver_version: unsafe extern "thiscall" fn(*mut IAsio) -> i32,
    pub get_error_message: unsafe extern "thiscall" fn(*mut IAsio, msg: *mut c_char),
    pub start: unsafe extern "thiscall" fn(*mut IAsio) -> i32,
    pub stop: unsafe extern "thiscall" fn(*mut IAsio) -> i32,
    pub get_channels:
        unsafe extern "thiscall" fn(*mut IAsio, num_in: *mut i32, num_out: *mut i32) -> i32,
    pub get_latencies:
        unsafe extern "thiscall" fn(*mut IAsio, in_latency: *mut i32, out_latency: *mut i32) -> i32,
    pub get_buffer_size: unsafe extern "thiscall" fn(
        *mut IAsio,
        min_size: *mut i32,
        max_size: *mut i32,
        preferred_size: *mut i32,
        granularity: *mut i32,
    ) -> i32,
    pub can_sample_rate: unsafe extern "thiscall" fn(*mut IAsio, sample_rate: f64) -> i32,
    pub get_sample_rate: unsafe extern "thiscall" fn(*mut IAsio, sample_rate: *mut f64) -> i32,
    pub set_sample_rate: unsafe extern "thiscall" fn(*mut IAsio, sample_rate: f64) -> i32,
    pub get_clock_sources:
        unsafe extern "thiscall" fn(*mut IAsio, clocks: *mut c_void, num_sources: *mut i32) -> i32,
    pub set_clock_source: unsafe extern "thiscall" fn(*mut IAsio, reference: i32) -> i32,
    pub get_sample_position:
        unsafe extern "thiscall" fn(*mut IAsio, s_pos: *mut i64, t_stamp: *mut i64) -> i32,
    pub get_channel_info: unsafe extern "thiscall" fn(*mut IAsio, info: *mut AsioChannelInfo) -> i32,
    pub create_buffers: unsafe extern "thiscall" fn(
        *mut IAsio,
        buffer_infos: *mut AsioBufferInfo,
        num_channels: i32,
        buffer_size: i32,
        callbacks: *mut AsioCallbacks,
    ) -> i32,
    pub dispose_buffers: unsafe extern "thiscall" fn(*mut IAsio) -> i32,
    pub control_panel: unsafe extern "thiscall" fn(*mut IAsio) -> i32,
    pub future: unsafe extern "thiscall" fn(*mut IAsio, selector: i32, opt: *mut c_void) -> i32,
    pub output_ready: unsafe extern "thiscall" fn(*mut IAsio) -> i32,
}

#[cfg(not(target_arch = "x86"))]
#[repr(C)]
pub struct IAsioVtbl {
    pub query_interface:
        unsafe extern "system" fn(*mut IAsio, *const GUID, *mut *mut c_void) -> i32,
    pub add_ref: unsafe extern "system" fn(*mut IAsio) -> u32,
    pub release: unsafe extern "system" fn(*mut IAsio) -> u32,
    pub init: unsafe extern "C" fn(*mut IAsio, sys_handle: *mut c_void) -> i32,
    pub get_driver_name: unsafe extern "C" fn(*mut IAsio, name: *mut c_char),
    pub get_driver_version: unsafe extern "C" fn(*mut IAsio) -> i32,
    pub get_error_message: unsafe extern "C" fn(*mut IAsio, msg: *mut c_char),
    pub start: unsafe extern "C" fn(*mut IAsio) -> i32,
    pub stop: unsafe extern "C" fn(*mut IAsio) -> i32,
    pub get_channels:
        unsafe extern "C" fn(*mut IAsio, num_in: *mut i32, num_out: *mut i32) -> i32,
    pub get_latencies:
        unsafe extern "C" fn(*mut IAsio, in_latency: *mut i32, out_latency: *mut i32) -> i32,
    pub get_buffer_size: unsafe extern "C" fn(
        *mut IAsio,
        min_size: *mut i32,
        max_size: *mut i32,
        preferred_size: *mut i32,
        granularity: *mut i32,
    ) -> i32,
    pub can_sample_rate: unsafe extern "C" fn(*mut IAsio, sample_rate: f64) -> i32,
    pub get_sample_rate: unsafe extern "C" fn(*mut IAsio, sample_rate: *mut f64) -> i32,
    pub set_sample_rate: unsafe extern "C" fn(*mut IAsio, sample_rate: f64) -> i32,
    pub get_clock_sources:
        unsafe extern "C" fn(*mut IAsio, clocks: *mut c_void, num_sources: *mut i32) -> i32,
    pub set_clock_source: unsafe extern "C" fn(*mut IAsio, reference: i32) -> i32,
    pub get_sample_position:
        unsafe extern "C" fn(*mut IAsio, s_pos: *mut i64, t_stamp: *mut i64) -> i32,
    pub get_channel_info: unsafe extern "C" fn(*mut IAsio, info: *mut AsioChannelInfo) -> i32,
    pub create_buffers: unsafe extern "C" fn(
        *mut IAsio,
        buffer_infos: *mut AsioBufferInfo,
        num_channels: i32,
        buffer_size: i32,
        callbacks: *mut AsioCallbacks,
    ) -> i32,
    pub dispose_buffers: unsafe extern "C" fn(*mut IAsio) -> i32,
    pub control_panel: unsafe extern "C" fn(*mut IAsio) -> i32,
    pub future: unsafe extern "C" fn(*mut IAsio, selector: i32, opt: *mut c_void) -> i32,
    pub output_ready: unsafe extern "C" fn(*mut IAsio) -> i32,
}

pub fn c_bytes_to_string(buf: &[u8]) -> String {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).trim().to_string()
}

pub fn is_asio_ok(code: i32) -> bool {
    code == ASE_OK || code == ASE_SUCCESS
}
