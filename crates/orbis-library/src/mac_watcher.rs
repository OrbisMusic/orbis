use anyhow::Result;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use orbis_audio_mac::{DiskVolumeWatcher, is_volume_online};
use orbis_db::OrbisDb;
use orbis_types::Track;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

/// Debounced macOS `FSEvents` + `DiskArbitration` watcher for live library & external volume changes.
pub struct MacLibraryWatcher {
    _watcher: RecommendedWatcher,
    disk_arb: DiskVolumeWatcher,
    rx: Receiver<PathBuf>,
    pending: Vec<PathBuf>,
    last_emit: Instant,
    debounce: Duration,
}

impl MacLibraryWatcher {
    pub fn start(root: &Path, debounce_ms: u64) -> Result<Self> {
        let (tx, rx) = mpsc::channel();
        let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            if let Ok(ev) = res {
                for p in ev.paths {
                    let _ = tx.send(p);
                }
            }
        })?;
        watcher.watch(root, RecursiveMode::Recursive)?;
        Ok(Self {
            _watcher: watcher,
            disk_arb: DiskVolumeWatcher::start(),
            rx,
            pending: Vec::new(),
            last_emit: Instant::now() - Duration::from_secs(10),
            debounce: Duration::from_millis(debounce_ms.max(50)),
        })
    }

    /// Returns `true` if macOS `DiskArbitration` signaled a volume mount or unmount event.
    pub fn take_volume_event(&self) -> bool {
        self.disk_arb.take_changed()
    }

    /// Drains debounced filesystem change paths without blocking the caller.
    pub fn poll_changed_paths(&mut self) -> Vec<PathBuf> {
        while let Ok(p) = self.rx.try_recv() {
            if !self.pending.contains(&p) {
                self.pending.push(p);
            }
        }
        if self.pending.is_empty() || self.last_emit.elapsed() < self.debounce {
            return Vec::new();
        }
        self.last_emit = Instant::now();
        std::mem::take(&mut self.pending)
    }
}

/// Preserves user metadata when an external SSD disconnects by marking tracks `is_online = false`
/// instead of deleting rows from SQLite.
pub fn reconcile_online_volumes(db: &OrbisDb, tracks: &[Track]) -> Result<usize> {
    let mut offline_count = 0_usize;
    for tr in tracks {
        let online = is_volume_online(&tr.audio_path);
        db.set_online(&tr.id, online)?;
        if !online {
            offline_count += 1;
        }
    }
    Ok(offline_count)
}
