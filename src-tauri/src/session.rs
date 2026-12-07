//! Recording & on-device Speech Recognition orchestrator.
//!
//! State machine:
//!   Idle → Recording → Processing → Idle
//!
//! All speech-to-text runs locally on-device using whisper.cpp via `SttEngine`.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Instant;
use tauri::{Emitter, Manager};
use tauri_plugin_global_shortcut::GlobalShortcutExt;
use tokio::sync::{mpsc, Mutex};

use crate::config::{read_settings, UserSettings};
use crate::recorder::{self, RecorderEvent, RecorderHandle};
use crate::stt::{ensure_model, model_path, SttEngine};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    Idle,
    Recording,
    Processing,
}

pub struct RecordingSession {
    pub state: SessionState,
    recorder: Option<RecorderHandle>,
    chunks: Vec<Vec<u8>>,
}

impl RecordingSession {
    pub fn new() -> Self {
        Self {
            state: SessionState::Idle,
            recorder: None,
            chunks: Vec::new(),
        }
    }
}

/// Shared app state held in Tauri's managed state.
pub struct AppState {
    pub session: Arc<Mutex<RecordingSession>>,
    pub stt: SttEngine,
    pub emitter: Arc<OnceLock<tauri::AppHandle>>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            session: Arc::new(Mutex::new(RecordingSession::new())),
            stt: SttEngine::new(),
            emitter: Arc::new(OnceLock::new()),
        }
    }
}

fn emit_state(emitter: &OnceLock<tauri::AppHandle>, state: &str) {
    if let Some(h) = emitter.get() {
        let _ = h.emit("vt://state", state);
    }
}

fn emit_error(emitter: &OnceLock<tauri::AppHandle>, msg: &str) {
    if let Some(h) = emitter.get() {
        let _ = h.emit("vt://error", msg);
    }
}

fn unregister_escape(app: &AppState) {
    if let Some(h) = app.emitter.get() {
        let _ = h.global_shortcut().unregister("Escape");
    }
}

/// Preload (and download if missing) the configured Whisper model into RAM.
pub async fn preload_model(app: &AppState) -> Result<String, String> {
    let settings = read_settings().unwrap_or_default();
    let model_id = settings.model.clone();
    let handle = app.emitter.get().cloned();

    if let Some(h) = &handle {
        let _ = h.emit(
            "vt://model-status",
            serde_json::json!({ "model": model_id, "ready": false, "loading": true }),
        );
    }

    let path = ensure_model(&model_id, handle.as_ref())
        .await
        .map_err(|e| e.to_string())?;

    let stt = app.stt.clone();
    let mid = model_id.clone();
    tokio::task::spawn_blocking(move || stt.get_or_load(&mid, &path))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;

    if let Some(h) = &handle {
        let _ = h.emit(
            "vt://model-status",
            serde_json::json!({ "model": model_id, "ready": true, "loading": false }),
        );
    }
    Ok(model_id)
}

/// Begin capturing audio from the default microphone.
pub async fn start_recording(app: &AppState) -> Result<(), String> {
    let settings = read_settings().unwrap_or_default();
    let silence_ms = if settings.auto_stop_on_silence_duration_ms > 0
        && settings.auto_stop_on_silence_duration_ms < 300_000
    {
        Some(settings.auto_stop_on_silence_duration_ms)
    } else {
        None
    };

    {
        let mut session = app.session.lock().await;
        if session.state != SessionState::Idle {
            return Err("already recording or processing".into());
        }
        session.state = SessionState::Recording;
        session.chunks.clear();
    }

    let (tx, mut rx) = mpsc::unbounded_channel::<RecorderEvent>();
    let recorder = match recorder::start_capture(tx, silence_ms) {
        Ok(r) => r,
        Err(e) => {
            let mut session = app.session.lock().await;
            session.state = SessionState::Idle;
            return Err(format!("microphone error: {}", e));
        }
    };

    if let Some(h) = app.emitter.get() {
        let _ = h.global_shortcut().register("Escape");
        if let Some(w) = h.get_webview_window("overlay") {
            let _ = w.show();
        }
    }

    if settings.play_sound {
        crate::sounds::play_start();
    }

    emit_state(&app.emitter, "recording");

    {
        let mut session = app.session.lock().await;
        session.recorder = Some(recorder);
    }

    let session_arc = Arc::clone(&app.session);
    let emitter = Arc::clone(&app.emitter);
    let stt = app.stt.clone();
    let live_captions = settings.live_captions;
    let model_id = settings.model.clone();
    let language = settings.recording_language.clone();
    let remove_fillers = settings.remove_fillers;

    tokio::spawn(async move {
        let mut last_partial = Instant::now();
        let partial_busy = Arc::new(std::sync::atomic::AtomicBool::new(false));

        while let Some(ev) = rx.recv().await {
            match ev {
                RecorderEvent::Chunk(bytes) => {
                    if let Some(h) = emitter.get() {
                        let levels = crate::overlay::levels_from_chunk(
                            &bytes,
                            crate::overlay::WAVEFORM_BANDS,
                        );
                        let _ = h.emit("vt://levels", &levels);
                    }

                    let buf_snapshot: Option<Vec<u8>> = {
                        let mut s = session_arc.lock().await;
                        if s.state == SessionState::Recording {
                            s.chunks.push(bytes);
                            let total_bytes: usize = s.chunks.iter().map(|c| c.len()).sum();
                            // Run streaming partial preview every ~1.2s once >= 0.8s audio captured
                            if live_captions
                                && total_bytes >= 25_600
                                && last_partial.elapsed().as_millis() >= 1200
                                && stt.is_loaded(&model_id)
                                && !partial_busy.load(std::sync::atomic::Ordering::Relaxed)
                            {
                                last_partial = Instant::now();
                                Some(s.chunks.concat())
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    };

                    if let Some(pcm) = buf_snapshot {
                        let stt_c = stt.clone();
                        let mid = model_id.clone();
                        let lang = language.clone();
                        let em = Arc::clone(&emitter);
                        let busy = Arc::clone(&partial_busy);
                        busy.store(true, std::sync::atomic::Ordering::Relaxed);
                        tokio::task::spawn_blocking(move || {
                            if let Ok(path) = model_path(&mid) {
                                if let Ok(text) = stt_c.transcribe_pcm16(
                                    &mid,
                                    &path,
                                    &pcm,
                                    &lang,
                                    remove_fillers,
                                ) {
                                    if !text.is_empty() {
                                        if let Some(h) = em.get() {
                                            let _ = h.emit("vt://partial", &text);
                                        }
                                    }
                                }
                            }
                            busy.store(false, std::sync::atomic::Ordering::Relaxed);
                        });
                    }
                }
                RecorderEvent::SilenceStop => {
                    let temp = AppState {
                        session: Arc::clone(&session_arc),
                        stt: stt.clone(),
                        emitter: Arc::clone(&emitter),
                    };
                    if let Err(e) = stop_recording(&temp).await {
                        log::error!("silence auto-stop: {e}");
                        unregister_escape(&temp);
                        emit_error(&emitter, &e);
                        emit_state(&emitter, "idle");
                        let mut s = session_arc.lock().await;
                        s.state = SessionState::Idle;
                        s.recorder = None;
                        s.chunks.clear();
                    }
                    break;
                }
                RecorderEvent::Stopped => break,
            }
        }
    });

    Ok(())
}

/// Stop capture, run ultra-fast local Whisper transcription, and paste/copy result.
pub async fn stop_recording(app: &AppState) -> Result<String, String> {
    let handle = {
        let mut session = app.session.lock().await;
        if session.state != SessionState::Recording {
            return Err("not recording".into());
        }
        session.state = SessionState::Processing;
        session.recorder.take()
    };

    unregister_escape(app);
    emit_state(&app.emitter, "processing");

    if let Some(h) = handle {
        tokio::task::spawn_blocking(|| h.stop())
            .await
            .map_err(|e| format!("stop join: {}", e))?;
    }

    let settings: UserSettings = read_settings().unwrap_or_default();
    if settings.play_sound {
        crate::sounds::play_stop();
    }

    let pcm_bytes = {
        let mut session = app.session.lock().await;
        let chunks = std::mem::take(&mut session.chunks);
        chunks.concat()
    };

    let t0 = Instant::now();
    let handle_opt = app.emitter.get().cloned();
    let mpath = match ensure_model(&settings.model, handle_opt.as_ref()).await {
        Ok(p) => p,
        Err(e) => {
            reset_idle(app).await;
            return Err(format!("model error: {e}"));
        }
    };

    let stt = app.stt.clone();
    let model_id = settings.model.clone();
    let language = settings.recording_language.clone();
    let remove_fillers = settings.remove_fillers;

    let transcript = tokio::task::spawn_blocking(move || {
        stt.transcribe_pcm16(&model_id, &mpath, &pcm_bytes, &language, remove_fillers)
    })
    .await
    .map_err(|e| format!("stt join: {e}"))
    .and_then(|r| r.map_err(|e| e.to_string()));

    let raw_text = match transcript {
        Ok(t) => t,
        Err(e) => {
            reset_idle(app).await;
            return Err(e);
        }
    };

    let latency_ms = t0.elapsed().as_millis() as u64;
    let mut final_text = raw_text.clone();
    let mut pasted = false;

    if !raw_text.trim().is_empty() {
        let rules = crate::paste::parse_replacements(&settings.text_replacements);
        let auto_paste = settings.auto_paste;
        let preserve = settings.preserve_clipboard;
        let to_paste = raw_text.clone();

        // If the overlay window somehow gained keyboard focus (e.g. Wayland click),
        // briefly hide it so the compositor returns focus to the user's text box
        // before injecting Ctrl+V, then restore the popup.
        let mut hid_for_focus = false;
        if auto_paste {
            if let Some(h) = app.emitter.get() {
                if let Some(w) = h.get_webview_window("overlay") {
                    if w.is_focused().unwrap_or(false) {
                        let _ = w.hide();
                        hid_for_focus = true;
                        tokio::time::sleep(std::time::Duration::from_millis(60)).await;
                    }
                }
            }
        }

        match tokio::task::spawn_blocking(move || {
            crate::paste::paste_text(&to_paste, auto_paste, preserve, &rules)
        })
        .await
        {
            Ok(Ok((out, did_paste))) => {
                final_text = out;
                pasted = did_paste;
            }
            Ok(Err(e)) => log::warn!("clipboard/paste warning: {e}"),
            Err(e) => log::warn!("paste join error: {e}"),
        }

        if hid_for_focus {
            if let Some(h) = app.emitter.get() {
                if let Some(w) = h.get_webview_window("overlay") {
                    let _ = w.set_focusable(false);
                    let _ = w.show();
                }
            }
        }
    }

    reset_idle(app).await;

    if let Some(h) = app.emitter.get() {
        let _ = h.emit(
            "vt://result",
            serde_json::json!({
                "text": final_text,
                "latencyMs": latency_ms,
                "pasted": pasted
            }),
        );
    }

    Ok(final_text)
}

/// Cancel capture and discard audio.
pub async fn cancel_recording(app: &AppState) {
    let handle = {
        let mut session = app.session.lock().await;
        if session.state != SessionState::Recording {
            return;
        }
        session.state = SessionState::Idle;
        session.chunks.clear();
        session.recorder.take()
    };

    unregister_escape(app);
    if let Some(h) = handle {
        let _ = tokio::task::spawn_blocking(|| h.stop()).await;
    }
    emit_state(&app.emitter, "idle");
}

/// Transcribe a pre-recorded audio file locally and copy to clipboard.
pub async fn transcribe_file(app: &AppState, file_path: String) -> Result<serde_json::Value, String> {
    let settings = read_settings().unwrap_or_default();
    let handle_opt = app.emitter.get().cloned();
    let mpath = ensure_model(&settings.model, handle_opt.as_ref())
        .await
        .map_err(|e| format!("model error: {e}"))?;

    let t0 = Instant::now();
    let stt = app.stt.clone();
    let model_id = settings.model.clone();
    let language = settings.recording_language.clone();
    let remove_fillers = settings.remove_fillers;
    let audio_path = PathBuf::from(&file_path);

    let text = tokio::task::spawn_blocking(move || {
        stt.transcribe_file(&model_id, &mpath, &audio_path, &language, remove_fillers)
    })
    .await
    .map_err(|e| format!("join error: {e}"))?
    .map_err(|e| e.to_string())?;

    let latency_ms = t0.elapsed().as_millis() as u64;
    if !text.trim().is_empty() {
        let _ = crate::paste::clipboard_write(&text);
    }

    Ok(serde_json::json!({
        "text": text,
        "latencyMs": latency_ms
    }))
}

async fn reset_idle(app: &AppState) {
    let mut session = app.session.lock().await;
    session.state = SessionState::Idle;
    session.recorder = None;
    session.chunks.clear();
}
