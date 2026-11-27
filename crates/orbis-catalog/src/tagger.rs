//! Best-effort `lofty` metadata tag enrichment for downloaded open-licensed tracks.

use crate::downloader::DownloadRequest;
use lofty::config::WriteOptions;
use lofty::file::TaggedFileExt;
use lofty::probe::Probe;
use lofty::tag::{Accessor, Tag, TagExt};
use std::path::Path;

/// Fills missing or empty title, artist, album, genre, and license-attribution comment tags
/// while preserving any studio tags already embedded in the downloaded file.
pub fn fill_missing_tags(path: &Path, req: &DownloadRequest) {
    let Ok(mut tagged) = Probe::open(path).and_then(Probe::read) else { return };
    let tag_type = tagged.primary_tag_type();
    let tag = match tagged.primary_tag_mut() {
        Some(t) => t,
        None => {
            tagged.insert_tag(Tag::new(tag_type));
            let Some(t) = tagged.primary_tag_mut() else { return };
            t
        }
    };
    let mut changed = false;
    if tag.title().as_deref().map(str::trim).unwrap_or("").is_empty() && !req.title.trim().is_empty() {
        tag.set_title(req.title.trim().to_string());
        changed = true;
    }
    if tag.artist().as_deref().map(str::trim).unwrap_or("").is_empty() && !req.artist.trim().is_empty() {
        tag.set_artist(req.artist.trim().to_string());
        changed = true;
    }
    if tag.album().as_deref().map(str::trim).unwrap_or("").is_empty() && !req.album.trim().is_empty() {
        tag.set_album(req.album.trim().to_string());
        changed = true;
    }
    if tag.genre().as_deref().map(str::trim).unwrap_or("").is_empty() && !req.genre.trim().is_empty() {
        tag.set_genre(req.genre.trim().to_string());
        changed = true;
    }
    if tag.comment().as_deref().map(str::trim).unwrap_or("").is_empty() {
        let note = match req.license.attribution.as_deref() {
            Some(attr) if !attr.trim().is_empty() => format!("{} · {} ({attr})", req.source_label, req.license.label),
            _ => format!("{} · {}", req.source_label, req.license.label),
        };
        tag.set_comment(note);
        changed = true;
    }
    if changed {
        let _ = tag.save_to_path(path, WriteOptions::default());
    }
}
