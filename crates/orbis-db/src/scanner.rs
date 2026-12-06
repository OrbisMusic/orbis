mod dsd_meta;
mod metadata;

pub use metadata::{capitalize_words, read_track_from_path};

use metadata::read_track_guarded;
use orbis_types::{Track, track_id_for_path};
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

pub(crate) const SUPPORTED_EXTS: &[&str] = &["flac", "wav", "aiff", "aif", "m4a", "mp3", "ogg", "caf", "dsf", "dff"];

/// Cap on the files one library import reads; a scan that reaches it was truncated.
pub const MAX_SCAN_FILES: usize = 1_000_000;
/// Tracks handed to the scan's sink at a time.
pub const SCAN_BATCH: usize = 512;
/// Share of one core's time a scan (or the missing-file check) may use.
const SCAN_CPU_SHARE: f64 = 0.25;

/// The sleep after `busy` time of work that keeps the work at `SCAN_CPU_SHARE` (three times `busy`).
pub fn throttle(busy: Duration) -> Duration {
    Duration::from_nanos((busy.as_nanos() as f64 * (1.0 - SCAN_CPU_SHARE) / SCAN_CPU_SHARE).round() as u64)
}

/// Sleeps off the work since `busy_since`, then starts timing the next stretch.
fn pace(busy_since: &mut Instant) {
    std::thread::sleep(throttle(busy_since.elapsed()));
    *busy_since = Instant::now();
}

/// An interrupted tag edit or download leaves its temp copy (a whole audio file) in the library; the scan skips dotfiles, so it
/// deletes those older than an hour (a running edit is younger).
fn sweep_stale_tag_temp(entry: &fs::DirEntry) {
    let ours = |n: &str| n.contains(".orbis-tmp-") || n.ends_with(".orbis-dl-part");
    let stale = ours(&entry.file_name().to_string_lossy())
        && entry.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|age| age > Duration::from_secs(3600)));
    if stale {
        let _ = fs::remove_file(entry.path());
    }
}

/// Scans up to `max_files` new audio files recursively on the calling thread, without following symlinks (including
/// `.dsf`/`.dff`), at `SCAN_CPU_SHARE` of one core. Files not modified since `unchanged_since` whose track id `known`
/// accepts are skipped without reading their tags. The tracks go to `sink` `SCAN_BATCH` at a time (the work `sink`
/// does is paced too); returns how many it got.
pub fn scan_music_folder(root: &Path, max_files: usize, known: &dyn Fn(&str) -> bool, unchanged_since: SystemTime, sink: &mut dyn FnMut(Vec<Track>)) -> usize {
    let (mut batch, mut total, mut picked) = (Vec::with_capacity(SCAN_BATCH), 0_usize, 0_usize);
    let mut busy_since = Instant::now();
    let mut stack = vec![root.to_path_buf()];
    'walk: while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            if picked >= max_files {
                break 'walk;
            }
            // Skip dotfiles: macOS `._` AppleDouble sidecars on exFAT and our own `.orbis-tmp-*` tag-edit files.
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') {
                sweep_stale_tag_temp(&entry);
                continue;
            }
            let Ok(ft) = entry.file_type() else { continue };
            let path = entry.path();
            if ft.is_dir() {
                stack.push(path);
                continue;
            }
            if !ft.is_file() {
                continue;
            }
            let Some(ext) = path.extension().and_then(|e| e.to_str()).map(str::to_lowercase) else {
                continue;
            };
            if !SUPPORTED_EXTS.contains(&ext.as_str()) {
                continue;
            }
            if entry.metadata().and_then(|m| m.modified()).is_ok_and(|t| t < unchanged_since) && known(&track_id_for_path(&path)) {
                continue;
            }
            picked += 1;
            batch.extend(read_track_guarded(&path, &ext));
            pace(&mut busy_since);
            if batch.len() == SCAN_BATCH {
                total += batch.len();
                sink(std::mem::replace(&mut batch, Vec::with_capacity(SCAN_BATCH)));
            }
        }
        pace(&mut busy_since);
    }
    if !batch.is_empty() {
        total += batch.len();
        sink(batch);
    }
    total
}

/// Up to `limit` supported audio files under `dir` (symlinks are not followed): what a folder that was moved in holds.
pub fn audio_files_under(dir: &Path, limit: usize) -> Vec<std::path::PathBuf> {
    let (mut out, mut stack) = (Vec::new(), vec![dir.to_path_buf()]);
    while let Some(d) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for entry in rd.flatten() {
            let Ok(ft) = entry.file_type() else { continue };
            let path = entry.path();
            if ft.is_dir() {
                stack.push(path);
            } else if ft.is_file() && path.extension().and_then(|e| e.to_str()).is_some_and(|e| SUPPORTED_EXTS.contains(&e.to_lowercase().as_str())) {
                out.push(path);
                if out.len() >= limit {
                    return out;
                }
            }
        }
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{scan_music_folder, throttle};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    #[test]
    fn a_scan_sweeps_old_tag_temp_files_and_keeps_young_ones() {
        let dir = std::env::temp_dir().join(format!("orbis-sweep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (old, young, other) = (dir.join(".a.orbis-tmp-1.flac"), dir.join(".b.orbis-tmp-2.flac"), dir.join(".c.txt"));
        for p in [&old, &young, &other] {
            std::fs::write(p, b"x").unwrap();
        }
        std::fs::File::options().write(true).open(&old).unwrap().set_modified(SystemTime::now() - Duration::from_secs(7200)).unwrap();
        std::fs::File::options().write(true).open(&other).unwrap().set_modified(SystemTime::now() - Duration::from_secs(7200)).unwrap();
        scan_music_folder(&dir, 10, &|_| false, UNIX_EPOCH, &mut |_| {});
        assert!(!old.exists() && young.exists() && other.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn duty_cycle_sleeps_three_times_busy_time() {
        assert_eq!(throttle(Duration::from_millis(30)), Duration::from_millis(90));
        assert_eq!(throttle(Duration::ZERO), Duration::ZERO);
    }
}
