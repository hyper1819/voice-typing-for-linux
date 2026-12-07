//! On-device AI Speech Recognition engine powered by whisper.cpp (`whisper-rs`).
//!
//! Runs 100% locally on CPU (AVX2 / FMA) with zero cloud calls and zero API keys.
//! Keeps the active GGML model preloaded in RAM for ultra-low-latency dictation.

use anyhow::{Context, Result};
use futures_util::StreamExt;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

use crate::config::models_dir;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub id: &'static str,
    pub filename: &'static str,
    pub size_mb: u32,
    pub multilingual: bool,
    pub description: &'static str,
    pub url: &'static str,
    pub installed: bool,
}

pub struct ModelSpec {
    pub id: &'static str,
    pub filename: &'static str,
    pub size_mb: u32,
    pub multilingual: bool,
    pub description: &'static str,
    pub url: &'static str,
}

pub const MODELS: &[ModelSpec] = &[
    ModelSpec {
        id: "tiny.en",
        filename: "ggml-tiny.en.bin",
        size_mb: 75,
        multilingual: false,
        description: "Fastest English (~80-150ms latency, ideal for real-time voice typing)",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.en.bin",
    },
    ModelSpec {
        id: "base.en",
        filename: "ggml-base.en.bin",
        size_mb: 142,
        multilingual: false,
        description: "Balanced English (great accuracy, ~200-350ms latency)",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en.bin",
    },
    ModelSpec {
        id: "small.en",
        filename: "ggml-small.en.bin",
        size_mb: 466,
        multilingual: false,
        description: "High-accuracy English (for dictation & long audio files)",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.en.bin",
    },
    ModelSpec {
        id: "tiny",
        filename: "ggml-tiny.bin",
        size_mb: 75,
        multilingual: true,
        description: "Fastest Multilingual (99 languages, ~100-180ms latency)",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.bin",
    },
    ModelSpec {
        id: "base",
        filename: "ggml-base.bin",
        size_mb: 142,
        multilingual: true,
        description: "Balanced Multilingual (99 languages)",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin",
    },
    ModelSpec {
        id: "small",
        filename: "ggml-small.bin",
        size_mb: 466,
        multilingual: true,
        description: "High-accuracy Multilingual (99 languages)",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.bin",
    },
];

pub fn find_model_spec(id: &str) -> &'static ModelSpec {
    MODELS
        .iter()
        .find(|m| m.id == id)
        .unwrap_or(&MODELS[0])
}

pub fn model_path(id: &str) -> Result<PathBuf> {
    let spec = find_model_spec(id);
    Ok(models_dir()?.join(spec.filename))
}

pub fn list_models() -> Vec<ModelInfo> {
    let dir = models_dir().ok();
    MODELS
        .iter()
        .map(|m| {
            let installed = dir
                .as_ref()
                .map(|d| d.join(m.filename).exists())
                .unwrap_or(false);
            ModelInfo {
                id: m.id,
                filename: m.filename,
                size_mb: m.size_mb,
                multilingual: m.multilingual,
                description: m.description,
                url: m.url,
                installed,
            }
        })
        .collect()
}

/// Download a GGML model if not already present locally, emitting `vt://model-progress`.
pub async fn ensure_model(id: &str, emitter: Option<&AppHandle>) -> Result<PathBuf> {
    let spec = find_model_spec(id);
    let path = models_dir()?.join(spec.filename);
    if path.exists() && std::fs::metadata(&path).map(|m| m.len() > 1_000_000).unwrap_or(false) {
        return Ok(path);
    }

    let tmp_path = path.with_extension("bin.part");
    log::info!("downloading speech model {} from {}", spec.id, spec.url);
    if let Some(h) = emitter {
        let _ = h.emit(
            "vt://model-progress",
            serde_json::json!({ "model": spec.id, "percent": 0, "status": "downloading" }),
        );
    }

    let client = reqwest::Client::builder()
        .user_agent("voice-typing-linux/1.0")
        .build()?;
    let resp = client
        .get(spec.url)
        .send()
        .await
        .with_context(|| format!("downloading model {}", spec.id))?
        .error_for_status()?;

    let total = resp.content_length().unwrap_or(0);
    let mut downloaded: u64 = 0;
    let mut last_pct: u64 = 0;

    let mut file = tokio::fs::File::create(&tmp_path).await?;
    let mut stream = resp.bytes_stream();
    use tokio::io::AsyncWriteExt;
    while let Some(chunk) = stream.next().await {
        let bytes = chunk?;
        file.write_all(&bytes).await?;
        downloaded += bytes.len() as u64;
        if total > 0 {
            let pct = (downloaded * 100) / total;
            if pct >= last_pct + 5 || pct == 100 {
                last_pct = pct;
                if let Some(h) = emitter {
                    let _ = h.emit(
                        "vt://model-progress",
                        serde_json::json!({
                            "model": spec.id,
                            "percent": pct,
                            "status": "downloading"
                        }),
                    );
                }
            }
        }
    }
    file.flush().await?;
    drop(file);

    tokio::fs::rename(&tmp_path, &path).await?;
    if let Some(h) = emitter {
        let _ = h.emit(
            "vt://model-progress",
            serde_json::json!({ "model": spec.id, "percent": 100, "status": "ready" }),
        );
    }
    log::info!("model {} saved to {}", spec.id, path.display());
    Ok(path)
}

/// Preloaded in-memory Whisper context cache.
struct LoadedModel {
    id: String,
    ctx: Arc<WhisperContext>,
}

#[derive(Clone)]
pub struct SttEngine {
    loaded: Arc<Mutex<Option<LoadedModel>>>,
}

impl SttEngine {
    pub fn new() -> Self {
        Self {
            loaded: Arc::new(Mutex::new(None)),
        }
    }

    pub fn is_loaded(&self, model_id: &str) -> bool {
        self.loaded
            .lock()
            .map(|g| g.as_ref().is_some_and(|m| m.id == model_id))
            .unwrap_or(false)
    }

    /// Load model from disk into RAM (or return cached Arc).
    pub fn get_or_load(&self, model_id: &str, path: &Path) -> Result<Arc<WhisperContext>> {
        {
            let guard = self.loaded.lock().unwrap();
            if let Some(m) = guard.as_ref() {
                if m.id == model_id {
                    return Ok(Arc::clone(&m.ctx));
                }
            }
        }

        let path_str = path.to_str().context("non-UTF8 model path")?;
        let params = WhisperContextParameters::default();
        let ctx = WhisperContext::new_with_params(path_str, params)
            .map_err(|e| anyhow::anyhow!("loading whisper model {}: {:?}", model_id, e))?;
        let arc = Arc::new(ctx);

        let mut guard = self.loaded.lock().unwrap();
        *guard = Some(LoadedModel {
            id: model_id.to_string(),
            ctx: Arc::clone(&arc),
        });
        Ok(arc)
    }

    /// Transcribe 16kHz mono f32 samples directly in memory.
    pub fn transcribe_samples(
        &self,
        model_id: &str,
        model_path: &Path,
        samples: &[f32],
        language: &str,
        remove_fillers: bool,
    ) -> Result<String> {
        if samples.len() < 1600 {
            // Less than 100ms of audio — ignore accidental taps
            return Ok(String::new());
        }

        let ctx = self.get_or_load(model_id, model_path)?;
        let mut state = ctx
            .create_state()
            .map_err(|e| anyhow::anyhow!("whisper create_state: {:?}", e))?;

        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        let threads = std::thread::available_parallelism()
            .map(|n| n.get().clamp(2, 6) as i32)
            .unwrap_or(4);
        params.set_n_threads(threads);
        params.set_translate(false);
        params.set_no_context(true);
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        params.set_suppress_blank(true);
        params.set_suppress_nst(true);

        let lang = language.trim();
        let is_en_only = model_id.ends_with(".en");
        if is_en_only {
            params.set_language(Some("en"));
        } else if lang.is_empty() || lang.eq_ignore_ascii_case("auto") {
            params.set_language(None);
        } else {
            params.set_language(Some(lang));
        }

        state
            .full(params, samples)
            .map_err(|e| anyhow::anyhow!("whisper inference failed: {:?}", e))?;

        let mut out = String::new();
        for seg in state.as_iter() {
            if let Ok(text) = seg.to_str_lossy() {
                out.push_str(&text);
            }
        }

        Ok(clean_transcript(&out, remove_fillers))
    }

    /// Transcribe raw PCM16 LE 16kHz mono bytes.
    pub fn transcribe_pcm16(
        &self,
        model_id: &str,
        model_path: &Path,
        pcm16_le: &[u8],
        language: &str,
        remove_fillers: bool,
    ) -> Result<String> {
        let samples = pcm16_le_to_f32(pcm16_le);
        self.transcribe_samples(model_id, model_path, &samples, language, remove_fillers)
    }

    /// Transcribe a pre-recorded audio file (.wav natively, or .mp3/.m4a/.ogg/.flac via ffmpeg).
    pub fn transcribe_file(
        &self,
        model_id: &str,
        model_path: &Path,
        audio_path: &Path,
        language: &str,
        remove_fillers: bool,
    ) -> Result<String> {
        let samples = load_audio_file_16k(audio_path)?;
        self.transcribe_samples(model_id, model_path, &samples, language, remove_fillers)
    }
}

/// Convert raw PCM16 little-endian bytes to normalized [-1.0, 1.0] f32 samples.
pub fn pcm16_le_to_f32(bytes: &[u8]) -> Vec<f32> {
    let n = bytes.len() / 2;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let s = i16::from_le_bytes([bytes[2 * i], bytes[2 * i + 1]]);
        out.push(s as f32 / 32768.0);
    }
    out
}

/// Load a WAV natively (any rate/channels → 16kHz mono f32) or use ffmpeg for compressed audio.
pub fn load_audio_file_16k(path: &Path) -> Result<Vec<f32>> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if ext == "wav" {
        if let Ok(samples) = decode_wav_16k(path) {
            return Ok(samples);
        }
    }

    // Fallback: decode any audio/video container to 16kHz mono s16le via ffmpeg
    let output = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-i",
            path.to_str().context("invalid file path")?,
            "-ar",
            "16000",
            "-ac",
            "1",
            "-f",
            "s16le",
            "-",
        ])
        .output()
        .context("failed to launch ffmpeg (install ffmpeg for non-WAV formats)")?;

    anyhow::ensure!(
        output.status.success(),
        "ffmpeg decode failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(pcm16_le_to_f32(&output.stdout))
}

fn decode_wav_16k(path: &Path) -> Result<Vec<f32>> {
    let mut reader = hound::WavReader::open(path)?;
    let spec = reader.spec();
    let channels = spec.channels.max(1) as usize;
    let rate = spec.sample_rate;

    let mono: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => {
            let all: Vec<f32> = reader.samples::<f32>().filter_map(|s| s.ok()).collect();
            downmix_mono(&all, channels)
        }
        hound::SampleFormat::Int => {
            let max_val = (1i64 << (spec.bits_per_sample.saturating_sub(1))) as f32;
            let all: Vec<f32> = reader
                .samples::<i32>()
                .filter_map(|s| s.ok().map(|v| v as f32 / max_val))
                .collect();
            downmix_mono(&all, channels)
        }
    };

    if rate == 16000 || mono.is_empty() {
        return Ok(mono);
    }

    // Fast linear resampling to 16000 Hz
    let ratio = rate as f64 / 16000.0;
    let out_len = ((mono.len() as f64) / ratio).round() as usize;
    let mut resampled = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let src_pos = i as f64 * ratio;
        let idx = (src_pos as usize).min(mono.len() - 1);
        let frac = (src_pos - idx as f64) as f32;
        let next = mono.get(idx + 1).copied().unwrap_or(mono[idx]);
        resampled.push(mono[idx] + (next - mono[idx]) * frac);
    }
    Ok(resampled)
}

fn downmix_mono(samples: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return samples.to_vec();
    }
    samples
        .chunks_exact(channels)
        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
        .collect()
}

/// Remove Whisper non-speech tokens (e.g. `[BLANK_AUDIO]`, `(music)`) and optional fillers.
pub fn clean_transcript(raw: &str, remove_fillers: bool) -> String {
    let mut text = raw.trim().to_string();
    // Strip common Whisper bracketed artifacts
    for artifact in [
        "[BLANK_AUDIO]",
        "[SILENCE]",
        "[INAUDIBLE]",
        "(silence)",
        "(blank audio)",
        "[Music]",
        "[Applause]",
    ] {
        text = text.replace(artifact, "");
    }

    if remove_fillers {
        if let Ok(re) = fancy_regex::Regex::new(r"(?i)\b(?:um+|uh+|er+|ah+)\b[,\s]*") {
            text = re.replace_all(&text, " ").into_owned();
        }
    }

    // Collapse extra whitespace
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_transcript_strips_blank_audio_and_fillers() {
        let cleaned = clean_transcript("  Um, hello [BLANK_AUDIO] uh world!  ", true);
        assert_eq!(cleaned, "hello world!");
    }

    #[test]
    fn pcm16_roundtrip_range() {
        let bytes = [0u8, 0, 0xff, 0x7f, 0x00, 0x80];
        let f = pcm16_le_to_f32(&bytes);
        assert_eq!(f.len(), 3);
        assert_eq!(f[0], 0.0);
        assert!(f[1] > 0.999);
        assert_eq!(f[2], -1.0);
    }
}
