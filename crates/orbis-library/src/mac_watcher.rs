use crate::Result;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use orbis_audio_mac::DiskVolumeWatcher;
use orbis_db::OrbisDb;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

/// Debounced macOS `FSEvents` + `DiskArbitration` watcher for live library & external volume changes.
pub struct MacLibraryWatcher {
    _watcher: RecommendedWatcher,
    disk_arb: DiskVolumeWatcher,
    rx: Receiver<PathBuf>,
    pending: HashSet<PathBuf>,
    /// More changes arrived than `MAX_PENDING`: the paths were dropped and a full check must replace them.
    overflowed: bool,
    mounted: Option<Vec<OsString>>,
    last_emit: Option<Instant>,
    debounce: Duration,
}

/// Most paths one poll hands to the core.
const MAX_PATHS_PER_POLL: usize = 4_096;
/// Changed paths kept between polls; an rsync of a million files would otherwise hold millions of paths.
const MAX_PENDING: usize = 50_000;

impl MacLibraryWatcher {
    /// Watches every root that exists; missing roots (e.g. an unplugged drive) are skipped.
    pub fn start(roots: &[PathBuf], debounce_ms: u64) -> Result<Self> {
        let (tx, rx) = mpsc::channel();
        let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            if let Ok(ev) = res {
                for p in ev.paths {
                    let _ = tx.send(p);
                }
            }
        })?;
        for root in roots.iter().filter(|r| r.exists()) {
            // One unwatchable folder must not leave the others unwatched.
            if let Err(e) = watcher.watch(root, RecursiveMode::Recursive) {
                eprintln!("orbis: cannot watch {}: {e}", root.display());
            }
        }
        Ok(Self {
            _watcher: watcher,
            disk_arb: DiskVolumeWatcher::start(),
            rx,
            pending: HashSet::new(),
            overflowed: false,
            mounted: None,
            last_emit: None,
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
            if self.overflowed {
                continue;
            }
            self.pending.insert(p);
            if self.pending.len() > MAX_PENDING {
                self.pending = HashSet::new();
                self.overflowed = true;
            }
        }
        if self.pending.is_empty() || self.last_emit.is_some_and(|t| t.elapsed() < self.debounce) {
            return Vec::new();
        }
        self.last_emit = Some(Instant::now());
        // A bulk retag or rsync of 100k files is handed over in slices, never in one pass on the core thread.
        let batch: Vec<PathBuf> = self.pending.iter().take(MAX_PATHS_PER_POLL).cloned().collect();
        for p in &batch {
            self.pending.remove(p);
        }
        batch
    }

    /// True once after changes overflowed `MAX_PENDING` and were dropped: the caller checks the whole library instead.
    pub fn take_overflow(&mut self) -> bool {
        std::mem::take(&mut self.overflowed)
    }

    /// Puts paths back for the next poll (work a poll chose to leave for later).
    pub fn requeue(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        self.pending.extend(paths);
    }

    /// Returns `true` on the first call and whenever the set of entries under `/Volumes` changed since the last call.
    pub fn volumes_changed(&mut self) -> bool {
        let mut now: Vec<OsString> = std::fs::read_dir("/Volumes").map(|rd| rd.flatten().map(|e| e.file_name()).collect()).unwrap_or_default();
        now.sort();
        let changed = self.mounted.as_ref() != Some(&now);
        self.mounted = Some(now);
        changed
    }
}

/// Preserves user metadata when an external SSD disconnects by marking tracks `is_online = false`
/// instead of deleting rows from SQLite. One UPDATE per `/Volumes/<name>` prefix, in one transaction. `paths` are
/// library files (one per volume is enough, `OrbisDb::library_volumes`); returns how many of them are offline.
pub fn reconcile_online_volumes(db: &OrbisDb, paths: &[PathBuf]) -> Result<usize> {
    let mut per_volume: HashMap<OsString, usize> = HashMap::new();
    for path in paths {
        let mut comps = path.components();
        if let (Some(Component::RootDir), Some(Component::Normal(v)), Some(Component::Normal(name))) = (comps.next(), comps.next(), comps.next())
            && v == "Volumes"
        {
            *per_volume.entry(name.to_os_string()).or_default() += 1;
        }
    }
    let mut offline_count = 0_usize;
    let mut updates = Vec::with_capacity(per_volume.len());
    for (name, count) in per_volume {
        // An empty mount point is a volume that is not up (the same rule as the missing-file reconcile).
        let online = std::fs::read_dir(Path::new("/Volumes").join(&name)).is_ok_and(|mut e| e.next().is_some());
        if !online {
            offline_count += count;
        }
        updates.push((name.to_string_lossy().into_owned(), online));
    }
    db.set_volumes_online(updates)?;
    Ok(offline_count)
}
