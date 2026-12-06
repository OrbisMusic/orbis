//! Collision-safe placement of finished `.part` download files.

use crate::{Error, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static PART_SEQ: AtomicU64 = AtomicU64::new(1);

/// Moves the finished part to `dest` without ever clobbering: an existing file with identical bytes is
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
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => fs::OpenOptions::new().write(true).create_new(true).open(&candidate).and_then(|_| {
                fs::rename(part, &candidate).inspect_err(|_| {
                    let _ = fs::remove_file(&candidate);
                })
            }),
            linked => linked,
        };
        match placed {
            Ok(()) => {
                let _ = fs::remove_file(part);
                return Ok(candidate);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                if fs::metadata(&candidate).is_ok_and(|m| m.len() == size) && same_bytes(part, &candidate, size) {
                    let _ = fs::remove_file(part);
                    return Ok(candidate);
                }
            }
            Err(e) => return Err(e.into()),
        }
    }
    Err(Error::NoFreeName(dest.to_path_buf()))
}

/// Whether two files of `size` bytes hold the same bytes (read in chunks; an unreadable one is not the same).
fn same_bytes(a: &Path, b: &Path, size: u64) -> bool {
    use std::io::Read;
    let (Ok(mut fa), Ok(mut fb)) = (fs::File::open(a), fs::File::open(b)) else { return false };
    let (mut ba, mut bb) = (vec![0_u8; 64 * 1024], vec![0_u8; 64 * 1024]);
    let mut left = size;
    while left > 0 {
        let n = left.min(ba.len() as u64) as usize;
        if fa.read_exact(&mut ba[..n]).is_err() || fb.read_exact(&mut bb[..n]).is_err() || ba[..n] != bb[..n] {
            return false;
        }
        left -= n as u64;
    }
    true
}

pub(crate) fn part_path_for(dest: &Path) -> PathBuf {
    let name = dest.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let seq = PART_SEQ.fetch_add(1, Ordering::Relaxed);
    dest.with_file_name(format!(".{name}.{}.{seq}.orbis-dl-part", std::process::id()))
}
