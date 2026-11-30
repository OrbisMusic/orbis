use orbis_analysis::spectrogram::{Spectrogram, compute_spectrogram};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};

const CACHE_CAP: usize = 8;
const COLS: usize = 1200;
const ROWS: usize = 512;

pub enum SpectroStatus {
    Missing,
    Pending,
    Ready(Arc<Spectrogram>),
    Failed(String),
}

struct Job {
    id: String,
    cancel: Arc<AtomicBool>,
    rx: Receiver<Result<Spectrogram, String>>,
}

/// One background spectrogram job at a time plus the last few results; polled from the UI tick.
#[derive(Default)]
pub struct SpectroState {
    cache: VecDeque<(String, Arc<Spectrogram>)>,
    pending: Option<Job>,
    failed: Option<(String, String)>,
}

impl SpectroState {
    /// Starts computing `track_id` unless it is cached or already running; any other running job is cancelled.
    pub fn request(&mut self, track_id: &str, path: PathBuf, duration_s: f64) {
        if self.cache.iter().any(|(id, _)| id == track_id) || self.pending.as_ref().is_some_and(|j| j.id == track_id) {
            return;
        }
        self.cancel();
        self.failed = None;
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let flag = cancel.clone();
        std::thread::spawn(move || {
            orbis_analysis::set_utility_qos();
            let _ = tx.send(compute_spectrogram(&path, duration_s, COLS, ROWS, &flag).map_err(|e| e.to_string()));
        });
        self.pending = Some(Job { id: track_id.to_string(), cancel, rx });
    }

    pub fn cancel(&mut self) {
        if let Some(job) = self.pending.take() {
            job.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// True when a pending job finished (ready or failed).
    pub fn poll(&mut self) -> bool {
        let Some(job) = &self.pending else { return false };
        let result = match job.rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err("analysis thread stopped".into()),
        };
        let Some(job) = self.pending.take() else { return false };
        match result {
            Ok(s) => {
                if self.cache.len() == CACHE_CAP {
                    self.cache.pop_front();
                }
                self.cache.push_back((job.id, Arc::new(s)));
            }
            Err(e) => self.failed = Some((job.id, e)),
        }
        true
    }

    pub fn status(&self, track_id: &str) -> SpectroStatus {
        if let Some((_, s)) = self.cache.iter().find(|(id, _)| id == track_id) {
            return SpectroStatus::Ready(s.clone());
        }
        if self.pending.as_ref().is_some_and(|j| j.id == track_id) {
            return SpectroStatus::Pending;
        }
        match &self.failed {
            Some((id, e)) if id == track_id => SpectroStatus::Failed(e.clone()),
            _ => SpectroStatus::Missing,
        }
    }

    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn write_wav(name: &str) -> PathBuf {
        let (sr, frames) = (44_100_u32, 44_100_u32);
        let wav = std::env::temp_dir().join(format!("orbis-spectro-ui-{name}-{}.wav", std::process::id()));
        let mut b = Vec::new();
        for chunk in [&b"RIFF"[..], &(36 + frames * 4).to_le_bytes(), b"WAVEfmt ", &16_u32.to_le_bytes(), &1_u16.to_le_bytes(),
            &2_u16.to_le_bytes(), &sr.to_le_bytes(), &(sr * 4).to_le_bytes(), &4_u16.to_le_bytes(),
            &16_u16.to_le_bytes(), b"data", &(frames * 4).to_le_bytes()] { b.extend_from_slice(chunk); }
        b.resize(b.len() + frames as usize * 4, 0);
        std::fs::write(&wav, b).unwrap();
        wav
    }

    fn settle(st: &mut SpectroState) {
        let t = Instant::now();
        while st.is_pending() && t.elapsed() < Duration::from_secs(10) {
            st.poll();
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn request_then_poll_becomes_ready() {
        let wav = write_wav("ready");
        let mut st = SpectroState::default();
        st.request("a", wav.clone(), 1.0);
        assert!(matches!(st.status("a"), SpectroStatus::Pending));
        settle(&mut st);
        let _ = std::fs::remove_file(&wav);
        assert!(matches!(st.status("a"), SpectroStatus::Ready(_)));
    }

    #[test]
    fn missing_file_fails_not_hangs() {
        let mut st = SpectroState::default();
        st.request("x", "/nope/missing.flac".into(), 1.0);
        settle(&mut st);
        assert!(!st.is_pending());
        assert!(matches!(st.status("x"), SpectroStatus::Failed(_)));
    }

    #[test]
    fn switching_track_discards_stale_job() {
        let wav = write_wav("switch");
        let mut st = SpectroState::default();
        st.request("a", wav.clone(), 1.0);
        st.request("b", wav.clone(), 1.0);
        settle(&mut st);
        let _ = std::fs::remove_file(&wav);
        assert!(matches!(st.status("a"), SpectroStatus::Missing));
        assert!(matches!(st.status("b"), SpectroStatus::Ready(_)));
    }

    #[test]
    fn cache_keeps_last_eight() {
        let wav = write_wav("lru");
        let mut st = SpectroState::default();
        for i in 0..9 {
            st.request(&format!("t{i}"), wav.clone(), 1.0);
            settle(&mut st);
        }
        let _ = std::fs::remove_file(&wav);
        assert!(matches!(st.status("t0"), SpectroStatus::Missing));
        assert!(matches!(st.status("t1"), SpectroStatus::Ready(_)));
        assert!(matches!(st.status("t8"), SpectroStatus::Ready(_)));
    }
}
