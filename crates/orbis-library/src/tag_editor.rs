use anyhow::{Result, bail};
use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::iff::aiff::AiffFile;
use lofty::iff::wav::WavFile;
use lofty::mp4::Mp4File;
use lofty::mpeg::MpegFile;
use lofty::probe::Probe;
use lofty::tag::{Accessor, Tag, TagExt};
use orbis_types::{TagDiff, TagPatch, Track};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Atomic `lofty` tag editor with `dry_run: true` staging by default so AI/bulk edits
/// never mutate audio files without explicit confirmation.
/// Each file is handled independently: returns the diffs that were applied (or staged) plus
/// `"<track_id>: <error>"` for every patch that failed, so callers can sync exactly what hit disk.
pub fn apply_tag_patches(tracks: &[Track], patches: &[TagPatch], dry_run: bool) -> (Vec<TagDiff>, Vec<String>) {
    let by_id: HashMap<&str, &Track> = tracks.iter().map(|t| (t.id.as_str(), t)).collect();
    let mut diffs = Vec::new();
    let mut failures = Vec::new();
    for patch in patches {
        let Some(track) = by_id.get(patch.track_id.as_str()).copied() else {
            failures.push(format!("{}: unknown track", patch.track_id));
            continue;
        };
        match patch_one(track, patch, dry_run) {
            Ok(d) => diffs.extend(d),
            Err(e) => failures.push(format!("{}: {e}", track.id)),
        }
    }
    (diffs, failures)
}

fn patch_one(track: &Track, patch: &TagPatch, dry_run: bool) -> Result<Vec<TagDiff>> {
    if track.format.eq_ignore_ascii_case("CUE") {
        bail!("CUE sheet tracks share one album file; edit tags on the audio file instead");
    }
    let mut local_diffs = Vec::new();
    if let Some(ref title) = patch.title
        && title != &track.title
    {
        local_diffs.push(TagDiff {
            track_id: track.id.clone(),
            field: "title".into(),
            before: track.title.clone(),
            after: title.clone(),
        });
    }
    if let Some(ref artist) = patch.artist
        && artist != &track.artist
    {
        local_diffs.push(TagDiff {
            track_id: track.id.clone(),
            field: "artist".into(),
            before: track.artist.clone(),
            after: artist.clone(),
        });
    }
    if let Some(ref album) = patch.album
        && album != &track.album
    {
        local_diffs.push(TagDiff {
            track_id: track.id.clone(),
            field: "album".into(),
            before: track.album.clone(),
            after: album.clone(),
        });
    }
    if let Some(ref genre) = patch.genre
        && genre != &track.genre
    {
        local_diffs.push(TagDiff {
            track_id: track.id.clone(),
            field: "genre".into(),
            before: track.genre.clone(),
            after: genre.clone(),
        });
    }
    if !dry_run && !local_diffs.is_empty() {
        if !fs::symlink_metadata(&track.audio_path).is_ok_and(|m| m.file_type().is_file()) {
            bail!("audio file must be an existing regular file: {}", track.audio_path.display());
        }
        let before = file_stamp(&track.audio_path)?;
        if !write_native_tag(&track.audio_path, patch, before)? {
            let mut tagged = Probe::open(&track.audio_path)?.read()?;
            let tag_type = tagged.primary_tag_type();
            if tagged.primary_tag().is_none() {
                // Seed from e.g. an ID3v1-only MP3 so the new primary tag keeps the other fields.
                let mut seed = tagged.first_tag().cloned().unwrap_or_else(|| Tag::new(tag_type));
                seed.re_map(tag_type);
                tagged.insert_tag(seed);
            }
            let Some(tag) = tagged.primary_tag_mut() else { bail!("no writable tag for {}", track.audio_path.display()) };
            set_fields(tag, patch);
            write_tag_atomically(&track.audio_path, before, |tmp| Ok(tag.save_to_path(tmp, WriteOptions::default())?))?;
        }
    }
    Ok(local_diffs)
}

fn set_fields(tag: &mut impl Accessor, patch: &TagPatch) {
    if let Some(ref v) = patch.title { tag.set_title(v.clone()); }
    if let Some(ref v) = patch.artist { tag.set_artist(v.clone()); }
    if let Some(ref v) = patch.album { tag.set_album(v.clone()); }
    if let Some(ref v) = patch.genre { tag.set_genre(v.clone()); }
}

/// Edits the file's own ID3v2 / MP4 `ilst` tag. lofty's generic `Tag` rebuilds those from scratch on save,
/// dropping what it cannot map (CHAP/CTOC, SYLT, GEOB, PRIV, COMM/USLT language, freeform atoms).
/// `Ok(false)` when there is no such tag yet (nothing to lose): the caller takes the generic path.
fn write_native_tag(path: &Path, patch: &TagPatch, before: (u64, SystemTime)) -> Result<bool> {
    let Some(file_type) = Probe::open(path)?.guess_file_type()?.file_type() else { return Ok(false) };
    let mut f = File::open(path)?;
    let opts = ParseOptions::new().read_properties(false);
    match file_type {
        FileType::Mpeg => save_native(MpegFile::read_from(&mut f, opts)?.id3v2_mut(), path, patch, before),
        FileType::Wav => save_native(WavFile::read_from(&mut f, opts)?.id3v2_mut(), path, patch, before),
        FileType::Aiff => save_native(AiffFile::read_from(&mut f, opts)?.id3v2_mut(), path, patch, before),
        FileType::Mp4 => save_native(Mp4File::read_from(&mut f, opts)?.ilst_mut(), path, patch, before),
        _ => Ok(false),
    }
}

fn save_native<T>(tag: Option<&mut T>, path: &Path, patch: &TagPatch, before: (u64, SystemTime)) -> Result<bool>
where
    T: Accessor + TagExt,
    anyhow::Error: From<T::Err>,
{
    let Some(tag) = tag else { return Ok(false) };
    set_fields(tag, patch);
    write_tag_atomically(path, before, |tmp| Ok(tag.save_to_path(tmp, WriteOptions::default())?))?;
    Ok(true)
}

/// Size and modification time, used to detect another app rewriting the file mid-edit.
fn file_stamp(path: &Path) -> Result<(u64, SystemTime)> {
    let m = fs::metadata(path)?;
    Ok((m.len(), m.modified()?))
}

fn write_tag_atomically(dest: &Path, before: (u64, SystemTime), save: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    // Reserve a unique name, then free it so fs::copy can clone into it (clonefile needs a new path).
    let (tmp, tmp_file) = create_exclusive_sibling(dest)?;
    drop(tmp_file);
    let _ = fs::remove_file(&tmp);
    // fs::copy uses clonefile/fcopyfile on macOS: keeps xattrs (Finder tags) and ACLs, and is a
    // near-instant copy-on-write clone on APFS instead of rewriting a 2 GB file.
    let copy_res = (|| -> Result<()> {
        fs::copy(dest, &tmp)?;
        File::open(&tmp)?.sync_all()?;
        Ok(())
    })();
    if let Err(err) = copy_res {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    if let Err(err) = save(&tmp) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    if let Ok(f) = File::open(&tmp) {
        let _ = f.sync_all();
    }
    // The temp file is created 0600; keep the original file's mode after the rename.
    if let Err(err) = fs::metadata(dest).and_then(|m| fs::set_permissions(&tmp, m.permissions())) {
        let _ = fs::remove_file(&tmp);
        return Err(err.into());
    }
    if file_stamp(dest).ok() != Some(before) {
        let _ = fs::remove_file(&tmp);
        bail!("{} changed on disk while tagging; not overwriting it", dest.display());
    }
    if let Err(err) = fs::rename(&tmp, dest) {
        let _ = fs::remove_file(&tmp);
        return Err(err.into());
    }
    Ok(())
}

fn create_exclusive_sibling(dest: &Path) -> Result<(PathBuf, File)> {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let stem = dest.file_stem().and_then(|s| s.to_str()).unwrap_or("track");
    let pid = std::process::id();
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    for _ in 0..8 {
        let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
        let mut hasher = blake3::Hasher::new();
        hasher.update(&pid.to_le_bytes());
        hasher.update(&nanos.to_le_bytes());
        hasher.update(&seq.to_le_bytes());
        hasher.update(dest.to_string_lossy().as_bytes());
        let nonce = &hasher.finalize().to_hex()[..16];
        let name = match dest.extension().and_then(|e| e.to_str()) {
            Some(ext) if !ext.is_empty() => format!(".{stem}.orbis-tmp-{nonce}.{ext}"),
            _ => format!(".{stem}.orbis-tmp-{nonce}"),
        };
        let path = dest.with_file_name(name);
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        match opts.open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    bail!("failed to allocate unique temporary sibling file")
}
