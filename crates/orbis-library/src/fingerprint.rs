use anyhow::Result;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const SLICE_BYTES: usize = 64 * 1024;

/// Fast `blake3` partial-content audio fingerprint (size + head + middle + tail) for move/rename relinking.
pub fn fingerprint_file(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    let mut hasher = blake3::Hasher::new();
    hasher.update(&len.to_le_bytes());

    let mut buf = vec![0_u8; SLICE_BYTES];
    let n = file.read(&mut buf)?;
    hasher.update(&buf[..n]);

    if len > (SLICE_BYTES as u64) * 2 {
        file.seek(SeekFrom::Start(len / 2))?;
        let m = file.read(&mut buf)?;
        hasher.update(&buf[..m]);
    }
    if len > SLICE_BYTES as u64 {
        let tail = len.saturating_sub(SLICE_BYTES as u64);
        file.seek(SeekFrom::Start(tail))?;
        let t = file.read(&mut buf)?;
        hasher.update(&buf[..t]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}
