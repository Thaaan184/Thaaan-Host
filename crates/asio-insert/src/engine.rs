//! Real-time Voicemeeter Insert Virtual ASIO engine running on a dedicated STA COM thread.

use crate::convert::{
    read_asio_buffer, strip_channel_index, write_asio_buffer, SampleFormat, STRIP_COUNT,
    TOTAL_HOST_CHANNELS,
};
use crate::raw::{
    c_bytes_to_string, is_asio_ok, AsioBufferInfo, AsioCallbacks, AsioChannelInfo, IAsio,
    ASIO_TRUE, K_ASIO_BUFFER_SIZE_CHANGE, K_ASIO_ENGINE_VERSION, K_ASIO_LATENCIES_CHANGED,
    K_ASIO_RESET_REQUEST, K_ASIO_RESYNC_REQUEST, K_ASIO_SELECTOR_SUPPORTED,
    K_ASIO_SUPPORTS_TIME_INFO, VOICEMEETER_INSERT_CLSID,
};
use atomic_float::AtomicF32;
use parking_lot::{Condvar, Mutex};
use std::ffi::{c_char, c_void};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use thiserror::Error;
use windows_sys::core::GUID;
use windows_sys::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows_sys::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW,
};

const MAX_BLOCK_FRAMES: usize = 4096;
const TOTAL_BUFFER_INFOS: usize = TOTAL_HOST_CHANNELS * 2; // 6 inputs + 6 outputs

#[derive(Debug, Error)]
pub enum AsioError {
    #[error("COM init failed (HRESULT 0x{0:08X})")]
    ComInit(i32),
    #[error("Voicemeeter Insert ASIO driver could not be opened (HRESULT 0x{0:08X}). Make sure Voicemeeter Banana or Potato is running and no other ASIO insert host is active.")]
    CreateInstance(i32),
    #[error("ASIO init failed: {0}")]
    Init(String),
    #[error("Not enough channels: in={0}, out={1} (need at least {TOTAL_HOST_CHANNELS})")]
    InsufficientChannels(i32, i32),
    #[error("Unsupported ASIO sample format: {0}")]
    UnsupportedFormat(i32),
    #[error("ASIO call `{0}` failed (code={1}): {2}")]
    DriverCall(&'static str, i32, String),
}

pub struct StripAudioBlock<'a> {
    pub strip_index: usize,
    pub sample_rate: f32,
    pub frames: usize,
    pub insert_active: bool,
    pub in_l: &'a [f32],
    pub in_r: &'a [f32],
    pub out_l: &'a mut [f32],
    pub out_r: &'a mut [f32],
}

pub type ProcessCallback = Arc<dyn Fn(&mut StripAudioBlock<'_>) + Send + Sync>;

#[derive(Debug, Clone, serde::Serialize)]
pub struct AsioStatusSnapshot {
    pub connected: bool,
    pub driver_name: String,
    pub sample_rate: u32,
    pub buffer_size: u32,
    pub cpu_load_pct: f32,
    pub xrun_count: u64,
    pub sample_format: String,
    pub last_error: Option<String>,
    pub in_peaks: [[f32; 2]; STRIP_COUNT],
    pub out_peaks: [[f32; 2]; STRIP_COUNT],
}

pub struct AsioSharedState {
    connected: AtomicBool,
    ui_visible: AtomicBool,
    strip_insert_mask: AtomicU8,
    sample_rate_hz: AtomicU32,
    buffer_size: AtomicU32,
    cpu_load_pct: AtomicF32,
    xrun_count: AtomicU64,
    callback_count: AtomicU64,
    in_peaks: [[AtomicF32; 2]; STRIP_COUNT],
    out_peaks: [[AtomicF32; 2]; STRIP_COUNT],
    driver_name: Mutex<String>,
    sample_format: Mutex<String>,
    last_error: Mutex<Option<String>>,
}

impl Default for AsioSharedState {
    fn default() -> Self {
        Self::new()
    }
}

impl AsioSharedState {
    pub fn new() -> Self {
        Self {
            connected: AtomicBool::new(false),
            ui_visible: AtomicBool::new(false),
            strip_insert_mask: AtomicU8::new(0b111),
            sample_rate_hz: AtomicU32::new(48_000),
            buffer_size: AtomicU32::new(0),
            cpu_load_pct: AtomicF32::new(0.0),
            xrun_count: AtomicU64::new(0),
            callback_count: AtomicU64::new(0),
            in_peaks: Default::default(),
            out_peaks: Default::default(),
            driver_name: Mutex::new("Voicemeeter Insert Virtual ASIO".to_string()),
            sample_format: Mutex::new(String::new()),
            last_error: Mutex::new(None),
        }
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Acquire)
    }

    pub fn set_ui_visible(&self, visible: bool) {
        self.ui_visible.store(visible, Ordering::Release);
        if !visible {
            for s in 0..STRIP_COUNT {
                for c in 0..2 {
                    self.in_peaks[s][c].store(0.0, Ordering::Relaxed);
                    self.out_peaks[s][c].store(0.0, Ordering::Relaxed);
                }
            }
        }
    }

    pub fn set_strip_insert_mask(&self, mask: u8) {
        self.strip_insert_mask.store(mask, Ordering::Release);
    }

    pub fn is_strip_insert_active(&self, idx: usize) -> bool {
        if idx >= STRIP_COUNT {
            return false;
        }
        (self.strip_insert_mask.load(Ordering::Acquire) & (1 << idx)) != 0
    }

    pub fn snapshot_and_drain_peaks(&self) -> AsioStatusSnapshot {
        let mut in_peaks = [[0.0f32; 2]; STRIP_COUNT];
        let mut out_peaks = [[0.0f32; 2]; STRIP_COUNT];
        for s in 0..STRIP_COUNT {
            for c in 0..2 {
                in_peaks[s][c] = self.in_peaks[s][c].swap(0.0, Ordering::Relaxed);
                out_peaks[s][c] = self.out_peaks[s][c].swap(0.0, Ordering::Relaxed);
            }
        }
        AsioStatusSnapshot {
            connected: self.connected.load(Ordering::Acquire),
            driver_name: self.driver_name.lock().clone(),
            sample_rate: self.sample_rate_hz.load(Ordering::Relaxed),
            buffer_size: self.buffer_size.load(Ordering::Relaxed),
            cpu_load_pct: self.cpu_load_pct.load(Ordering::Relaxed),
            xrun_count: self.xrun_count.load(Ordering::Relaxed),
            sample_format: self.sample_format.lock().clone(),
            last_error: self.last_error.lock().clone(),
            in_peaks,
            out_peaks,
        }
    }

    fn set_error(&self, msg: Option<String>) {
        *self.last_error.lock() = msg;
    }

    #[inline]
    fn store_peak(target: &AtomicF32, buf: &[f32]) {
        let mut peak = 0.0f32;
        for &x in buf {
            let a = x.abs();
            if a > peak {
                peak = a;
            }
        }
        let mut cur = target.load(Ordering::Relaxed);
        while peak > cur {
            match target.compare_exchange_weak(cur, peak, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => break,
                Err(next) => cur = next,
            }
        }
    }
}

type WakeSignal = Arc<(Mutex<bool>, Condvar)>;

fn notify_wake(wake: &WakeSignal) {
    let (lock, cv) = wake.as_ref();
    *lock.lock() = true;
    cv.notify_all();
}

fn wait_wake(wake: &WakeSignal, timeout: Duration) {
    let (lock, cv) = wake.as_ref();
    let mut guard = lock.lock();
    if !*guard {
        let _ = cv.wait_for(&mut guard, timeout);
    }
    *guard = false;
}

struct ActiveCallbackContext {
    asio: *mut IAsio,
    buffer_infos: [AsioBufferInfo; TOTAL_BUFFER_INFOS],
    in_formats: [SampleFormat; TOTAL_HOST_CHANNELS],
    out_formats: [SampleFormat; TOTAL_HOST_CHANNELS],
    buffer_size: usize,
    sample_rate: f32,
    shared: Arc<AsioSharedState>,
    process_cb: ProcessCallback,
    reset_requested: Arc<AtomicBool>,
    wake: WakeSignal,
    // Pre-allocated audio scratch buffers (never resized in callback).
    in_l: [[f32; MAX_BLOCK_FRAMES]; STRIP_COUNT],
    in_r: [[f32; MAX_BLOCK_FRAMES]; STRIP_COUNT],
    out_l: [[f32; MAX_BLOCK_FRAMES]; STRIP_COUNT],
    out_r: [[f32; MAX_BLOCK_FRAMES]; STRIP_COUNT],
}

static ACTIVE_CTX: AtomicPtr<ActiveCallbackContext> = AtomicPtr::new(ptr::null_mut());
static IN_CALLBACK: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn asio_buffer_switch(double_buffer_index: i32, _direct_process: i32) {
    let ctx_ptr = ACTIVE_CTX.load(Ordering::Acquire);
    if ctx_ptr.is_null() {
        return;
    }
    IN_CALLBACK.fetch_add(1, Ordering::AcqRel);
    let ctx_ptr = ACTIVE_CTX.load(Ordering::Acquire);
    if !ctx_ptr.is_null() {
        let start = Instant::now();
        let ctx = &mut *ctx_ptr;
        ctx.shared.callback_count.fetch_add(1, Ordering::Relaxed);
        let idx = (double_buffer_index & 1) as usize;
        let frames = ctx.buffer_size.min(MAX_BLOCK_FRAMES);
        let ui_vis = ctx.shared.ui_visible.load(Ordering::Relaxed);
        let ins_mask = ctx.shared.strip_insert_mask.load(Ordering::Relaxed);

        for strip in 0..STRIP_COUNT {
            let Some(ch_l) = strip_channel_index(strip, 0) else {
                continue;
            };
            let Some(ch_r) = strip_channel_index(strip, 1) else {
                continue;
            };

            let in_ptr_l = ctx.buffer_infos[ch_l].buffers[idx] as *const u8;
            let in_ptr_r = ctx.buffer_infos[ch_r].buffers[idx] as *const u8;
            let out_ptr_l = ctx.buffer_infos[TOTAL_HOST_CHANNELS + ch_l].buffers[idx] as *mut u8;
            let out_ptr_r = ctx.buffer_infos[TOTAL_HOST_CHANNELS + ch_r].buffers[idx] as *mut u8;
            let insert_active = (ins_mask & (1 << strip)) != 0;

            read_asio_buffer(in_ptr_l, ctx.in_formats[ch_l], &mut ctx.in_l[strip][..frames]);
            read_asio_buffer(in_ptr_r, ctx.in_formats[ch_r], &mut ctx.in_r[strip][..frames]);

            if ui_vis {
                AsioSharedState::store_peak(&ctx.shared.in_peaks[strip][0], &ctx.in_l[strip][..frames]);
                AsioSharedState::store_peak(&ctx.shared.in_peaks[strip][1], &ctx.in_r[strip][..frames]);
            }

            let mut block = StripAudioBlock {
                strip_index: strip,
                sample_rate: ctx.sample_rate,
                frames,
                insert_active,
                in_l: &ctx.in_l[strip][..frames],
                in_r: &ctx.in_r[strip][..frames],
                out_l: &mut ctx.out_l[strip][..frames],
                out_r: &mut ctx.out_r[strip][..frames],
            };
            (ctx.process_cb)(&mut block);

            if ui_vis {
                AsioSharedState::store_peak(
                    &ctx.shared.out_peaks[strip][0],
                    &ctx.out_l[strip][..frames],
                );
                AsioSharedState::store_peak(
                    &ctx.shared.out_peaks[strip][1],
                    &ctx.out_r[strip][..frames],
                );
            }

            write_asio_buffer(
                out_ptr_l,
                ctx.out_formats[ch_l],
                &ctx.out_l[strip][..frames],
            );
            write_asio_buffer(
                out_ptr_r,
                ctx.out_formats[ch_r],
                &ctx.out_r[strip][..frames],
            );
        }

        let elapsed_s = start.elapsed().as_secs_f32();
        let budget_s = (frames as f32) / ctx.sample_rate.max(8_000.0);
        if budget_s > 0.0 {
            let load = (elapsed_s / budget_s) * 100.0;
            let prev = ctx.shared.cpu_load_pct.load(Ordering::Relaxed);
            let smoothed = prev * 0.85 + load * 0.15;
            ctx.shared.cpu_load_pct.store(smoothed, Ordering::Relaxed);
            if load >= 100.0 {
                ctx.shared.xrun_count.fetch_add(1, Ordering::Relaxed);
            }
        }

        if !ctx.asio.is_null() {
            let _ = ((*(*ctx.asio).vtbl).output_ready)(ctx.asio);
        }
    }
    IN_CALLBACK.fetch_sub(1, Ordering::AcqRel);
}

unsafe extern "C" fn asio_sample_rate_did_change(_s_rate: f64) {
    let ctx_ptr = ACTIVE_CTX.load(Ordering::Acquire);
    if !ctx_ptr.is_null() {
        let ctx = &*ctx_ptr;
        ctx.reset_requested.store(true, Ordering::Release);
        notify_wake(&ctx.wake);
    }
}

unsafe extern "C" fn asio_message(
    selector: i32,
    value: i32,
    _message: *mut c_void,
    _opt: *mut f64,
) -> i32 {
    match selector {
        K_ASIO_SELECTOR_SUPPORTED => match value {
            K_ASIO_ENGINE_VERSION
            | K_ASIO_RESET_REQUEST
            | K_ASIO_BUFFER_SIZE_CHANGE
            | K_ASIO_RESYNC_REQUEST
            | K_ASIO_LATENCIES_CHANGED => 1,
            K_ASIO_SUPPORTS_TIME_INFO => 0,
            _ => 0,
        },
        K_ASIO_ENGINE_VERSION => 2,
        K_ASIO_RESET_REQUEST | K_ASIO_BUFFER_SIZE_CHANGE => {
            let ctx_ptr = ACTIVE_CTX.load(Ordering::Acquire);
            if !ctx_ptr.is_null() {
                let ctx = &*ctx_ptr;
                ctx.reset_requested.store(true, Ordering::Release);
                notify_wake(&ctx.wake);
            }
            1
        }
        K_ASIO_RESYNC_REQUEST => {
            let ctx_ptr = ACTIVE_CTX.load(Ordering::Acquire);
            if !ctx_ptr.is_null() {
                let ctx = &*ctx_ptr;
                ctx.shared.xrun_count.fetch_add(1, Ordering::Relaxed);
            }
            1
        }
        K_ASIO_LATENCIES_CHANGED => 1,
        _ => 0,
    }
}

unsafe extern "C" fn asio_buffer_switch_time_info(
    _params: *mut c_void,
    double_buffer_index: i32,
    direct_process: i32,
) -> *mut c_void {
    asio_buffer_switch(double_buffer_index, direct_process);
    ptr::null_mut()
}

pub struct AsioEngine {
    shared: Arc<AsioSharedState>,
    stop_flag: Arc<AtomicBool>,
    reconnect_flag: Arc<AtomicBool>,
    vm_running: Arc<AtomicBool>,
    wake: WakeSignal,
    thread: Option<JoinHandle<()>>,
}

impl AsioEngine {
    pub fn start(process_cb: ProcessCallback) -> Self {
        let shared = Arc::new(AsioSharedState::new());
        let stop_flag = Arc::new(AtomicBool::new(false));
        let reconnect_flag = Arc::new(AtomicBool::new(false));
        let vm_running = Arc::new(AtomicBool::new(true));
        let wake = Arc::new((Mutex::new(false), Condvar::new()));

        let s_clone = shared.clone();
        let stop_clone = stop_flag.clone();
        let rec_clone = reconnect_flag.clone();
        let vm_clone = vm_running.clone();
        let wake_clone = wake.clone();

        let thread = thread::Builder::new()
            .name("thaaan-asio-com".to_string())
            .spawn(move || {
                run_com_thread(s_clone, stop_clone, rec_clone, vm_clone, wake_clone, process_cb);
            })
            .expect("spawn asio com thread");

        Self {
            shared,
            stop_flag,
            reconnect_flag,
            vm_running,
            wake,
            thread: Some(thread),
        }
    }

    pub fn shared(&self) -> Arc<AsioSharedState> {
        self.shared.clone()
    }

    pub fn request_reconnect(&self) {
        self.reconnect_flag.store(true, Ordering::Release);
        notify_wake(&self.wake);
    }

    pub fn set_vm_running(&self, running: bool) {
        let prev = self.vm_running.swap(running, Ordering::AcqRel);
        if prev != running {
            if !prev && running {
                self.reconnect_flag.store(true, Ordering::Release);
            }
            notify_wake(&self.wake);
        }
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        notify_wake(&self.wake);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for AsioEngine {
    fn drop(&mut self) {
        self.stop();
    }
}

unsafe fn get_driver_error(asio: *mut IAsio) -> String {
    let mut buf = [0u8; 128];
    ((*(*asio).vtbl).get_error_message)(asio, buf.as_mut_ptr() as *mut c_char);
    c_bytes_to_string(&buf)
}

unsafe fn run_session(
    shared: &Arc<AsioSharedState>,
    stop_flag: &Arc<AtomicBool>,
    reconnect_flag: &Arc<AtomicBool>,
    vm_running: &Arc<AtomicBool>,
    wake: &WakeSignal,
    process_cb: &ProcessCallback,
) -> Result<(), AsioError> {
    let clsid: GUID = VOICEMEETER_INSERT_CLSID;
    let mut raw_ptr: *mut c_void = ptr::null_mut();
    let hr = CoCreateInstance(
        &clsid,
        ptr::null_mut(),
        CLSCTX_INPROC_SERVER,
        &clsid,
        &mut raw_ptr,
    );
    if hr < 0 || raw_ptr.is_null() {
        return Err(AsioError::CreateInstance(hr));
    }
    let asio = raw_ptr as *mut IAsio;

    let init_ok = ((*(*asio).vtbl).init)(asio, ptr::null_mut());
    if init_ok != ASIO_TRUE {
        let msg = get_driver_error(asio);
        ((*(*asio).vtbl).release)(asio);
        return Err(AsioError::Init(msg));
    }

    let mut name_buf = [0u8; 64];
    ((*(*asio).vtbl).get_driver_name)(asio, name_buf.as_mut_ptr() as *mut c_char);
    let drv_name = c_bytes_to_string(&name_buf);
    if !drv_name.is_empty() {
        *shared.driver_name.lock() = drv_name;
    }

    let (mut num_in, mut num_out) = (0i32, 0i32);
    let code = ((*(*asio).vtbl).get_channels)(asio, &mut num_in, &mut num_out);
    if !is_asio_ok(code) {
        let err = get_driver_error(asio);
        ((*(*asio).vtbl).release)(asio);
        return Err(AsioError::DriverCall("getChannels", code, err));
    }
    if num_in < TOTAL_HOST_CHANNELS as i32 || num_out < TOTAL_HOST_CHANNELS as i32 {
        ((*(*asio).vtbl).release)(asio);
        return Err(AsioError::InsufficientChannels(num_in, num_out));
    }

    let (mut min_sz, mut max_sz, mut pref_sz, mut gran) = (0i32, 0i32, 0i32, 0i32);
    let code =
        ((*(*asio).vtbl).get_buffer_size)(asio, &mut min_sz, &mut max_sz, &mut pref_sz, &mut gran);
    if !is_asio_ok(code) {
        let err = get_driver_error(asio);
        ((*(*asio).vtbl).release)(asio);
        return Err(AsioError::DriverCall("getBufferSize", code, err));
    }
    let buffer_size = pref_sz.max(min_sz).clamp(32, MAX_BLOCK_FRAMES as i32) as usize;

    let mut sample_rate = 48_000.0f64;
    let code = ((*(*asio).vtbl).get_sample_rate)(asio, &mut sample_rate);
    if !is_asio_ok(code) || sample_rate < 8_000.0 {
        sample_rate = 48_000.0;
    }

    let mut in_formats = [SampleFormat::Int32Lsb; TOTAL_HOST_CHANNELS];
    let mut out_formats = [SampleFormat::Int32Lsb; TOTAL_HOST_CHANNELS];
    for ch in 0..TOTAL_HOST_CHANNELS {
        let mut info = AsioChannelInfo {
            channel: ch as i32,
            is_input: 1,
            ..Default::default()
        };
        let code = ((*(*asio).vtbl).get_channel_info)(asio, &mut info);
        if !is_asio_ok(code) {
            let err = get_driver_error(asio);
            ((*(*asio).vtbl).release)(asio);
            return Err(AsioError::DriverCall("getChannelInfo(in)", code, err));
        }
        let fmt = SampleFormat::from_asio_type(info.sample_type);
        if !fmt.is_supported() {
            ((*(*asio).vtbl).release)(asio);
            return Err(AsioError::UnsupportedFormat(info.sample_type));
        }
        in_formats[ch] = fmt;

        let mut out_info = AsioChannelInfo {
            channel: ch as i32,
            is_input: 0,
            ..Default::default()
        };
        let code = ((*(*asio).vtbl).get_channel_info)(asio, &mut out_info);
        if !is_asio_ok(code) {
            let err = get_driver_error(asio);
            ((*(*asio).vtbl).release)(asio);
            return Err(AsioError::DriverCall("getChannelInfo(out)", code, err));
        }
        let out_fmt = SampleFormat::from_asio_type(out_info.sample_type);
        if !out_fmt.is_supported() {
            ((*(*asio).vtbl).release)(asio);
            return Err(AsioError::UnsupportedFormat(out_info.sample_type));
        }
        out_formats[ch] = out_fmt;
    }

    let mut buffer_infos = [AsioBufferInfo::default(); TOTAL_BUFFER_INFOS];
    for ch in 0..TOTAL_HOST_CHANNELS {
        buffer_infos[ch] = AsioBufferInfo {
            is_input: 1,
            channel_num: ch as i32,
            buffers: [ptr::null_mut(), ptr::null_mut()],
        };
        buffer_infos[TOTAL_HOST_CHANNELS + ch] = AsioBufferInfo {
            is_input: 0,
            channel_num: ch as i32,
            buffers: [ptr::null_mut(), ptr::null_mut()],
        };
    }

    let mut callbacks = AsioCallbacks {
        buffer_switch: asio_buffer_switch,
        sample_rate_did_change: asio_sample_rate_did_change,
        asio_message,
        buffer_switch_time_info: asio_buffer_switch_time_info,
    };

    let code = ((*(*asio).vtbl).create_buffers)(
        asio,
        buffer_infos.as_mut_ptr(),
        TOTAL_BUFFER_INFOS as i32,
        buffer_size as i32,
        &mut callbacks,
    );
    if !is_asio_ok(code) {
        let err = get_driver_error(asio);
        ((*(*asio).vtbl).release)(asio);
        return Err(AsioError::DriverCall("createBuffers", code, err));
    }

    let reset_requested = Arc::new(AtomicBool::new(false));
    let ctx = Box::new(ActiveCallbackContext {
        asio,
        buffer_infos,
        in_formats,
        out_formats,
        buffer_size,
        sample_rate: sample_rate as f32,
        shared: shared.clone(),
        process_cb: process_cb.clone(),
        reset_requested: reset_requested.clone(),
        wake: wake.clone(),
        in_l: [[0.0; MAX_BLOCK_FRAMES]; STRIP_COUNT],
        in_r: [[0.0; MAX_BLOCK_FRAMES]; STRIP_COUNT],
        out_l: [[0.0; MAX_BLOCK_FRAMES]; STRIP_COUNT],
        out_r: [[0.0; MAX_BLOCK_FRAMES]; STRIP_COUNT],
    });
    let ctx_ptr = Box::into_raw(ctx);
    ACTIVE_CTX.store(ctx_ptr, Ordering::Release);

    let code = ((*(*asio).vtbl).start)(asio);
    if !is_asio_ok(code) {
        let err = get_driver_error(asio);
        ACTIVE_CTX.store(ptr::null_mut(), Ordering::Release);
        while IN_CALLBACK.load(Ordering::Acquire) > 0 {
            thread::yield_now();
        }
        drop(Box::from_raw(ctx_ptr));
        let _ = ((*(*asio).vtbl).dispose_buffers)(asio);
        ((*(*asio).vtbl).release)(asio);
        return Err(AsioError::DriverCall("start", code, err));
    }

    shared.sample_rate_hz.store(sample_rate.round() as u32, Ordering::Relaxed);
    shared.buffer_size.store(buffer_size as u32, Ordering::Relaxed);
    *shared.sample_format.lock() = in_formats[0].name().to_string();
    shared.set_error(None);
    shared.connected.store(true, Ordering::Release);

    let mut last_cb = shared.callback_count.load(Ordering::Relaxed);
    let mut last_cb_at = Instant::now();

    while !stop_flag.load(Ordering::Acquire)
        && !reconnect_flag.load(Ordering::Acquire)
        && !reset_requested.load(Ordering::Acquire)
        && vm_running.load(Ordering::Acquire)
    {
        wait_wake(wake, Duration::from_millis(500));
        let cur_cb = shared.callback_count.load(Ordering::Relaxed);
        if cur_cb != last_cb {
            last_cb = cur_cb;
            last_cb_at = Instant::now();
        } else if last_cb_at.elapsed() >= Duration::from_secs(3) {
            break;
        }
    }

    shared.connected.store(false, Ordering::Release);
    shared.cpu_load_pct.store(0.0, Ordering::Relaxed);

    let _ = ((*(*asio).vtbl).stop)(asio);
    ACTIVE_CTX.store(ptr::null_mut(), Ordering::Release);
    while IN_CALLBACK.load(Ordering::Acquire) > 0 {
        thread::yield_now();
    }
    let _ = ((*(*asio).vtbl).dispose_buffers)(asio);
    drop(Box::from_raw(ctx_ptr));
    ((*(*asio).vtbl).release)(asio);
    Ok(())
}

fn run_com_thread(
    shared: Arc<AsioSharedState>,
    stop_flag: Arc<AtomicBool>,
    reconnect_flag: Arc<AtomicBool>,
    vm_running: Arc<AtomicBool>,
    wake: WakeSignal,
    process_cb: ProcessCallback,
) {
    unsafe {
        let hr = CoInitializeEx(ptr::null_mut(), COINIT_APARTMENTTHREADED as u32);
        if hr < 0 {
            shared.set_error(Some(AsioError::ComInit(hr).to_string()));
            return;
        }

        let task_name: Vec<u16> = "Pro Audio\0".encode_utf16().collect();
        let mut task_idx = 0u32;
        let mmcss_handle = AvSetMmThreadCharacteristicsW(task_name.as_ptr(), &mut task_idx);
        let mut waited_for_vm = false;

        while !stop_flag.load(Ordering::Acquire) {
            if !vm_running.load(Ordering::Acquire) {
                shared.connected.store(false, Ordering::Release);
                shared.cpu_load_pct.store(0.0, Ordering::Relaxed);
                shared.set_error(Some("Waiting for Voicemeeter".to_string()));
                waited_for_vm = true;
                wait_wake(&wake, Duration::from_millis(500));
                continue;
            }
            if waited_for_vm {
                waited_for_vm = false;
                wait_wake(&wake, Duration::from_millis(500));
                if stop_flag.load(Ordering::Acquire) || !vm_running.load(Ordering::Acquire) {
                    continue;
                }
            }

            reconnect_flag.store(false, Ordering::Release);
            if let Err(err) =
                run_session(&shared, &stop_flag, &reconnect_flag, &vm_running, &wake, &process_cb)
            {
                shared.connected.store(false, Ordering::Release);
                shared.set_error(Some(err.to_string()));
                wait_wake(&wake, Duration::from_millis(2000));
            }
        }

        if !mmcss_handle.is_null() {
            let _ = AvRevertMmThreadCharacteristics(mmcss_handle);
        }
        CoUninitialize();
    }
}
