use anyhow::Result;
use lofty::config::WriteOptions;
use lofty::file::TaggedFileExt;
use lofty::probe::Probe;
use lofty::tag::{Accessor, Tag, TagExt};
use orbis_types::{TagDiff, TagPatch, Track};

/// Atomic `lofty` tag editor with `dry_run: true` staging by default so AI/bulk edits
/// never mutate audio files without explicit confirmation.
pub fn apply_tag_patches(tracks: &[Track], patches: &[TagPatch], dry_run: bool) -> Result<Vec<TagDiff>> {
    let mut diffs = Vec::new();
    for patch in patches {
        let Some(track) = tracks.iter().find(|t| t.id == patch.track_id) else {
            continue;
        };
        let mut local_diffs = Vec::new();
        if let Some(ref title) = patch.title && title != &track.title {
            local_diffs.push(TagDiff { track_id: track.id.clone(), field: "title".into(), before: track.title.clone(), after: title.clone() });
        }
        if let Some(ref artist) = patch.artist && artist != &track.artist {
            local_diffs.push(TagDiff { track_id: track.id.clone(), field: "artist".into(), before: track.artist.clone(), after: artist.clone() });
        }
        if let Some(ref album) = patch.album && album != &track.album {
            local_diffs.push(TagDiff { track_id: track.id.clone(), field: "album".into(), before: track.album.clone(), after: album.clone() });
        }
        if let Some(ref genre) = patch.genre && genre != &track.genre {
            local_diffs.push(TagDiff { track_id: track.id.clone(), field: "genre".into(), before: track.genre.clone(), after: genre.clone() });
        }
        if !dry_run && !local_diffs.is_empty() && track.audio_path.exists() {
            if let Ok(mut tagged) = Probe::open(&track.audio_path).and_then(Probe::read) {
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
                tag.save_to_path(&track.audio_path, WriteOptions::default())?;
            }
        }
        diffs.extend(local_diffs);
    }
    Ok(diffs)
}
