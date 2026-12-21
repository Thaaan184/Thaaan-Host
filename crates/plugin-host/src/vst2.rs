//! Windows x64 VST 2.4 plugin loader supporting chunks, params, aux buffers, and Win32 editors.

use crate::types::{
    HostedPlugin, NativeWindowHandle, PluginError, PluginFormat, SavedPluginState,
    MAX_PROCESS_FRAMES,
};
use libloading::{Library, Symbol};
use std::ffi::{c_char, c_void, CStr};
use std::path::Path;
use std::ptr;

const K_EFFECT_MAGIC: i32 = 0x5673_7450; // 'VstP'
const EFF_FLAGS_HAS_EDITOR: i32 = 1 << 0;
const EFF_FLAGS_CAN_REPLACING: i32 = 1 << 4;
const EFF_FLAGS_PROGRAM_CHUNKS: i32 = 1 << 5;

const EFF_OPEN: i32 = 0;
const EFF_CLOSE: i32 = 1;
const EFF_SET_SAMPLE_RATE: i32 = 10;
const EFF_SET_BLOCK_SIZE: i32 = 11;
const EFF_MAINS_CHANGED: i32 = 12;
const EFF_EDIT_GET_RECT: i32 = 13;
const EFF_EDIT_OPEN: i32 = 14;
const EFF_EDIT_CLOSE: i32 = 15;
const EFF_EDIT_IDLE: i32 = 19;
const EFF_GET_CHUNK: i32 = 23;
const EFF_SET_CHUNK: i32 = 24;
const EFF_GET_EFFECT_NAME: i32 = 45;
const EFF_GET_VENDOR_STRING: i32 = 47;
const EFF_START_PROCESS: i32 = 71;
const EFF_STOP_PROCESS: i32 = 72;

const AM_VERSION: i32 = 1;
const AM_SIZE_WINDOW: i32 = 15;
const AM_GET_SAMPLE_RATE: i32 = 16;
const AM_GET_BLOCK_SIZE: i32 = 17;
const AM_GET_CURRENT_PROCESS_LEVEL: i32 = 23;
const AM_GET_VENDOR_STRING: i32 = 32;
const AM_GET_PRODUCT_STRING: i32 = 33;
const AM_GET_VENDOR_VERSION: i32 = 34;
const AM_CAN_DO: i32 = 37;
const AM_GET_LANGUAGE: i32 = 38;

const MAX_IO_CHANNELS: usize = 8;

type AudioMasterFn = unsafe extern "C" fn(
    effect: *mut AEffect,
    opcode: i32,
    index: i32,
    value: isize,
    ptr: *mut c_void,
    opt: f32,
) -> isize;

type VstPluginMainFn = unsafe extern "C" fn(AudioMasterFn) -> *mut AEffect;

#[repr(C)]
struct ERect {
    top: i16,
    left: i16,
    bottom: i16,
    right: i16,
}

#[repr(C)]
struct AEffect {
    magic: i32,
    dispatcher: unsafe extern "C" fn(
        *mut AEffect,
        opcode: i32,
        index: i32,
        value: isize,
        ptr: *mut c_void,
        opt: f32,
    ) -> isize,
    process: Option<unsafe extern "C" fn(*mut AEffect, *const *const f32, *mut *mut f32, i32)>,
    set_parameter: Option<unsafe extern "C" fn(*mut AEffect, i32, f32)>,
    get_parameter: Option<unsafe extern "C" fn(*mut AEffect, i32) -> f32>,
    num_programs: i32,
    num_params: i32,
    num_inputs: i32,
    num_outputs: i32,
    flags: i32,
    resvd1: isize,
    resvd2: isize,
    initial_delay: i32,
    real_qualities: i32,
    off_qualities: i32,
    io_ratio: f32,
    object: *mut c_void,
    user: *mut c_void,
    unique_id: i32,
    version: i32,
    process_replacing:
        Option<unsafe extern "C" fn(*mut AEffect, *const *const f32, *mut *mut f32, i32)>,
    process_double_replacing: *const c_void,
}

unsafe fn copy_c_string(dst: *mut c_void, text: &[u8]) {
    if dst.is_null() {
        return;
    }
    let out = dst as *mut u8;
    ptr::copy_nonoverlapping(text.as_ptr(), out, text.len());
    *out.add(text.len()) = 0;
}

unsafe extern "C" fn audio_master_callback(
    _effect: *mut AEffect,
    opcode: i32,
    _index: i32,
    _value: isize,
    ptr: *mut c_void,
    _opt: f32,
) -> isize {
    match opcode {
        AM_VERSION => 2400,
        AM_SIZE_WINDOW => 1,
        AM_GET_SAMPLE_RATE => 48_000,
        AM_GET_BLOCK_SIZE => 512,
        AM_GET_CURRENT_PROCESS_LEVEL => 2, // kVstProcessLevelRealtime
        AM_GET_VENDOR_STRING => {
            copy_c_string(ptr, b"Thaaan");
            1
        }
        AM_GET_PRODUCT_STRING => {
            copy_c_string(ptr, b"Thaaan Host");
            1
        }
        AM_GET_VENDOR_VERSION => 1000,
        AM_GET_LANGUAGE => 1, // kVstLangEnglish
        AM_CAN_DO => {
            if ptr.is_null() {
                return 0;
            }
            let s = CStr::from_ptr(ptr as *const c_char).to_string_lossy();
            match s.as_ref() {
                "sizeWindow" | "supplyIdle" | "sendVstTimeInfo" => 1,
                _ => 0,
            }
        }
        _ => 0,
    }
}

pub struct Vst2Plugin {
    effect: *mut AEffect,
    // Keep library pinned for process lifetime to avoid JUCE hidden WndProc crashes on FreeLibrary.
    lib: std::mem::ManuallyDrop<Library>,
    name: String,
    vendor: String,
    path: String,
    num_inputs: usize,
    num_outputs: usize,
    num_params: usize,
    flags: i32,
    editor_open: bool,
    aux_in: Box<[[f32; MAX_PROCESS_FRAMES]; MAX_IO_CHANNELS]>,
    aux_out: Box<[[f32; MAX_PROCESS_FRAMES]; MAX_IO_CHANNELS]>,
    in_ptrs: [*const f32; MAX_IO_CHANNELS],
    out_ptrs: [*mut f32; MAX_IO_CHANNELS],
}

// SAFETY: `AEffect` calls are serialized via Mutex on UI/config calls and try_lock on audio.
unsafe impl Send for Vst2Plugin {}

impl Vst2Plugin {
    pub fn load(path: &str, sample_rate: f64, max_frames: usize) -> Result<Self, PluginError> {
        unsafe {
            let lib = Library::new(path).map_err(|e| PluginError::LoadLibrary {
                path: path.to_string(),
                msg: e.to_string(),
            })?;

            let entry: Symbol<VstPluginMainFn> = lib
                .get(b"VSTPluginMain\0")
                .or_else(|_| lib.get(b"main\0"))
                .map_err(|_| PluginError::MissingEntryPoint(path.to_string()))?;

            let effect = entry(audio_master_callback);
            if effect.is_null() || (*effect).magic != K_EFFECT_MAGIC {
                return Err(PluginError::InitFailed(format!(
                    "Plugin VST2 `{path}` tidak mengembalikan AEffect valid"
                )));
            }

            let disp = (*effect).dispatcher;
            disp(effect, EFF_OPEN, 0, 0, ptr::null_mut(), 0.0);

            let mut name_buf = [0u8; 64];
            let mut vendor_buf = [0u8; 64];
            disp(
                effect,
                EFF_GET_EFFECT_NAME,
                0,
                0,
                name_buf.as_mut_ptr() as *mut c_void,
                0.0,
            );
            disp(
                effect,
                EFF_GET_VENDOR_STRING,
                0,
                0,
                vendor_buf.as_mut_ptr() as *mut c_void,
                0.0,
            );

            let fallback_name = Path::new(path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("VST2 Plugin")
                .to_string();
            let name = c_bytes_to_string(&name_buf).unwrap_or(fallback_name);
            let vendor = c_bytes_to_string(&vendor_buf).unwrap_or_else(|| "VST2".to_string());

            let num_inputs = ((*effect).num_inputs.max(0) as usize).min(MAX_IO_CHANNELS);
            let num_outputs = ((*effect).num_outputs.max(0) as usize).min(MAX_IO_CHANNELS);
            let num_params = (*effect).num_params.max(0) as usize;
            let flags = (*effect).flags;

            let mut plugin = Self {
                effect,
                lib: std::mem::ManuallyDrop::new(lib),
                name,
                vendor,
                path: path.to_string(),
                num_inputs,
                num_outputs,
                num_params,
                flags,
                editor_open: false,
                aux_in: Box::new([[0.0; MAX_PROCESS_FRAMES]; MAX_IO_CHANNELS]),
                aux_out: Box::new([[0.0; MAX_PROCESS_FRAMES]; MAX_IO_CHANNELS]),
                in_ptrs: [ptr::null(); MAX_IO_CHANNELS],
                out_ptrs: [ptr::null_mut(); MAX_IO_CHANNELS],
            };
            plugin.prepare(sample_rate, max_frames);
            Ok(plugin)
        }
    }

    pub fn unique_id(&self) -> i32 {
        unsafe { (*self.effect).unique_id }
    }
}

fn c_bytes_to_string(buf: &[u8]) -> Option<String> {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    let s = String::from_utf8_lossy(&buf[..end]).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

impl HostedPlugin for Vst2Plugin {
    fn format(&self) -> PluginFormat {
        PluginFormat::Vst2
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn vendor(&self) -> &str {
        &self.vendor
    }

    fn path(&self) -> &str {
        &self.path
    }

    fn has_editor(&self) -> bool {
        (self.flags & EFF_FLAGS_HAS_EDITOR) != 0
    }

    fn prepare(&mut self, sample_rate: f64, max_frames: usize) {
        unsafe {
            let disp = (*self.effect).dispatcher;
            disp(self.effect, EFF_STOP_PROCESS, 0, 0, ptr::null_mut(), 0.0);
            disp(self.effect, EFF_MAINS_CHANGED, 0, 0, ptr::null_mut(), 0.0);
            disp(
                self.effect,
                EFF_SET_SAMPLE_RATE,
                0,
                0,
                ptr::null_mut(),
                sample_rate as f32,
            );
            disp(
                self.effect,
                EFF_SET_BLOCK_SIZE,
                0,
                max_frames.clamp(16, MAX_PROCESS_FRAMES) as isize,
                ptr::null_mut(),
                0.0,
            );
            disp(self.effect, EFF_MAINS_CHANGED, 0, 1, ptr::null_mut(), 0.0);
            disp(self.effect, EFF_START_PROCESS, 0, 0, ptr::null_mut(), 0.0);
        }
    }

    fn process_stereo(
        &mut self,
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
        if frames == 0 {
            return;
        }

        let Some(proc_fn) = (unsafe { (*self.effect).process_replacing }) else {
            out_l[..frames].copy_from_slice(&in_l[..frames]);
            out_r[..frames].copy_from_slice(&in_r[..frames]);
            return;
        };

        if (self.flags & EFF_FLAGS_CAN_REPLACING) == 0 && unsafe { (*self.effect).process.is_none() } {
            out_l[..frames].copy_from_slice(&in_l[..frames]);
            out_r[..frames].copy_from_slice(&in_r[..frames]);
            return;
        }

        // Fill pre-allocated input/aux buffers safely (handles 4-in/2-out plugins like ReaComp).
        if self.num_inputs >= 1 {
            self.aux_in[0][..frames].copy_from_slice(&in_l[..frames]);
        }
        if self.num_inputs >= 2 {
            self.aux_in[1][..frames].copy_from_slice(&in_r[..frames]);
        }
        for ch in 2..self.num_inputs {
            self.aux_in[ch][..frames].fill(0.0);
        }
        for ch in 0..self.num_outputs {
            self.aux_out[ch][..frames].fill(0.0);
        }

        for ch in 0..MAX_IO_CHANNELS {
            self.in_ptrs[ch] = self.aux_in[ch].as_ptr();
            self.out_ptrs[ch] = self.aux_out[ch].as_mut_ptr();
        }

        unsafe {
            proc_fn(
                self.effect,
                self.in_ptrs.as_ptr(),
                self.out_ptrs.as_mut_ptr(),
                frames as i32,
            );
        }

        if self.num_outputs >= 2 {
            out_l[..frames].copy_from_slice(&self.aux_out[0][..frames]);
            out_r[..frames].copy_from_slice(&self.aux_out[1][..frames]);
        } else if self.num_outputs == 1 {
            out_l[..frames].copy_from_slice(&self.aux_out[0][..frames]);
            out_r[..frames].copy_from_slice(&self.aux_out[0][..frames]);
        } else {
            out_l[..frames].copy_from_slice(&in_l[..frames]);
            out_r[..frames].copy_from_slice(&in_r[..frames]);
        }
    }

    fn save_state(&mut self) -> Result<SavedPluginState, PluginError> {
        unsafe {
            if (self.flags & EFF_FLAGS_PROGRAM_CHUNKS) != 0 {
                let mut chunk_ptr: *mut c_void = ptr::null_mut();
                let len = ((*self.effect).dispatcher)(
                    self.effect,
                    EFF_GET_CHUNK,
                    0, // bank chunk
                    0,
                    &mut chunk_ptr as *mut *mut c_void as *mut c_void,
                    0.0,
                );
                if len > 0 && !chunk_ptr.is_null() {
                    let bytes = std::slice::from_raw_parts(chunk_ptr as *const u8, len as usize).to_vec();
                    return Ok(SavedPluginState {
                        state_bytes: Some(bytes),
                        controller_state_bytes: None,
                        params: None,
                    });
                }
            }

            let mut params = Vec::with_capacity(self.num_params);
            if let Some(get_p) = (*self.effect).get_parameter {
                for i in 0..self.num_params {
                    params.push(get_p(self.effect, i as i32));
                }
            }
            Ok(SavedPluginState {
                state_bytes: None,
                controller_state_bytes: None,
                params: Some(params),
            })
        }
    }

    fn load_state(&mut self, state: &SavedPluginState) -> Result<(), PluginError> {
        unsafe {
            if let Some(ref bytes) = state.state_bytes {
                if (self.flags & EFF_FLAGS_PROGRAM_CHUNKS) != 0 && !bytes.is_empty() {
                    let disp = (*self.effect).dispatcher;
                    disp(
                        self.effect,
                        EFF_SET_CHUNK,
                        0, // bank chunk
                        bytes.len() as isize,
                        bytes.as_ptr() as *mut c_void,
                        0.0,
                    );
                    return Ok(());
                }
            }

            if let Some(ref params) = state.params {
                if let Some(set_p) = (*self.effect).set_parameter {
                    for (i, &val) in params.iter().enumerate().take(self.num_params) {
                        set_p(self.effect, i as i32, val);
                    }
                }
            }
            Ok(())
        }
    }

    fn editor_size(&mut self) -> Option<(i32, i32)> {
        if !self.has_editor() {
            return None;
        }
        unsafe {
            let mut rect_ptr: *mut ERect = ptr::null_mut();
            ((*self.effect).dispatcher)(
                self.effect,
                EFF_EDIT_GET_RECT,
                0,
                0,
                &mut rect_ptr as *mut *mut ERect as *mut c_void,
                0.0,
            );
            if rect_ptr.is_null() {
                None
            } else {
                let r = &*rect_ptr;
                let w = (r.right - r.left) as i32;
                let h = (r.bottom - r.top) as i32;
                if w > 0 && h > 0 {
                    Some((w, h))
                } else {
                    None
                }
            }
        }
    }

    unsafe fn open_editor(&mut self, hwnd: NativeWindowHandle) -> Result<(i32, i32), PluginError> {
        if !self.has_editor() {
            return Err(PluginError::NoEditor);
        }
        ((*self.effect).dispatcher)(self.effect, EFF_EDIT_OPEN, 0, 0, hwnd as *mut c_void, 0.0);
        self.editor_open = true;
        Ok(self.editor_size().unwrap_or((640, 400)))
    }

    unsafe fn editor_idle(&mut self) {
        if self.editor_open {
            ((*self.effect).dispatcher)(self.effect, EFF_EDIT_IDLE, 0, 0, ptr::null_mut(), 0.0);
        }
    }

    unsafe fn close_editor(&mut self) {
        if self.editor_open {
            ((*self.effect).dispatcher)(self.effect, EFF_EDIT_CLOSE, 0, 0, ptr::null_mut(), 0.0);
            self.editor_open = false;
        }
    }
}

impl Drop for Vst2Plugin {
    fn drop(&mut self) {
        unsafe {
            self.close_editor();
            let disp = (*self.effect).dispatcher;
            disp(self.effect, EFF_STOP_PROCESS, 0, 0, ptr::null_mut(), 0.0);
            disp(self.effect, EFF_MAINS_CHANGED, 0, 0, ptr::null_mut(), 0.0);
            disp(self.effect, EFF_CLOSE, 0, 0, ptr::null_mut(), 0.0);
            crate::types::pin_plugin_library(std::mem::ManuallyDrop::take(&mut self.lib));
        }
    }
}
