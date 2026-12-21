//! Pure-Rust Windows x64 COM VST3 loader (`COM_COMPATIBLE=1`).
//! Verified against `nih-plug` single-component plugins (`ThaaanAmp.vst3`) and
//! split component/controller plugins.

use crate::types::{
    HostedPlugin, NativeWindowHandle, PluginError, PluginFormat, SavedPluginState,
    MAX_PROCESS_FRAMES,
};
use libloading::{Library, Symbol};
use parking_lot::Mutex;
use std::ffi::{c_char, c_void};
use std::path::Path;
use std::ptr;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

const K_RESULT_OK: i32 = 0;
const E_NOINTERFACE: i32 = -2147467262; // 0x80004002

const K_AUDIO: i32 = 0;
const K_INPUT: i32 = 0;
const K_OUTPUT: i32 = 1;
const K_REALTIME: i32 = 0;
const K_SAMPLE_32: i32 = 0;
const K_SEEK_SET: i32 = 0;
const K_SEEK_CUR: i32 = 1;
const K_SEEK_END: i32 = 2;

const fn vst_iid(a: u32, b: u32, c: u32, d: u32) -> [u8; 16] {
    [
        (a & 0xFF) as u8,
        ((a >> 8) & 0xFF) as u8,
        ((a >> 16) & 0xFF) as u8,
        ((a >> 24) & 0xFF) as u8,
        ((b >> 16) & 0xFF) as u8,
        ((b >> 24) & 0xFF) as u8,
        (b & 0xFF) as u8,
        ((b >> 8) & 0xFF) as u8,
        ((c >> 24) & 0xFF) as u8,
        ((c >> 16) & 0xFF) as u8,
        ((c >> 8) & 0xFF) as u8,
        (c & 0xFF) as u8,
        ((d >> 24) & 0xFF) as u8,
        ((d >> 16) & 0xFF) as u8,
        ((d >> 8) & 0xFF) as u8,
        (d & 0xFF) as u8,
    ]
}

const IID_IUNKNOWN: [u8; 16] = vst_iid(0x0000_0000, 0x0000_0000, 0xC000_0000, 0x0000_0046);
const IID_ICOMPONENT: [u8; 16] = vst_iid(0xE831_FF31, 0xF2D5_4301, 0x928E_BBEE, 0x2569_7802);
const IID_IAUDIOPROCESSOR: [u8; 16] = vst_iid(0x4204_3F99, 0xB7DA_453C, 0xA569_E79D, 0x9AAE_C33D);
const IID_IEDITCONTROLLER: [u8; 16] = vst_iid(0xDCD7_BBE3, 0x7742_448D, 0xA874_AACC, 0x979C_759E);
const IID_IHOSTAPPLICATION: [u8; 16] = vst_iid(0x58E5_95CC, 0xDB2D_4969, 0x8B6A_AF8C, 0x36A6_64E5);
const IID_ICOMPONENTHANDLER: [u8; 16] =
    vst_iid(0x93A0_BEA3, 0x0BD0_45DB, 0x8E89_0B0C, 0xC1E4_6AC6);
const IID_IBSTREAM: [u8; 16] = vst_iid(0xC3BF_6EA2, 0x3099_4752, 0x9B6B_F990, 0x1EE3_3E9B);
const IID_IPARAMVALUEQUEUE: [u8; 16] =
    vst_iid(0x0126_3A18, 0xED07_4F6F, 0x98C9_D356, 0x4686_F9BA);
const IID_IPARAMETERCHANGES: [u8; 16] =
    vst_iid(0xA477_9663, 0x0BB6_4A56, 0xB443_84A8, 0x466F_EB9D);

const MAX_PARAM_CHANGES: usize = 64;

type PendingParamEdits = Arc<Mutex<Vec<(u32, f64)>>>;

#[repr(C)]
struct PFactoryInfo {
    vendor: [u8; 64],
    url: [u8; 256],
    email: [u8; 128],
    flags: i32,
}

#[repr(C)]
struct PClassInfo {
    cid: [u8; 16],
    cardinality: i32,
    category: [u8; 32],
    name: [u8; 64],
}

#[repr(C)]
struct ViewRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct BusInfo {
    media_type: i32,
    direction: i32,
    channel_count: i32,
    name: [u16; 128],
    bus_type: i32,
    flags: u32,
}

#[repr(C)]
struct ProcessSetup {
    process_mode: i32,
    symbolic_sample_size: i32,
    max_samples_per_block: i32,
    sample_rate: f64,
}

#[repr(C)]
struct AudioBusBuffers {
    num_channels: i32,
    silence_flags: u64,
    channel_buffers_32: *mut *mut f32,
}

#[repr(C)]
struct ProcessData {
    process_mode: i32,
    symbolic_sample_size: i32,
    num_samples: i32,
    num_inputs: i32,
    num_outputs: i32,
    inputs: *mut AudioBusBuffers,
    outputs: *mut AudioBusBuffers,
    input_parameter_changes: *mut c_void,
    output_parameter_changes: *mut c_void,
    input_events: *mut c_void,
    output_events: *mut c_void,
    process_context: *mut c_void,
}

#[inline]
unsafe fn vtbl(obj: *mut c_void) -> *const *const c_void {
    *(obj as *const *const *const c_void)
}

#[inline]
unsafe fn vtbl_fn<T: Copy>(obj: *mut c_void, index: usize) -> T {
    let slot = *vtbl(obj).add(index);
    std::mem::transmute_copy(&slot)
}

unsafe fn com_release(obj: *mut c_void) {
    if !obj.is_null() {
        let release: unsafe extern "system" fn(*mut c_void) -> u32 = vtbl_fn(obj, 2);
        release(obj);
    }
}

unsafe fn com_qi(obj: *mut c_void, iid: &[u8; 16]) -> *mut c_void {
    let qi: unsafe extern "system" fn(*mut c_void, *const u8, *mut *mut c_void) -> i32 =
        vtbl_fn(obj, 0);
    let mut out: *mut c_void = ptr::null_mut();
    let hr = qi(obj, iid.as_ptr(), &mut out);
    if hr == K_RESULT_OK && !out.is_null() {
        out
    } else {
        ptr::null_mut()
    }
}

// --- Host COM objects ---

#[repr(C)]
struct HostApplication {
    vtbl: *const HostApplicationVtbl,
    refs: AtomicU32,
}

#[repr(C)]
struct HostApplicationVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const u8, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_name: unsafe extern "system" fn(*mut c_void, *mut u16) -> i32,
    create_instance:
        unsafe extern "system" fn(*mut c_void, *const u8, *const u8, *mut *mut c_void) -> i32,
}

unsafe extern "system" fn host_qi(
    this: *mut c_void,
    iid: *const u8,
    out: *mut *mut c_void,
) -> i32 {
    if iid.is_null() || out.is_null() {
        return E_NOINTERFACE;
    }
    let id = std::slice::from_raw_parts(iid, 16);
    if id == IID_IUNKNOWN || id == IID_IHOSTAPPLICATION {
        let obj = &*(this as *mut HostApplication);
        obj.refs.fetch_add(1, Ordering::Relaxed);
        *out = this;
        K_RESULT_OK
    } else {
        *out = ptr::null_mut();
        E_NOINTERFACE
    }
}

unsafe extern "system" fn host_add_ref(this: *mut c_void) -> u32 {
    (*(this as *mut HostApplication))
        .refs
        .fetch_add(1, Ordering::Relaxed)
        + 1
}

unsafe extern "system" fn host_release(this: *mut c_void) -> u32 {
    let refs = &(*(this as *mut HostApplication)).refs;
    let cur = refs.load(Ordering::Relaxed);
    if cur > 1 {
        refs.fetch_sub(1, Ordering::Relaxed) - 1
    } else {
        1
    }
}

unsafe extern "system" fn host_get_name(_this: *mut c_void, buf: *mut u16) -> i32 {
    if !buf.is_null() {
        let name: Vec<u16> = "Thaaan Host\0".encode_utf16().collect();
        ptr::copy_nonoverlapping(name.as_ptr(), buf, name.len().min(128));
    }
    K_RESULT_OK
}

unsafe extern "system" fn host_create_instance(
    _this: *mut c_void,
    _cid: *const u8,
    _iid: *const u8,
    out: *mut *mut c_void,
) -> i32 {
    if !out.is_null() {
        *out = ptr::null_mut();
    }
    E_NOINTERFACE
}

static HOST_APP_VTBL: HostApplicationVtbl = HostApplicationVtbl {
    query_interface: host_qi,
    add_ref: host_add_ref,
    release: host_release,
    get_name: host_get_name,
    create_instance: host_create_instance,
};

#[repr(C)]
struct ComponentHandler {
    vtbl: *const ComponentHandlerVtbl,
    refs: AtomicU32,
    pending: PendingParamEdits,
}

#[repr(C)]
struct ComponentHandlerVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const u8, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    begin_edit: unsafe extern "system" fn(*mut c_void, u32) -> i32,
    perform_edit: unsafe extern "system" fn(*mut c_void, u32, f64) -> i32,
    end_edit: unsafe extern "system" fn(*mut c_void, u32) -> i32,
    restart_component: unsafe extern "system" fn(*mut c_void, i32) -> i32,
}

unsafe extern "system" fn ch_qi(
    this: *mut c_void,
    iid: *const u8,
    out: *mut *mut c_void,
) -> i32 {
    if iid.is_null() || out.is_null() {
        return E_NOINTERFACE;
    }
    let id = std::slice::from_raw_parts(iid, 16);
    if id == IID_IUNKNOWN || id == IID_ICOMPONENTHANDLER {
        let obj = &*(this as *mut ComponentHandler);
        obj.refs.fetch_add(1, Ordering::Relaxed);
        *out = this;
        K_RESULT_OK
    } else {
        *out = ptr::null_mut();
        E_NOINTERFACE
    }
}

unsafe extern "system" fn ch_add_ref(this: *mut c_void) -> u32 {
    (*(this as *mut ComponentHandler))
        .refs
        .fetch_add(1, Ordering::Relaxed)
        + 1
}

unsafe extern "system" fn ch_release(this: *mut c_void) -> u32 {
    let refs = &(*(this as *mut ComponentHandler)).refs;
    let cur = refs.load(Ordering::Relaxed);
    if cur > 1 {
        refs.fetch_sub(1, Ordering::Relaxed) - 1
    } else {
        1
    }
}

unsafe extern "system" fn ch_begin_edit(_this: *mut c_void, _id: u32) -> i32 {
    K_RESULT_OK
}
unsafe extern "system" fn ch_perform_edit(this: *mut c_void, id: u32, val: f64) -> i32 {
    let handler = &*(this as *mut ComponentHandler);
    let mut queue = handler.pending.lock();
    if let Some(entry) = queue.iter_mut().find(|(pid, _)| *pid == id) {
        entry.1 = val;
    } else {
        queue.push((id, val));
    }
    K_RESULT_OK
}
unsafe extern "system" fn ch_end_edit(_this: *mut c_void, _id: u32) -> i32 {
    K_RESULT_OK
}
unsafe extern "system" fn ch_restart(_this: *mut c_void, _flags: i32) -> i32 {
    K_RESULT_OK
}

// --- Pre-allocated IParameterChanges / IParamValueQueue (zero heap alloc in process) ---

#[repr(C)]
struct HostParamValueQueue {
    vtbl: *const IParamValueQueueVtbl,
    param_id: u32,
    value: f64,
}

#[repr(C)]
struct IParamValueQueueVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const u8, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_parameter_id: unsafe extern "system" fn(*mut c_void) -> u32,
    get_point_count: unsafe extern "system" fn(*mut c_void) -> i32,
    get_point: unsafe extern "system" fn(*mut c_void, i32, *mut i32, *mut f64) -> i32,
    add_point: unsafe extern "system" fn(*mut c_void, i32, f64, *mut i32) -> i32,
}

unsafe extern "system" fn pvq_qi(
    this: *mut c_void,
    iid: *const u8,
    out: *mut *mut c_void,
) -> i32 {
    if iid.is_null() || out.is_null() {
        return E_NOINTERFACE;
    }
    let id = std::slice::from_raw_parts(iid, 16);
    if id == IID_IUNKNOWN || id == IID_IPARAMVALUEQUEUE {
        *out = this;
        K_RESULT_OK
    } else {
        *out = ptr::null_mut();
        E_NOINTERFACE
    }
}
unsafe extern "system" fn pvq_add_ref(_this: *mut c_void) -> u32 {
    1
}
unsafe extern "system" fn pvq_release(_this: *mut c_void) -> u32 {
    1
}
unsafe extern "system" fn pvq_get_param_id(this: *mut c_void) -> u32 {
    (*(this as *mut HostParamValueQueue)).param_id
}
unsafe extern "system" fn pvq_get_point_count(_this: *mut c_void) -> i32 {
    1
}
unsafe extern "system" fn pvq_get_point(
    this: *mut c_void,
    index: i32,
    sample_offset: *mut i32,
    value: *mut f64,
) -> i32 {
    if index != 0 || sample_offset.is_null() || value.is_null() {
        return 1;
    }
    let q = &*(this as *mut HostParamValueQueue);
    *sample_offset = 0;
    *value = q.value;
    K_RESULT_OK
}
unsafe extern "system" fn pvq_add_point(
    _this: *mut c_void,
    _sample_offset: i32,
    _value: f64,
    _index: *mut i32,
) -> i32 {
    1
}

static PARAM_VALUE_QUEUE_VTBL: IParamValueQueueVtbl = IParamValueQueueVtbl {
    query_interface: pvq_qi,
    add_ref: pvq_add_ref,
    release: pvq_release,
    get_parameter_id: pvq_get_param_id,
    get_point_count: pvq_get_point_count,
    get_point: pvq_get_point,
    add_point: pvq_add_point,
};

#[repr(C)]
struct HostParameterChanges {
    vtbl: *const IParameterChangesVtbl,
    count: usize,
    queues: [HostParamValueQueue; MAX_PARAM_CHANGES],
}

#[repr(C)]
struct IParameterChangesVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const u8, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    get_parameter_count: unsafe extern "system" fn(*mut c_void) -> i32,
    get_parameter_data: unsafe extern "system" fn(*mut c_void, i32) -> *mut c_void,
    add_parameter_data: unsafe extern "system" fn(*mut c_void, *const u32, *mut i32) -> *mut c_void,
}

unsafe extern "system" fn pc_qi(
    this: *mut c_void,
    iid: *const u8,
    out: *mut *mut c_void,
) -> i32 {
    if iid.is_null() || out.is_null() {
        return E_NOINTERFACE;
    }
    let id = std::slice::from_raw_parts(iid, 16);
    if id == IID_IUNKNOWN || id == IID_IPARAMETERCHANGES {
        *out = this;
        K_RESULT_OK
    } else {
        *out = ptr::null_mut();
        E_NOINTERFACE
    }
}
unsafe extern "system" fn pc_add_ref(_this: *mut c_void) -> u32 {
    1
}
unsafe extern "system" fn pc_release(_this: *mut c_void) -> u32 {
    1
}
unsafe extern "system" fn pc_get_count(this: *mut c_void) -> i32 {
    (*(this as *mut HostParameterChanges)).count as i32
}
unsafe extern "system" fn pc_get_data(this: *mut c_void, index: i32) -> *mut c_void {
    let pc = &mut *(this as *mut HostParameterChanges);
    if index >= 0 && (index as usize) < pc.count {
        &mut pc.queues[index as usize] as *mut HostParamValueQueue as *mut c_void
    } else {
        ptr::null_mut()
    }
}
unsafe extern "system" fn pc_add_data(
    _this: *mut c_void,
    _id: *const u32,
    _index: *mut i32,
) -> *mut c_void {
    ptr::null_mut()
}

static PARAM_CHANGES_VTBL: IParameterChangesVtbl = IParameterChangesVtbl {
    query_interface: pc_qi,
    add_ref: pc_add_ref,
    release: pc_release,
    get_parameter_count: pc_get_count,
    get_parameter_data: pc_get_data,
    add_parameter_data: pc_add_data,
};

impl HostParameterChanges {
    fn new_boxed() -> Box<Self> {
        let queues = std::array::from_fn(|_| HostParamValueQueue {
            vtbl: &PARAM_VALUE_QUEUE_VTBL,
            param_id: 0,
            value: 0.0,
        });
        Box::new(Self {
            vtbl: &PARAM_CHANGES_VTBL,
            count: 0,
            queues,
        })
    }

    fn drain_from(&mut self, pending: &PendingParamEdits) -> usize {
        self.count = 0;
        let Some(mut queue) = pending.try_lock() else {
            return 0;
        };
        let n = queue.len().min(MAX_PARAM_CHANGES);
        for (i, (id, val)) in queue.drain(..n).enumerate() {
            self.queues[i].param_id = id;
            self.queues[i].value = val;
        }
        self.count = n;
        n
    }
}

static COMP_HANDLER_VTBL: ComponentHandlerVtbl = ComponentHandlerVtbl {
    query_interface: ch_qi,
    add_ref: ch_add_ref,
    release: ch_release,
    begin_edit: ch_begin_edit,
    perform_edit: ch_perform_edit,
    end_edit: ch_end_edit,
    restart_component: ch_restart,
};

// --- In-memory IBStream ---

struct StreamInner {
    data: Vec<u8>,
    pos: usize,
}

#[repr(C)]
struct MemoryStream {
    vtbl: *const IBStreamVtbl,
    refs: AtomicU32,
    inner: Mutex<StreamInner>,
}

#[repr(C)]
struct IBStreamVtbl {
    query_interface: unsafe extern "system" fn(*mut c_void, *const u8, *mut *mut c_void) -> i32,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    read: unsafe extern "system" fn(*mut c_void, *mut c_void, i32, *mut i32) -> i32,
    write: unsafe extern "system" fn(*mut c_void, *const c_void, i32, *mut i32) -> i32,
    seek: unsafe extern "system" fn(*mut c_void, i64, i32, *mut i64) -> i32,
    tell: unsafe extern "system" fn(*mut c_void, *mut i64) -> i32,
}

unsafe extern "system" fn st_qi(
    this: *mut c_void,
    iid: *const u8,
    out: *mut *mut c_void,
) -> i32 {
    if iid.is_null() || out.is_null() {
        return E_NOINTERFACE;
    }
    let id = std::slice::from_raw_parts(iid, 16);
    if id == IID_IUNKNOWN || id == IID_IBSTREAM {
        (*(this as *mut MemoryStream))
            .refs
            .fetch_add(1, Ordering::Relaxed);
        *out = this;
        K_RESULT_OK
    } else {
        *out = ptr::null_mut();
        E_NOINTERFACE
    }
}

unsafe extern "system" fn st_add_ref(this: *mut c_void) -> u32 {
    (*(this as *mut MemoryStream))
        .refs
        .fetch_add(1, Ordering::Relaxed)
        + 1
}

unsafe extern "system" fn st_release(this: *mut c_void) -> u32 {
    let refs = &(*(this as *mut MemoryStream)).refs;
    let cur = refs.load(Ordering::Relaxed);
    if cur > 1 {
        refs.fetch_sub(1, Ordering::Relaxed) - 1
    } else {
        1
    }
}

unsafe extern "system" fn st_read(
    this: *mut c_void,
    buffer: *mut c_void,
    num_bytes: i32,
    num_read: *mut i32,
) -> i32 {
    if buffer.is_null() || num_bytes < 0 {
        return 1;
    }
    let stream = &*(this as *mut MemoryStream);
    let mut inner = stream.inner.lock();
    let avail = inner.data.len().saturating_sub(inner.pos);
    let to_read = (num_bytes as usize).min(avail);
    if to_read > 0 {
        ptr::copy_nonoverlapping(
            inner.data.as_ptr().add(inner.pos),
            buffer as *mut u8,
            to_read,
        );
        inner.pos += to_read;
    }
    if !num_read.is_null() {
        *num_read = to_read as i32;
    }
    K_RESULT_OK
}

unsafe extern "system" fn st_write(
    this: *mut c_void,
    buffer: *const c_void,
    num_bytes: i32,
    num_written: *mut i32,
) -> i32 {
    if buffer.is_null() || num_bytes < 0 {
        return 1;
    }
    let stream = &*(this as *mut MemoryStream);
    let mut inner = stream.inner.lock();
    let n = num_bytes as usize;
    let end = inner.pos + n;
    if end > inner.data.len() {
        inner.data.resize(end, 0);
    }
    let pos = inner.pos;
    ptr::copy_nonoverlapping(
        buffer as *const u8,
        inner.data.as_mut_ptr().add(pos),
        n,
    );
    inner.pos = end;
    if !num_written.is_null() {
        *num_written = num_bytes;
    }
    K_RESULT_OK
}

unsafe extern "system" fn st_seek(
    this: *mut c_void,
    pos: i64,
    mode: i32,
    result: *mut i64,
) -> i32 {
    let stream = &*(this as *mut MemoryStream);
    let mut inner = stream.inner.lock();
    let base = match mode {
        K_SEEK_SET => 0i64,
        K_SEEK_CUR => inner.pos as i64,
        K_SEEK_END => inner.data.len() as i64,
        _ => return 1,
    };
    let next = (base + pos).max(0) as usize;
    inner.pos = next;
    if !result.is_null() {
        *result = next as i64;
    }
    K_RESULT_OK
}

unsafe extern "system" fn st_tell(this: *mut c_void, pos: *mut i64) -> i32 {
    if !pos.is_null() {
        let stream = &*(this as *mut MemoryStream);
        *pos = stream.inner.lock().pos as i64;
    }
    K_RESULT_OK
}

static IBSTREAM_VTBL: IBStreamVtbl = IBStreamVtbl {
    query_interface: st_qi,
    add_ref: st_add_ref,
    release: st_release,
    read: st_read,
    write: st_write,
    seek: st_seek,
    tell: st_tell,
};

fn make_memory_stream(initial: Vec<u8>) -> Box<MemoryStream> {
    Box::new(MemoryStream {
        vtbl: &IBSTREAM_VTBL,
        refs: AtomicU32::new(1),
        inner: Mutex::new(StreamInner {
            data: initial,
            pos: 0,
        }),
    })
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

pub struct Vst3Plugin {
    factory: *mut c_void,
    component: *mut c_void,
    processor: *mut c_void,
    controller: *mut c_void,
    split_controller: bool,
    view: *mut c_void,
    host_app: Box<HostApplication>,
    comp_handler: Box<ComponentHandler>,
    pending_edits: PendingParamEdits,
    param_changes: Box<HostParameterChanges>,
    // Keep library pinned for process lifetime so multi-instance VST3 globals stay valid.
    lib: std::mem::ManuallyDrop<Library>,
    name: String,
    vendor: String,
    path: String,
    in_channels: usize,
    out_channels: usize,
    has_in_bus: bool,
    has_out_bus: bool,
    in_bufs: Box<[[f32; MAX_PROCESS_FRAMES]; 2]>,
    out_bufs: Box<[[f32; MAX_PROCESS_FRAMES]; 2]>,
    in_ptrs: [*mut f32; 2],
    out_ptrs: [*mut f32; 2],
}

// SAFETY: Serialized via Mutex for lifecycle/GUI calls and try_lock on audio thread.
unsafe impl Send for Vst3Plugin {}

impl Vst3Plugin {
    pub fn load(path: &str, sample_rate: f64, max_frames: usize) -> Result<Self, PluginError> {
        unsafe {
            let lib = Library::new(path).map_err(|e| PluginError::LoadLibrary {
                path: path.to_string(),
                msg: e.to_string(),
            })?;

            if crate::types::mark_vst3_module_initialized(path) {
                #[cfg(windows)]
                if let Ok(init_dll) = lib.get::<unsafe extern "C" fn() -> bool>(b"InitDll\0") {
                    let _ = init_dll();
                }
                #[cfg(target_os = "linux")]
                if let Ok(mod_entry) =
                    lib.get::<unsafe extern "C" fn(*mut c_void) -> bool>(b"ModuleEntry\0")
                {
                    let _ = mod_entry(ptr::null_mut());
                }
            }

            let get_factory: Symbol<unsafe extern "C" fn() -> *mut c_void> = lib
                .get(b"GetPluginFactory\0")
                .map_err(|_| PluginError::MissingEntryPoint(path.to_string()))?;

            let factory = get_factory();
            if factory.is_null() {
                return Err(PluginError::InitFailed(format!(
                    "GetPluginFactory mengembalikan NULL untuk `{path}`"
                )));
            }

            let mut f_info = std::mem::zeroed::<PFactoryInfo>();
            let get_fi: unsafe extern "system" fn(*mut c_void, *mut PFactoryInfo) -> i32 =
                vtbl_fn(factory, 3);
            let _ = get_fi(factory, &mut f_info);
            let vendor =
                c_bytes_to_string(&f_info.vendor).unwrap_or_else(|| "VST3".to_string());

            let count_classes: unsafe extern "system" fn(*mut c_void) -> i32 =
                vtbl_fn(factory, 4);
            let get_class_info: unsafe extern "system" fn(
                *mut c_void,
                i32,
                *mut PClassInfo,
            ) -> i32 = vtbl_fn(factory, 5);
            let create_inst: unsafe extern "system" fn(
                *mut c_void,
                *const u8,
                *const u8,
                *mut *mut c_void,
            ) -> i32 = vtbl_fn(factory, 6);

            let count = count_classes(factory);
            let mut chosen: Option<PClassInfo> = None;
            for i in 0..count {
                let mut ci = std::mem::zeroed::<PClassInfo>();
                if get_class_info(factory, i, &mut ci) == K_RESULT_OK {
                    let cat = c_bytes_to_string(&ci.category).unwrap_or_default();
                    if cat == "Audio Module Class" {
                        chosen = Some(ci);
                        break;
                    }
                }
            }
            let Some(ci) = chosen else {
                com_release(factory);
                return Err(PluginError::InitFailed(format!(
                    "Tidak ada Audio Module Class pada `{path}`"
                )));
            };

            let fallback_name = Path::new(path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("VST3 Plugin")
                .to_string();
            let name = c_bytes_to_string(&ci.name).unwrap_or(fallback_name);

            let mut component: *mut c_void = ptr::null_mut();
            let hr = create_inst(
                factory,
                ci.cid.as_ptr(),
                IID_ICOMPONENT.as_ptr(),
                &mut component,
            );
            if hr != K_RESULT_OK || component.is_null() {
                com_release(factory);
                return Err(PluginError::InitFailed(format!(
                    "createInstance(IComponent) gagal (hr={hr})"
                )));
            }

            let pending_edits: PendingParamEdits = Arc::new(Mutex::new(Vec::with_capacity(MAX_PARAM_CHANGES)));
            let mut host_app = Box::new(HostApplication {
                vtbl: &HOST_APP_VTBL,
                refs: AtomicU32::new(1),
            });
            let mut comp_handler = Box::new(ComponentHandler {
                vtbl: &COMP_HANDLER_VTBL,
                refs: AtomicU32::new(1),
                pending: pending_edits.clone(),
            });

            let comp_init: unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32 =
                vtbl_fn(component, 3);
            let hr = comp_init(component, host_app.as_mut() as *mut _ as *mut c_void);
            if hr != K_RESULT_OK {
                com_release(component);
                com_release(factory);
                return Err(PluginError::InitFailed(format!(
                    "IComponent::initialize gagal (hr={hr})"
                )));
            }

            let processor = com_qi(component, &IID_IAUDIOPROCESSOR);
            if processor.is_null() {
                let terminate: unsafe extern "system" fn(*mut c_void) -> i32 =
                    vtbl_fn(component, 4);
                let _ = terminate(component);
                com_release(component);
                com_release(factory);
                return Err(PluginError::InitFailed(
                    "Plugin tidak mengimplementasikan IAudioProcessor".to_string(),
                ));
            }

            // Single-component (nih-plug) vs dual-component (JUCE / Steinberg SDK)
            let mut controller = com_qi(component, &IID_IEDITCONTROLLER);
            let mut split_controller = false;
            if controller.is_null() {
                let get_ctrl_id: unsafe extern "system" fn(*mut c_void, *mut u8) -> i32 =
                    vtbl_fn(component, 5);
                let mut ctrl_cid = [0u8; 16];
                if get_ctrl_id(component, ctrl_cid.as_mut_ptr()) == K_RESULT_OK {
                    let mut c_ptr: *mut c_void = ptr::null_mut();
                    if create_inst(
                        factory,
                        ctrl_cid.as_ptr(),
                        IID_IEDITCONTROLLER.as_ptr(),
                        &mut c_ptr,
                    ) == K_RESULT_OK
                        && !c_ptr.is_null()
                    {
                        let ctrl_init: unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32 =
                            vtbl_fn(c_ptr, 3);
                        let _ = ctrl_init(c_ptr, host_app.as_mut() as *mut _ as *mut c_void);
                        controller = c_ptr;
                        split_controller = true;
                    }
                }
            }

            if !controller.is_null() {
                let set_ch: unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32 =
                    vtbl_fn(controller, 16);
                let _ = set_ch(controller, comp_handler.as_mut() as *mut _ as *mut c_void);
            }

            let get_bus_count: unsafe extern "system" fn(*mut c_void, i32, i32) -> i32 =
                vtbl_fn(component, 7);
            let get_bus_info: unsafe extern "system" fn(
                *mut c_void,
                i32,
                i32,
                i32,
                *mut BusInfo,
            ) -> i32 = vtbl_fn(component, 8);
            let activate_bus: unsafe extern "system" fn(*mut c_void, i32, i32, i32, u8) -> i32 =
                vtbl_fn(component, 10);

            let has_in_bus = get_bus_count(component, K_AUDIO, K_INPUT) > 0;
            let has_out_bus = get_bus_count(component, K_AUDIO, K_OUTPUT) > 0;

            let mut in_channels = 2usize;
            if has_in_bus {
                let mut bi = std::mem::zeroed::<BusInfo>();
                if get_bus_info(component, K_AUDIO, K_INPUT, 0, &mut bi) == K_RESULT_OK {
                    in_channels = (bi.channel_count as usize).clamp(1, 2);
                }
                let _ = activate_bus(component, K_AUDIO, K_INPUT, 0, 1);
            }
            let mut out_channels = 2usize;
            if has_out_bus {
                let mut bi = std::mem::zeroed::<BusInfo>();
                if get_bus_info(component, K_AUDIO, K_OUTPUT, 0, &mut bi) == K_RESULT_OK {
                    out_channels = (bi.channel_count as usize).clamp(1, 2);
                }
                let _ = activate_bus(component, K_AUDIO, K_OUTPUT, 0, 1);
            }

            let mut plugin = Self {
                factory,
                component,
                processor,
                controller,
                split_controller,
                view: ptr::null_mut(),
                host_app,
                comp_handler,
                pending_edits,
                param_changes: HostParameterChanges::new_boxed(),
                lib: std::mem::ManuallyDrop::new(lib),
                name,
                vendor,
                path: path.to_string(),
                in_channels,
                out_channels,
                has_in_bus,
                has_out_bus,
                in_bufs: Box::new([[0.0; MAX_PROCESS_FRAMES]; 2]),
                out_bufs: Box::new([[0.0; MAX_PROCESS_FRAMES]; 2]),
                in_ptrs: [ptr::null_mut(); 2],
                out_ptrs: [ptr::null_mut(); 2],
            };
            plugin.prepare(sample_rate, max_frames);
            Ok(plugin)
        }
    }
}

impl HostedPlugin for Vst3Plugin {
    fn format(&self) -> PluginFormat {
        PluginFormat::Vst3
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
        !self.controller.is_null()
    }

    fn prepare(&mut self, sample_rate: f64, max_frames: usize) {
        unsafe {
            let set_processing: unsafe extern "system" fn(*mut c_void, u8) -> i32 =
                vtbl_fn(self.processor, 8);
            let set_active: unsafe extern "system" fn(*mut c_void, u8) -> i32 =
                vtbl_fn(self.component, 11);
            let _ = set_processing(self.processor, 0);
            let _ = set_active(self.component, 0);

            let setup_fn: unsafe extern "system" fn(*mut c_void, *mut ProcessSetup) -> i32 =
                vtbl_fn(self.processor, 7);
            let mut setup = ProcessSetup {
                process_mode: K_REALTIME,
                symbolic_sample_size: K_SAMPLE_32,
                max_samples_per_block: max_frames.clamp(16, MAX_PROCESS_FRAMES) as i32,
                sample_rate,
            };
            let _ = setup_fn(self.processor, &mut setup);

            let _ = set_active(self.component, 1);
            let _ = set_processing(self.processor, 1);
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

        if self.in_channels == 1 {
            for i in 0..frames {
                self.in_bufs[0][i] = 0.5 * (in_l[i] + in_r[i]);
            }
        } else {
            self.in_bufs[0][..frames].copy_from_slice(&in_l[..frames]);
            self.in_bufs[1][..frames].copy_from_slice(&in_r[..frames]);
        }
        self.out_bufs[0][..frames].fill(0.0);
        self.out_bufs[1][..frames].fill(0.0);

        self.in_ptrs[0] = self.in_bufs[0].as_mut_ptr();
        self.in_ptrs[1] = self.in_bufs[1].as_mut_ptr();
        self.out_ptrs[0] = self.out_bufs[0].as_mut_ptr();
        self.out_ptrs[1] = self.out_bufs[1].as_mut_ptr();

        let mut in_bus = AudioBusBuffers {
            num_channels: self.in_channels as i32,
            silence_flags: 0,
            channel_buffers_32: self.in_ptrs.as_mut_ptr(),
        };
        let mut out_bus = AudioBusBuffers {
            num_channels: self.out_channels as i32,
            silence_flags: 0,
            channel_buffers_32: self.out_ptrs.as_mut_ptr(),
        };
        let param_count = self.param_changes.drain_from(&self.pending_edits);
        let input_param_ptr = if param_count > 0 {
            self.param_changes.as_mut() as *mut HostParameterChanges as *mut c_void
        } else {
            ptr::null_mut()
        };
        let mut data = ProcessData {
            process_mode: K_REALTIME,
            symbolic_sample_size: K_SAMPLE_32,
            num_samples: frames as i32,
            num_inputs: if self.has_in_bus { 1 } else { 0 },
            num_outputs: if self.has_out_bus { 1 } else { 0 },
            inputs: if self.has_in_bus {
                &mut in_bus
            } else {
                ptr::null_mut()
            },
            outputs: if self.has_out_bus {
                &mut out_bus
            } else {
                ptr::null_mut()
            },
            input_parameter_changes: input_param_ptr,
            output_parameter_changes: ptr::null_mut(),
            input_events: ptr::null_mut(),
            output_events: ptr::null_mut(),
            process_context: ptr::null_mut(),
        };

        unsafe {
            let process_fn: unsafe extern "system" fn(*mut c_void, *mut ProcessData) -> i32 =
                vtbl_fn(self.processor, 9);
            let _ = process_fn(self.processor, &mut data);
        }

        if self.out_channels >= 2 {
            out_l[..frames].copy_from_slice(&self.out_bufs[0][..frames]);
            out_r[..frames].copy_from_slice(&self.out_bufs[1][..frames]);
        } else {
            out_l[..frames].copy_from_slice(&self.out_bufs[0][..frames]);
            out_r[..frames].copy_from_slice(&self.out_bufs[0][..frames]);
        }
    }

    fn flush_pending_params(&mut self) {
        let count = self.param_changes.drain_from(&self.pending_edits);
        if count == 0 {
            return;
        }
        let mut data = ProcessData {
            process_mode: K_REALTIME,
            symbolic_sample_size: K_SAMPLE_32,
            num_samples: 0,
            num_inputs: 0,
            num_outputs: 0,
            inputs: ptr::null_mut(),
            outputs: ptr::null_mut(),
            input_parameter_changes: self.param_changes.as_mut() as *mut HostParameterChanges
                as *mut c_void,
            output_parameter_changes: ptr::null_mut(),
            input_events: ptr::null_mut(),
            output_events: ptr::null_mut(),
            process_context: ptr::null_mut(),
        };
        unsafe {
            let process_fn: unsafe extern "system" fn(*mut c_void, *mut ProcessData) -> i32 =
                vtbl_fn(self.processor, 9);
            let _ = process_fn(self.processor, &mut data);
        }
    }

    fn save_state(&mut self) -> Result<SavedPluginState, PluginError> {
        self.flush_pending_params();
        unsafe {
            let mut comp_stream = make_memory_stream(Vec::new());
            let get_state: unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32 =
                vtbl_fn(self.component, 13);
            let hr = get_state(self.component, comp_stream.as_mut() as *mut _ as *mut c_void);
            let comp_bytes = if hr == K_RESULT_OK {
                let b = comp_stream.inner.lock().data.clone();
                if b.is_empty() { None } else { Some(b) }
            } else {
                None
            };

            let mut ctrl_bytes = None;
            if self.split_controller && !self.controller.is_null() {
                let mut ctrl_stream = make_memory_stream(Vec::new());
                let c_get_state: unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32 =
                    vtbl_fn(self.controller, 7);
                if c_get_state(self.controller, ctrl_stream.as_mut() as *mut _ as *mut c_void)
                    == K_RESULT_OK
                {
                    let b = ctrl_stream.inner.lock().data.clone();
                    if !b.is_empty() {
                        ctrl_bytes = Some(b);
                    }
                }
            }

            Ok(SavedPluginState {
                state_bytes: comp_bytes,
                controller_state_bytes: ctrl_bytes,
                params: None,
            })
        }
    }

    fn load_state(&mut self, state: &SavedPluginState) -> Result<(), PluginError> {
        unsafe {
            if let Some(ref bytes) = state.state_bytes {
                if !bytes.is_empty() {
                    let mut stream = make_memory_stream(bytes.clone());
                    let set_state: unsafe extern "system" fn(*mut c_void, *mut c_void) -> i32 =
                        vtbl_fn(self.component, 12);
                    let _ = set_state(self.component, stream.as_mut() as *mut _ as *mut c_void);

                    if self.split_controller && !self.controller.is_null() {
                        stream.inner.lock().pos = 0;
                        let set_comp_state: unsafe extern "system" fn(
                            *mut c_void,
                            *mut c_void,
                        ) -> i32 = vtbl_fn(self.controller, 5);
                        let _ = set_comp_state(
                            self.controller,
                            stream.as_mut() as *mut _ as *mut c_void,
                        );
                    }
                }
            }

            if self.split_controller && !self.controller.is_null() {
                if let Some(ref bytes) = state.controller_state_bytes {
                    if !bytes.is_empty() {
                        let mut stream = make_memory_stream(bytes.clone());
                        let set_ctrl_state: unsafe extern "system" fn(
                            *mut c_void,
                            *mut c_void,
                        ) -> i32 = vtbl_fn(self.controller, 6);
                        let _ = set_ctrl_state(
                            self.controller,
                            stream.as_mut() as *mut _ as *mut c_void,
                        );
                    }
                }
            }
            Ok(())
        }
    }

    fn editor_size(&mut self) -> Option<(i32, i32)> {
        if self.controller.is_null() {
            return None;
        }
        unsafe {
            let view = if !self.view.is_null() {
                self.view
            } else {
                let create_view: unsafe extern "system" fn(
                    *mut c_void,
                    *const c_char,
                ) -> *mut c_void = vtbl_fn(self.controller, 17);
                let v = create_view(self.controller, c"editor".as_ptr());
                if v.is_null() {
                    return None;
                }
                self.view = v;
                v
            };
            let mut vr = ViewRect {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            let get_size: unsafe extern "system" fn(*mut c_void, *mut ViewRect) -> i32 =
                vtbl_fn(view, 9);
            if get_size(view, &mut vr) == K_RESULT_OK {
                let w = vr.right - vr.left;
                let h = vr.bottom - vr.top;
                if w > 0 && h > 0 {
                    return Some((w, h));
                }
            }
            None
        }
    }

    unsafe fn open_editor(&mut self, hwnd: NativeWindowHandle) -> Result<(i32, i32), PluginError> {
        if self.controller.is_null() {
            return Err(PluginError::NoEditor);
        }
        if self.view.is_null() {
            let create_view: unsafe extern "system" fn(*mut c_void, *const c_char) -> *mut c_void =
                vtbl_fn(self.controller, 17);
            let v = create_view(self.controller, c"editor".as_ptr());
            if v.is_null() {
                return Err(PluginError::NoEditor);
            }
            self.view = v;
        }

        let size = self.editor_size().unwrap_or((640, 400));
        let attached: unsafe extern "system" fn(*mut c_void, *mut c_void, *const c_char) -> i32 =
            vtbl_fn(self.view, 4);
        #[cfg(windows)]
        let platform_type = c"HWND";
        #[cfg(target_os = "linux")]
        let platform_type = c"X11EmbedWindowID";
        #[cfg(not(any(windows, target_os = "linux")))]
        let platform_type = c"HWND";
        let hr = attached(self.view, hwnd as *mut c_void, platform_type.as_ptr());
        if hr != K_RESULT_OK {
            com_release(self.view);
            self.view = ptr::null_mut();
            return Err(PluginError::InitFailed(format!(
                "IPlugView::attached gagal (hr={hr})"
            )));
        }
        Ok(size)
    }

    unsafe fn close_editor(&mut self) {
        if !self.view.is_null() {
            let removed: unsafe extern "system" fn(*mut c_void) -> i32 = vtbl_fn(self.view, 5);
            let _ = removed(self.view);
            com_release(self.view);
            self.view = ptr::null_mut();
        }
    }
}

impl Drop for Vst3Plugin {
    fn drop(&mut self) {
        unsafe {
            self.close_editor();
            let set_processing: unsafe extern "system" fn(*mut c_void, u8) -> i32 =
                vtbl_fn(self.processor, 8);
            let set_active: unsafe extern "system" fn(*mut c_void, u8) -> i32 =
                vtbl_fn(self.component, 11);
            let _ = set_processing(self.processor, 0);
            let _ = set_active(self.component, 0);
            com_release(self.processor);

            if !self.controller.is_null() {
                if self.split_controller {
                    let term: unsafe extern "system" fn(*mut c_void) -> i32 =
                        vtbl_fn(self.controller, 4);
                    let _ = term(self.controller);
                }
                com_release(self.controller);
            }

            let term: unsafe extern "system" fn(*mut c_void) -> i32 = vtbl_fn(self.component, 4);
            let _ = term(self.component);
            com_release(self.component);
            com_release(self.factory);

            // Never call ExitDll/ModuleExit or FreeLibrary mid-process while sibling instances may run.
            crate::types::pin_plugin_library(std::mem::ManuallyDrop::take(&mut self.lib));
            // Keep host_app and comp_handler dropped automatically after plugin COM teardown.
            let _ = (&self.host_app, &self.comp_handler);
        }
    }
}

#[cfg(test)]
impl Vst3Plugin {
    pub(crate) fn debug_find_param_id(&self, title_needle: &str) -> Option<u32> {
        #[repr(C)]
        struct ParameterInfo {
            id: u32,
            title: [u16; 128],
            short_title: [u16; 128],
            units: [u16; 128],
            step_count: i32,
            default_normalized_value: f64,
            unit_id: i32,
            flags: i32,
        }
        unsafe {
            let get_count: unsafe extern "system" fn(*mut c_void) -> i32 =
                vtbl_fn(self.controller, 8);
            let get_info: unsafe extern "system" fn(*mut c_void, i32, *mut ParameterInfo) -> i32 =
                vtbl_fn(self.controller, 9);
            let count = get_count(self.controller);
            for i in 0..count {
                let mut info = std::mem::zeroed::<ParameterInfo>();
                if get_info(self.controller, i, &mut info) == K_RESULT_OK {
                    let end = info.title.iter().position(|&c| c == 0).unwrap_or(128);
                    let title = String::from_utf16_lossy(&info.title[..end]);
                    if title == title_needle {
                        return Some(info.id);
                    }
                }
            }
            None
        }
    }

    pub(crate) fn debug_get_param_normalized(&self, id: u32) -> f64 {
        unsafe {
            let get_norm: unsafe extern "system" fn(*mut c_void, u32) -> f64 =
                vtbl_fn(self.controller, 14);
            get_norm(self.controller, id)
        }
    }

    pub(crate) fn debug_simulate_perform_edit(&mut self, id: u32, normalized: f64) {
        unsafe {
            ch_perform_edit(
                self.comp_handler.as_mut() as *mut ComponentHandler as *mut c_void,
                id,
                normalized,
            );
        }
    }
}
