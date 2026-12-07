#![allow(dead_code)] // wired into Tauri flow in Sprint 1/2
//! Live microphone capture via cpal.
//!
//! Pipeline (mirrors Voicy's AudioContext 16kHz + pcm-processor worklet):
//!   mic (default input) → 16kHz mono f32 → float→i16 →
//!   PcmChunker (1024-sample chunks) → base64 → tokio mpsc sender
//!
//! Also feeds a SilenceDetector on each 200ms window (3200 samples @16kHz).
//!
//! NOTE: cpal::Stream is not Send, so the stream is created and owned by a
//! dedicated OS thread. Only a Send-safe RecorderHandle crosses threads.

use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleRate, StreamConfig};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::mpsc;

use crate::audio::{rms, PcmChunker, SilenceDetector, SAMPLE_RATE};

/// 200ms of audio @16kHz — the silence-detector tick window.
const SILENCE_WINDOW_SAMPLES: usize = 3200;

/// Events emitted by the recorder to the app layer.
#[derive(Debug, Clone)]
pub enum RecorderEvent {
    /// Raw PCM16 LE bytes for one chunk, sent as a binary WS frame.
    Chunk(Vec<u8>),
    /// Silence auto-stop threshold reached.
    SilenceStop,
    /// Capture stopped (normal stop or error).
    Stopped,
}

/// Send-safe handle to a running capture. Dropping/calling stop() ends it.
pub struct RecorderHandle {
    running: Arc<AtomicBool>,
    stop_tx: Option<std::sync::mpsc::Sender<()>>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl RecorderHandle {
    pub fn stop(mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
        self.running.store(false, Ordering::SeqCst);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

impl Drop for RecorderHandle {
    fn drop(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
        self.running.store(false, Ordering::SeqCst);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

/// Start capturing from the default input device.
/// `tx` receives RecorderEvents; the cpal stream lives on its own thread.
pub fn start_capture(
    tx: mpsc::UnboundedSender<RecorderEvent>,
    silence_stop_ms: Option<u64>,
) -> Result<RecorderHandle> {
    let running = Arc::new(AtomicBool::new(true));
    let running_c = running.clone();

    // Probe the device up front so config errors surface synchronously.
    let host = cpal::default_host();
    if host.default_input_device().is_none() {
        anyhow::bail!("no default input device");
    }

    // Stop is a wakeup, not a 10ms poll: offline and running threads see it at once.
    let (stop_tx, stop_rx) = std::sync::mpsc::channel::<()>();
    let join = std::thread::spawn(move || {
        if let Err(e) = run_capture_thread(tx, running_c.clone(), silence_stop_ms, stop_rx) {
            log::error!("capture error: {e}");
        }
        running_c.store(false, Ordering::SeqCst);
    });

    Ok(RecorderHandle { running, stop_tx: Some(stop_tx), join: Some(join) })
}

fn run_capture_thread(
    tx: mpsc::UnboundedSender<RecorderEvent>,
    running: Arc<AtomicBool>,
    silence_stop_ms: Option<u64>,
    stop_rx: std::sync::mpsc::Receiver<()>,
) -> Result<()> {
    let host = cpal::default_host();
    let device = host.default_input_device().context("no default input device")?;

    let config = StreamConfig {
        channels: 1,
        sample_rate: SampleRate(SAMPLE_RATE),
        buffer_size: cpal::BufferSize::Default,
    };

    let running_cb = running.clone();
    let mut chunker = PcmChunker::new();
    let mut detector = silence_stop_ms.map(SilenceDetector::new);
    let mut silence_buf: Vec<f32> = Vec::with_capacity(SILENCE_WINDOW_SAMPLES);

    // Clone for the post-loop Stopped event; the original moves into the callback.
    let tx_stopped = tx.clone();

    let stream = device.build_input_stream(
        &config,
        move |data: &[f32], _: &cpal::InputCallbackInfo| {
            if !running_cb.load(Ordering::SeqCst) {
                return;
            }
            // 1. chunk → raw PCM bytes → out
            for chunk in chunker.feed(data) {
                let bytes: Vec<u8> = chunk.iter().flat_map(|s| s.to_le_bytes()).collect();
                if tx.send(RecorderEvent::Chunk(bytes)).is_err() {
                    running_cb.store(false, Ordering::SeqCst);
                    return;
                }
            }
            // 2. silence detection on 200ms windows
            if let Some(d) = detector.as_mut() {
                silence_buf.extend_from_slice(data);
                while silence_buf.len() >= SILENCE_WINDOW_SAMPLES {
                    let window: Vec<f32> =
                        silence_buf.drain(..SILENCE_WINDOW_SAMPLES).collect();
                    if d.feed(rms(&window)) {
                        let _ = tx.send(RecorderEvent::SilenceStop);
                        running_cb.store(false, Ordering::SeqCst);
                        return;
                    }
                }
            }
        },
        move |err| {
            log::error!("cpal stream error: {err}");
        },
        None,
    )?;

    stream.play().context("starting input stream")?;

    // Block until stop requested, then drop the stream (releases device).
    // The 1h timeout is only a backstop for a handle that is never stopped.
    let _ = stop_rx.recv_timeout(std::time::Duration::from_secs(3600));
    drop(stream);
    let _ = tx_stopped.send(RecorderEvent::Stopped);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{float_to_i16, CHUNK_SAMPLES};

    /// Convert f32 samples to i16 using Voicy's exact conversion.
    pub fn samples_to_i16(samples: &[f32]) -> Vec<i16> {
        samples.iter().map(|&s| float_to_i16(s)).collect()
    }

    #[test]
    fn samples_to_i16_conversion() {
        assert_eq!(samples_to_i16(&[0.0, 1.0, -1.0]), vec![0, 32767, -32768]);
    }

    #[test]
    fn silence_window_is_200ms() {
        assert_eq!(SILENCE_WINDOW_SAMPLES, (SAMPLE_RATE as usize) / 5);
    }

    #[test]
    fn chunk_size_divides_silence_window() {
        // 3200 = 3*1024 + 128 — chunker buffers the remainder across windows
        assert_eq!(SILENCE_WINDOW_SAMPLES % CHUNK_SAMPLES, 128);
    }

    #[test]
    fn handle_is_send() {
        fn assert_send<T: Send>() {}
        assert_send::<RecorderHandle>();
    }
}