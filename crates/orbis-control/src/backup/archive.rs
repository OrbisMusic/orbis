//! Streaming `.orbisbackup` archive (ustar tar + gzip via `flate2`), keeping memory constant for large DBs.

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use orbis_types::BackupManifest;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;

const BLOCK: usize = 512;
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
const MAX_EXTRACT_TOTAL_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const MAX_USTAR_ENTRY_BYTES: u64 = (1_u64 << 33) - 1;

/// Writes a `.orbisbackup` archive from `entries` (`(archive_rel_path, disk_path)`).
pub(super) fn write_archive(dest: &Path, entries: &[(String, &Path)]) -> io::Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = dest.with_extension("orbisbackup.tmp");
    let file = File::create(&tmp)?;
    let mut gz = GzEncoder::new(file, Compression::default());
    for (rel, src) in entries {
        append_file(&mut gz, rel, src)?;
    }
    gz.write_all(&[0_u8; BLOCK * 2])?;
    gz.finish()?.sync_all()?;
    fs::rename(tmp, dest)?;
    Ok(())
}

/// Reads only `manifest.json` from an archive without extracting the rest.
pub(super) fn read_manifest(archive: &Path) -> io::Result<BackupManifest> {
    let file = File::open(archive)?;
    let mut gz = GzDecoder::new(file);
    let mut hdr = [0_u8; BLOCK];
    loop {
        if !read_exact_or_eof(&mut gz, &mut hdr)? || hdr.iter().all(|&b| b == 0) {
            return Err(io::Error::new(io::ErrorKind::NotFound, "manifest.json missing"));
        }
        let (name, size, _is_dir) = parse_header(&hdr)?;
        if name == "manifest.json" {
            if size > MAX_MANIFEST_BYTES {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "manifest.json exceeds size cap"));
            }
            let mut buf = vec![0_u8; size as usize];
            gz.read_exact(&mut buf)?;
            return serde_json::from_slice(&buf).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e));
        }
        skip_padded(&mut gz, size)?;
    }
}

/// Extracts all entries in `archive` into `dest_dir` (blocking path traversal and links).
pub(super) fn extract_archive(archive: &Path, dest_dir: &Path) -> io::Result<()> {
    let file = File::open(archive)?;
    let mut gz = GzDecoder::new(file);
    let mut hdr = [0_u8; BLOCK];
    let mut buf = [0_u8; 64 * 1024];
    let mut total_extracted = 0_u64;
    while read_exact_or_eof(&mut gz, &mut hdr)? && !hdr.iter().all(|&b| b == 0) {
        let (name, size, is_dir) = parse_header(&hdr)?;
        let rel = Path::new(&name);
        if name.is_empty() || !rel.components().all(|c| matches!(c, std::path::Component::Normal(_))) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "unsafe archive path"));
        }
        let out_path = dest_dir.join(rel);
        if is_dir {
            fs::create_dir_all(&out_path)?;
            skip_padded(&mut gz, size)?;
            continue;
        }
        total_extracted = total_extracted
            .checked_add(size)
            .filter(|&t| t <= MAX_EXTRACT_TOTAL_BYTES)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "archive exceeds extraction cap"))?;
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = File::create(out_path)?;
        let mut left = size;
        while left > 0 {
            let chunk = buf.len().min(left as usize);
            gz.read_exact(&mut buf[..chunk])?;
            out.write_all(&buf[..chunk])?;
            left -= chunk as u64;
        }
        let pad = (BLOCK - (size as usize % BLOCK)) % BLOCK;
        if pad > 0 {
            gz.read_exact(&mut buf[..pad])?;
        }
    }
    Ok(())
}

fn append_file(out: &mut impl Write, rel: &str, src: &Path) -> io::Result<()> {
    let file = File::open(src)?;
    let size = file.metadata()?.len();
    let hdr = build_header(rel, size)?;
    out.write_all(&hdr)?;
    let mut buf = [0_u8; 64 * 1024];
    let mut copied = 0_u64;
    let mut limited = file.take(size);
    loop {
        let n = limited.read(&mut buf)?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])?;
        copied += n as u64;
    }
    if copied != size {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "file shrank while archiving"));
    }
    let pad = (BLOCK - (copied as usize % BLOCK)) % BLOCK;
    if pad > 0 {
        out.write_all(&vec![0_u8; pad])?;
    }
    Ok(())
}

fn build_header(rel: &str, size: u64) -> io::Result<[u8; BLOCK]> {
    if size > MAX_USTAR_ENTRY_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "archive entry exceeds ustar 8 GiB limit"));
    }
    let bytes = rel.as_bytes();
    if bytes.len() > 255 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "archive path too long"));
    }
    let mut hdr = [0_u8; BLOCK];
    if bytes.len() <= 100 {
        hdr[..bytes.len()].copy_from_slice(bytes);
    } else {
        let split = bytes.iter().rposition(|&b| b == b'/').filter(|&i| i <= 155 && bytes.len() - i - 1 <= 100);
        let Some(idx) = split else {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "archive path cannot fit ustar"));
        };
        hdr[..bytes.len() - idx - 1].copy_from_slice(&bytes[idx + 1..]);
        hdr[345..345 + idx].copy_from_slice(&bytes[..idx]);
    }
    hdr[100..108].copy_from_slice(b"0000644\0");
    hdr[108..116].copy_from_slice(b"0000000\0");
    hdr[116..124].copy_from_slice(b"0000000\0");
    let sz = format!("{size:011o}\0");
    hdr[124..136].copy_from_slice(sz.as_bytes());
    hdr[136..148].copy_from_slice(b"00000000000\0");
    hdr[148..156].copy_from_slice(b"        ");
    hdr[156] = b'0';
    hdr[257..263].copy_from_slice(b"ustar\0");
    hdr[263..265].copy_from_slice(b"00");
    let sum: u32 = hdr.iter().map(|&b| u32::from(b)).sum();
    let chk = format!("{sum:06o}\0 ");
    hdr[148..156].copy_from_slice(chk.as_bytes());
    Ok(hdr)
}

fn parse_header(hdr: &[u8; BLOCK]) -> io::Result<(String, u64, bool)> {
    let cstr = |s: &[u8]| -> String {
        let end = s.iter().position(|&b| b == 0).unwrap_or(s.len());
        String::from_utf8_lossy(&s[..end]).into_owned()
    };
    let chk_str = cstr(&hdr[148..156]);
    let expected = u32::from_str_radix(chk_str.trim(), 8).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let actual: u32 = hdr[..148].iter().chain(&[b' '; 8]).chain(&hdr[156..]).map(|&b| u32::from(b)).sum();
    if actual != expected {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid tar header checksum"));
    }
    let is_dir = match hdr[156] {
        b'0' | 0 => false,
        b'5' => true,
        _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "unsupported tar entry type")),
    };
    let name = cstr(&hdr[0..100]);
    let prefix = cstr(&hdr[345..500]);
    let full = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
    let size_str = cstr(&hdr[124..136]);
    let size = u64::from_str_radix(size_str.trim(), 8).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok((full, size, is_dir))
}

fn read_exact_or_eof(r: &mut impl Read, buf: &mut [u8]) -> io::Result<bool> {
    let mut off = 0;
    while off < buf.len() {
        let n = r.read(&mut buf[off..])?;
        if n == 0 {
            return if off == 0 { Ok(false) } else { Err(io::Error::new(io::ErrorKind::UnexpectedEof, "truncated tar")) };
        }
        off += n;
    }
    Ok(true)
}

fn skip_padded(r: &mut impl Read, size: u64) -> io::Result<()> {
    let pad = (BLOCK - (size as usize % BLOCK)) % BLOCK;
    let mut left = size + pad as u64;
    let mut buf = [0_u8; 8192];
    while left > 0 {
        let n = buf.len().min(left as usize);
        r.read_exact(&mut buf[..n])?;
        left -= n as u64;
    }
    Ok(())
}
