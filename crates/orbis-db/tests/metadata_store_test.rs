#![allow(clippy::unwrap_used)]
use orbis_db::{OrbisDb, OrbisStore};
use orbis_types::{AlbumMetadata, StoreWrite, TrackMetadata};

#[test]
fn persists_and_reloads_rich_album_and_track_metadata() {
    let dir = std::env::temp_dir().join(format!("orbis-meta-db-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db_path = dir.join("orbis.sqlite");

    let db = OrbisDb::open(&db_path).expect("open writer");
    let store = OrbisStore::open(&db_path, dir.clone()).expect("open store");
    let album = AlbumMetadata {
        cluster_key: "astervale::solaris".into(),
        album_title: "Solaris".into(),
        artist: "Aster Vale".into(),
        record_label: Some("Horizon Tapes".into()),
        review_summary: "Warm analog electronics.".into(),
        generated_by: "Test".into(),
        ..Default::default()
    };
    let track = TrackMetadata {
        track_id: "tr-sol-1".into(),
        title: "Eventide".into(),
        artist: "Aster Vale".into(),
        album: "Solaris".into(),
        bpm: Some(112.0),
        musical_key: Some("C minor".into()),
        lyrics_lrc: Some("[00:02.00] Beneath the amber dusk\n[00:06.50] Signals drift across the dunes\n".into()),
        lyrics_source: Some("LRCLIB Synced".into()),
        generated_by: "Test".into(),
        ..Default::default()
    };

    db.store(StoreWrite::AlbumMetadata(album.clone())).expect("save album meta");
    db.store(StoreWrite::TrackMetadata(track.clone())).expect("save track meta");

    let albums = store.load_all_album_metadata();
    let tracks = store.load_track_metadata(&["tr-sol-1".into(), "absent".into()]);
    assert_eq!(tracks.len(), 1);
    assert_eq!(albums.get("astervale::solaris"), Some(&album));
    assert_eq!(tracks.get("tr-sol-1"), Some(&track));

    let _ = std::fs::remove_dir_all(&dir);
}
