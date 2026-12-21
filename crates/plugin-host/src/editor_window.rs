//! Dedicated GUI message-pump thread hosting dark-framed plugin editor windows.
//! Uses blocking `GetMessageW` on Windows so CPU usage and wakeups drop to 0 when no editor is open.

use crate::types::{HostedPlugin, PluginError};
use parking_lot::Mutex;
use std::sync::Arc;

pub type OnEditorClosedCallback = Arc<dyn Fn() + Send + Sync>;

#[cfg(windows)]
mod win_editor {
    use super::*;
    use std::collections::HashMap;
    use std::ptr;
    use std::sync::mpsc::{self, Sender};
    use std::sync::Once;
    use std::thread::{self, JoinHandle};
    use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    use windows_sys::Win32::Graphics::Gdi::CreateSolidBrush;
    use windows_sys::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        AdjustWindowRectEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
        GetMessageW, KillTimer, PeekMessageW, PostThreadMessageW, RegisterClassExW,
        SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow, TranslateMessage, CW_USEDEFAULT,
        MSG, PM_NOREMOVE, SWP_NOMOVE, SWP_NOZORDER, SW_SHOW, WM_APP, WM_CLOSE, WM_TIMER,
        WNDCLASSEXW, WS_CAPTION, WS_CLIPCHILDREN, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
        WS_VISIBLE,
    };

    const WM_HOST_CMD: u32 = WM_APP + 42;
    const TIMER_IDLE_ID: usize = 1;
    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;

    enum EditorCmd {
        Open {
            slot_id: String,
            title: String,
            plugin: Arc<Mutex<Box<dyn HostedPlugin>>>,
            reply: Sender<Result<(), PluginError>>,
        },
        Close {
            slot_id: String,
            reply: Sender<()>,
        },
        Shutdown,
    }

    struct OpenWindow {
        hwnd: HWND,
        plugin: Arc<Mutex<Box<dyn HostedPlugin>>>,
    }

    static REGISTER_ONCE: Once = Once::new();
    thread_local! {
        static OPEN_WINDOWS: std::cell::RefCell<HashMap<isize, String>> =
            std::cell::RefCell::new(HashMap::new());
        static CLOSE_QUEUE: std::cell::RefCell<Vec<String>> =
            const { std::cell::RefCell::new(Vec::new()) };
        static IDLE_TICK: std::cell::RefCell<Vec<String>> =
            const { std::cell::RefCell::new(Vec::new()) };
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe extern "system" fn editor_wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_CLOSE => {
                OPEN_WINDOWS.with(|map| {
                    if let Some(slot_id) = map.borrow().get(&(hwnd as isize)).cloned() {
                        CLOSE_QUEUE.with(|q| q.borrow_mut().push(slot_id));
                    }
                });
                0
            }
            WM_TIMER if wparam == TIMER_IDLE_ID => {
                OPEN_WINDOWS.with(|map| {
                    if let Some(slot_id) = map.borrow().get(&(hwnd as isize)).cloned() {
                        IDLE_TICK.with(|q| q.borrow_mut().push(slot_id));
                    }
                });
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    fn ensure_class_registered() -> Vec<u16> {
        let class_name = to_wide("ThaaanHostPluginEditor");
        REGISTER_ONCE.call_once(|| unsafe {
            let hinst = GetModuleHandleW(ptr::null());
            let bg_color: COLORREF = 0x0017_1514;
            let brush = CreateSolidBrush(bg_color);
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(editor_wndproc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: ptr::null_mut(),
                hCursor: ptr::null_mut(),
                hbrBackground: brush,
                lpszMenuName: ptr::null(),
                lpszClassName: class_name.as_ptr(),
                hIconSm: ptr::null_mut(),
            };
            RegisterClassExW(&wc);
        });
        class_name
    }

    pub struct EditorWindowManager {
        tx: Sender<EditorCmd>,
        thread_id: u32,
        on_closed: Arc<Mutex<Option<OnEditorClosedCallback>>>,
        join: Option<JoinHandle<()>>,
    }

    impl Default for EditorWindowManager {
        fn default() -> Self {
            Self::new(None)
        }
    }

    impl EditorWindowManager {
        pub fn new(on_closed: Option<OnEditorClosedCallback>) -> Self {
            let (tx, rx) = mpsc::channel::<EditorCmd>();
            let (tid_tx, tid_rx) = mpsc::channel::<u32>();
            let on_closed_slot = Arc::new(Mutex::new(on_closed));
            let slot_for_thread = on_closed_slot.clone();

            let join = thread::Builder::new()
                .name("thaaan-editor-gui".to_string())
                .spawn(move || unsafe {
                    // Force message queue creation before exposing thread ID so PostThreadMessageW never drops.
                    let mut init_msg: MSG = std::mem::zeroed();
                    let _ = PeekMessageW(&mut init_msg, ptr::null_mut(), 0, 0, PM_NOREMOVE);
                    let tid = windows_sys::Win32::System::Threading::GetCurrentThreadId();
                    let _ = tid_tx.send(tid);
                    run_gui_loop(rx, slot_for_thread);
                })
                .expect("spawn editor gui thread");

            let thread_id = tid_rx.recv().unwrap_or(0);
            Self {
                tx,
                thread_id,
                on_closed: on_closed_slot,
                join: Some(join),
            }
        }

        pub fn set_on_closed(&self, cb: OnEditorClosedCallback) {
            *self.on_closed.lock() = Some(cb);
        }

        pub fn open_editor(
            &self,
            slot_id: String,
            title: String,
            plugin: Arc<Mutex<Box<dyn HostedPlugin>>>,
        ) -> Result<(), PluginError> {
            let (reply_tx, reply_rx) = mpsc::channel();
            self.tx
                .send(EditorCmd::Open {
                    slot_id,
                    title,
                    plugin,
                    reply: reply_tx,
                })
                .map_err(|_| PluginError::InitFailed("Editor thread stopped".to_string()))?;
            unsafe {
                PostThreadMessageW(self.thread_id, WM_HOST_CMD, 0, 0);
            }
            reply_rx
                .recv()
                .unwrap_or_else(|_| Err(PluginError::InitFailed("Editor unresponsive".to_string())))
        }

        pub fn close_editor(&self, slot_id: &str) {
            let (reply_tx, reply_rx) = mpsc::channel();
            if self
                .tx
                .send(EditorCmd::Close {
                    slot_id: slot_id.to_string(),
                    reply: reply_tx,
                })
                .is_ok()
            {
                unsafe {
                    PostThreadMessageW(self.thread_id, WM_HOST_CMD, 0, 0);
                }
                let _ = reply_rx.recv();
            }
        }
    }

    impl Drop for EditorWindowManager {
        fn drop(&mut self) {
            let _ = self.tx.send(EditorCmd::Shutdown);
            unsafe {
                if self.thread_id != 0 {
                    PostThreadMessageW(self.thread_id, WM_HOST_CMD, 0, 0);
                }
            }
            if let Some(j) = self.join.take() {
                let _ = j.join();
            }
        }
    }

    unsafe fn close_window_entry(windows: &mut HashMap<String, OpenWindow>, slot_id: &str) {
        if let Some(entry) = windows.remove(slot_id) {
            KillTimer(entry.hwnd, TIMER_IDLE_ID);
            OPEN_WINDOWS.with(|m| {
                m.borrow_mut().remove(&(entry.hwnd as isize));
            });
            entry.plugin.lock().close_editor();
            DestroyWindow(entry.hwnd);
        }
    }

    unsafe fn drain_commands(
        rx: &mpsc::Receiver<EditorCmd>,
        windows: &mut HashMap<String, OpenWindow>,
        class_name: &[u16],
        hinst: *mut std::ffi::c_void,
    ) -> bool {
        let mut keep_running = true;
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                EditorCmd::Open {
                    slot_id,
                    title,
                    plugin,
                    reply,
                } => {
                    if let Some(existing) = windows.get(&slot_id) {
                        ShowWindow(existing.hwnd, SW_SHOW);
                        SetForegroundWindow(existing.hwnd);
                        let _ = reply.send(Ok(()));
                        continue;
                    }

                    let res = (|| -> Result<(), PluginError> {
                        let (mut w, mut h) = {
                            let mut p = plugin.lock();
                            if !p.has_editor() {
                                return Err(PluginError::NoEditor);
                            }
                            p.editor_size().unwrap_or((640, 420))
                        };
                        w = w.clamp(160, 1920);
                        h = h.clamp(100, 1200);

                        let style = WS_OVERLAPPED
                            | WS_CAPTION
                            | WS_SYSMENU
                            | WS_MINIMIZEBOX
                            | WS_CLIPCHILDREN;
                        let mut rc = RECT {
                            left: 0,
                            top: 0,
                            right: w,
                            bottom: h,
                        };
                        AdjustWindowRectEx(&mut rc, style, 0, 0);
                        let title_w = to_wide(&title);
                        let hwnd = CreateWindowExW(
                            0,
                            class_name.as_ptr(),
                            title_w.as_ptr(),
                            style | WS_VISIBLE,
                            CW_USEDEFAULT,
                            CW_USEDEFAULT,
                            rc.right - rc.left,
                            rc.bottom - rc.top,
                            ptr::null_mut(),
                            ptr::null_mut(),
                            hinst,
                            ptr::null(),
                        );
                        if hwnd.is_null() {
                            return Err(PluginError::InitFailed(
                                "CreateWindowExW editor failed".to_string(),
                            ));
                        }

                        let dark: i32 = 1;
                        let _ = DwmSetWindowAttribute(
                            hwnd,
                            DWMWA_USE_IMMERSIVE_DARK_MODE,
                            &dark as *const i32 as *const _,
                            std::mem::size_of::<i32>() as u32,
                        );

                        let attach_res = plugin.lock().open_editor(hwnd);
                        match attach_res {
                            Ok((real_w, real_h)) => {
                                if real_w > 0 && real_h > 0 && (real_w != w || real_h != h) {
                                    let mut nrc = RECT {
                                        left: 0,
                                        top: 0,
                                        right: real_w.clamp(160, 1920),
                                        bottom: real_h.clamp(100, 1200),
                                    };
                                    AdjustWindowRectEx(&mut nrc, style, 0, 0);
                                    let _ = SetWindowPos(
                                        hwnd,
                                        ptr::null_mut(),
                                        0,
                                        0,
                                        nrc.right - nrc.left,
                                        nrc.bottom - nrc.top,
                                        SWP_NOMOVE | SWP_NOZORDER,
                                    );
                                }
                                OPEN_WINDOWS.with(|m| {
                                    m.borrow_mut().insert(hwnd as isize, slot_id.clone());
                                });
                                SetTimer(hwnd, TIMER_IDLE_ID, 33, None);
                                ShowWindow(hwnd, SW_SHOW);
                                SetForegroundWindow(hwnd);
                                windows.insert(slot_id, OpenWindow { hwnd, plugin });
                                Ok(())
                            }
                            Err(err) => {
                                DestroyWindow(hwnd);
                                Err(err)
                            }
                        }
                    })();
                    let _ = reply.send(res);
                }
                EditorCmd::Close { slot_id, reply } => {
                    close_window_entry(windows, &slot_id);
                    let _ = reply.send(());
                }
                EditorCmd::Shutdown => {
                    let keys: Vec<String> = windows.keys().cloned().collect();
                    for k in keys {
                        close_window_entry(windows, &k);
                    }
                    keep_running = false;
                }
            }
        }
        keep_running
    }

    unsafe fn run_gui_loop(
        rx: mpsc::Receiver<EditorCmd>,
        on_closed: Arc<Mutex<Option<OnEditorClosedCallback>>>,
    ) {
        let com_hr = CoInitializeEx(ptr::null_mut(), COINIT_APARTMENTTHREADED as u32);
        let class_name = ensure_class_registered();
        let hinst = GetModuleHandleW(ptr::null());
        let mut windows: HashMap<String, OpenWindow> = HashMap::new();
        let mut msg: MSG = std::mem::zeroed();
        let mut running = drain_commands(&rx, &mut windows, &class_name, hinst);

        while running {
            // Blocks completely with 0 CPU & 0 wakeups when no editor windows or commands exist.
            let ret = GetMessageW(&mut msg, ptr::null_mut(), 0, 0);
            if ret <= 0 {
                break;
            }
            if msg.message == WM_HOST_CMD && msg.hwnd.is_null() {
                running = drain_commands(&rx, &mut windows, &class_name, hinst);
            } else {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            let to_close: Vec<String> = CLOSE_QUEUE.with(|q| q.borrow_mut().drain(..).collect());
            let closed_any = !to_close.is_empty();
            for k in to_close {
                close_window_entry(&mut windows, &k);
            }
            if closed_any {
                if let Some(cb) = on_closed.lock().clone() {
                    let _ = thread::Builder::new()
                        .name("thaaan-save-state".to_string())
                        .spawn(move || cb());
                }
            }

            let to_idle: Vec<String> = IDLE_TICK.with(|q| q.borrow_mut().drain(..).collect());
            for k in to_idle {
                if let Some(entry) = windows.get(&k) {
                    entry.plugin.lock().editor_idle();
                }
            }
        }
        if com_hr >= 0 {
            CoUninitialize();
        }
    }
}

#[cfg(windows)]
pub use win_editor::EditorWindowManager;

#[cfg(not(windows))]
pub struct EditorWindowManager {
    _on_closed: Arc<Mutex<Option<OnEditorClosedCallback>>>,
}

#[cfg(not(windows))]
impl Default for EditorWindowManager {
    fn default() -> Self {
        Self::new(None)
    }
}

#[cfg(not(windows))]
impl EditorWindowManager {
    pub fn new(on_closed: Option<OnEditorClosedCallback>) -> Self {
        Self {
            _on_closed: Arc::new(Mutex::new(on_closed)),
        }
    }

    pub fn set_on_closed(&self, cb: OnEditorClosedCallback) {
        *self._on_closed.lock() = Some(cb);
    }

    pub fn open_editor(
        &self,
        _slot_id: String,
        _title: String,
        _plugin: Arc<Mutex<Box<dyn HostedPlugin>>>,
    ) -> Result<(), PluginError> {
        Err(PluginError::NoEditor)
    }

    pub fn close_editor(&self, _slot_id: &str) {}
}
