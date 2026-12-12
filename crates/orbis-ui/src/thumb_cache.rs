mod worker;

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

pub(crate) const MAX_COVER_SRC_BYTES: u64 = 16 * 1024 * 1024;
const MAX_DECODE_ALLOC_BYTES: u64 = 64 * 1024 * 1024;
const MAX_RESOLVED_CACHE: usize = 2048;

static READY: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
struct ThumbCache {
    resolved: HashMap<(PathBuf, bool), PathBuf>,
    failed: HashSet<(PathBuf, bool)>,
    inflight: HashSet<(PathBuf, bool)>,
}

pub(crate) fn read_regular_bounded(path: &Path, max_bytes: u64) -> Option<Vec<u8>> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() || meta.len() > max_bytes {
        return None;
    }
    let file = File::open(path).ok()?;
    let mut raw = Vec::with_capacity(meta.len().min(max_bytes) as usize);
    file.take(max_bytes + 1).read_to_end(&mut raw).ok()?;
    (raw.len() as u64 <= max_bytes).then_some(raw)
}

pub(crate) fn decode_bounded(raw: &[u8]) -> Option<image::DynamicImage> {
    let mut reader = image::ImageReader::new(Cursor::new(raw)).with_guessed_format().ok()?;
    reader.limits(worker::decode_limits());
    reader.decode().ok()
}

fn cache() -> &'static Mutex<ThumbCache> {
    static CACHE: OnceLock<Mutex<ThumbCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(ThumbCache::default()))
}

fn record_result(cache_lock: &'static Mutex<ThumbCache>, key: (PathBuf, bool), out: PathBuf, ok: bool) {
    if let Ok(mut c) = cache_lock.lock() {
        c.inflight.remove(&key);
        if ok {
            // One entry makes room: wiping them all sent every cover on screen back through a full read and hash.
            if c.resolved.len() >= MAX_RESOLVED_CACHE
                && let Some(old) = c.resolved.keys().next().cloned()
            {
                c.resolved.remove(&old);
            }
            c.resolved.insert(key, out);
        } else {
            if c.failed.len() >= MAX_RESOLVED_CACHE {
                c.failed.clear();
            }
            c.failed.insert(key);
        }
    }
    READY.store(true, Ordering::Release);
}

/// Non-blocking thumbnail lookup for render paths; `None` schedules background scaling and falls back to the pattern.
pub fn resolve_thumbnail(path: &Path, hero: bool) -> Option<PathBuf> {
    let key = (path.to_path_buf(), hero);
    let c = cache();
    let should_spawn = {
        let mut g = c.lock().ok()?;
        if let Some(hit) = g.resolved.get(&key) {
            return Some(hit.clone());
        }
        // A failed thumbnail stays the pattern: the original would be read and decoded in full during paint, every frame it misses the source cache.
        if g.failed.contains(&key) {
            return None;
        }
        g.inflight.insert(key)
    };
    if should_spawn {
        worker::enqueue(c, path.to_path_buf(), hero);
    }
    None
}

/// Asks the next core tick to repaint the covers (a thumbnail or a cover source landed).
pub(crate) fn mark_ready() {
    READY.store(true, Ordering::Release);
}

/// `true` once after the background thumbnail worker finishes scaling an artwork.
pub(crate) fn take_ready() -> bool {
    READY.swap(false, Ordering::AcqRel)
}

/// Evicts cached thumbnail lookups when underlying audio or image cover files are modified on disk.
pub fn invalidate_paths(paths: &[PathBuf]) {
    if paths.is_empty() {
        return;
    }
    if let Ok(mut g) = cache().lock() {
        for p in paths {
            for hero in [false, true] {
                let key = (p.clone(), hero);
                g.resolved.remove(&key);
                g.failed.remove(&key);
                g.inflight.remove(&key);
            }
        }
    }
}

/// Synchronous thumbnail scaling for tests and callers already off the UI thread.
pub fn resolve_blocking(path: &Path, hero: bool) -> PathBuf {
    let dir = worker::thumb_dir();
    worker::resolve_into(&dir, path, hero).0
}
