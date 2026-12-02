use super::*;

pub(super) const CACHE_CAP: usize = 8;
pub(super) const COLS: usize = 1200;
pub(super) const ROWS: usize = 512;
/// Live columns are re-snapshotted at most this often (each snapshot is a 600 KB copy + a new sprite).
pub(super) const SNAPSHOT_EVERY: Duration = Duration::from_millis(100);

pub enum SpectroStatus {
    Missing,
    /// Columns finished so far (unfinished ones are black) and the fraction done.
    Pending(Option<(Arc<Spectrogram>, f32)>),
    Ready(Arc<Spectrogram>, Arc<Verdict>),
    Failed(String),
}

pub(super) type Outcome = Result<(Spectrogram, Verdict), String>;

pub(super) struct Live {
    db: Vec<u8>,
    done: usize,
}

pub(super) struct Job {
    id: String,
    cancel: Arc<AtomicBool>,
    rx: Receiver<Outcome>,
    live: Arc<Mutex<Live>>,
    sample_rate: u32,
    duration_s: f32,
    snapshot: Option<(Arc<Spectrogram>, usize, Instant)>,
}

/// One background spectrogram job at a time plus the last few results; polled from the UI tick.
#[derive(Default)]
pub struct SpectroState {
    cache: VecDeque<(String, Arc<Spectrogram>, Arc<Verdict>)>,
    pending: Option<Job>,
    failed: Option<(String, String)>,
}

impl SpectroState {
    /// Starts computing `track_id` unless it is cached or already running; any other running job is cancelled.
    /// `wake` runs on the worker after the result is sent: an idle UI loop only polls when woken. `orbis-control` runs
    /// the analysis (`QueryRequest::Spectrogram`).
    pub fn request(&mut self, queries: &QueryHandle, track_id: &str, path: PathBuf, duration_s: f64, claims: Claims, wake: impl FnOnce() + Send + 'static) {
        if let Some(i) = self.cache.iter().position(|(id, ..)| id == track_id) {
            // Reopened: now the most recent, so a new analysis can't evict the spectrogram on screen.
            if let Some(hit) = self.cache.remove(i) {
                self.cache.push_back(hit);
            }
            return;
        }
        if self.pending.as_ref().is_some_and(|j| j.id == track_id) {
            return;
        }
        self.cancel();
        self.failed = None;
        let cancel = Arc::new(AtomicBool::new(false));
        let live = Arc::new(Mutex::new(Live { db: vec![0; COLS * ROWS], done: 0 }));
        let (tx, rx) = mpsc::channel();
        let (flag, sink) = (cancel.clone(), live.clone());
        let on_column = move |c: usize, rows: &[u8]| {
            if let Ok(mut l) = sink.lock() {
                l.db[c * ROWS..(c + 1) * ROWS].copy_from_slice(rows);
                l.done = c + 1;
            }
        };
        let done = move |out: Outcome| {
            let _ = tx.send(out);
            wake();
        };
        let job = SpectrogramJob { path, duration_s, cols: COLS, rows: ROWS, claims, cancel: flag, on_column: Box::new(on_column), done: Box::new(done) };
        // A job that does not get through is dropped with its sender: `poll` reports the analysis as stopped.
        let _ = queries.0.try_send(QueryRequest::Spectrogram(job));
        self.pending = Some(Job {
            id: track_id.to_string(),
            cancel,
            rx,
            live,
            sample_rate: analysis_rate(claims.sample_rate, claims.is_dsd),
            duration_s: duration_s as f32,
            snapshot: None,
        });
    }

    pub fn cancel(&mut self) {
        if let Some(job) = self.pending.take() {
            job.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// True when something visible changed: the job finished, or a fresher live snapshot was taken.
    /// Live snapshots are only taken for `visible` (a job for a closed drawer runs without them).
    pub fn poll(&mut self, visible: Option<&str>) -> bool {
        let Some(job) = &mut self.pending else { return false };
        let result = match job.rx.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return visible == Some(job.id.as_str()) && job.refresh_snapshot(),
            Err(TryRecvError::Disconnected) => Err("analysis thread stopped".into()),
        };
        let Some(job) = self.pending.take() else { return false };
        match result {
            Ok((s, v)) => {
                if self.cache.len() == CACHE_CAP {
                    self.cache.pop_front();
                }
                self.cache.push_back((job.id, Arc::new(s), Arc::new(v)));
            }
            Err(e) => self.failed = Some((job.id, e)),
        }
        true
    }

    pub fn status(&self, track_id: &str) -> SpectroStatus {
        if let Some((_, s, v)) = self.cache.iter().find(|(id, ..)| id == track_id) {
            return SpectroStatus::Ready(s.clone(), v.clone());
        }
        if let Some(job) = self.pending.as_ref().filter(|j| j.id == track_id) {
            return SpectroStatus::Pending(job.snapshot.as_ref().map(|(s, done, _)| (s.clone(), *done as f32 / COLS as f32)));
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

impl Job {
    fn refresh_snapshot(&mut self) -> bool {
        if self.snapshot.as_ref().is_some_and(|(_, _, at)| at.elapsed() < SNAPSHOT_EVERY) {
            return false;
        }
        let Ok(live) = self.live.lock() else { return false };
        let done = live.done;
        if done == 0 || self.snapshot.as_ref().is_some_and(|(_, d, _)| *d == done) {
            return false;
        }
        let s = Spectrogram { sample_rate: self.sample_rate, duration_s: self.duration_s, cols: COLS, rows: ROWS, db: live.db.clone(), fits_16bit: false };
        drop(live);
        self.snapshot = Some((Arc::new(s), done, Instant::now()));
        true
    }
}

/// Bottom drawer motion, same curve as the output picker.
pub struct SpectroDrawer {
    pub track_id: Option<String>,
    pub open: bool,
    pub progress: f32,
    from: f32,
    started_at: Instant,
}

impl Default for SpectroDrawer {
    fn default() -> Self {
        Self { track_id: None, open: false, progress: 0.0, from: 0.0, started_at: Instant::now() }
    }
}

impl SpectroDrawer {
    pub fn set_open(&mut self, open: bool) {
        if self.open == open {
            return;
        }
        let now = Instant::now();
        self.from = reveal_eval(self.open, self.from, self.started_at, now).0;
        self.open = open;
        self.started_at = now;
    }

    /// (progress, still animating); call once per frame.
    pub fn step(&mut self) -> (f32, bool) {
        let (v, animating) = reveal_eval(self.open, self.from, self.started_at, Instant::now());
        self.progress = v;
        (v, animating)
    }
}

impl OrbisApp {
    /// Opens the drawer for `track_id` and starts (or reuses) its analysis; the same track again closes it.
    pub fn open_spectrogram(&mut self, track_id: &str) {
        if self.spectro_drawer.open && self.spectro_drawer.track_id.as_deref() == Some(track_id) {
            self.close_spectrogram();
            return;
        }
        let Some(tr) = self.track_by_id(track_id) else { return };
        let (path, dur, claims) = (tr.audio_path.clone(), tr.duration, claims_of(tr));
        let wake_tx = self.wake_tx.clone();
        self.spectro.request(&self.queries, track_id, path, dur, claims, move || {
            let _ = wake_tx.try_send(());
        });
        self.modal = None;
        self.spectro_drawer.track_id = Some(track_id.to_string());
        self.spectro_drawer.set_open(true);
    }

    /// Hides the drawer; the analysis keeps going (utility QoS) so reopening the same track resumes it.
    pub fn close_spectrogram(&mut self) {
        self.spectro_drawer.set_open(false);
    }
}
