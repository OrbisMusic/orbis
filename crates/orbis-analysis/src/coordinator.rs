use crate::mel_vector::StreamingMel64;
use crate::r128_waveform::StreamingR128Waveform;
use crate::tempo_key::{TEMPO_RATE, TEMPO_SECONDS, tempo_key_chroma};
use anyhow::Result;
use orbis_db::OrbisDb;
use orbis_decoder::AudioSource;
use orbis_types::TrackAnalysis;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::Duration;

const ANALYSIS_RATE: u32 = 44_100;
const MAX_ANALYSIS_SECONDS: usize = 300;

/// Streams a file chunk-by-chunk and computes real EBU R128 loudness, 256-band waveform, BPM/key and the
/// 83-D Orbit features; tempo/key see only the 30 s ending at 120 s (22.05 kHz mono, at most ~5 MB held).
pub fn analyze_track_file(track_id: &str, path: &Path) -> Result<TrackAnalysis> {
    analyze_capped(track_id, path, ANALYSIS_RATE as usize * 2 * MAX_ANALYSIS_SECONDS)
}

/// Loudness and Mel stop at `max_samples`; the waveform keeps reading so it spans the full track duration.
fn analyze_capped(track_id: &str, path: &Path, max_samples: usize) -> Result<TrackAnalysis> {
    let mut src = AudioSource::open(path, ANALYSIS_RATE)?;
    let mut r128 = StreamingR128Waveform::new(ANALYSIS_RATE)?;
    let mut mel = StreamingMel64::new(ANALYSIS_RATE);
    let mut chunk = vec![0.0_f32; 8_192];
    let mut processed = 0_usize;
    let (tempo_cap, tempo_keep) = (TEMPO_RATE as usize * 120, TEMPO_RATE as usize * TEMPO_SECONDS);
    let mut tempo_seen = 0_usize;
    let mut tempo: Vec<f32> = Vec::new();
    while !src.ended {
        let frames = src.fill_stereo(&mut chunk);
        if frames == 0 {
            break;
        }
        let (head, tail) = chunk[..frames * 2].split_at((frames * 2).min(max_samples - processed));
        r128.push_interleaved(head)?;
        mel.push_interleaved(head);
        // 44.1k stereo -> 22.05k mono: averaging 4 samples (2 frames) doubles as a cheap anti-alias filter.
        let take = head.as_chunks::<4>().0.len().min(tempo_cap - tempo_seen);
        tempo_seen += take;
        tempo.extend(head.as_chunks::<4>().0[..take].iter().map(|q| 0.25 * (q[0] + q[1] + q[2] + q[3])));
        // Only the last 30 s are analysed: trim in batches so RAM stays at <= 2x that window.
        if tempo.len() >= 2 * tempo_keep {
            tempo.drain(..tempo.len() - tempo_keep);
        }
        r128.push_waveform_only(tail);
        processed += head.len();
    }
    let (lufs, tp, lra, dr_score, waveform_256) = r128.finish_with_dr();
    let tk = tempo_key_chroma(&tempo);
    drop(tempo);
    let (mel_vec, spectral) = mel.finish_full();
    let mel_64 = crate::orbit_matrix::embed(&mel_vec, &spectral, &tk, lufs, lra, dr_score);
    Ok(TrackAnalysis {
        track_id: track_id.to_string(),
        integrated_lufs: lufs,
        true_peak_dbtp: tp,
        loudness_range_lu: lra,
        dr_score,
        waveform_256,
        mel_64,
        bpm: tk.bpm,
        musical_key: tk.key,
    })
}

/// QoS-throttled background analysis coordinator (`QOS_CLASS_UTILITY` on macOS).
/// Automatically pauses when real-time DSP headroom drops below `5.0x`.
pub struct AnalysisCoordinator {
    tx: Sender<(String, PathBuf)>,
    stop: Arc<AtomicBool>,
}

impl AnalysisCoordinator {
    pub fn start(db: OrbisDb, headroom_bits: Arc<AtomicU32>) -> Self {
        let (tx, rx) = mpsc::channel::<(String, PathBuf)>();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        thread::spawn(move || {
            set_utility_qos();
            while let Ok((id, path)) = rx.recv() {
                if stop_bg.load(Ordering::Relaxed) {
                    break;
                }
                while f32::from_bits(headroom_bits.load(Ordering::Relaxed)) < 5.0 {
                    if stop_bg.load(Ordering::Relaxed) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(50));
                }
                if let Ok(analysis) = analyze_track_file(&id, &path) {
                    let _ = db.save_analysis(analysis);
                }
            }
        });
        Self { tx, stop }
    }

    pub fn enqueue(&self, track_id: String, path: PathBuf) {
        let _ = self.tx.send((track_id, path));
    }
}

impl Drop for AnalysisCoordinator {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(target_os = "macos")]
fn set_utility_qos() {
    const QOS_CLASS_UTILITY: u32 = 0x11;
    unsafe extern "C" {
        fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
    }
    unsafe {
        let _ = pthread_set_qos_class_self_np(QOS_CLASS_UTILITY, 0);
    }
}

#[cfg(not(target_os = "macos"))]
fn set_utility_qos() {}

#[cfg(test)]
mod tests {
    #[test]
    fn waveform_spans_full_track_beyond_loudness_cap() {
        // 2 s WAV: first second silent, second second loud; loudness cap = 1 s.
        let wav = std::env::temp_dir().join(format!("orbis-wave-cap-{}.wav", std::process::id()));
        let frames = 2 * super::ANALYSIS_RATE;
        let mut b = Vec::new();
        for chunk in [&b"RIFF"[..], &(36 + frames * 4).to_le_bytes(), b"WAVEfmt ", &16_u32.to_le_bytes(), &1_u16.to_le_bytes(),
            &2_u16.to_le_bytes(), &super::ANALYSIS_RATE.to_le_bytes(), &(super::ANALYSIS_RATE * 4).to_le_bytes(), &4_u16.to_le_bytes(),
            &16_u16.to_le_bytes(), b"data", &(frames * 4).to_le_bytes()] { b.extend_from_slice(chunk); }
        for i in 0..frames {
            let s = if i < super::ANALYSIS_RATE { 0 } else if i % 50 < 25 { 16_000_i16 } else { -16_000 };
            b.extend_from_slice(&s.to_le_bytes());
            b.extend_from_slice(&s.to_le_bytes());
        }
        std::fs::write(&wav, b).unwrap();
        let a = super::analyze_capped("t", &wav, super::ANALYSIS_RATE as usize * 2).unwrap();
        let _ = std::fs::remove_file(&wav);
        assert!(a.waveform_256[..120].iter().all(|&v| v < 10), "first half is silence");
        assert!(a.waveform_256[136..].iter().all(|&v| v > 200), "second half (past the cap) must be drawn");
    }
}
