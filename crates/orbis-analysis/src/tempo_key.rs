use orbis_decoder::AudioSource;
use std::path::Path;
use stratum_dsp::features::chroma::extractor::extract_chroma;
use stratum_dsp::{AnalysisConfig, Key, analyze_audio};

/// Mono rate handed to stratum-dsp: half of the 44.1 kHz analysis rate keeps tempo/key detail (< 11 kHz) at half the RAM.
pub const TEMPO_RATE: u32 = 22_050;
/// Seconds analysed for BPM/key/chroma (the end of the first 120 s, past a typical intro). 30 s keeps 23/24 BPM
/// agreement with a 90 s run at a third of the cost.
pub const TEMPO_SECONDS: usize = 30;
const NOTES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

/// Track-level rhythm and harmony, measured once per analysis.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TempoKey {
    /// `None` when stratum-dsp finds no tempo in 40–250 BPM.
    pub bpm: Option<f32>,
    /// "A minor" (same style as the AI metadata); `None` for weakly tonal tracks.
    pub key: Option<String>,
    /// Beat-grid stability 0..1 (steady electronic ≈ 1, rubato classical ≈ 0).
    pub stability: f32,
    /// L2-normalized mean chroma (C..B).
    pub chroma: [f32; 12],
}

/// Runs stratum-dsp on the last 30 s of `mono` (22.05 kHz). Its `bpm_confidence` reads 0 even on a clean click
/// track, so tempo is gated on range only; key is gated on tonal clarity.
pub fn tempo_key_chroma(mono: &[f32]) -> TempoKey {
    let seg = &mono[mono.len().saturating_sub(TEMPO_SECONDS * TEMPO_RATE as usize)..];
    let mut out = TempoKey::default();
    if seg.len() < 10 * TEMPO_RATE as usize {
        return out;
    }
    // Lean config (measured on 24 tracks: 37x faster, same felt BPM). Defaults run a 8192/512 key STFT,
    // multi-resolution + band-fused tempograms and onset consensus, ~1.2 s and ~300 MB per track.
    let cfg = AnalysisConfig {
        key_stft_hop_size: 2048,
        key_stft_frame_size: 4096,
        enable_tempogram_multi_resolution: false,
        enable_tempogram_band_fusion: false,
        enable_tempogram_mel_novelty: false,
        enable_onset_consensus: false,
        enable_normalization: false,
        enable_silence_trimming: false,
        enable_key_spectrogram_time_smoothing: false,
        enable_key_harmonic_mask: false,
        ..AnalysisConfig::default()
    };
    if let Ok(r) = analyze_audio(seg, TEMPO_RATE, cfg) {
        out.bpm = (40.0..=250.0).contains(&r.bpm).then_some(r.bpm);
        out.stability = if r.grid_stability.is_finite() { r.grid_stability.clamp(0.0, 1.0) } else { 0.0 };
        out.key = (r.key_clarity >= 0.2).then(|| match r.key {
            Key::Major(n) => format!("{} major", NOTES[n as usize % 12]),
            Key::Minor(n) => format!("{} minor", NOTES[n as usize % 12]),
        });
    }
    // Non-overlapping 4096 frames: ~160 FFTs for 30 s, enough for a track-level average.
    for v in extract_chroma(seg, TEMPO_RATE, 4096, 4096).unwrap_or_default() {
        for (c, x) in out.chroma.iter_mut().zip(v) {
            *c += x;
        }
    }
    let norm = out.chroma.iter().map(|c| c * c).sum::<f32>().sqrt();
    if norm.is_finite() && norm > 1e-6 {
        out.chroma.iter_mut().for_each(|c| *c /= norm);
    }
    out
}

/// AcoustID-ready Chromaprint (compressed, base64url) of the first 120 s, decoded straight at Chromaprint's 11025 Hz.
pub fn chromaprint_base64(path: &Path) -> Option<String> {
    use base64::Engine;
    use rusty_chromaprint::{Configuration, FingerprintCompressor, Fingerprinter};
    let cfg = Configuration::preset_test2();
    let rate = cfg.sample_rate();
    let mut src = AudioSource::open(path, rate).ok()?;
    let mut fp = Fingerprinter::new(&cfg);
    fp.start(rate, 2).ok()?;
    let (mut buf, mut pcm) = (vec![0.0_f32; 8_192], vec![0_i16; 8_192]);
    let mut left = rate as usize * 120;
    while !src.ended && left > 0 {
        let frames = src.fill_stereo(&mut buf).min(left);
        if frames == 0 {
            break;
        }
        for (d, s) in pcm.iter_mut().zip(&buf[..frames * 2]) {
            *d = (s.clamp(-1.0, 1.0) * 32_767.0) as i16;
        }
        fp.consume(&pcm[..frames * 2]);
        left -= frames;
    }
    fp.finish();
    let raw = fp.fingerprint();
    (!raw.is_empty()).then(|| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(FingerprintCompressor::from(&cfg).compress(raw)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_click_track_tempo_and_a_chroma() {
        // 30 s of a 440 Hz (A) tone pulsed at 120 BPM.
        let sr = TEMPO_RATE as usize;
        let mono: Vec<f32> = (0..30 * sr)
            .map(|i| {
                let env = if i % (sr / 2) < sr / 20 { 1.0 } else { 0.05 };
                env * (2.0 * std::f32::consts::PI * 440.0 * i as f32 / sr as f32).sin()
            })
            .collect();
        let tk = tempo_key_chroma(&mono);
        let bpm = tk.bpm.expect("tempo on a click track");
        assert!((bpm - 120.0).abs() < 3.0 || (bpm - 60.0).abs() < 2.0 || (bpm - 240.0).abs() < 5.0, "bpm {bpm}");
        let top = tk.chroma.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|x| x.0);
        assert_eq!(top, Some(9), "A dominates chroma: {:?}", tk.chroma);
    }

    #[test]
    fn too_short_is_empty() {
        assert_eq!(tempo_key_chroma(&[0.0; 1000]), TempoKey::default());
    }
}
