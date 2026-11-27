use crate::mel_vector::StreamingMel64;
use crate::r128_waveform::StreamingR128Waveform;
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

/// Streams a file chunk-by-chunk and computes real EBU R128 loudness, 256-band waveform, and 64-D Mel vector
/// without buffering the entire decoded PCM track in RAM.
pub fn analyze_track_file(track_id: &str, path: &Path) -> Result<TrackAnalysis> {
    let mut src = AudioSource::open(path, ANALYSIS_RATE)?;
    let max_samples = ANALYSIS_RATE as usize * 2 * MAX_ANALYSIS_SECONDS;
    let mut r128 = StreamingR128Waveform::new(ANALYSIS_RATE)?;
    let mut mel = StreamingMel64::new(ANALYSIS_RATE);
    let mut chunk = vec![0.0_f32; 8_192];
    let mut processed = 0_usize;
    while !src.ended && processed < max_samples {
        let frames = src.fill_stereo(&mut chunk);
        if frames == 0 {
            break;
        }
        let slice = &chunk[..(frames * 2).min(max_samples - processed)];
        r128.push_interleaved(slice)?;
        mel.push_interleaved(slice);
        processed += slice.len();
    }
    let (lufs, tp, lra, dr_score, waveform_256) = r128.finish_with_dr();
    let mel_64 = mel.finish();
    Ok(TrackAnalysis {
        track_id: track_id.to_string(),
        integrated_lufs: lufs,
        true_peak_dbtp: tp,
        loudness_range_lu: lra,
        dr_score,
        waveform_256,
        mel_64,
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
