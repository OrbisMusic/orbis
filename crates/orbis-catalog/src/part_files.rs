//! Collision-safe placement of finished `.part` download files.

use anyhow::{Result, bail};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static PART_SEQ: AtomicU64 = AtomicU64::new(1);

/// Moves the finished part to `dest` without ever clobbering: an existing file of identical size is
/// treated as this same download, otherwise (e.g. "Intro" vs "INTRO" on case-insensitive APFS) a
/// numbered sibling like `Intro (2).flac` is used. Returns the final path.
pub(crate) fn place_part(part: &Path, dest: &Path) -> Result<PathBuf> {
    let size = fs::metadata(part)?.len();
    let stem = dest.file_stem().and_then(|s| s.to_str()).unwrap_or("track");
    let ext = dest.extension().and_then(|e| e.to_str()).map(|e| format!(".{e}")).unwrap_or_default();
    for n in 1..100 {
        let candidate = if n == 1 { dest.to_path_buf() } else { dest.with_file_name(format!("{stem} ({n}){ext}")) };
        // hard_link fails with AlreadyExists instead of overwriting, so concurrent downloads can't race.
        let placed = match fs::hard_link(part, &candidate) {
            // exFAT/FAT/some SMB shares have no hard links: reserve the name exclusively, then rename over it.
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => {
                fs::OpenOptions::new().write(true).create_new(true).open(&candidate).and_then(|_| {
                    fs::rename(part, &candidate).inspect_err(|_| { let _ = fs::remove_file(&candidate); })
                })
            }
            linked => linked,
        };
        match placed {
            Ok(()) => {
                let _ = fs::remove_file(part);
                return Ok(candidate);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if fs::metadata(&candidate).is_ok_and(|m| m.len() == size) {
                    let _ = fs::remove_file(part);
                    return Ok(candidate);
                }
            }
            Err(e) => return Err(e.into()),
        }
    }
    bail!("no free file name for {}", dest.display())
}

pub(crate) fn part_path_for(dest: &Path) -> PathBuf {
    let name = dest.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let seq = PART_SEQ.fetch_add(1, Ordering::Relaxed);
    dest.with_file_name(format!(".{name}.{}.{seq}.orbis-dl-part", std::process::id()))
}
