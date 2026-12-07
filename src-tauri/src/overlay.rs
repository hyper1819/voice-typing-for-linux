#![allow(dead_code)]
//! Overlay metering — derive waveform band levels from raw PCM chunks.
//!
//! The overlay draws mirrored bars (Voicy's waveform look). The renderer
//! has no AnalyserNode (audio lives in Rust), so we compute per-band RMS
//! from each 1024-sample chunk and stream it to the webview as
//! `voicy://levels` (~15.6 events/s at 64ms/chunk).

/// Number of mirrored bars in the overlay waveform.
pub const WAVEFORM_BANDS: usize = 32;

/// Split a PCM16 LE chunk into `bands` windows and return normalized RMS
/// per window in [0.0, 1.0]. Short chunks pad trailing bands with 0.
pub fn levels_from_chunk(bytes: &[u8], bands: usize) -> Vec<f32> {
    if bands == 0 || bytes.len() < 2 {
        return vec![0.0; bands];
    }
    let n = bytes.len() / 2;
    let samples: Vec<i16> = (0..n)
        .map(|i| i16::from_le_bytes([bytes[2 * i], bytes[2 * i + 1]]))
        .collect();
    let per = samples.len().div_ceil(bands);
    (0..bands)
        .map(|b| {
            let start = b * per;
            if start >= samples.len() {
                return 0.0;
            }
            let end = ((b + 1) * per).min(samples.len());
            let win = &samples[start..end];
            let rms = (win.iter().map(|v| (*v as f32) * (*v as f32)).sum::<f32>()
                / win.len() as f32)
                .sqrt();
            (rms / 32768.0).min(1.0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn silence(n: usize) -> Vec<u8> {
        vec![0u8; n * 2]
    }

    fn square(amps: &[i16]) -> Vec<u8> {
        amps.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    #[test]
    fn silence_is_all_zeros() {
        let l = levels_from_chunk(&silence(1024), WAVEFORM_BANDS);
        assert_eq!(l.len(), WAVEFORM_BANDS);
        assert!(l.iter().all(|&v| v == 0.0));
    }

    #[test]
    fn full_scale_is_near_one() {
        // ±32767 square wave → RMS ≈ 32767 → normalized ≈ 0.99997
        let amps: Vec<i16> = (0..1024).map(|i| if i % 2 == 0 { 32767 } else { -32767 }).collect();
        let l = levels_from_chunk(&square(&amps), WAVEFORM_BANDS);
        assert!(l.iter().all(|&v| v > 0.99), "levels: {:?}", l);
        assert!(l.iter().all(|&v| v <= 1.0));
    }

    #[test]
    fn single_band_equals_overall_rms() {
        let amps: Vec<i16> = (0..1024).map(|_| 16384).collect();
        let l = levels_from_chunk(&square(&amps), 1);
        assert_eq!(l.len(), 1);
        assert!((l[0] - 0.5).abs() < 0.001, "got {}", l[0]);
    }

    #[test]
    fn short_chunk_pads_trailing_bands() {
        // 5 samples into 4 bands (per = ceil(5/4) = 2):
        // band0 [0..2), band1 [2..4), band2 [4..5), band3 start=6 → padded 0
        let amps: Vec<i16> = vec![1000; 5];
        let l = levels_from_chunk(&square(&amps), 4);
        assert!(l[0] > 0.0);
        assert!(l[1] > 0.0);
        assert!(l[2] > 0.0);
        assert_eq!(l[3], 0.0);
    }

    #[test]
    fn empty_and_zero_bands() {
        assert!(levels_from_chunk(&[], WAVEFORM_BANDS).iter().all(|&v| v == 0.0));
        assert!(levels_from_chunk(&silence(1024), 0).is_empty());
    }

    #[test]
    fn odd_byte_tail_ignored() {
        // 3 bytes → 1 full sample, no panic
        let l = levels_from_chunk(&[0xff, 0x7f, 0x00], 2);
        assert_eq!(l.len(), 2);
    }
}