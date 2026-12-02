mod metadata;

pub use metadata::{capitalize_words, read_track_from_path};
pub(crate) use metadata::{find_folder_cover, pseudo_waveform_from_file};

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
            if entry.file_name().to_string_lossy().starts_with('.') {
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::throttle;
    use std::time::Duration;

    #[test]
    fn duty_cycle_sleeps_three_times_busy_time() {
        assert_eq!(throttle(Duration::from_millis(30)), Duration::from_millis(90));
        assert_eq!(throttle(Duration::ZERO), Duration::ZERO);
    }
}
