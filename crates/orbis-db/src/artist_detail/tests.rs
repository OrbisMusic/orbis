#![allow(clippy::unwrap_used)]

use crate::OrbisStore;
use orbis_types::Track;
use orbis_types::catalog_keys::artist_key;
use std::path::PathBuf;

fn track(id: &str, artist: &str, album: &str, genre: &str, cover: bool) -> Track {
    Track {
        id: id.into(),
        title: format!("T-{id}"),
        album: album.into(),
        artist: artist.into(),
        genre: genre.into(),
        duration: 60.0,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: Vec::new(),
        cover_path: cover.then(|| PathBuf::from(format!("/c/{id}.jpg"))),
        audio_path: format!("/x/{id}.flac").into(),
    }
}

fn store(tag: &str, tracks: &[Track], liked: &[&str]) -> (OrbisStore, PathBuf) {
    let dir = std::env::temp_dir().join(format!("orbis-artist-detail-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (db, s, _) = crate::testing::open(&dir, "db.sqlite");
    db.store(orbis_types::StoreWrite::UserTracks(tracks.to_vec())).unwrap();
    db.sync_display(std::sync::Arc::new(tracks.to_vec())).unwrap();
    let session = orbis_types::PersistedSession { liked: liked.iter().map(ToString::to_string).collect(), ..Default::default() };
    db.store(orbis_types::StoreWrite::Session(Box::new(session))).unwrap();
    (s, dir)
}

/// What `build_detail_page` and `artist_index_groups` gave the old page for the same tracks.
#[test]
fn artist_page_groups_albums_with_a_covered_lead() {
    let tracks = vec![
        track("x", "Other", "Other Album", "Rock", true),
        track("1", " Miles ", "Dawn", "Jazz", false),
        track("2", "Miles", "Dawn", "jazz", true),
        track("3", "miles", "Dusk", "Blues", false),
        track("4", "MILES", "", "Jazz", false),
    ];
    let (s, dir) = store("page", &tracks, &["3"]);
    let d = s.artist_detail(&artist_key("Miles")).unwrap().unwrap();
    assert_eq!((d.name.as_str(), d.track_count, d.total_secs, d.any_liked), ("Miles", 4, 240.0, true), "named by its first track, trimmed");
    assert_eq!(d.album_count, 3, "the single with no album counts as its own cluster");
    assert_eq!(d.genres, ["Jazz", "Blues"], "one per spelling, first seen first");
    assert_eq!(d.lead.id, "2", "first covered track");
    let albums: Vec<(&str, Vec<&str>, &str)> =
        d.albums.iter().map(|a| (a.key.as_str(), a.ids.iter().map(String::as_str).collect(), a.lead.id.as_str())).collect();
    assert_eq!(albums.len(), 2, "singles are not albums");
    assert_eq!((albums[0].1.as_slice(), albums[0].2), (["1", "2"].as_slice(), "2"));
    assert_eq!((albums[1].1.as_slice(), albums[1].2), (["3"].as_slice(), "3"));
    assert!(s.artist_detail("nobody").unwrap().is_none());
    assert_eq!(&*d.ids, ["1", "2", "3", "4"]);
    assert_eq!(s.artists_present(&["miles".into(), "nobody".into(), "other".into()]).unwrap().len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}
