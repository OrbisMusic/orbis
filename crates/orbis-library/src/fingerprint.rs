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

    let mut buf = Vec::with_capacity(SLICE_BYTES);
    read_slice(&mut file, &mut buf)?;
    hasher.update(&buf);

    if len > (SLICE_BYTES as u64) * 2 {
        file.seek(SeekFrom::Start(len / 2))?;
        read_slice(&mut file, &mut buf)?;
        hasher.update(&buf);
    }
    if len > SLICE_BYTES as u64 {
        let tail = len.saturating_sub(SLICE_BYTES as u64);
        file.seek(SeekFrom::Start(tail))?;
        read_slice(&mut file, &mut buf)?;
        hasher.update(&buf);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

/// Up to `SLICE_BYTES`, looping over short reads (network volumes return partial chunks).
fn read_slice(file: &mut File, buf: &mut Vec<u8>) -> Result<()> {
    buf.clear();
    file.by_ref().take(SLICE_BYTES as u64).read_to_end(buf)?;
    Ok(())
}
