use anyhow::{Result, bail};
use lofty::config::WriteOptions;
use lofty::file::TaggedFileExt;
use lofty::probe::Probe;
use lofty::tag::{Accessor, Tag, TagExt};
use orbis_types::{TagDiff, TagPatch, Track};
use std::fs;
use std::path::{Path, PathBuf};

/// Atomic `lofty` tag editor with `dry_run: true` staging by default so AI/bulk edits
/// never mutate audio files without explicit confirmation.
pub fn apply_tag_patches(
    tracks: &[Track],
    patches: &[TagPatch],
    dry_run: bool,
) -> Result<Vec<TagDiff>> {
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
            if !track.audio_path.exists() {
                bail!("audio file does not exist: {}", track.audio_path.display());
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
            if let Some(ref v) = patch.title {
                tag.set_title(v.clone());
            }
            if let Some(ref v) = patch.artist {
                tag.set_artist(v.clone());
            }
            if let Some(ref v) = patch.album {
                tag.set_album(v.clone());
            }
            if let Some(ref v) = patch.genre {
                tag.set_genre(v.clone());
            }
            write_tag_atomically(&track.audio_path, tag)?;
        }
        diffs.extend(local_diffs);
    }
    Ok(diffs)
}

fn write_tag_atomically(dest: &Path, tag: &Tag) -> Result<()> {
    let tmp = temp_sibling_path(dest);
    fs::copy(dest, &tmp)?;
    if let Err(err) = tag.save_to_path(&tmp, WriteOptions::default()) {
        let _ = fs::remove_file(&tmp);
        return Err(err.into());
    }
    if let Err(err) = fs::rename(&tmp, dest) {
        let _ = fs::remove_file(&tmp);
        return Err(err.into());
    }
    Ok(())
}

fn temp_sibling_path(dest: &Path) -> PathBuf {
    let stem = dest.file_stem().and_then(|s| s.to_str()).unwrap_or("track");
    let pid = std::process::id();
    let name = match dest.extension().and_then(|e| e.to_str()) {
        Some(ext) if !ext.is_empty() => format!(".{stem}.orbis-tmp-{pid}.{ext}"),
        _ => format!(".{stem}.orbis-tmp-{pid}"),
    };
    dest.with_file_name(name)
}
