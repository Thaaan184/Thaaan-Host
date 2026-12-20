#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use asio_insert::{AsioEngine, AsioSharedState, AsioStatusSnapshot};
use parking_lot::Mutex;
use plugin_host::{
    scan_plugins as scan_plugin_dirs, AudioRack, HostConfig, PluginDescriptor, PluginSlotConfig,
};
use serde::Serialize;
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, State, WindowEvent};
use vm_bridge::{VmBridge, VmStatusSnapshot};

struct AppState {
    rack: Arc<AudioRack>,
    asio: Mutex<Option<AsioEngine>>,
    asio_shared: Arc<AsioSharedState>,
    vm: Mutex<VmBridge>,
    last_vm: Mutex<VmStatusSnapshot>,
    startup_warnings: Mutex<Vec<String>>,
}

#[derive(Serialize)]
struct HostStatusPayload {
    asio: AsioStatusSnapshot,
    vm: VmStatusSnapshot,
    rack: HostConfig,
    warnings: Vec<String>,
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
    let vm = state.vm.lock().poll_snapshot();
    *state.last_vm.lock() = vm.clone();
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
async fn scan_plugins(state: State<'_, AppState>) -> Result<Vec<PluginDescriptor>, String> {
    let custom = state.rack.custom_scan_dirs();
    tauri::async_runtime::spawn_blocking(move || scan_plugin_dirs(&custom))
        .await
        .map_err(|e| format!("Scan task gagal: {e}"))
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
        Err("Slot plugin tidak ditemukan".to_string())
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
        Err("Slot plugin tidak ditemukan".to_string())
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
    state
        .vm
        .lock()
        .set_strip_toggle(strip_index, &field, on)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn add_custom_scan_dir(state: State<'_, AppState>, dir: String) -> Result<Vec<String>, String> {
    let clean = dir.trim().to_string();
    if clean.is_empty() {
        return Ok(state.rack.custom_scan_dirs());
    }
    if !std::path::Path::new(&clean).is_dir() {
        return Err(format!("Folder tidak ditemukan: {clean}"));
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
    if let Some(mut asio) = state.asio.lock().take() {
        asio.stop();
    }
    state.rack.shutdown();
}

fn main() {
    let rack = Arc::new(AudioRack::new(None, 48_000.0));
    let mut startup_warnings = Vec::new();
    match rack.load_config_if_exists() {
        Ok(mut w) => startup_warnings.append(&mut w),
        Err(e) => startup_warnings.push(format!("Gagal memuat config: {e}")),
    }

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
    let asio_shared = asio_engine.shared();

    let app_state = AppState {
        rack,
        asio: Mutex::new(Some(asio_engine)),
        asio_shared,
        vm: Mutex::new(VmBridge::default()),
        last_vm: Mutex::new(VmStatusSnapshot::default()),
        startup_warnings: Mutex::new(startup_warnings),
    };

    tauri::Builder::default()
        .manage(app_state)
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .setup(|app| {
            let item_open = MenuItem::with_id(app, "open", "Open Thaaan Host", true, None::<&str>)?;
            let sep1 = PredefinedMenuItem::separator(app)?;
            let item_s1 =
                MenuItem::with_id(app, "toggle_s1", "Toggle Strip 1 Insert", true, None::<&str>)?;
            let item_s2 =
                MenuItem::with_id(app, "toggle_s2", "Toggle Strip 2 Insert", true, None::<&str>)?;
            let item_bypass =
                MenuItem::with_id(app, "bypass_all", "Bypass All Plugins", true, None::<&str>)?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let item_quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;

            let menu = Menu::with_items(
                app,
                &[&item_open, &sep1, &item_s1, &item_s2, &item_bypass, &sep2, &item_quit],
            )?;

            let mut builder = TrayIconBuilder::with_id("main-tray")
                .menu(&menu)
                .tooltip("Thaaan Host - Voicemeeter Insert Rack")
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
                        "quit" => {
                            shutdown_app(app);
                            app.exit(0);
                        }
                        _ => {}
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                builder = builder.icon(icon.clone());
            } else if let Ok(fallback) =
                tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))
            {
                builder = builder.icon(fallback);
            }
            builder.build(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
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
}
