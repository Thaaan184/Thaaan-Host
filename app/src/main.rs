#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod i18n;
mod platform;
mod renderer;
mod startup;
mod ui;

use asio_insert::{AsioEngine, AsioSharedState};
use i18n::{tr, Lang};
use parking_lot::Mutex;
use plugin_host::{scan_plugins as scan_plugin_dirs, AudioRack, PluginDescriptor};
use renderer::Renderer;
use softbuffer::{Context as SbContext, Surface as SbSurface};
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon as TrayIconImg, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use ui::{render_ui, IntegrationSnapshot, TextFocus, ToastKind, UiAction, UiState};
use vm_bridge::VmBridge;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton as WMouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use winit::window::{Icon as WinIcon, Window, WindowAttributes, WindowId};

const ICON_PNG_32: &[u8] = include_bytes!("../../assets/icons/32x32.png");

#[derive(Debug)]
enum AppEvent {
    TrayClick,
    Menu(String),
    ScanDone(Vec<PluginDescriptor>),
    IntegrationDone(IntegrationSnapshot),
    AutoConnectDone(Result<(String, bool), String>),
    PluginAdded(Result<String, String>),
    ErrorToast(String),
    VmSnapshotUpdated,
}

enum WorkerJob {
    Scan(Vec<String>),
    CheckIntegration,
    AutoConnect([bool; 3]),
    AddPlugin { strip: usize, desc: PluginDescriptor },
    OpenEditor { strip: usize, slot_id: String },
    SaveConfig,
    ToggleVm { strip: usize, field: &'static str, next: bool },
}

fn decode_icon_rgba() -> Option<(Vec<u8>, u32, u32)> {
    let decoder = png::Decoder::new(ICON_PNG_32);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    buf.truncate(info.buffer_size());
    Some((buf, info.width, info.height))
}

fn build_tray_icon(
    lang: Lang,
    autostart: bool,
) -> Result<(TrayIcon, CheckMenuItem), String> {
    let t = tr(lang);
    let menu = Menu::new();
    let item_open = MenuItem::with_id("open", t.tray_open, true, None);
    let item_guide = MenuItem::with_id("guide", t.tray_guide, true, None);
    let sep1 = PredefinedMenuItem::separator();
    let item_s1 = MenuItem::with_id("toggle_s1", t.tray_toggle_s1, true, None);
    let item_s2 = MenuItem::with_id("toggle_s2", t.tray_toggle_s2, true, None);
    let item_bypass = MenuItem::with_id("bypass_all", t.tray_bypass, true, None);
    let item_autostart =
        CheckMenuItem::with_id("autostart", t.tray_autostart, true, autostart, None);
    let sep2 = PredefinedMenuItem::separator();
    let item_quit = MenuItem::with_id("quit", t.tray_quit, true, None);

    menu.append_items(&[
        &item_open,
        &item_guide,
        &sep1,
        &item_s1,
        &item_s2,
        &item_bypass,
        &item_autostart,
        &sep2,
        &item_quit,
    ])
    .map_err(|e| e.to_string())?;

    let icon = if let Some((rgba, w, h)) = decode_icon_rgba() {
        TrayIconImg::from_rgba(rgba, w, h).map_err(|e| e.to_string())?
    } else {
        TrayIconImg::from_rgba(vec![229, 149, 56, 255], 1, 1).map_err(|e| e.to_string())?
    };

    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("Thaaan Host")
        .with_icon(icon)
        .with_menu_on_left_click(false)
        .build()
        .map_err(|e| e.to_string())?;

    Ok((tray, item_autostart))
}

fn spawn_worker(
    rack: Arc<AudioRack>,
    vm: Arc<Mutex<VmBridge>>,
    last_vm: Arc<Mutex<vm_bridge::VmStatusSnapshot>>,
    asio_ctrl: Arc<Mutex<Option<AsioEngine>>>,
    asio_shared: Arc<AsioSharedState>,
    proxy: EventLoopProxy<AppEvent>,
) -> Sender<WorkerJob> {
    let (tx, rx) = mpsc::channel::<WorkerJob>();
    let _ = thread::Builder::new()
        .name("thaaan-worker".to_string())
        .spawn(move || {
            while let Ok(job) = rx.recv() {
                match job {
                    WorkerJob::Scan(custom) => {
                        let list = scan_plugin_dirs(&custom);
                        let _ = proxy.send_event(AppEvent::ScanDone(list));
                    }
                    WorkerJob::CheckIntegration => {
                        let (vm_installed, snap) = {
                            let mut v = vm.lock();
                            (v.is_dll_installed(), v.poll_snapshot())
                        };
                        *last_vm.lock() = snap.clone();
                        let mask = (0..3u8).fold(0u8, |acc, i| {
                            if snap.strips[i as usize].insert_on {
                                acc | (1 << i)
                            } else {
                                acc
                            }
                        });
                        asio_shared.set_strip_insert_mask(mask);
                        let info = IntegrationSnapshot {
                            vm_installed,
                            driver_registered: platform::is_audio_driver_registered(),
                            vm_running: snap.connected,
                            vm_type: snap.vm_type.clone(),
                            insert_supported: !snap.connected || snap.vm_type != "Standard",
                            asio_connected: asio_shared.is_connected(),
                            conflicting_host: platform::detect_conflicting_host(),
                            has_thaaan_amp: platform::has_thaaan_amp(),
                            vst3_dir: platform::DEFAULT_VST3_DIR.to_string(),
                        };
                        let _ = proxy.send_event(AppEvent::IntegrationDone(info));
                    }
                    WorkerJob::AutoConnect(desired) => {
                        let res = (|| -> Result<(String, bool), String> {
                            let vm_installed = vm.lock().is_dll_installed();
                            if !vm_installed || !platform::is_audio_driver_registered() {
                                return Err(
                                    "Voicemeeter Banana/Potato driver missing.".to_string(),
                                );
                            }
                            if !asio_shared.is_connected() {
                                if let Some(host) = platform::detect_conflicting_host() {
                                    return Err(format!("Close {host} first."));
                                }
                            }
                            let mut snap = vm.lock().poll_snapshot();
                            if !snap.connected {
                                platform::launch_audio_backend()?;
                                for _ in 0..32 {
                                    thread::sleep(Duration::from_millis(250));
                                    snap = vm.lock().poll_snapshot();
                                    if snap.connected {
                                        break;
                                    }
                                }
                            }
                            if !snap.connected {
                                return Err("Voicemeeter did not respond in time.".to_string());
                            }
                            if snap.vm_type == "Standard" {
                                return Err("Voicemeeter Standard has no Insert ASIO.".to_string());
                            }
                            let actual = vm
                                .lock()
                                .set_patch_inserts_only(desired)
                                .map_err(|e| e.to_string())?;
                            let updated = vm.lock().poll_snapshot();
                            *last_vm.lock() = updated.clone();
                            let mask = (0..3u8).fold(0u8, |acc, i| {
                                if actual[i as usize] { acc | (1 << i) } else { acc }
                            });
                            asio_shared.set_strip_insert_mask(mask);
                            if let Some(a) = asio_ctrl.lock().as_ref() {
                                a.set_vm_running(true);
                                if !asio_shared.is_connected() {
                                    a.request_reconnect();
                                }
                            }
                            let mut ok = asio_shared.is_connected();
                            if !ok {
                                for _ in 0..40 {
                                    thread::sleep(Duration::from_millis(100));
                                    if asio_shared.is_connected() {
                                        ok = true;
                                        break;
                                    }
                                }
                            }
                            let as_snap = asio_shared.snapshot_and_drain_peaks();
                            let msg = if ok {
                                format!(
                                    "{} | {}Hz | {}",
                                    updated.vm_type, as_snap.sample_rate, as_snap.buffer_size
                                )
                            } else {
                                format!("{} | reconnecting...", updated.vm_type)
                            };
                            Ok((msg, ok))
                        })();
                        let _ = proxy.send_event(AppEvent::AutoConnectDone(res));
                    }
                    WorkerJob::AddPlugin { strip, desc } => {
                        let res = rack
                            .add_plugin(strip, &desc, None, false, None)
                            .map(|slot| slot.name)
                            .map_err(|e| e.to_string());
                        let _ = proxy.send_event(AppEvent::PluginAdded(res));
                    }
                    WorkerJob::OpenEditor { strip, slot_id } => {
                        if let Err(e) = rack.open_plugin_editor(strip, &slot_id) {
                            let _ = proxy.send_event(AppEvent::ErrorToast(e.to_string()));
                        }
                    }
                    WorkerJob::SaveConfig => {
                        let _ = rack.save_config();
                    }
                    WorkerJob::ToggleVm { strip, field, next } => {
                        match vm.lock().set_strip_toggle(strip, field, next) {
                            Ok(()) => {
                                let snap = vm.lock().poll_snapshot();
                                let mask = (0..3u8).fold(0u8, |acc, i| {
                                    if snap.strips[i as usize].insert_on {
                                        acc | (1 << i)
                                    } else {
                                        acc
                                    }
                                });
                                asio_shared.set_strip_insert_mask(mask);
                                *last_vm.lock() = snap;
                                let _ = proxy.send_event(AppEvent::VmSnapshotUpdated);
                            }
                            Err(e) => {
                                let _ = proxy.send_event(AppEvent::ErrorToast(e.to_string()));
                            }
                        }
                    }
                }
            }
        });
    tx
}

struct LiveWindow {
    window: Arc<Window>,
    _context: SbContext<Arc<Window>>,
    surface: SbSurface<Arc<Window>, Arc<Window>>,
    pixmap: Option<Pixmap>,
}

struct ThaaanApp {
    rack: Arc<AudioRack>,
    asio: Arc<Mutex<Option<AsioEngine>>>,
    asio_shared: Arc<AsioSharedState>,
    last_vm: Arc<Mutex<vm_bridge::VmStatusSnapshot>>,
    watchdog_stop: Arc<AtomicBool>,
    watchdog_ui_open: Arc<AtomicBool>,
    worker_tx: Sender<WorkerJob>,
    _tray: Option<TrayIcon>,
    autostart_item: Option<CheckMenuItem>,
    renderer: Renderer,
    ui: UiState,
    live: Option<LiveWindow>,
    modifiers: ModifiersState,
    last_frame: Instant,
    last_poll: Instant,
    open_on_start: bool,
    open_setup_on_start: bool,
}

impl ThaaanApp {
    fn open_or_focus_window(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(lw) = &self.live {
            lw.window.set_minimized(false);
            lw.window.set_visible(true);
            lw.window.focus_window();
            self.asio_shared.set_ui_visible(true);
        self.watchdog_ui_open.store(true, Ordering::Release);
            lw.window.request_redraw();
            return;
        }

        let mut attrs = WindowAttributes::default()
            .with_title("Thaaan Host")
            .with_inner_size(LogicalSize::new(920.0, 520.0))
            .with_min_inner_size(LogicalSize::new(820.0, 460.0))
            .with_resizable(true);

        if let Some((rgba, w, h)) = decode_icon_rgba() {
            if let Ok(icon) = WinIcon::from_rgba(rgba, w, h) {
                attrs = attrs.with_window_icon(Some(icon));
            }
        }

        let Ok(raw_win) = event_loop.create_window(attrs) else {
            return;
        };
        if let Ok(wh) = raw_win.window_handle() {
            if let RawWindowHandle::Win32(h) = wh.as_raw() {
                platform::set_titlebar_theme(h.hwnd.get(), self.ui.dark_mode);
            }
        }
        let window = Arc::new(raw_win);
        let Ok(context) = SbContext::new(window.clone()) else {
            return;
        };
        let Ok(surface) = SbSurface::new(&context, window.clone()) else {
            return;
        };

        // Sync fresh status right before first frame
        self.ui.rack = self.rack.snapshot_ui_state();
        self.ui.vm = self.last_vm.lock().clone();
        self.ui.asio = self.asio_shared.snapshot_and_drain_peaks();
        self.ui.sleeping = self.rack.strip_sleeping_states();
        self.ui.autostart_enabled = startup::is_autostart_enabled();
        if let Some(item) = &self.autostart_item {
            let _ = item.set_checked(self.ui.autostart_enabled);
        }

        self.asio_shared.set_ui_visible(true);
        self.watchdog_ui_open.store(true, Ordering::Release);
        self.live = Some(LiveWindow {
            window,
            _context: context,
            surface,
            pixmap: None,
        });

        if self.ui.scanned_plugins.is_empty() && !self.ui.scanning {
            self.trigger_scan();
        }
        let _ = self.worker_tx.send(WorkerJob::CheckIntegration);
        if let Some(lw) = &self.live {
            lw.window.request_redraw();
        }
    }

    fn destroy_window_to_tray(&mut self) {
        self.watchdog_ui_open.store(false, Ordering::Release);
        self.asio_shared.set_ui_visible(false);
        self.ui.text_focus = TextFocus::None;
        self.ui.open_browser_strip = None;
        self.ui.folders_open = false;
        self.live = None;
        self.renderer.release_glyph_cache();
        let _ = self.worker_tx.send(WorkerJob::SaveConfig);
        platform::trim_working_set();
    }

    fn trigger_scan(&mut self) {
        self.ui.scanning = true;
        let _ = self.worker_tx.send(WorkerJob::Scan(self.rack.custom_scan_dirs()));
    }

    fn request_redraw(&self) {
        if let Some(lw) = &self.live {
            lw.window.request_redraw();
        }
    }

    fn handle_action(&mut self, action: UiAction) {
        let t = tr(self.ui.lang);
        match action {
            UiAction::ReconnectAsio => {
                if let Some(a) = self.asio.lock().as_ref() {
                    a.request_reconnect();
                }
                self.ui.show_toast(t.toast_reconnecting, ToastKind::Info, 2.0);
            }
            UiAction::LaunchVm => {
                if !self.ui.vm.connected {
                    match platform::launch_audio_backend() {
                        Ok(()) => self.ui.show_toast(t.toast_starting_vm, ToastKind::Info, 2.4),
                        Err(e) => self.ui.show_toast(e, ToastKind::Err, 4.0),
                    }
                }
            }
            UiAction::ToggleTheme => {
                let next_dark = !self.ui.dark_mode;
                self.ui.dark_mode = next_dark;
                self.rack
                    .set_theme(Some(if next_dark { "dark" } else { "light" }.to_string()));
                if let Some(lw) = &self.live {
                    if let Ok(wh) = lw.window.window_handle() {
                        if let RawWindowHandle::Win32(h) = wh.as_raw() {
                            platform::set_titlebar_theme(h.hwnd.get(), next_dark);
                        }
                    }
                }
            }
            UiAction::SelectStrip(idx) => {
                if idx < 3 && self.ui.selected_strip != idx {
                    self.ui.selected_strip = idx;
                    self.ui.open_browser_strip = None;
                    self.ui.browser_query.clear();
                    self.ui.browser_scroll = 0.0;
                    self.ui.text_focus = TextFocus::None;
                }
            }
            UiAction::ToggleAutostart => {
                let next = !startup::is_autostart_enabled();
                match startup::set_autostart_enabled(next) {
                    Ok(actual) => {
                        self.ui.autostart_enabled = actual;
                        if let Some(item) = &self.autostart_item {
                            let _ = item.set_checked(actual);
                        }
                        self.ui.show_toast(
                            if actual { t.toast_startup_on } else { t.toast_startup_off },
                            ToastKind::Ok,
                            2.4,
                        );
                    }
                    Err(e) => self.ui.show_toast(e, ToastKind::Err, 4.0),
                }
            }
            UiAction::OpenSetup => {
                self.ui.modal_open = true;
                self.ui.wizard_step = if self.rack.onboarding_done() { 2 } else { 1 };
                self.ui.wizard_result = None;
                self.ui.sync_wizard_recommendations();
                let _ = self.worker_tx.send(WorkerJob::CheckIntegration);
            }
            UiAction::ScanPlugins => self.trigger_scan(),
            UiAction::ToggleBypassAll => {
                let next = !self.rack.bypass_all();
                self.rack.set_bypass_all(next);
                self.ui.rack.bypass_all = next;
            }
            UiAction::ToggleVmField { strip, field, next } => {
                let _ = self.worker_tx.send(WorkerJob::ToggleVm { strip, field, next });
            }
            UiAction::ToggleStripSleep { strip, next } => {
                self.rack.set_strip_auto_sleep(strip, next);
                self.ui.rack.strips[strip].auto_sleep = next;
                self.ui.sleeping = self.rack.strip_sleeping_states();
                self.ui.show_toast(
                    if next { t.toast_sleep_on } else { t.toast_sleep_off },
                    ToastKind::Info,
                    2.2,
                );
            }
            UiAction::ToggleSlotBypass { strip, slot_id, next } => {
                let _ = self.rack.set_slot_bypass(strip, &slot_id, next);
                self.ui.rack = self.rack.snapshot_ui_state();
            }
            UiAction::OpenSlotUi { strip, slot_id } => {
                let _ = self.worker_tx.send(WorkerJob::OpenEditor { strip, slot_id });
            }
            UiAction::MoveSlot { strip, slot_id, delta } => {
                let _ = self.rack.move_plugin(strip, &slot_id, delta);
                self.ui.rack = self.rack.snapshot_ui_state();
            }
            UiAction::RemoveSlot { strip, slot_id } => {
                let name = self.ui.rack.strips[strip]
                    .plugins
                    .iter()
                    .find(|p| p.id == slot_id)
                    .map(|p| p.name.clone())
                    .unwrap_or_default();
                let _ = self.rack.remove_plugin(strip, &slot_id);
                self.ui.rack = self.rack.snapshot_ui_state();
                self.ui.show_toast(format!("{}{name}", t.toast_removed_prefix), ToastKind::Info, 2.0);
            }
            UiAction::ToggleBrowser { strip } => {
                if self.ui.open_browser_strip == Some(strip) {
                    self.ui.open_browser_strip = None;
                    self.ui.browser_query.clear();
                    self.ui.text_focus = TextFocus::None;
                } else {
                    self.ui.selected_strip = strip.min(2);
                    self.ui.open_browser_strip = Some(strip);
                    self.ui.browser_query.clear();
                    self.ui.browser_scroll = 0.0;
                    self.ui.text_focus = TextFocus::BrowserSearch;
                }
            }
            UiAction::SetBrowserFilter(filter) => {
                self.ui.browser_filter = filter;
                self.ui.browser_scroll = 0.0;
            }
            UiAction::FocusBrowserInput => {
                self.ui.text_focus = TextFocus::BrowserSearch;
            }
            UiAction::AddPlugin { strip, plugin_idx } => {
                if let Some(desc) = self.ui.scanned_plugins.get(plugin_idx).cloned() {
                    let _ = self.worker_tx.send(WorkerJob::AddPlugin { strip, desc });
                    self.ui.open_browser_strip = None;
                    self.ui.browser_query.clear();
                    self.ui.text_focus = TextFocus::None;
                }
            }
            UiAction::ToggleFoldersDrawer => {
                self.ui.folders_open = !self.ui.folders_open;
                self.ui.text_focus = if self.ui.folders_open {
                    TextFocus::FolderPath
                } else {
                    TextFocus::None
                };
            }
            UiAction::CloseFoldersDrawer => {
                self.ui.folders_open = false;
                self.ui.text_focus = TextFocus::None;
            }
            UiAction::FocusFolderInput => {
                self.ui.text_focus = TextFocus::FolderPath;
            }
            UiAction::AddFolder => {
                let dir = self.ui.folder_input.trim().to_string();
                if !dir.is_empty() {
                    if std::path::Path::new(&dir).is_dir() {
                        let mut dirs = self.rack.custom_scan_dirs();
                        if !dirs.iter().any(|d| d.eq_ignore_ascii_case(&dir)) {
                            dirs.push(dir);
                            self.rack.set_custom_scan_dirs(dirs);
                            self.ui.rack = self.rack.snapshot_ui_state();
                        }
                        self.ui.folder_input.clear();
                        self.trigger_scan();
                        self.ui.show_toast(t.toast_folder_added, ToastKind::Ok, 2.0);
                    } else {
                        self.ui.show_toast(format!("Folder not found: {dir}"), ToastKind::Err, 3.2);
                    }
                }
            }
            UiAction::RemoveFolder(dir) => {
                let mut dirs = self.rack.custom_scan_dirs();
                dirs.retain(|d| !d.eq_ignore_ascii_case(&dir));
                self.rack.set_custom_scan_dirs(dirs);
                self.ui.rack = self.rack.snapshot_ui_state();
                self.trigger_scan();
            }
            UiAction::CloseModal => {
                self.ui.modal_open = false;
                self.ui.wizard_result = None;
                let has_setup = self.ui.vm.connected
                    || self.ui.rack.strips.iter().any(|s| !s.plugins.is_empty());
                if !self.rack.onboarding_done() && has_setup {
                    self.rack.set_onboarding_done(true);
                    self.ui.rack.onboarding_done = true;
                }
            }
            UiAction::SetLang(lang) => {
                self.ui.lang = lang;
                self.rack.set_language(Some(lang.code().to_string()));
            }
            UiAction::WizardStep(step) => {
                self.ui.wizard_step = step.clamp(1, 4);
                if step == 2 || step == 4 {
                    let _ = self.worker_tx.send(WorkerJob::CheckIntegration);
                }
                if step == 3 {
                    self.ui.sync_wizard_recommendations();
                }
            }
            UiAction::WizardLaunchVm => {
                match platform::launch_audio_backend() {
                    Ok(()) => {
                        self.ui.show_toast(t.toast_starting_vm, ToastKind::Info, 2.5);
                        let _ = self.worker_tx.send(WorkerJob::CheckIntegration);
                    }
                    Err(e) => self.ui.show_toast(e, ToastKind::Err, 3.5),
                }
            }
            UiAction::WizardRecheck => {
                let _ = self.worker_tx.send(WorkerJob::CheckIntegration);
            }
            UiAction::WizardToggleStrip(idx) => {
                if idx < 3 {
                    self.ui.wizard_strip_checks[idx] = !self.ui.wizard_strip_checks[idx];
                }
            }
            UiAction::WizardAutoConnect => {
                self.ui.wizard_connecting = true;
                self.ui.wizard_result = Some((t.s3_connecting.to_string(), ToastKind::Info));
                let _ = self
                    .worker_tx
                    .send(WorkerJob::AutoConnect(self.ui.wizard_strip_checks));
            }
            UiAction::WizardOpenVst3Folder => {
                if let Err(e) = platform::open_vst3_folder() {
                    self.ui.show_toast(e, ToastKind::Err, 3.2);
                }
            }
            UiAction::WizardFinish => {
                self.rack.set_onboarding_done(true);
                self.ui.rack.onboarding_done = true;
                self.ui.modal_open = false;
                if self.ui.scanned_plugins.is_empty() && !self.ui.scanning {
                    self.trigger_scan();
                }
            }
        }
        self.request_redraw();
    }

    fn shutdown(&mut self) {
        self.watchdog_stop.store(true, Ordering::Release);
        if let Some(mut asio) = self.asio.lock().take() {
            asio.stop();
        }
        self.rack.shutdown();
    }
}

impl ApplicationHandler<AppEvent> for ThaaanApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.open_on_start {
            self.open_on_start = false;
            self.open_or_focus_window(event_loop);
            if self.open_setup_on_start || !self.rack.onboarding_done() {
                self.open_setup_on_start = false;
                self.ui.modal_open = true;
                self.ui.wizard_step = if self.rack.onboarding_done() { 2 } else { 1 };
                self.ui.sync_wizard_recommendations();
                self.request_redraw();
            }
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: AppEvent) {
        match event {
            AppEvent::TrayClick => self.open_or_focus_window(event_loop),
            AppEvent::Menu(id) => match id.as_str() {
                "open" => self.open_or_focus_window(event_loop),
                "guide" => {
                    self.open_or_focus_window(event_loop);
                    self.ui.modal_open = true;
                    self.ui.wizard_step = 1;
                    self.ui.sync_wizard_recommendations();
                    let _ = self.worker_tx.send(WorkerJob::CheckIntegration);
                    self.request_redraw();
                }
                "toggle_s1" => {
                    let cur = self.last_vm.lock().strips[0].insert_on;
                    let _ = self.worker_tx.send(WorkerJob::ToggleVm {
                        strip: 0,
                        field: "insert",
                        next: !cur,
                    });
                }
                "toggle_s2" => {
                    let cur = self.last_vm.lock().strips[1].insert_on;
                    let _ = self.worker_tx.send(WorkerJob::ToggleVm {
                        strip: 1,
                        field: "insert",
                        next: !cur,
                    });
                }
                "bypass_all" => {
                    let next = !self.rack.bypass_all();
                    self.rack.set_bypass_all(next);
                    self.ui.rack.bypass_all = next;
                    self.request_redraw();
                }
                "autostart" => {
                    self.handle_action(UiAction::ToggleAutostart);
                }
                "quit" => {
                    self.shutdown();
                    event_loop.exit();
                }
                _ => {}
            },
            AppEvent::VmSnapshotUpdated => {
                if self.live.is_some() {
                    self.ui.vm = self.last_vm.lock().clone();
                    self.ui.sleeping = self.rack.strip_sleeping_states();
                    self.request_redraw();
                }
            }
            AppEvent::ScanDone(list) => {
                self.ui.scanning = false;
                self.ui.scanned_plugins = list;
                self.request_redraw();
            }
            AppEvent::IntegrationDone(info) => {
                self.ui.integration = info;
                self.ui.vm = self.last_vm.lock().clone();
                self.ui.sync_wizard_recommendations();
                self.request_redraw();
            }
            AppEvent::AutoConnectDone(res) => {
                self.ui.wizard_connecting = false;
                let t = tr(self.ui.lang);
                match res {
                    Ok((detail, ok)) => {
                        let msg = if ok {
                            format!("{} ({detail})", t.s3_connected_msg)
                        } else {
                            format!("{} ({detail})", t.s3_reconnecting_msg)
                        };
                        self.ui.wizard_result = Some((
                            detail,
                            if ok { ToastKind::Ok } else { ToastKind::Info },
                        ));
                        self.ui.show_toast(msg, if ok { ToastKind::Ok } else { ToastKind::Info }, 3.4);
                        let _ = self.worker_tx.send(WorkerJob::CheckIntegration);
                    }
                    Err(e) => {
                        self.ui.wizard_result = Some((e.clone(), ToastKind::Err));
                        self.ui.show_toast(e, ToastKind::Err, 4.2);
                    }
                }
                self.request_redraw();
            }
            AppEvent::PluginAdded(res) => {
                let t = tr(self.ui.lang);
                match res {
                    Ok(name) => {
                        self.ui.rack = self.rack.snapshot_ui_state();
                        self.ui.show_toast(format!("{}{name}", t.toast_added_prefix), ToastKind::Ok, 2.2);
                    }
                    Err(e) => self.ui.show_toast(e, ToastKind::Err, 4.0),
                }
                self.request_redraw();
            }
            AppEvent::ErrorToast(msg) => {
                self.ui.show_toast(msg, ToastKind::Err, 4.0);
                self.request_redraw();
            }
        }
    }

    fn window_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let scale = self
            .live
            .as_ref()
            .map(|lw| lw.window.scale_factor() as f32)
            .unwrap_or(1.0);

        match event {
            WindowEvent::CloseRequested => {
                self.destroy_window_to_tray();
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.ui.hover_pos = (position.x as f32 / scale, position.y as f32 / scale);
                self.request_redraw();
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: WMouseButton::Left,
                ..
            } => {
                let (hx, hy) = self.ui.hover_pos;
                if let Some(action) = self.ui.hit_test(hx, hy) {
                    self.handle_action(action);
                } else {
                    self.ui.text_focus = TextFocus::None;
                    self.request_redraw();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y * 28.0,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / scale,
                };
                if self.ui.open_browser_strip.is_some() {
                    self.ui.browser_scroll = (self.ui.browser_scroll - dy).max(0.0);
                } else {
                    let col = self.ui.selected_strip.min(2);
                    self.ui.strip_scroll[col] = (self.ui.strip_scroll[col] - dy).max(0.0);
                }
                self.request_redraw();
            }
            WindowEvent::ModifiersChanged(m) => {
                self.modifiers = m.state();
            }
            WindowEvent::KeyboardInput { event: key_ev, .. }
                if key_ev.state == ElementState::Pressed =>
            {
                match key_ev.logical_key {
                    Key::Named(NamedKey::Escape) => {
                        if self.ui.modal_open {
                            self.handle_action(UiAction::CloseModal);
                            return;
                        } else if self.ui.folders_open {
                            self.ui.folders_open = false;
                            self.ui.text_focus = TextFocus::None;
                        } else if self.ui.open_browser_strip.is_some() {
                            self.ui.open_browser_strip = None;
                            self.ui.browser_query.clear();
                            self.ui.text_focus = TextFocus::None;
                        }
                        self.request_redraw();
                    }
                    Key::Named(NamedKey::Backspace) => {
                        match self.ui.text_focus {
                            TextFocus::BrowserSearch => {
                                self.ui.browser_query.pop();
                                self.ui.browser_scroll = 0.0;
                            }
                            TextFocus::FolderPath => {
                                self.ui.folder_input.pop();
                            }
                            TextFocus::None => {}
                        }
                        self.request_redraw();
                    }
                    Key::Named(NamedKey::Enter) => {
                        if self.ui.text_focus == TextFocus::FolderPath {
                            self.handle_action(UiAction::AddFolder);
                        }
                    }
                    Key::Character(ref ch) => {
                        if self.modifiers.control_key() && ch.eq_ignore_ascii_case("v") {
                            if let Some(clip) = platform::read_clipboard_text() {
                                match self.ui.text_focus {
                                    TextFocus::BrowserSearch => {
                                        self.ui.browser_query.push_str(&clip);
                                        self.ui.browser_scroll = 0.0;
                                    }
                                    TextFocus::FolderPath => {
                                        self.ui.folder_input.push_str(&clip);
                                    }
                                    TextFocus::None => {}
                                }
                                self.request_redraw();
                            }
                        } else if !self.modifiers.control_key() && !self.modifiers.alt_key() {
                            match self.ui.text_focus {
                                TextFocus::BrowserSearch => {
                                    self.ui.browser_query.push_str(ch.as_str());
                                    self.ui.browser_scroll = 0.0;
                                    self.request_redraw();
                                }
                                TextFocus::FolderPath => {
                                    self.ui.folder_input.push_str(ch.as_str());
                                    self.request_redraw();
                                }
                                TextFocus::None => {}
                            }
                        }
                    }
                    _ => {}
                }
            }
            WindowEvent::RedrawRequested => {
                let Some(lw) = self.live.as_mut() else {
                    return;
                };
                let size = lw.window.inner_size();
                if size.width == 0 || size.height == 0 {
                    return;
                }
                let (Some(nw), Some(nh)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else {
                    return;
                };
                let recreate_pixmap = lw
                    .pixmap
                    .as_ref()
                    .map(|p| p.width() != size.width || p.height() != size.height)
                    .unwrap_or(true);
                if recreate_pixmap {
                    lw.pixmap = Pixmap::new(size.width, size.height);
                    let _ = lw.surface.resize(nw, nh);
                }
                if let Some(pixmap) = lw.pixmap.as_mut() {
                    render_ui(pixmap, &mut self.renderer, &mut self.ui, scale);
                    if let Ok(mut buf) = lw.surface.buffer_mut() {
                        let data = pixmap.data();
                        for (dst, px) in buf.iter_mut().zip(data.chunks_exact(4)) {
                            *dst = ((px[0] as u32) << 16) | ((px[1] as u32) << 8) | (px[2] as u32);
                        }
                        let _ = buf.present();
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.live.is_none() {
            // Destroyed to tray: block indefinitely until tray/menu/watchdog wakes us (0% UI CPU).
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        }

        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32();
        let need_anim = if dt >= 0.030 {
            self.ui.asio = self.asio_shared.snapshot_and_drain_peaks();
            self.ui.sleeping = self.rack.strip_sleeping_states();
            self.last_frame = now;
            let anim = self.ui.tick_animation(dt.clamp(0.008, 0.1));
            self.request_redraw();
            anim
        } else {
            self.ui.toast.is_some()
                || self.ui.peak_in.iter().chain(self.ui.peak_out.iter()).any(|&p| p > 0.001)
        };

        // Keep light 33ms timer while window is visible and audio is connected so meters react instantly;
        // drop to 250ms idle tick when audio is disconnected.
        if need_anim || self.ui.asio.connected {
            event_loop.set_control_flow(ControlFlow::WaitUntil(now + Duration::from_millis(33)));
        } else if now - self.last_poll >= Duration::from_millis(250) {
            self.last_poll = now;
            self.ui.asio = self.asio_shared.snapshot_and_drain_peaks();
            event_loop.set_control_flow(ControlFlow::WaitUntil(now + Duration::from_millis(250)));
        } else {
            event_loop.set_control_flow(ControlFlow::WaitUntil(
                self.last_poll + Duration::from_millis(250),
            ));
        }
    }
}

fn main() {
    let Some(instance_mutex) = platform::acquire_single_instance() else {
        return;
    };

    startup::migrate_legacy_run_key();

    let args: Vec<String> = std::env::args().collect();
    let start_in_tray = args
        .iter()
        .any(|a| a.eq_ignore_ascii_case("--tray") || a.eq_ignore_ascii_case("--minimized"));
    let open_setup_arg = args.iter().any(|a| a.eq_ignore_ascii_case("--setup"));

    let rack = Arc::new(AudioRack::new(None, 48_000.0));
    let rack_on_close = Arc::downgrade(&rack);
    rack.set_on_editor_closed(Arc::new(move || {
        if let Some(r) = rack_on_close.upgrade() {
            let _ = r.save_config();
        }
    }));

    let _ = rack.load_config_if_exists();
    let lang = Lang::from_opt(rack.language().as_deref());
    let dark_mode = !matches!(rack.theme().as_deref(), Some("light"));
    let (icon_rgba, icon_w, icon_h) = decode_icon_rgba().unwrap_or_default();

    let vm = Arc::new(Mutex::new(VmBridge::default()));
    let initial_vm = vm.lock().poll_snapshot();
    let last_vm = Arc::new(Mutex::new(initial_vm.clone()));

    let rack_cb = rack.clone();
    let asio_engine = AsioEngine::start(Arc::new(move |block| {
        rack_cb.process_strip(
            block.strip_index,
            block.sample_rate,
            block.insert_active,
            block.in_l,
            block.in_r,
            block.out_l,
            block.out_r,
        );
    }));
    asio_engine.set_vm_running(initial_vm.connected);
    let init_mask = (0..3u8).fold(0u8, |acc, i| {
        if initial_vm.strips[i as usize].insert_on {
            acc | (1 << i)
        } else {
            acc
        }
    });
    let asio_shared = asio_engine.shared();
    asio_shared.set_strip_insert_mask(init_mask);
    asio_shared.set_ui_visible(!start_in_tray);
    let asio_arc = Arc::new(Mutex::new(Some(asio_engine)));

    let event_loop = EventLoop::<AppEvent>::with_user_event()
        .build()
        .expect("create event loop");
    let proxy = event_loop.create_proxy();

    let proxy_tray = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |ev: TrayIconEvent| {
        if matches!(
            ev,
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } | TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            }
        ) {
            let _ = proxy_tray.send_event(AppEvent::TrayClick);
        }
    }));

    let proxy_menu = proxy.clone();
    MenuEvent::set_event_handler(Some(move |ev: tray_icon::menu::MenuEvent| {
        let _ = proxy_menu.send_event(AppEvent::Menu(ev.id.0.clone()));
    }));

    let init_autostart = startup::is_autostart_enabled();
    #[cfg(not(target_os = "linux"))]
    let (tray, autostart_item) = {
        let (t, item) = build_tray_icon(lang, init_autostart).expect("create tray icon");
        (Some(t), Some(item))
    };
    #[cfg(target_os = "linux")]
    let (tray, autostart_item): (Option<TrayIcon>, Option<CheckMenuItem>) = {
        let _ = thread::Builder::new()
            .name("thaaan-gtk-tray".to_string())
            .spawn(move || {
                if gtk::init().is_ok() {
                    let _tray = build_tray_icon(lang, init_autostart).ok();
                    gtk::main();
                }
            });
        (None, None)
    };

    let worker_tx = spawn_worker(
        rack.clone(),
        vm.clone(),
        last_vm.clone(),
        asio_arc.clone(),
        asio_shared.clone(),
        proxy.clone(),
    );

    // Lightweight 1s background watchdog (zero String allocations when hidden in tray)
    let watchdog_stop = Arc::new(AtomicBool::new(false));
    let wd_stop = watchdog_stop.clone();
    let wd_vm = vm.clone();
    let wd_last_vm = last_vm.clone();
    let wd_asio = asio_arc.clone();
    let wd_shared = asio_shared.clone();
    let wd_proxy = proxy.clone();
    // Check whether UI is open without draining peaks or allocating strings.
    let watchdog_ui_open = Arc::new(AtomicBool::new(!start_in_tray));
    let wd_ui_open = watchdog_ui_open.clone();
    let _ = thread::Builder::new()
        .name("thaaan-vm-watchdog".to_string())
        .spawn(move || {
            let mut last_conn = initial_vm.connected;
            let mut last_mask = init_mask;
            while !wd_stop.load(Ordering::Acquire) {
                let (conn, mask, _type_code) = wd_vm.lock().poll_lightweight();
                wd_shared.set_strip_insert_mask(mask);
                if let Some(a) = wd_asio.lock().as_ref() {
                    a.set_vm_running(conn);
                }
                if conn != last_conn || mask != last_mask || wd_ui_open.load(Ordering::Relaxed) {
                    last_conn = conn;
                    last_mask = mask;
                    let full = wd_vm.lock().poll_snapshot();
                    *wd_last_vm.lock() = full;
                    let _ = wd_proxy.send_event(AppEvent::VmSnapshotUpdated);
                }
                thread::sleep(Duration::from_millis(1000));
            }
        });

    let init_asio = asio_shared.snapshot_and_drain_peaks();
    let init_rack = rack.snapshot_ui_state();
    let mut app = ThaaanApp {
        rack,
        asio: asio_arc,
        asio_shared,
        last_vm,
        watchdog_stop,
        watchdog_ui_open,
        worker_tx,
        _tray: tray,
        autostart_item,
        renderer: Renderer::new(),
        ui: UiState::new(
            lang,
            dark_mode,
            init_asio,
            initial_vm,
            init_rack,
            icon_rgba,
            icon_w,
            icon_h,
        ),
        live: None,
        modifiers: ModifiersState::empty(),
        last_frame: Instant::now(),
        last_poll: Instant::now(),
        open_on_start: !start_in_tray,
        open_setup_on_start: open_setup_arg,
    };

    if start_in_tray {
        platform::trim_working_set();
    }

    let _ = event_loop.run_app(&mut app);
    platform::release_single_instance(instance_mutex);
}
