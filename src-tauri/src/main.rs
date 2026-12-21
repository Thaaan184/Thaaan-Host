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
use tauri::window::Color;
use tauri::{Manager, State, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use vm_bridge::{VmBridge, VmStatusSnapshot};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, GetCurrentProcess, OpenEventW, SetEvent, WaitForSingleObject,
    EVENT_MODIFY_STATE, INFINITE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
};
use winreg::enums::HKEY_LOCAL_MACHINE;
use winreg::RegKey;

const SINGLE_INSTANCE_MUTEX: &str = "Local\\ThaaanHostSingleInstance";
const WAKE_EVENT_NAME: &str = "Local\\ThaaanHostWakeEvent";
const DEFAULT_VST3_DIR: &str = r"C:\Program Files\Common Files\VST3";
const STRIP_CHANNEL_LABELS: [&str; 3] = ["1-2", "3-4", "5-6"];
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
    ui_open: Arc<AtomicBool>,
    wake_event_raw: usize,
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

#[derive(Serialize)]
struct IntegrationStripInfo {
    index: usize,
    channels: &'static str,
    label: String,
    device_name: String,
    insert_on: bool,
    plugin_count: usize,
    recommended: bool,
}

#[derive(Serialize)]
struct IntegrationCheckPayload {
    vm_installed: bool,
    asio_driver_registered: bool,
    vm_running: bool,
    vm_type: String,
    vm_insert_supported: bool,
    asio_connected: bool,
    asio_error: Option<String>,
    conflicting_host: Option<String>,
    strips: Vec<IntegrationStripInfo>,
    vst3_dir: String,
    vst3_dir_exists: bool,
    has_thaaan_amp: bool,
}

#[derive(Serialize)]
struct AutoIntegrateResult {
    vm_type: String,
    patched_strips: Vec<usize>,
    asio_connected: bool,
    sample_rate: u32,
    buffer_size: u32,
    message: String,
}

fn is_asio_insert_registered() -> bool {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SOFTWARE\ASIO\Voicemeeter Insert Virtual ASIO")
        .is_ok()
}

fn detect_conflicting_asio_host() -> Option<String> {
    const CONFLICTS: &[(&str, &str)] = &[
        ("light host.exe", "Light Host"),
        ("cantabile.exe", "Cantabile"),
        ("carla.exe", "Carla"),
        ("element.exe", "Element"),
        ("savihost.exe", "SAVIHost"),
        ("liveprofessor.exe", "LiveProfessor"),
    ];
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return None;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = None;
        if Process32FirstW(snap, &mut entry) != 0 {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let exe = String::from_utf16_lossy(&entry.szExeFile[..len]).to_ascii_lowercase();
                if let Some(&(_, name)) = CONFLICTS.iter().find(|(proc_name, _)| *proc_name == exe)
                {
                    found = Some(name.to_string());
                    break;
                }
                if Process32NextW(snap, &mut entry) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
        found
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn trim_working_set() {
    unsafe {
        let _ = K32EmptyWorkingSet(GetCurrentProcess());
    }
}

fn insert_mask_from_vm(snap: &VmStatusSnapshot) -> u8 {
    let mut mask = 0u8;
    for i in 0..3 {
        if snap.strips[i].insert_on {
            mask |= 1 << i;
        }
    }
    mask
}

fn vm_type_name(code: i32) -> &'static str {
    match code {
        1 => "Standard",
        2 => "Banana",
        3 => "Potato",
        _ => "Voicemeeter",
    }
}

fn acquire_single_instance_or_focus() -> Option<*mut std::ffi::c_void> {
    let mutex_name = to_wide(SINGLE_INSTANCE_MUTEX);
    unsafe {
        let handle = CreateMutexW(ptr::null(), 1, mutex_name.as_ptr());
        if handle.is_null() {
            return None;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let wake_name = to_wide(WAKE_EVENT_NAME);
            let ev = OpenEventW(EVENT_MODIFY_STATE, 0, wake_name.as_ptr());
            if !ev.is_null() {
                let _ = SetEvent(ev);
                CloseHandle(ev);
            }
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
    let state = app.state::<AppState>();
    if let Some(win) = app.get_webview_window("main") {
        state.ui_open.store(true, Ordering::Release);
        state.asio_shared.set_ui_visible(true);
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return;
    }

    let snap = state.vm.lock().poll_snapshot();
    state.asio_shared.set_strip_insert_mask(insert_mask_from_vm(&snap));
    *state.last_vm.lock() = snap;

    match WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Thaaan Host")
        .inner_size(980.0, 620.0)
        .min_inner_size(860.0, 540.0)
        .resizable(true)
        .decorations(true)
        .center()
        .background_color(Color(0x14, 0x15, 0x17, 255))
        .visible(true)
        .build()
    {
        Ok(win) => {
            state.ui_open.store(true, Ordering::Release);
            state.asio_shared.set_ui_visible(true);
            let _ = win.set_focus();
        }
        Err(e) => {
            eprintln!("Failed to recreate main window: {e}");
        }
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
fn check_integration(state: State<'_, AppState>) -> IntegrationCheckPayload {
    let (vm_installed, snap) = {
        let mut vm = state.vm.lock();
        let installed = vm.is_dll_installed();
        let snap = vm.poll_snapshot();
        (installed, snap)
    };
    state.asio_shared.set_strip_insert_mask(insert_mask_from_vm(&snap));
    *state.last_vm.lock() = snap.clone();

    let asio_driver_registered = is_asio_insert_registered();
    let conflicting_host = detect_conflicting_asio_host();
    let asio = state.asio_shared.snapshot_and_drain_peaks();
    let rack = state.rack.snapshot_ui_state();

    let vm_insert_supported = !snap.connected || snap.vm_type != "Standard";
    let vst3_path = Path::new(DEFAULT_VST3_DIR);
    let vst3_dir_exists = vst3_path.is_dir();
    let has_thaaan_amp = vst3_path.join("ThaaanAmp.vst3").exists();

    let strips = (0..3)
        .map(|i| {
            let s = &snap.strips[i];
            let plugin_count = rack.strips[i].plugins.len();
            let recommended = s.insert_on || !s.device_name.is_empty() || plugin_count > 0;
            IntegrationStripInfo {
                index: i,
                channels: STRIP_CHANNEL_LABELS[i],
                label: s.label.clone(),
                device_name: s.device_name.clone(),
                insert_on: s.insert_on,
                plugin_count,
                recommended,
            }
        })
        .collect();

    IntegrationCheckPayload {
        vm_installed,
        asio_driver_registered,
        vm_running: snap.connected,
        vm_type: snap.vm_type,
        vm_insert_supported,
        asio_connected: asio.connected,
        asio_error: asio.last_error,
        conflicting_host,
        strips,
        vst3_dir: DEFAULT_VST3_DIR.to_string(),
        vst3_dir_exists,
        has_thaaan_amp,
    }
}

#[tauri::command]
async fn auto_integrate_voicemeeter(
    app: tauri::AppHandle,
    strip_inserts: [bool; 3],
) -> Result<AutoIntegrateResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let vm_installed = state.vm.lock().is_dll_installed();
        if !vm_installed || !is_asio_insert_registered() {
            return Err(
                "Voicemeeter Banana or Potato is not installed (Insert Virtual ASIO driver missing)."
                    .to_string(),
            );
        }

        if !state.asio_shared.is_connected() {
            if let Some(host) = detect_conflicting_asio_host() {
                return Err(format!(
                    "Close {host} first because Voicemeeter Insert ASIO allows only one host at a time."
                ));
            }
        }

        let mut snap = {
            let mut vm = state.vm.lock();
            vm.poll_snapshot()
        };
        if !snap.connected {
            launch_voicemeeter()?;
            for _ in 0..32 {
                thread::sleep(Duration::from_millis(250));
                snap = state.vm.lock().poll_snapshot();
                if snap.connected {
                    break;
                }
            }
        }
        *state.last_vm.lock() = snap.clone();

        if !snap.connected {
            return Err("Voicemeeter did not finish starting within 8 seconds.".to_string());
        }
        if snap.vm_type == "Standard" {
            return Err(
                "Voicemeeter Standard does not support Insert Virtual ASIO. Install Voicemeeter Banana or Potato."
                    .to_string(),
            );
        }

        let actual = state
            .vm
            .lock()
            .set_patch_inserts_only(strip_inserts)
            .map_err(|e| e.to_string())?;

        let updated_snap = state.vm.lock().poll_snapshot();
        state
            .asio_shared
            .set_strip_insert_mask(insert_mask_from_vm(&updated_snap));
        *state.last_vm.lock() = updated_snap.clone();

        if let Some(asio) = state.asio.lock().as_ref() {
            asio.set_vm_running(true);
            if !state.asio_shared.is_connected() {
                asio.request_reconnect();
            }
        }

        let mut asio_connected = state.asio_shared.is_connected();
        if !asio_connected {
            for _ in 0..40 {
                thread::sleep(Duration::from_millis(100));
                if state.asio_shared.is_connected() {
                    asio_connected = true;
                    break;
                }
            }
        }

        let asio_snap = state.asio_shared.snapshot_and_drain_peaks();
        let patched_strips: Vec<usize> = actual
            .iter()
            .enumerate()
            .filter_map(|(i, &on)| if on { Some(i) } else { None })
            .collect();
        let ch_summary = if patched_strips.is_empty() {
            "none".to_string()
        } else {
            patched_strips
                .iter()
                .map(|&i| STRIP_CHANNEL_LABELS[i])
                .collect::<Vec<_>>()
                .join(", ")
        };

        let message = if asio_connected {
            let khz = (asio_snap.sample_rate as f32) / 1000.0;
            let khz_txt = if asio_snap.sample_rate % 1000 == 0 {
                format!("{:.0}kHz", khz)
            } else {
                format!("{:.1}kHz", khz)
            };
            format!(
                "Connected: {} | {} | {} | Inserts: {}",
                updated_snap.vm_type, khz_txt, asio_snap.buffer_size, ch_summary
            )
        } else {
            format!(
                "Patch Inserts updated ({}) on {}. ASIO reconnecting...",
                ch_summary, updated_snap.vm_type
            )
        };

        Ok(AutoIntegrateResult {
            vm_type: updated_snap.vm_type,
            patched_strips,
            asio_connected,
            sample_rate: asio_snap.sample_rate,
            buffer_size: asio_snap.buffer_size,
            message,
        })
    })
    .await
    .map_err(|e| format!("Auto-integrate task failed: {e}"))?
}

#[tauri::command]
fn open_vst3_folder() -> Result<(), String> {
    let target = if Path::new(DEFAULT_VST3_DIR).is_dir() {
        DEFAULT_VST3_DIR
    } else {
        r"C:\Program Files\Common Files"
    };
    Command::new("explorer.exe")
        .arg(target)
        .spawn()
        .map_err(|e| format!("Failed to open VST3 folder: {e}"))?;
    Ok(())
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
        state
            .asio_shared
            .set_strip_insert_mask(insert_mask_from_vm(&snap));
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
    if state.wake_event_raw != 0 {
        unsafe {
            let _ = SetEvent(state.wake_event_raw as *mut std::ffi::c_void);
        }
    }
    if let Some(mut asio) = state.asio.lock().take() {
        asio.stop();
    }
    state.rack.shutdown();
}

fn main() {
    let Some(instance_mutex) = acquire_single_instance_or_focus() else {
        return;
    };

    let wake_event = unsafe {
        CreateEventW(ptr::null(), 0, 0, to_wide(WAKE_EVENT_NAME).as_ptr())
    };
    let wake_event_raw = wake_event as usize;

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
    let initial_mask = insert_mask_from_vm(&initial_vm);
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
    let asio_shared = asio_engine.shared();
    asio_shared.set_ui_visible(false);
    asio_shared.set_strip_insert_mask(initial_mask);

    let watchdog_stop = Arc::new(AtomicBool::new(false));
    let ui_open = Arc::new(AtomicBool::new(false));

    let app_state = AppState {
        rack,
        asio: Mutex::new(Some(asio_engine)),
        asio_shared,
        vm,
        last_vm,
        watchdog_stop,
        ui_open,
        wake_event_raw,
        startup_warnings: Mutex::new(startup_warnings),
        autostart_item: Mutex::new(None),
    };

    let app = tauri::Builder::default()
        .manage(app_state)
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let WindowEvent::Destroyed = event {
                    let state = window.app_handle().state::<AppState>();
                    state.ui_open.store(false, Ordering::Release);
                    state.asio_shared.set_ui_visible(false);
                    let rack_save = state.rack.clone();
                    let ui_open = state.ui_open.clone();
                    let _ = thread::Builder::new()
                        .name("thaaan-destroy-cleanup".to_string())
                        .spawn(move || {
                            let _ = rack_save.save_config();
                            thread::sleep(Duration::from_millis(800));
                            if !ui_open.load(Ordering::Acquire) {
                                trim_working_set();
                            }
                        });
                }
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
                            if state.vm.lock().set_strip_insert(0, !cur).is_ok() {
                                let snap = state.vm.lock().poll_snapshot();
                                state
                                    .asio_shared
                                    .set_strip_insert_mask(insert_mask_from_vm(&snap));
                                *state.last_vm.lock() = snap;
                            }
                        }
                        "toggle_s2" => {
                            let cur = state.vm.lock().poll_snapshot().strips[1].insert_on;
                            if state.vm.lock().set_strip_insert(1, !cur).is_ok() {
                                let snap = state.vm.lock().poll_snapshot();
                                state
                                    .asio_shared
                                    .set_strip_insert_mask(insert_mask_from_vm(&snap));
                                *state.last_vm.lock() = snap;
                            }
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

            // Wake listener so double-clicking Desktop/Start Menu shortcut recreates window from tray.
            let wake_raw = app.state::<AppState>().wake_event_raw;
            if wake_raw != 0 {
                let wake_handle = app.handle().clone();
                let wake_stop = app.state::<AppState>().watchdog_stop.clone();
                let _ = thread::Builder::new()
                    .name("thaaan-wake-listener".to_string())
                    .spawn(move || {
                        let ev = wake_raw as *mut std::ffi::c_void;
                        while !wake_stop.load(Ordering::Acquire) {
                            let rc = unsafe { WaitForSingleObject(ev, INFINITE) };
                            if rc != WAIT_OBJECT_0 || wake_stop.load(Ordering::Acquire) {
                                break;
                            }
                            let h = wake_handle.clone();
                            let _ = wake_handle.run_on_main_thread(move || {
                                show_main_window(&h);
                            });
                        }
                    });
            }

            // Background Voicemeeter lifecycle watchdog (zero-alloc while hidden in tray).
            let handle = app.handle().clone();
            let stop = app.state::<AppState>().watchdog_stop.clone();
            let _ = thread::Builder::new()
                .name("thaaan-vm-watchdog".to_string())
                .spawn(move || {
                    let mut last_connected = false;
                    let mut last_mask = u8::MAX;
                    let mut last_vm_type = -1i32;
                    let mut last_asio_on = false;
                    let mut tooltip_initialized = false;

                    while !stop.load(Ordering::Acquire) {
                        let (connected, type_code, asio_on, vm_type_override) = {
                            let st = handle.state::<AppState>();
                            if st.ui_open.load(Ordering::Acquire) {
                                let snap = st.vm.lock().poll_snapshot();
                                let mask = insert_mask_from_vm(&snap);
                                st.asio_shared.set_strip_insert_mask(mask);
                                let conn = snap.connected;
                                let tcode = match snap.vm_type.as_str() {
                                    "Standard" => 1,
                                    "Banana" => 2,
                                    "Potato" => 3,
                                    _ => 0,
                                };
                                let vtype = snap.vm_type.clone();
                                *st.last_vm.lock() = snap;
                                if conn != last_connected {
                                    if let Some(asio) = st.asio.lock().as_ref() {
                                        asio.set_vm_running(conn);
                                    }
                                }
                                last_mask = mask;
                                (conn, tcode, st.asio_shared.is_connected(), Some(vtype))
                            } else {
                                let (conn, mask, type_code) = st.vm.lock().poll_lightweight();
                                if mask != last_mask {
                                    st.asio_shared.set_strip_insert_mask(mask);
                                    last_mask = mask;
                                }
                                if conn != last_connected {
                                    if let Some(asio) = st.asio.lock().as_ref() {
                                        asio.set_vm_running(conn);
                                    }
                                }
                                (conn, type_code, st.asio_shared.is_connected(), None)
                            }
                        };

                        if !tooltip_initialized
                            || connected != last_connected
                            || type_code != last_vm_type
                            || asio_on != last_asio_on
                        {
                            let tooltip = if connected {
                                let mode = if asio_on { "ASIO" } else { "reconnecting" };
                                let label = vm_type_override
                                    .as_deref()
                                    .unwrap_or_else(|| vm_type_name(type_code));
                                format!("Thaaan Host - {label} ({mode})")
                            } else {
                                "Thaaan Host - Waiting for Voicemeeter".to_string()
                            };
                            let _ = tray.set_tooltip(Some(&tooltip));
                            last_connected = connected;
                            last_vm_type = type_code;
                            last_asio_on = asio_on;
                            tooltip_initialized = true;
                        }
                        thread::sleep(Duration::from_millis(1000));
                    }
                });

            if start_in_tray {
                let ui_open = app.state::<AppState>().ui_open.clone();
                let _ = thread::Builder::new()
                    .name("thaaan-startup-trim".to_string())
                    .spawn(move || {
                        thread::sleep(Duration::from_millis(1200));
                        if !ui_open.load(Ordering::Acquire) {
                            trim_working_set();
                        }
                    });
            } else {
                show_main_window(app.handle());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            get_autostart,
            set_autostart,
            launch_voicemeeter,
            check_integration,
            auto_integrate_voicemeeter,
            open_vst3_folder,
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
        .build(tauri::generate_context!())
        .expect("failed to build Thaaan Host");

    app.run(|_app_handle, event| {
        if let tauri::RunEvent::ExitRequested { api, code, .. } = event {
            if code.is_none() {
                api.prevent_exit();
            }
        }
    });

    unsafe {
        if !wake_event.is_null() {
            CloseHandle(wake_event);
        }
        CloseHandle(instance_mutex);
    }
}
