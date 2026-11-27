use anyhow::{Result, bail};
use lofty::config::WriteOptions;
use lofty::file::TaggedFileExt;
use lofty::probe::Probe;
use lofty::tag::{Accessor, Tag, TagExt};
use orbis_types::{TagDiff, TagPatch, Track};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Atomic `lofty` tag editor with `dry_run: true` staging by default so AI/bulk edits
/// never mutate audio files without explicit confirmation.
pub fn apply_tag_patches(tracks: &[Track], patches: &[TagPatch], dry_run: bool) -> Result<Vec<TagDiff>> {
    let mut diffs = Vec::new();
    for patch in patches {
        let Some(track) = tracks.iter().find(|t| t.id == patch.track_id) else {
            continue;
        };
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
            let mut tagged = Probe::open(&track.audio_path)?.read()?;
            let tag_type = tagged.primary_tag_type();
            let tag = match tagged.primary_tag_mut() {
                Some(t) => t,
                None => {
                    tagged.insert_tag(Tag::new(tag_type));
                    tagged.primary_tag_mut().expect("inserted tag")
                }
            };
            if let Some(ref v) = patch.title { tag.set_title(v.clone()); }
            if let Some(ref v) = patch.artist { tag.set_artist(v.clone()); }
            if let Some(ref v) = patch.album { tag.set_album(v.clone()); }
            if let Some(ref v) = patch.genre { tag.set_genre(v.clone()); }
            write_tag_atomically(&track.audio_path, tag)?;
        }
        diffs.extend(local_diffs);
    }
    Ok(diffs)
}

fn write_tag_atomically(dest: &Path, tag: &Tag) -> Result<()> {
    let (tmp, mut tmp_file) = create_exclusive_sibling(dest)?;
    let copy_res = (|| -> Result<()> {
        let mut src = File::open(dest)?;
        io::copy(&mut src, &mut tmp_file)?;
        tmp_file.sync_all()?;
        Ok(())
    })();
    drop(tmp_file);
    if let Err(err) = copy_res {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    if let Err(err) = tag.save_to_path(&tmp, WriteOptions::default()) {
        let _ = fs::remove_file(&tmp);
        return Err(err.into());
    }
    if let Ok(f) = File::open(&tmp) {
        let _ = f.sync_all();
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
