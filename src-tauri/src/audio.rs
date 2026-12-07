#![allow(dead_code)] // mic capture wiring lands later in Sprint 1
//! Audio pipeline — mic capture (cpal) + silence detection + PCM chunking.
//! Ported verbatim from Voicy's silence-detector.js and pcm-processor.worklet.js.
//!
//! Silence algorithm (silence-detector.js):
//!   - Tick every 200ms, compute RMS over 2048-sample window
//!   - Grace period: first 2000ms ignored (d += 200; if d < 2000 return)
//!   - rms < 0.03 → accumulate silence; else reset counter
//!   - silence >= autoStopOnSilenceDurationMs (user: 5000) → auto-stop
//!   - Speech gating: until speech detected, monitor frequency energy (sum >= 50)
//!
//! PCM chunking (pcm-processor.worklet.js):
//!   - 1024-sample Int16 buffers at 16kHz (64ms per chunk)
//!   - float→int16: clamp [-1,1], negative ×32768, positive ×32767

/// Chunk size from Voicy's worklet: 1024 samples @ 16kHz = 64ms
pub const CHUNK_SAMPLES: usize = 1024;
pub const SAMPLE_RATE: u32 = 16_000;

/// Silence detection constants (from silence-detector.js)
pub const SILENCE_TICK_MS: u64 = 200;
pub const SILENCE_GRACE_MS: u64 = 2000;
pub const SILENCE_RMS_THRESHOLD: f32 = 0.03;
pub const MIC_FREQUENCY_THRESHOLD: u32 = 50;
pub const MIC_CHECK_WINDOW_MS: u64 = 8000;

/// float [-1,1] → i16, matching Voicy's worklet exactly
#[inline]
pub fn float_to_i16(s: f32) -> i16 {
    let c = s.clamp(-1.0, 1.0);
    if c < 0.0 {
        (c * 32768.0) as i16
    } else {
        (c * 32767.0) as i16
    }
}

/// RMS over a float window — same math as getByteTimeDomainData path
/// (Voicy converts to bytes first: byte/128-1; we compute directly on floats,
/// which is mathematically identical for the same signal)
pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f32 = samples.iter().map(|s| s * s).sum();
    (sum / samples.len() as f32).sqrt()
}

/// Stateful silence detector — mirrors Voicy's interval logic
pub struct SilenceDetector {
    elapsed_ms: u64,      // d: total time since start (grace tracking)
    silence_ms: u64,      // r: accumulated silence
    stop_after_ms: u64,   // E: autoStopOnSilenceDurationMs
    speech_detected: bool,
}

impl SilenceDetector {
    pub fn new(stop_after_ms: u64) -> Self {
        Self {
            elapsed_ms: 0,
            silence_ms: 0,
            stop_after_ms,
            speech_detected: false,
        }
    }

    /// Feed one RMS sample (called every tick). Returns true when auto-stop fires.
    pub fn feed(&mut self, rms: f32) -> bool {
        self.elapsed_ms += SILENCE_TICK_MS;
        if self.elapsed_ms < SILENCE_GRACE_MS {
            return false; // grace period — ignore
        }
        if rms < SILENCE_RMS_THRESHOLD {
            self.silence_ms += SILENCE_TICK_MS;
            self.silence_ms >= self.stop_after_ms
        } else {
            self.silence_ms = 0;
            self.speech_detected = true;
            false
        }
    }

    pub fn speech_detected(&self) -> bool {
        self.speech_detected
    }
}

/// Accumulates float samples into 1024-sample i16 chunks (worklet behavior)
pub struct PcmChunker {
    buf: Vec<i16>,
}

impl PcmChunker {
    pub fn new() -> Self {
        Self { buf: Vec::with_capacity(CHUNK_SAMPLES) }
    }

    /// Feed float samples; returns complete 1024-sample i16 chunks
    pub fn feed(&mut self, samples: &[f32]) -> Vec<Vec<i16>> {
        let mut out = Vec::new();
        for &s in samples {
            self.buf.push(float_to_i16(s));
            if self.buf.len() == CHUNK_SAMPLES {
                out.push(std::mem::take(&mut self.buf));
            }
        }
        out
    }

    /// Flush partial buffer (worklet "flush" message)
    pub fn flush(&mut self) -> Option<Vec<i16>> {
        if self.buf.is_empty() {
            None
        } else {
            Some(std::mem::take(&mut self.buf))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- float_to_i16: exact Voicy semantics ---
    #[test]
    fn float_to_i16_matches_asymmetry() {
        assert_eq!(float_to_i16(-1.0), -32768); // ×32768
        assert_eq!(float_to_i16(1.0), 32767);   // ×32767
        assert_eq!(float_to_i16(0.0), 0);
        assert_eq!(float_to_i16(0.5), 16383);     // 0.5×32767
        assert_eq!(float_to_i16(-0.5), -16384);   // 0.5×32768
    }

    #[test]
    fn float_to_i16_clamps() {
        assert_eq!(float_to_i16(2.0), 32767);
        assert_eq!(float_to_i16(-2.0), -32768);
    }

    // --- rms ---
    #[test]
    fn rms_of_silence_is_zero() {
        assert_eq!(rms(&[0.0; 2048]), 0.0);
    }

    #[test]
    fn rms_of_full_scale_sine_is_expected() {
        // sine at amplitude 1 → RMS = 1/√2 ≈ 0.7077
        let win: Vec<f32> = (0..2048)
            .map(|i| (2.0 * std::f32::consts::PI * i as f32 / 2048.0).sin())
            .collect();
        let r = rms(&win);
        assert!((r - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.001, "rms was {}", r);
        assert!(r > SILENCE_RMS_THRESHOLD);
    }

    #[test]
    fn rms_below_threshold_for_quiet_signal() {
        // amplitude 0.01 → RMS ≈ 0.007 < 0.03
        let win: Vec<f32> = (0..2048)
            .map(|i| 0.01 * (2.0 * std::f32::consts::PI * i as f32 / 2048.0).sin())
            .collect();
        assert!(rms(&win) < SILENCE_RMS_THRESHOLD);
    }

    // --- silence detector state machine ---
    #[test]
    fn silence_ignored_during_grace_period() {
        let mut d = SilenceDetector::new(5000);
        // Voicy: d += 200; if (d < 2000) return → ticks reaching d=200..1800 ignored (9 ticks)
        for _ in 0..9 {
            assert!(!d.feed(0.0), "must not fire during grace");
        }
    }

    #[test]
    fn silence_fires_after_duration() {
        let mut d = SilenceDetector::new(5000);
        // grace = ticks where elapsed < 2000 → 9 ticks; tick 10 (elapsed=2000) is active
        let grace_ticks = SILENCE_GRACE_MS / SILENCE_TICK_MS - 1; // 9
        for _ in 0..grace_ticks {
            d.feed(0.0);
        }
        // need 5000ms of silence = 25 ticks after grace
        let stop_ticks = 5000 / SILENCE_TICK_MS; // 25
        for i in 0..stop_ticks {
            let fired = d.feed(0.0);
            if i < stop_ticks - 1 {
                assert!(!fired, "fired too early at tick {}", i);
            } else {
                assert!(fired, "should fire at tick {}", i);
            }
        }
    }

    #[test]
    fn speech_resets_silence_counter() {
        let mut d = SilenceDetector::new(5000);
        for _ in 0..9 { d.feed(0.0); }         // grace (elapsed < 2000)
        d.feed(0.5);                            // speech at elapsed=2000
        for _ in 0..20 { d.feed(0.0); }        // 4000ms silence (not enough)
        assert!(!d.feed(0.5));                  // speech → reset
        for i in 0..25 {                        // need full 5000ms again
            let fired = d.feed(0.0);
            assert_eq!(fired, i == 24);
        }
        assert!(d.speech_detected());
    }

    // --- pcm chunker ---
    #[test]
    fn chunker_emits_1024_sample_chunks() {
        let mut c = PcmChunker::new();
        // feed 2048 samples → exactly 2 chunks
        let chunks = c.feed(&vec![0.5; 2048]);
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0].len(), CHUNK_SAMPLES);
        assert_eq!(chunks[0][0], float_to_i16(0.5));
    }

    #[test]
    fn chunker_buffers_partial_input() {
        let mut c = PcmChunker::new();
        assert!(c.feed(&vec![0.1; 500]).is_empty());
        let chunks = c.feed(&vec![0.1; 600]); // 1100 total → 1 chunk + 76 buffered
        assert_eq!(chunks.len(), 1);
        let flush = c.flush().expect("76 samples buffered");
        assert_eq!(flush.len(), 76);
    }

    #[test]
    fn chunker_flush_empty_returns_none() {
        let mut c = PcmChunker::new();
        assert!(c.flush().is_none());
    }

    #[test]
    fn chunk_duration_is_64ms() {
        // 1024 samples @ 16kHz = 64ms — matches Voicy's streaming cadence
        assert_eq!(CHUNK_SAMPLES as f64 / SAMPLE_RATE as f64 * 1000.0, 64.0);
    }
}