// set_utility_qos calls pthread_set_qos_class_self_np (a macOS API).
#![allow(unsafe_code)]
use crate::Result;
use crate::mel_vector::StreamingMel64;
use crate::r128_waveform::StreamingR128Waveform;
use crate::tempo_key::{TEMPO_RATE, TEMPO_SECONDS, tempo_key_chroma};
use orbis_db::OrbisDb;
use orbis_decoder::AudioSource;
use orbis_types::TrackAnalysis;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::thread;
use std::time::{Duration, Instant};

const ANALYSIS_RATE: u32 = 44_100;
const MAX_ANALYSIS_SECONDS: usize = 300;
const BACKFILL_BATCH: usize = 256;
/// Direct jobs waiting at most; a full queue drops the rest, which the backfill finds in the catalog (no 1M-path queue in RAM).
const MAX_QUEUED_JOBS: usize = 1_024;
const LAUNCH_BACKFILL_DELAY: Duration = Duration::from_secs(5);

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

enum Job {
    Track(String, PathBuf),
    Backfill,
}

fn sleep_interruptible(total: Duration, stop: &AtomicBool) {
    let deadline = Instant::now() + total;
    while !stop.load(Ordering::Relaxed) {
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            break;
        }
        thread::sleep(rem.min(Duration::from_millis(50)));
    }
}

/// Starts a backfill over the catalog, or stretches a running one to the rows added since it began.
fn start_backfill_cursor(db: &OrbisDb, cursor: &mut Option<(i64, i64)>) {
    if let Ok(max) = db.max_track_rowid()
        && max > 0
    {
        *cursor = Some(cursor.map_or((0, max), |(after, _)| (after, max)));
    }
}

fn next_job(rx: &Receiver<Job>, db: &OrbisDb, cursor: &mut Option<(i64, i64)>, buf: &mut VecDeque<(String, PathBuf)>) -> Option<(String, PathBuf)> {
    loop {
        match rx.try_recv() {
            Ok(Job::Track(id, path)) => return Some((id, path)),
            Ok(Job::Backfill) => start_backfill_cursor(db, cursor),
            Err(_) => {
                if let Some(item) = buf.pop_front() {
                    return Some(item);
                }
                if let Some((after, max)) = *cursor {
                    if after >= max {
                        *cursor = None;
                    } else {
                        match db.pending_analysis_after(crate::EMBEDDING_DIM, after, BACKFILL_BATCH) {
                            Ok(rows) if !rows.is_empty() => {
                                *cursor = rows.last().map(|(r, ..)| (*r, max));
                                buf.extend(rows.into_iter().map(|(_, id, path)| (id, path)));
                                continue;
                            }
                            Ok(_) => {
                                let next_after = after.saturating_add(orbis_db::ANALYSIS_WINDOW);
                                *cursor = (next_after < max).then_some((next_after, max));
                                continue;
                            }
                            Err(_) => *cursor = None,
                        }
                    }
                }
                match rx.recv() {
                    Ok(Job::Track(id, path)) => return Some((id, path)),
                    Ok(Job::Backfill) => start_backfill_cursor(db, cursor),
                    Err(_) => return None,
                }
            }
        }
    }
}

/// QoS-throttled background analysis coordinator (`QOS_CLASS_UTILITY` on macOS).
/// Automatically pauses when real-time DSP headroom drops below `5.0x` and paces CPU to `25%` of one core.
pub struct AnalysisCoordinator {
    tx: SyncSender<Job>,
    stop: Arc<AtomicBool>,
}

impl AnalysisCoordinator {
    pub fn start(db: OrbisDb, headroom_bits: Arc<AtomicU32>) -> Self {
        let (tx, rx) = mpsc::sync_channel::<Job>(MAX_QUEUED_JOBS);
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        thread::spawn(move || {
            set_utility_qos();
            let mut cursor = None;
            let mut buf = VecDeque::new();
            while let Some((id, path)) = next_job(&rx, &db, &mut cursor, &mut buf) {
                if stop_bg.load(Ordering::Relaxed) {
                    break;
                }
                while f32::from_bits(headroom_bits.load(Ordering::Relaxed)) < 5.0 {
                    if stop_bg.load(Ordering::Relaxed) {
                        return;
                    }
                    thread::sleep(Duration::from_millis(50));
                }
                // Checked here, not on the core thread: a stat on a slow volume must not hold up playback commands.
                if !std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_file()) {
                    continue;
                }
                let started = Instant::now();
                analyze_and_store(&db, &id, &path);
                sleep_interruptible(orbis_db::scanner::throttle(started.elapsed()), &stop_bg);
            }
        });
        Self { tx, stop }
    }

    pub fn enqueue(&self, track_id: String, path: PathBuf) {
        if let Err(TrySendError::Disconnected(_)) = self.tx.try_send(Job::Track(track_id, path)) {
            eprintln!("orbis: analysis thread is gone; not analysing");
        }
    }

    /// Streams pending tracks from the catalog in small keyset batches after a short launch grace period.
    pub fn start_backfill(&self) {
        let tx = self.tx.clone();
        let stop = Arc::clone(&self.stop);
        thread::spawn(move || {
            sleep_interruptible(LAUNCH_BACKFILL_DELAY, &stop);
            if !stop.load(Ordering::Relaxed) {
                let _ = tx.send(Job::Backfill);
            }
        });
    }
}

/// A panic in any analysis library (stratum-dsp, ebur128, chromaprint...) only fails this file, and a
/// failure is recorded so the next boot doesn't put the same file first in line again.
fn analyze_and_store(db: &OrbisDb, id: &str, path: &Path) {
    let res = std::panic::catch_unwind(|| analyze_track_file(id, path)).unwrap_or(Err(crate::Error::Panicked));
    let saved = match res {
        Ok(analysis) => db.save_analysis(analysis),
        // An unplugged volume is not a broken file: leave it for a later run.
        Err(e) if !path.exists() => return eprintln!("orbis: analysis skipped {}: {e:#}", path.display()),
        Err(e) => {
            eprintln!("orbis: analysis failed for {}: {e:#}", path.display());
            db.mark_analysis_failed(id)
        }
    };
    if let Err(e) = saved {
        eprintln!("orbis: saving analysis for {id} failed: {e:#}");
    }
}

impl Drop for AnalysisCoordinator {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(target_os = "macos")]
pub fn set_utility_qos() {
    const QOS_CLASS_UTILITY: u32 = 0x11;
    // SAFETY: the signature matches pthread_set_qos_class_self_np in <pthread/qos.h>.
    unsafe extern "C" {
        fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
    }
    // SAFETY: takes plain integers, touches only the calling thread's QoS, and a failure is just ignored.
    unsafe {
        let _ = pthread_set_qos_class_self_np(QOS_CLASS_UTILITY, 0);
    }
}

#[cfg(not(target_os = "macos"))]
pub fn set_utility_qos() {}

#[cfg(test)]
#[path = "coordinator_tests.rs"]
mod tests;
