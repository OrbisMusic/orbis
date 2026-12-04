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
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        fill_missing_tags_inner(path, req);
    }));
}

fn fill_missing_tags_inner(path: &Path, req: &DownloadRequest) {
    // Content sniffing, so `.orbis-dl-part` files (no audio extension) can be tagged before placement.
    let Ok(mut tagged) = Probe::open(path).and_then(|p| Ok(p.guess_file_type()?)).and_then(Probe::read) else { return };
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::fill_missing_tags;
    use crate::downloader::DownloadRequest;
    use crate::types::{AudioFormat, OnlineLicense};
    use lofty::config::WriteOptions;
    use lofty::file::TaggedFileExt;
    use lofty::probe::Probe;
    use lofty::tag::{Accessor, Tag, TagExt};

    fn silent_wav() -> Vec<u8> {
        let data_bytes: u32 = 4_000;
        let mut b = Vec::with_capacity(44 + data_bytes as usize);
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16_u32.to_le_bytes());
        b.extend_from_slice(&1_u16.to_le_bytes());
        b.extend_from_slice(&2_u16.to_le_bytes());
        b.extend_from_slice(&44_100_u32.to_le_bytes());
        b.extend_from_slice(&(44_100_u32 * 4).to_le_bytes());
        b.extend_from_slice(&4_u16.to_le_bytes());
        b.extend_from_slice(&16_u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&data_bytes.to_le_bytes());
        b.resize(44 + data_bytes as usize, 0);
        b
    }

    #[test]
    fn fill_missing_tags_writes_empty_fields_without_overwriting_existing() {
        let path = std::env::temp_dir().join(format!("orbis-tag-test-{}.wav", std::process::id()));
        std::fs::write(&path, silent_wav()).unwrap();

        let tagged = Probe::open(&path).unwrap().read().unwrap();
        let mut init_tag = Tag::new(tagged.primary_tag_type());
        init_tag.set_title("Studio Master Title".into());
        init_tag.save_to_path(&path, WriteOptions::default()).unwrap();
        drop(tagged);

        let req = DownloadRequest {
            title: "Fallback Title".into(),
            artist: "Bach".into(),
            album: "Goldberg".into(),
            genre: "Classical".into(),
            track_num: Some(1),
            format: AudioFormat::Wav,
            download_url: "https://archive.org/download/x/a.wav".into(),
            cover_url: None,
            license: OnlineLicense { label: "CC0".into(), url: None, attribution: Some("Musopen".into()) },
            source_label: "Internet Archive".into(),
        };
        fill_missing_tags(&path, &req);

        let reread = Probe::open(&path).unwrap().read().unwrap();
        let tag = reread.primary_tag().expect("tag persisted");
        assert_eq!(tag.title().as_deref(), Some("Studio Master Title"));
        assert_eq!(tag.artist().as_deref(), Some("Bach"));
        assert_eq!(tag.album().as_deref(), Some("Goldberg"));
        assert_eq!(tag.comment().as_deref(), Some("Internet Archive · CC0 (Musopen)"));
        let _ = std::fs::remove_file(&path);
    }
}
