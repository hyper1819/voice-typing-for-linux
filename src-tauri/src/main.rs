// Prevents additional console window on Windows in release
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod config;
mod hotkeys;
mod overlay;
mod paste;
mod recorder;
mod session;
mod sounds;
mod stt;

use std::io::Write;
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Listener, Manager};
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Shortcut, ShortcutState};

/// Live-swappable recording hotkey.
struct CurrentHotkey(Arc<Mutex<Shortcut>>);

#[tauri::command]
fn get_settings() -> Result<serde_json::Value, String> {
    let s = config::read_settings().map_err(|e| e.to_string())?;
    serde_json::to_value(&s).map_err(|e| e.to_string())
}

#[tauri::command]
fn save_settings(patch: serde_json::Value) -> Result<serde_json::Value, String> {
    let s = config::merge_settings(&patch).map_err(|e| e.to_string())?;
    serde_json::to_value(&s).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_models() -> Vec<stt::ModelInfo> {
    stt::list_models()
}

#[tauri::command]
fn get_model_status(state: tauri::State<'_, session::AppState>) -> serde_json::Value {
    let settings = config::read_settings().unwrap_or_default();
    let ready = state.stt.is_loaded(&settings.model);
    serde_json::json!({
        "model": settings.model,
        "ready": ready
    })
}

#[tauri::command]
async fn select_model(
    state: tauri::State<'_, session::AppState>,
    model_id: String,
) -> Result<serde_json::Value, String> {
    let s = config::merge_settings(&serde_json::json!({ "model": model_id }))
        .map_err(|e| e.to_string())?;
    let loaded = session::preload_model(&state).await?;
    Ok(serde_json::json!({
        "model": loaded,
        "settings": s
    }))
}

#[tauri::command]
fn show_overlay(app: tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("overlay") {
        let _ = w.set_focusable(false);
        let _ = w.show();
    }
}

#[tauri::command]
fn hide_overlay(app: tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("overlay") {
        let _ = w.hide();
    }
}

#[tauri::command]
fn resize_overlay(app: tauri::AppHandle, width: f64, height: f64) {
    if let Some(w) = app.get_webview_window("overlay") {
        let _ = w.set_size(tauri::LogicalSize::new(width, height));
    }
}

#[tauri::command]
async fn start_recording(
    state: tauri::State<'_, session::AppState>,
) -> Result<(), String> {
    session::start_recording(&state).await
}

#[tauri::command]
async fn stop_recording(
    state: tauri::State<'_, session::AppState>,
) -> Result<String, String> {
    session::stop_recording(&state).await
}

#[tauri::command]
async fn toggle_recording(
    app: tauri::AppHandle,
    state: tauri::State<'_, session::AppState>,
) -> Result<(), String> {
    let current = state.session.lock().await.state;
    match current {
        session::SessionState::Idle => session::start_recording(&state).await,
        session::SessionState::Recording => {
            if let Err(e) = session::stop_recording(&state).await {
                let _ = app.emit("vt://error", &e);
                let _ = app.emit("vt://state", "idle");
                return Err(e);
            }
            Ok(())
        }
        session::SessionState::Processing => Ok(()),
    }
}

#[tauri::command]
async fn cancel_recording(
    state: tauri::State<'_, session::AppState>,
) -> Result<(), String> {
    session::cancel_recording(&state).await;
    Ok(())
}

#[tauri::command]
fn copy_result(text: String) -> Result<(), String> {
    crate::paste::clipboard_write(&text).map_err(|e| e.to_string())
}

#[tauri::command]
async fn transcribe_audio_file(
    state: tauri::State<'_, session::AppState>,
    path: String,
) -> Result<serde_json::Value, String> {
    session::transcribe_file(&state, path).await
}

#[tauri::command]
fn set_shortcut(
    app: tauri::AppHandle,
    hk: tauri::State<'_, CurrentHotkey>,
    electron_accel: String,
) -> Result<(), String> {
    let accel = hotkeys::to_tauri_accelerator(&electron_accel)
        .ok_or_else(|| format!("cannot parse shortcut: {electron_accel}"))?;
    let new = Shortcut::from_str(&accel)
        .map_err(|_| format!("invalid shortcut: {accel}"))?;
    let old = *hk.0.lock().unwrap();
    if new != old {
        let gs = app.global_shortcut();
        let _ = gs.unregister(old);
        gs.register(new).map_err(|e| format!("register failed: {e}"))?;
        *hk.0.lock().unwrap() = new;
    }
    config::set_recording_shortcut(&electron_accel).map_err(|e| e.to_string())
}

#[tauri::command]
fn open_settings(app: tauri::AppHandle) -> Result<(), String> {
    let w = app
        .get_webview_window("settings")
        .ok_or("settings window missing")?;
    if w.is_minimized().unwrap_or(false) {
        let _ = w.unminimize();
    }
    let _ = w.show();
    let _ = w.set_focus();
    Ok(())
}

fn is_recording_now(app: &tauri::AppHandle) -> bool {
    app.state::<session::AppState>()
        .session
        .try_lock()
        .map(|g| g.state == session::SessionState::Recording)
        .unwrap_or(false)
}

fn toggle_pipeline(app: &tauri::AppHandle, rapid: &Arc<Mutex<hotkeys::RapidPressGuard>>) {
    let verdict = rapid.lock().unwrap().check(hotkeys::now_ms());
    let st = app.state::<session::AppState>();
    let current = match st.session.try_lock() {
        Ok(g) => g.state,
        Err(_) => return,
    };

    match hotkeys::decide_toggle(current, verdict) {
        hotkeys::HotkeyAction::Start => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let st = app.state::<session::AppState>();
                if let Err(e) = session::start_recording(&st).await {
                    log::error!("start_recording: {e}");
                    let _ = app.emit("vt://error", &e);
                    let _ = app.emit("vt://state", "idle");
                }
            });
        }
        hotkeys::HotkeyAction::Stop => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let st = app.state::<session::AppState>();
                match session::stop_recording(&st).await {
                    Ok(text) => log::info!("transcribed {} chars", text.len()),
                    Err(e) => {
                        log::error!("stop_recording: {e}");
                        let _ = app.emit("vt://error", &e);
                        let _ = app.emit("vt://state", "idle");
                    }
                }
            });
        }
        hotkeys::HotkeyAction::Ignore => {
            log::debug!("rapid press suppressed ({:?})", verdict);
        }
    }
}

fn main() {
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("info"),
    )
    .init();

    // Single-instance guard: if already running, signal it to show the popup and exit.
    let sock_path = std::path::PathBuf::from(format!(
        "/tmp/voice-typing-{}.sock",
        std::env::var("USER").unwrap_or_default()
    ));
    if let Ok(mut stream) = std::os::unix::net::UnixStream::connect(&sock_path) {
        let _ = stream.write_all(b"show\n");
        return;
    }
    let _ = std::fs::remove_file(&sock_path);
    let instance_listener = std::os::unix::net::UnixListener::bind(&sock_path).ok();

    let settings = config::read_settings().unwrap_or_default();
    let accelerator = hotkeys::to_tauri_accelerator(&settings.recording_shortcut)
        .unwrap_or_else(|| "Control+Shift+Space".into());
    let hotkey = Shortcut::from_str(&accelerator)
        .unwrap_or_else(|_| Shortcut::from_str("Control+Shift+Space").expect("fallback accel"));

    let current_hotkey = Arc::new(Mutex::new(hotkey));
    let hotkey_state = Arc::clone(&current_hotkey);

    let rapid = Arc::new(Mutex::new(hotkeys::RapidPressGuard::new()));
    let rapid_handler = Arc::clone(&rapid);
    let rapid_tray = Arc::clone(&rapid);

    tauri::Builder::default()
        .manage(session::AppState::new())
        .manage(CurrentHotkey(current_hotkey))
        .plugin(tauri_plugin_shell::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, shortcut, event| {
                    if event.state != ShortcutState::Pressed {
                        return;
                    }
                    if *shortcut == *hotkey_state.lock().unwrap() {
                        toggle_pipeline(app, &rapid_handler);
                        return;
                    }
                    if shortcut.key == Code::Escape && shortcut.mods.is_empty() && is_recording_now(app) {
                        let app = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let st = app.state::<session::AppState>();
                            session::cancel_recording(&st).await;
                        });
                    }
                })
                .build(),
        )
        .setup(move |app| {
            {
                let state = app.state::<session::AppState>();
                let _ = state.emitter.set(app.handle().clone());
            }

            if let Some(w) = app.get_webview_window("overlay") {
                let _ = w.set_focusable(false);
            }

            // Listen for second-instance "show" pings so clicking the app icon pops up Voice Typing.
            if let Some(listener) = instance_listener {
                let app_handle = app.handle().clone();
                std::thread::spawn(move || {
                    for stream in listener.incoming().flatten() {
                        drop(stream);
                        if let Some(w) = app_handle.get_webview_window("overlay") {
                            let _ = w.show();
                        }
                    }
                });
            }

            // Preload local Whisper model into RAM in the background for near-zero latency.
            let preload_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let st = preload_handle.state::<session::AppState>();
                if let Err(e) = session::preload_model(&st).await {
                    log::error!("model preload error: {e}");
                    let _ = preload_handle.emit("vt://error", &e);
                }
            });

            if let Some(w) = app.get_webview_window("settings") {
                if let Ok(icon) = tauri::image::Image::from_bytes(include_bytes!("../icons/icon.png")) {
                    let _ = w.set_icon(icon);
                }
            }

            let show_popup = MenuItemBuilder::with_id("show", "Show / Hide Popup").build(app)?;
            let toggle = MenuItemBuilder::with_id("toggle", "Start / Stop Listening").build(app)?;
            let cancel = MenuItemBuilder::with_id("cancel", "Cancel").build(app)?;
            let version = MenuItemBuilder::with_id(
                "version",
                format!("Voice Typing v{} (On-Device)", env!("CARGO_PKG_VERSION")),
            )
            .enabled(false)
            .build(app)?;
            let settings_item = MenuItemBuilder::with_id("settings", "Settings…").build(app)?;
            let quit = MenuItemBuilder::with_id("quit", "Quit").build(app)?;
            let menu = MenuBuilder::new(app)
                .items(&[&show_popup, &toggle, &cancel])
                .separator()
                .item(&version)
                .separator()
                .item(&settings_item)
                .separator()
                .item(&quit)
                .build()?;

            TrayIconBuilder::with_id("main-tray")
                .icon(app.default_window_icon().cloned().unwrap())
                .tooltip("Voice Typing")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(w) = app.get_webview_window("overlay") {
                            if w.is_visible().unwrap_or(false) {
                                let _ = w.hide();
                            } else {
                                let _ = w.show();
                            }
                        }
                    }
                })
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(w) = app.get_webview_window("overlay") {
                            if w.is_visible().unwrap_or(false) {
                                let _ = w.hide();
                            } else {
                                let _ = w.show();
                            }
                        }
                    }
                    "toggle" => toggle_pipeline(app, &rapid_tray),
                    "cancel" => {
                        let app = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let st = app.state::<session::AppState>();
                            session::cancel_recording(&st).await;
                        });
                    }
                    "settings" => {
                        if let Some(w) = app.get_webview_window("settings") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;

            let recording_icon = tauri::image::Image::from_bytes(include_bytes!(
                "../icons/tray-recording.png"
            ))
            .expect("tray-recording.png decodes");
            let icon_handle = app.handle().clone();
            let tray_handle = icon_handle.clone();
            let _ = icon_handle.listen_any("vt://state", move |event| {
                if let Some(tray) = tray_handle.tray_by_id("main-tray") {
                    let recording = event.payload().trim_matches('"') == "recording";
                    let icon = if recording {
                        recording_icon.clone()
                    } else {
                        tray_handle.default_window_icon().cloned().unwrap()
                    };
                    let _ = tray.set_icon(Some(icon));
                }
            });

            let gs = app.global_shortcut();
            if let Err(e) = gs.register(hotkey) {
                log::warn!("global shortcut registration note ({accelerator}): {e}");
            }

            log::info!("voice-typing started, hotkey: {accelerator}, model: {}", settings.model);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            list_models,
            get_model_status,
            select_model,
            show_overlay,
            hide_overlay,
            resize_overlay,
            start_recording,
            stop_recording,
            toggle_recording,
            cancel_recording,
            copy_result,
            transcribe_audio_file,
            set_shortcut,
            open_settings
        ])
        .run(tauri::generate_context!())
        .expect("error while running voice-typing");
}
