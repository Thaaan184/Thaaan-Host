#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod startup;

use asio_insert::{AsioEngine, AsioSharedState, AsioStatusSnapshot};
use parking_lot::Mutex;
use plugin_host::{
    scan_plugins as scan_plugin_dirs, AudioRack, HostConfig, PluginDescriptor, PluginSlotConfig,
};
use serde::Serialize;
use std::path::Path;
use std::process::Command;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, State, WindowEvent};
use vm_bridge::{VmBridge, VmStatusSnapshot};
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
};

const SINGLE_INSTANCE_MUTEX: &str = "Local\\ThaaanHostSingleInstance";
const VM_CANDIDATES: &[&str] = &[
    r"C:\Program Files (x86)\VB\Voicemeeter\voicemeeterpro_x64.exe",
    r"C:\Program Files (x86)\VB\Voicemeeter\voicemeeter8x64.exe",
    r"C:\Program Files (x86)\VB\Voicemeeter\voicemeeter.exe",
];

struct AppState {
    rack: Arc<AudioRack>,
    asio: Mutex<Option<AsioEngine>>,
    asio_shared: Arc<AsioSharedState>,
    vm: Arc<Mutex<VmBridge>>,
    last_vm: Arc<Mutex<VmStatusSnapshot>>,
    watchdog_stop: Arc<AtomicBool>,
    startup_warnings: Mutex<Vec<String>>,
    autostart_item: Mutex<Option<CheckMenuItem<tauri::Wry>>>,
}

#[derive(Serialize)]
struct HostStatusPayload {
    asio: AsioStatusSnapshot,
    vm: VmStatusSnapshot,
    rack: HostConfig,
    warnings: Vec<String>,
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn acquire_single_instance_or_focus() -> Option<*mut std::ffi::c_void> {
    let mutex_name = to_wide(SINGLE_INSTANCE_MUTEX);
    unsafe {
        let handle = CreateMutexW(ptr::null(), 1, mutex_name.as_ptr());
        if handle.is_null() {
            return None;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let title = to_wide("Thaaan Host");
            let hwnd = FindWindowW(ptr::null(), title.as_ptr());
            if !hwnd.is_null() {
                ShowWindow(hwnd, SW_SHOW);
                ShowWindow(hwnd, SW_RESTORE);
                SetForegroundWindow(hwnd);
            }
            CloseHandle(handle);
            return None;
        }
        Some(handle)
    }
}

fn sync_autostart_check(state: &AppState, enabled: bool) {
    if let Some(item) = state.autostart_item.lock().as_ref() {
        let _ = item.set_checked(enabled);
    }
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

#[tauri::command]
fn get_status(state: State<'_, AppState>) -> HostStatusPayload {
    let asio = state.asio_shared.snapshot_and_drain_peaks();
    let vm = state.last_vm.lock().clone();
    let rack = state.rack.snapshot_ui_state();
    let warnings = std::mem::take(&mut *state.startup_warnings.lock());
    HostStatusPayload {
        asio,
        vm,
        rack,
        warnings,
    }
}

#[tauri::command]
fn get_autostart() -> bool {
    startup::is_autostart_enabled()
}

#[tauri::command]
fn set_autostart(state: State<'_, AppState>, enabled: bool) -> Result<bool, String> {
    let actual = startup::set_autostart_enabled(enabled)?;
    sync_autostart_check(&state, actual);
    Ok(actual)
}

#[tauri::command]
fn launch_voicemeeter() -> Result<(), String> {
    for exe in VM_CANDIDATES {
        let p = Path::new(exe);
        if p.is_file() {
            Command::new(p)
                .spawn()
                .map_err(|e| format!("Failed to start Voicemeeter: {e}"))?;
            return Ok(());
        }
    }
    Err("Voicemeeter executable not found".to_string())
}

#[tauri::command]
async fn scan_plugins(state: State<'_, AppState>) -> Result<Vec<PluginDescriptor>, String> {
    let custom = state.rack.custom_scan_dirs();
    tauri::async_runtime::spawn_blocking(move || scan_plugin_dirs(&custom))
        .await
        .map_err(|e| format!("Scan failed: {e}"))
}

#[tauri::command]
async fn add_plugin(
    state: State<'_, AppState>,
    strip_index: usize,
    descriptor: PluginDescriptor,
) -> Result<PluginSlotConfig, String> {
    let rack = state.rack.clone();
    tauri::async_runtime::spawn_blocking(move || {
        rack.add_plugin(strip_index, &descriptor, None, false, None)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn remove_plugin(
    state: State<'_, AppState>,
    strip_index: usize,
    slot_id: String,
) -> Result<(), String> {
    if state.rack.remove_plugin(strip_index, &slot_id) {
        Ok(())
    } else {
        Err("Plugin slot not found".to_string())
    }
}

#[tauri::command]
fn toggle_plugin_bypass(
    state: State<'_, AppState>,
    strip_index: usize,
    slot_id: String,
    bypassed: bool,
) -> Result<(), String> {
    if state.rack.set_slot_bypass(strip_index, &slot_id, bypassed) {
        Ok(())
    } else {
        Err("Plugin slot not found".to_string())
    }
}

#[tauri::command]
fn move_plugin(
    state: State<'_, AppState>,
    strip_index: usize,
    slot_id: String,
    delta: i32,
) -> Result<(), String> {
    let _ = state.rack.move_plugin(strip_index, &slot_id, delta);
    Ok(())
}

#[tauri::command]
async fn open_plugin_ui(
    state: State<'_, AppState>,
    strip_index: usize,
    slot_id: String,
) -> Result<(), String> {
    let rack = state.rack.clone();
    tauri::async_runtime::spawn_blocking(move || {
        rack.open_plugin_editor(strip_index, &slot_id)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn set_bypass_all(state: State<'_, AppState>, bypass: bool) -> Result<(), String> {
    state.rack.set_bypass_all(bypass);
    Ok(())
}

#[tauri::command]
fn vm_toggle(
    state: State<'_, AppState>,
    strip_index: usize,
    field: String,
    on: bool,
) -> Result<(), String> {
    let res = state
        .vm
        .lock()
        .set_strip_toggle(strip_index, &field, on)
        .map_err(|e| e.to_string());
    if res.is_ok() {
        let snap = state.vm.lock().poll_snapshot();
        *state.last_vm.lock() = snap;
    }
    res
}

#[tauri::command]
fn add_custom_scan_dir(state: State<'_, AppState>, dir: String) -> Result<Vec<String>, String> {
    let clean = dir.trim().to_string();
    if clean.is_empty() {
        return Ok(state.rack.custom_scan_dirs());
    }
    if !Path::new(&clean).is_dir() {
        return Err(format!("Folder not found: {clean}"));
    }
    let mut dirs = state.rack.custom_scan_dirs();
    if !dirs.iter().any(|d| d.eq_ignore_ascii_case(&clean)) {
        dirs.push(clean);
        state.rack.set_custom_scan_dirs(dirs.clone());
    }
    Ok(dirs)
}

#[tauri::command]
fn remove_custom_scan_dir(state: State<'_, AppState>, dir: String) -> Result<Vec<String>, String> {
    let mut dirs = state.rack.custom_scan_dirs();
    dirs.retain(|d| !d.eq_ignore_ascii_case(&dir));
    state.rack.set_custom_scan_dirs(dirs.clone());
    Ok(dirs)
}

#[tauri::command]
fn reconnect_asio(state: State<'_, AppState>) -> Result<(), String> {
    if let Some(asio) = state.asio.lock().as_ref() {
        asio.request_reconnect();
    }
    Ok(())
}

#[tauri::command]
fn save_now(state: State<'_, AppState>) -> Result<(), String> {
    state.rack.save_config().map_err(|e| e.to_string())
}

fn shutdown_app(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    state.watchdog_stop.store(true, Ordering::Release);
    if let Some(mut asio) = state.asio.lock().take() {
        asio.stop();
    }
    state.rack.shutdown();
}

fn main() {
    let Some(instance_mutex) = acquire_single_instance_or_focus() else {
        return;
    };

    startup::migrate_legacy_run_key();

    let start_in_tray = std::env::args().any(|a| {
        a.eq_ignore_ascii_case("--tray") || a.eq_ignore_ascii_case("--minimized")
    });

    let rack = Arc::new(AudioRack::new(None, 48_000.0));
    let rack_on_close = Arc::downgrade(&rack);
    rack.set_on_editor_closed(Arc::new(move || {
        if let Some(r) = rack_on_close.upgrade() {
            let _ = r.save_config();
        }
    }));

    let mut startup_warnings = Vec::new();
    match rack.load_config_if_exists() {
        Ok(mut w) => startup_warnings.append(&mut w),
        Err(e) => startup_warnings.push(format!("Config load failed: {e}")),
    }

    let vm = Arc::new(Mutex::new(VmBridge::default()));
    let initial_vm = vm.lock().poll_snapshot();
    let last_vm = Arc::new(Mutex::new(initial_vm.clone()));

    let rack_cb = rack.clone();
    let asio_engine = AsioEngine::start(Arc::new(move |block| {
        rack_cb.process_strip(
            block.strip_index,
            block.sample_rate,
            block.in_l,
            block.in_r,
            block.out_l,
            block.out_r,
        );
    }));
    asio_engine.set_vm_running(initial_vm.connected);
    let asio_shared = asio_engine.shared();
    let watchdog_stop = Arc::new(AtomicBool::new(false));

    let app_state = AppState {
        rack,
        asio: Mutex::new(Some(asio_engine)),
        asio_shared,
        vm,
        last_vm,
        watchdog_stop,
        startup_warnings: Mutex::new(startup_warnings),
        autostart_item: Mutex::new(None),
    };

    tauri::Builder::default()
        .manage(app_state)
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
                let rack_save = window.app_handle().state::<AppState>().rack.clone();
                let _ = thread::Builder::new()
                    .name("thaaan-hide-save".to_string())
                    .spawn(move || {
                        let _ = rack_save.save_config();
                    });
            }
        })
        .setup(move |app| {
            let item_open = MenuItem::with_id(app, "open", "Open Thaaan Host", true, None::<&str>)?;
            let sep1 = PredefinedMenuItem::separator(app)?;
            let item_s1 =
                MenuItem::with_id(app, "toggle_s1", "Toggle Strip 1 Insert", true, None::<&str>)?;
            let item_s2 =
                MenuItem::with_id(app, "toggle_s2", "Toggle Strip 2 Insert", true, None::<&str>)?;
            let item_bypass =
                MenuItem::with_id(app, "bypass_all", "Bypass All Plugins", true, None::<&str>)?;
            let item_autostart = CheckMenuItem::with_id(
                app,
                "autostart",
                "System Tray (Run at Startup)",
                true,
                startup::is_autostart_enabled(),
                None::<&str>,
            )?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let item_quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;

            *app.state::<AppState>().autostart_item.lock() = Some(item_autostart.clone());

            let menu = Menu::with_items(
                app,
                &[
                    &item_open,
                    &sep1,
                    &item_s1,
                    &item_s2,
                    &item_bypass,
                    &item_autostart,
                    &sep2,
                    &item_quit,
                ],
            )?;

            let mut builder = TrayIconBuilder::with_id("main-tray")
                .menu(&menu)
                .tooltip("Thaaan Host - Waiting for Voicemeeter")
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| {
                    let state = app.state::<AppState>();
                    match event.id.as_ref() {
                        "open" => show_main_window(app),
                        "toggle_s1" => {
                            let cur = state.vm.lock().poll_snapshot().strips[0].insert_on;
                            let _ = state.vm.lock().set_strip_insert(0, !cur);
                        }
                        "toggle_s2" => {
                            let cur = state.vm.lock().poll_snapshot().strips[1].insert_on;
                            let _ = state.vm.lock().set_strip_insert(1, !cur);
                        }
                        "bypass_all" => {
                            let cur = state.rack.bypass_all();
                            state.rack.set_bypass_all(!cur);
                        }
                        "autostart" => {
                            let next = !startup::is_autostart_enabled();
                            if let Ok(actual) = startup::set_autostart_enabled(next) {
                                sync_autostart_check(&state, actual);
                            }
                        }
                        "quit" => {
                            shutdown_app(app);
                            app.exit(0);
                        }
                        _ => {}
                    }
                })
                .on_tray_icon_event(|tray, event| match event {
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    }
                    | TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    } => {
                        show_main_window(tray.app_handle());
                    }
                    _ => {}
                });

            if let Some(icon) = app.default_window_icon() {
                builder = builder.icon(icon.clone());
            } else if let Ok(fallback) =
                tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))
            {
                builder = builder.icon(fallback);
            }
            let tray = builder.build(app)?;

            // Background Voicemeeter lifecycle watchdog (runs even while hidden in tray)
            let handle = app.handle().clone();
            let stop = app.state::<AppState>().watchdog_stop.clone();
            let _ = thread::Builder::new()
                .name("thaaan-vm-watchdog".to_string())
                .spawn(move || {
                    let mut last_tooltip = String::new();
                    while !stop.load(Ordering::Acquire) {
                        let (snap, asio_on) = {
                            let st = handle.state::<AppState>();
                            let snap = st.vm.lock().poll_snapshot();
                            *st.last_vm.lock() = snap.clone();
                            if let Some(asio) = st.asio.lock().as_ref() {
                                asio.set_vm_running(snap.connected);
                            }
                            let asio_on = st.asio_shared.is_connected();
                            (snap, asio_on)
                        };
                        let tooltip = if snap.connected {
                            let mode = if asio_on { "ASIO" } else { "reconnecting" };
                            format!("Thaaan Host - {} ({mode})", snap.vm_type)
                        } else {
                            "Thaaan Host - Waiting for Voicemeeter".to_string()
                        };
                        if tooltip != last_tooltip {
                            let _ = tray.set_tooltip(Some(&tooltip));
                            last_tooltip = tooltip;
                        }
                        thread::sleep(Duration::from_millis(1000));
                    }
                });

            if !start_in_tray {
                show_main_window(app.handle());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            get_autostart,
            set_autostart,
            launch_voicemeeter,
            scan_plugins,
            add_plugin,
            remove_plugin,
            toggle_plugin_bypass,
            move_plugin,
            open_plugin_ui,
            set_bypass_all,
            vm_toggle,
            add_custom_scan_dir,
            remove_custom_scan_dir,
            reconnect_asio,
            save_now
        ])
        .run(tauri::generate_context!())
        .expect("failed to run Thaaan Host");

    unsafe {
        CloseHandle(instance_mutex);
    }
}
