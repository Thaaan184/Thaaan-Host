//! Linux audio insert backend loading `libjack.so.0` (compatible with PipeWire `pipewire-jack` and JACK2).

use crate::convert::{STRIP_COUNT, TOTAL_HOST_CHANNELS};
use atomic_float::AtomicF32;
use libloading::Library;
use parking_lot::{Condvar, Mutex};
use std::ffi::{c_char, c_int, c_void, CString};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use thiserror::Error;

const JACK_NO_START_SERVER: c_int = 0x01;
const JACK_PORT_IS_INPUT: c_int = 0x1;
const JACK_PORT_IS_OUTPUT: c_int = 0x2;

#[derive(Debug, Error)]
pub enum AsioError {
    #[error("libjack.so.0 not found (install pipewire-jack or jack2): {0}")]
    LibraryMissing(String),
    #[error("PipeWire/JACK server is not running")]
    ServerUnavailable,
    #[error("Failed to register JACK ports")]
    PortRegistration,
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
            in_peaks: Default::default(),
            out_peaks: Default::default(),
            driver_name: Mutex::new("PipeWire / JACK".to_string()),
            sample_format: Mutex::new("Float32".to_string()),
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

type FnClientOpen = unsafe extern "C" fn(*const c_char, c_int, *mut c_int) -> *mut c_void;
type FnClientClose = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnActivate = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnDeactivate = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnPortRegister =
    unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char, c_int, c_int) -> *mut c_void;
type FnPortGetBuffer = unsafe extern "C" fn(*mut c_void, u32) -> *mut c_void;
type FnSetProcessCb =
    unsafe extern "C" fn(*mut c_void, unsafe extern "C" fn(u32, *mut c_void) -> c_int, *mut c_void) -> c_int;
type FnGetSampleRate = unsafe extern "C" fn(*mut c_void) -> u32;
type FnGetBufferSize = unsafe extern "C" fn(*mut c_void) -> u32;

struct JackCtx {
    in_ports: [*mut c_void; TOTAL_HOST_CHANNELS],
    out_ports: [*mut c_void; TOTAL_HOST_CHANNELS],
    get_buf: FnPortGetBuffer,
    sample_rate: f32,
    shared: Arc<AsioSharedState>,
    process_cb: ProcessCallback,
}

static ACTIVE_JACK: AtomicPtr<JackCtx> = AtomicPtr::new(ptr::null_mut());

unsafe extern "C" fn jack_process(nframes: u32, _arg: *mut c_void) -> c_int {
    let ctx_ptr = ACTIVE_JACK.load(Ordering::Acquire);
    if ctx_ptr.is_null() {
        return 0;
    }
    let ctx = &*ctx_ptr;
    let start = Instant::now();
    let frames = nframes as usize;
    let ui_vis = ctx.shared.ui_visible.load(Ordering::Relaxed);
    let ins_mask = ctx.shared.strip_insert_mask.load(Ordering::Relaxed);

    for strip in 0..STRIP_COUNT {
        let ch_l = strip * 2;
        let ch_r = strip * 2 + 1;
        let in_l_ptr = (ctx.get_buf)(ctx.in_ports[ch_l], nframes) as *const f32;
        let in_r_ptr = (ctx.get_buf)(ctx.in_ports[ch_r], nframes) as *const f32;
        let out_l_ptr = (ctx.get_buf)(ctx.out_ports[ch_l], nframes) as *mut f32;
        let out_r_ptr = (ctx.get_buf)(ctx.out_ports[ch_r], nframes) as *mut f32;
        if in_l_ptr.is_null() || in_r_ptr.is_null() || out_l_ptr.is_null() || out_r_ptr.is_null() {
            continue;
        }
        let in_l = std::slice::from_raw_parts(in_l_ptr, frames);
        let in_r = std::slice::from_raw_parts(in_r_ptr, frames);
        let out_l = std::slice::from_raw_parts_mut(out_l_ptr, frames);
        let out_r = std::slice::from_raw_parts_mut(out_r_ptr, frames);

        if ui_vis {
            AsioSharedState::store_peak(&ctx.shared.in_peaks[strip][0], in_l);
            AsioSharedState::store_peak(&ctx.shared.in_peaks[strip][1], in_r);
        }

        let mut block = StripAudioBlock {
            strip_index: strip,
            sample_rate: ctx.sample_rate,
            frames,
            insert_active: (ins_mask & (1 << strip)) != 0,
            in_l,
            in_r,
            out_l,
            out_r,
        };
        (ctx.process_cb)(&mut block);

        if ui_vis {
            AsioSharedState::store_peak(&ctx.shared.out_peaks[strip][0], out_l);
            AsioSharedState::store_peak(&ctx.shared.out_peaks[strip][1], out_r);
        }
    }

    let elapsed_s = start.elapsed().as_secs_f32();
    let budget_s = (frames as f32) / ctx.sample_rate.max(8_000.0);
    if budget_s > 0.0 {
        let load = (elapsed_s / budget_s) * 100.0;
        let prev = ctx.shared.cpu_load_pct.load(Ordering::Relaxed);
        ctx.shared.cpu_load_pct.store(prev * 0.85 + load * 0.15, Ordering::Relaxed);
    }
    0
}

type WakeSignal = Arc<(Mutex<bool>, Condvar)>;

pub struct AsioEngine {
    shared: Arc<AsioSharedState>,
    stop_flag: Arc<AtomicBool>,
    reconnect_flag: Arc<AtomicBool>,
    wake: WakeSignal,
    thread: Option<JoinHandle<()>>,
}

impl AsioEngine {
    pub fn start(process_cb: ProcessCallback) -> Self {
        let shared = Arc::new(AsioSharedState::new());
        let stop_flag = Arc::new(AtomicBool::new(false));
        let reconnect_flag = Arc::new(AtomicBool::new(false));
        let wake = Arc::new((Mutex::new(false), Condvar::new()));

        let s = shared.clone();
        let stop = stop_flag.clone();
        let rec = reconnect_flag.clone();
        let w = wake.clone();
        let thread = thread::Builder::new()
            .name("thaaan-jack".to_string())
            .spawn(move || run_jack_thread(s, stop, rec, w, process_cb))
            .expect("spawn jack thread");

        Self {
            shared,
            stop_flag,
            reconnect_flag,
            wake,
            thread: Some(thread),
        }
    }

    pub fn shared(&self) -> Arc<AsioSharedState> {
        self.shared.clone()
    }

    pub fn request_reconnect(&self) {
        self.reconnect_flag.store(true, Ordering::Release);
        let (l, cv) = self.wake.as_ref();
        *l.lock() = true;
        cv.notify_all();
    }

    pub fn set_vm_running(&self, _running: bool) {}

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        let (l, cv) = self.wake.as_ref();
        *l.lock() = true;
        cv.notify_all();
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}

impl Drop for AsioEngine {
    fn drop(&mut self) {
        self.stop();
    }
}

fn wait_wake(wake: &WakeSignal, timeout: Duration) {
    let (l, cv) = wake.as_ref();
    let mut g = l.lock();
    if !*g {
        let _ = cv.wait_for(&mut g, timeout);
    }
    *g = false;
}

fn run_jack_thread(
    shared: Arc<AsioSharedState>,
    stop_flag: Arc<AtomicBool>,
    reconnect_flag: Arc<AtomicBool>,
    wake: WakeSignal,
    process_cb: ProcessCallback,
) {
    let lib = match unsafe { Library::new("libjack.so.0") } {
        Ok(l) => l,
        Err(e) => {
            shared.set_error(Some(AsioError::LibraryMissing(e.to_string()).to_string()));
            return;
        }
    };

    unsafe {
        let Ok(open) = lib.get::<FnClientOpen>(b"jack_client_open\0") else { return };
        let Ok(close) = lib.get::<FnClientClose>(b"jack_client_close\0") else { return };
        let Ok(activate) = lib.get::<FnActivate>(b"jack_activate\0") else { return };
        let Ok(deactivate) = lib.get::<FnDeactivate>(b"jack_deactivate\0") else { return };
        let Ok(port_reg) = lib.get::<FnPortRegister>(b"jack_port_register\0") else { return };
        let Ok(get_buf) = lib.get::<FnPortGetBuffer>(b"jack_port_get_buffer\0") else { return };
        let Ok(set_proc) = lib.get::<FnSetProcessCb>(b"jack_set_process_callback\0") else { return };
        let Ok(get_sr) = lib.get::<FnGetSampleRate>(b"jack_get_sample_rate\0") else { return };
        let Ok(get_bs) = lib.get::<FnGetBufferSize>(b"jack_get_buffer_size\0") else { return };

        let client_name = CString::new("ThaaanHost").unwrap();
        let audio_type = CString::new("32 bit float mono audio").unwrap();

        while !stop_flag.load(Ordering::Acquire) {
            reconnect_flag.store(false, Ordering::Release);
            let mut status: c_int = 0;
            let client = open(client_name.as_ptr(), JACK_NO_START_SERVER, &mut status);
            if client.is_null() {
                shared.connected.store(false, Ordering::Release);
                shared.set_error(Some(AsioError::ServerUnavailable.to_string()));
                wait_wake(&wake, Duration::from_secs(2));
                continue;
            }

            let mut in_ports = [ptr::null_mut(); TOTAL_HOST_CHANNELS];
            let mut out_ports = [ptr::null_mut(); TOTAL_HOST_CHANNELS];
            let mut ok = true;
            for ch in 0..TOTAL_HOST_CHANNELS {
                let strip = ch / 2 + 1;
                let side = if ch % 2 == 0 { "L" } else { "R" };
                let in_n = CString::new(format!("strip{strip}_in_{side}")).unwrap();
                let out_n = CString::new(format!("strip{strip}_out_{side}")).unwrap();
                in_ports[ch] = port_reg(client, in_n.as_ptr(), audio_type.as_ptr(), JACK_PORT_IS_INPUT, 0);
                out_ports[ch] = port_reg(client, out_n.as_ptr(), audio_type.as_ptr(), JACK_PORT_IS_OUTPUT, 0);
                if in_ports[ch].is_null() || out_ports[ch].is_null() {
                    ok = false;
                }
            }
            if !ok {
                let _ = close(client);
                shared.set_error(Some(AsioError::PortRegistration.to_string()));
                wait_wake(&wake, Duration::from_secs(2));
                continue;
            }

            let sr = get_sr(client);
            let bs = get_bs(client);
            let ctx = Box::new(JackCtx {
                in_ports,
                out_ports,
                get_buf: *get_buf,
                sample_rate: sr.max(8_000) as f32,
                shared: shared.clone(),
                process_cb: process_cb.clone(),
            });
            let ctx_ptr = Box::into_raw(ctx);
            ACTIVE_JACK.store(ctx_ptr, Ordering::Release);

            let _ = set_proc(client, jack_process, ptr::null_mut());
            if activate(client) == 0 {
                shared.sample_rate_hz.store(sr, Ordering::Relaxed);
                shared.buffer_size.store(bs, Ordering::Relaxed);
                shared.set_error(None);
                shared.connected.store(true, Ordering::Release);

                while !stop_flag.load(Ordering::Acquire) && !reconnect_flag.load(Ordering::Acquire) {
                    wait_wake(&wake, Duration::from_millis(500));
                }
                shared.connected.store(false, Ordering::Release);
                let _ = deactivate(client);
            }
            ACTIVE_JACK.store(ptr::null_mut(), Ordering::Release);
            let _ = close(client);
            drop(Box::from_raw(ctx_ptr));
        }
    }
}
