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
/// The largest content of a backup, the same for making, downloading and restoring one: what can be made can be restored.
pub(super) const MAX_TOTAL_BYTES: u64 = 64 << 30;
/// Bytes of the header's name field.
const NAME_FIELD: usize = 100;
/// The largest size the header's 11 octal digits hold; a larger one is written in binary (GNU tar's way).
const MAX_OCTAL_BYTES: u64 = (1_u64 << 33) - 1;
/// Marks a header whose data is the name of the entry after it, for names too long for the header itself (GNU tar's way).
const LONG_NAME: u8 = b'L';
const MAX_NAME_BYTES: u64 = 4096;

/// Writes a `.orbisbackup` archive from `entries` (`(archive_rel_path, disk_path)`).
pub(super) fn write_archive(dest: &Path, entries: &[(String, &Path)]) -> io::Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = dest.with_extension("orbisbackup.tmp");
    let done = write_entries(&tmp, entries).and_then(|()| fs::rename(&tmp, dest));
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    done
}

fn write_entries(tmp: &Path, entries: &[(String, &Path)]) -> io::Result<()> {
    let mut gz = GzEncoder::new(File::create(tmp)?, Compression::default());
    let mut total = 0_u64;
    for (rel, src) in entries {
        total += append_file(&mut gz, rel, src)?;
        if total > MAX_TOTAL_BYTES {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "backup is larger than the 64 GiB a restore accepts"));
        }
    }
    gz.write_all(&[0_u8; BLOCK * 2])?;
    gz.finish()?.sync_all()
}

/// Reads only `manifest.json` from an archive without extracting the rest.
pub(super) fn read_manifest(archive: &Path) -> io::Result<BackupManifest> {
    let file = File::open(archive)?;
    let mut gz = GzDecoder::new(file);
    let mut hdr = [0_u8; BLOCK];
    loop {
        let Some((name, size, _is_dir)) = next_entry(&mut gz, &mut hdr)? else {
            return Err(io::Error::new(io::ErrorKind::NotFound, "manifest.json missing"));
        };
        if name == "manifest.json" {
            if size > MAX_MANIFEST_BYTES {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "manifest.json exceeds size cap"));
            }
            let mut buf = vec![0_u8; size as usize];
            gz.read_exact(&mut buf)?;
            return serde_json::from_slice(&buf).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e));
        }
        skip(&mut gz, size + padding(size))?;
    }
}

/// Extracts all entries in `archive` into `dest_dir` (blocking path traversal and links).
pub(super) fn extract_archive(archive: &Path, dest_dir: &Path) -> io::Result<()> {
    let file = File::open(archive)?;
    let mut gz = GzDecoder::new(file);
    let mut hdr = [0_u8; BLOCK];
    let mut buf = [0_u8; 64 * 1024];
    let mut total_extracted = 0_u64;
    while let Some((name, size, is_dir)) = next_entry(&mut gz, &mut hdr)? {
        let rel = Path::new(&name);
        if name.is_empty() || !rel.components().all(|c| matches!(c, std::path::Component::Normal(_))) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "unsafe archive path"));
        }
        let out_path = dest_dir.join(rel);
        if is_dir {
            fs::create_dir_all(&out_path)?;
            skip(&mut gz, size + padding(size))?;
            continue;
        }
        total_extracted = total_extracted
            .checked_add(size)
            .filter(|&t| t <= MAX_TOTAL_BYTES)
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
        skip(&mut gz, padding(size))?;
    }
    Ok(())
}

/// The next entry's name, size and whether it is a folder; `None` at the end of the archive.
fn next_entry(r: &mut impl Read, hdr: &mut [u8; BLOCK]) -> io::Result<Option<(String, u64, bool)>> {
    let mut long_name = None;
    while read_exact_or_eof(r, hdr)? && !hdr.iter().all(|&b| b == 0) {
        let (name, size, kind) = parse_header(hdr)?;
        match kind {
            LONG_NAME if size <= MAX_NAME_BYTES => {
                let mut buf = vec![0_u8; size as usize];
                r.read_exact(&mut buf)?;
                skip(r, padding(size))?;
                long_name = Some(String::from_utf8(buf).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?);
            }
            b'0' | 0 | b'5' => return Ok(Some((long_name.unwrap_or(name), size, kind == b'5'))),
            _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "unsupported tar entry type")),
        }
    }
    Ok(None)
}

/// Zero bytes after `size` bytes of data, up to the next whole block.
fn padding(size: u64) -> u64 {
    size.next_multiple_of(BLOCK as u64) - size
}

/// Appends one file and returns its size.
fn append_file(out: &mut impl Write, rel: &str, src: &Path) -> io::Result<u64> {
    let file = File::open(src)?;
    let size = file.metadata()?.len();
    let name = rel.as_bytes();
    if name.len() as u64 > MAX_NAME_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "archive path too long"));
    }
    if name.len() > NAME_FIELD {
        out.write_all(&build_header(b"././@LongLink", LONG_NAME, name.len() as u64))?;
        out.write_all(name)?;
        out.write_all(&[0_u8; BLOCK][..padding(name.len() as u64) as usize])?;
    }
    out.write_all(&build_header(&name[..name.len().min(NAME_FIELD)], b'0', size))?;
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
    out.write_all(&[0_u8; BLOCK][..padding(size) as usize])?;
    Ok(size)
}

/// A header for `name` (at most `NAME_FIELD` bytes).
fn build_header(name: &[u8], kind: u8, size: u64) -> [u8; BLOCK] {
    let mut hdr = [0_u8; BLOCK];
    hdr[..name.len()].copy_from_slice(name);
    hdr[100..108].copy_from_slice(b"0000644\0");
    hdr[108..116].copy_from_slice(b"0000000\0");
    hdr[116..124].copy_from_slice(b"0000000\0");
    if size > MAX_OCTAL_BYTES {
        hdr[124] = 0x80;
        hdr[128..136].copy_from_slice(&size.to_be_bytes());
    } else {
        hdr[124..136].copy_from_slice(format!("{size:011o}\0").as_bytes());
    }
    hdr[136..148].copy_from_slice(b"00000000000\0");
    hdr[148..156].copy_from_slice(b"        ");
    hdr[156] = kind;
    hdr[257..263].copy_from_slice(b"ustar\0");
    hdr[263..265].copy_from_slice(b"00");
    let sum: u32 = hdr.iter().map(|&b| u32::from(b)).sum();
    let chk = format!("{sum:06o}\0 ");
    hdr[148..156].copy_from_slice(chk.as_bytes());
    hdr
}

/// The name in the header itself, the size and the entry type.
fn parse_header(hdr: &[u8; BLOCK]) -> io::Result<(String, u64, u8)> {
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
    let name = cstr(&hdr[0..100]);
    let prefix = cstr(&hdr[345..500]);
    let full = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
    let size = if hdr[124] == 0x80 {
        hdr[128..136].iter().fold(0, |n, &b| (n << 8) | u64::from(b))
    } else {
        u64::from_str_radix(cstr(&hdr[124..136]).trim(), 8).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?
    };
    if size > MAX_TOTAL_BYTES {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "archive entry exceeds size cap"));
    }
    Ok((full, size, hdr[156]))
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

fn skip(r: &mut impl Read, mut left: u64) -> io::Result<()> {
    let mut buf = [0_u8; 8192];
    while left > 0 {
        let n = buf.len().min(left as usize);
        r.read_exact(&mut buf[..n])?;
        left -= n as u64;
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn names_of_any_length_come_back() {
        let dir = std::env::temp_dir().join(format!("orbis-archive-names-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("src");
        fs::write(&src, b"milk").unwrap();
        let long = |n: usize| format!("packs/{}/é.milk", vec!["x".repeat(200); n].join("/"));
        let names = ["x".repeat(NAME_FIELD), "x".repeat(NAME_FIELD + 1), "x".repeat(200), long(1), long(4)];
        let entries: Vec<(String, &Path)> = names.iter().map(|n| (n.clone(), src.as_path())).collect();
        write_archive(&dir.join("a.orbisbackup"), &entries).unwrap();
        extract_archive(&dir.join("a.orbisbackup"), &dir.join("out")).unwrap();
        for n in &names {
            assert_eq!(fs::read(dir.join("out").join(n)).unwrap(), b"milk", "{n}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_long_name_cannot_leave_the_folder() {
        let dir = std::env::temp_dir().join(format!("orbis-archive-escape-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("src");
        fs::write(&src, b"x").unwrap();
        write_archive(&dir.join("a.orbisbackup"), &[(format!("../{}", "x".repeat(150)), src.as_path())]).unwrap();
        assert!(extract_archive(&dir.join("a.orbisbackup"), &dir.join("out")).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_header_holds_sizes_past_8_gib_up_to_the_cap() {
        for size in [0, MAX_OCTAL_BYTES, MAX_OCTAL_BYTES + 1, MAX_TOTAL_BYTES] {
            assert_eq!(parse_header(&build_header(b"catalog.sqlite", b'0', size)).unwrap(), ("catalog.sqlite".to_string(), size, b'0'));
        }
        assert!(parse_header(&build_header(b"catalog.sqlite", b'0', MAX_TOTAL_BYTES + 1)).is_err());
        assert!(parse_header(&build_header(b"catalog.sqlite", b'0', u64::MAX)).is_err());
    }
}
