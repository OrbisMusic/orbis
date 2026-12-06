use super::*;
use orbis_types::Track;
use orbis_types::artist_view::{ArtistQuery, ArtistSort};
use orbis_types::library_query::{AlbumQuery, AlbumSort, LibraryQuery, Listing, QuerySort};

fn mk(id: &str, album: &str, artist: &str) -> Track {
    mk_full(id, &format!("Title {id}"), album, artist, "Jazz", "FLAC")
}

fn mk_full(id: &str, title: &str, album: &str, artist: &str, genre: &str, format: &str) -> Track {
    Track {
        id: id.into(),
        title: title.into(),
        album: album.into(),
        artist: artist.into(),
        genre: genre.into(),
        duration: 60.0,
        sample_rate: 44_100,
        bit_depth: 16,
        format: format.into(),
        is_lossy: format == "MP3",
        is_dsd: false,
        wave: Vec::new(),
        cover_path: None,
        audio_path: format!("/m/{id}.flac").into(),
    }
}

#[test]
fn albums_by_title_and_by_artist_index_buckets_and_respects_filters() {
    let dir = std::env::temp_dir().join(format!("orbis-alpha-albums-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (db, _store, raw) = crate::testing::open(&dir, "db.sqlite");
    let tracks = vec![mk("t1", "2001", "Zebra"), mk("t2", "Astral", "Maelstrom"), mk("t3", "Bravo", "Astrid"), mk("t4", "Blue", "100 Monkeys")];
    db.store(orbis_types::StoreWrite::UserTracks(tracks.clone())).unwrap();
    db.sync_display(std::sync::Arc::new(tracks)).unwrap();

    let by_title = alpha_index(&raw, &AlphaTarget::Albums(AlbumQuery { sort: AlbumSort::ByTitle, ..Default::default() })).unwrap();
    assert_eq!(by_title.offsets[0], Some(0));
    assert_eq!(by_title.offsets[1], Some(1));
    assert_eq!(by_title.offsets[2], Some(2));
    assert_eq!(by_title.offsets[3], None);

    let by_artist = alpha_index(&raw, &AlphaTarget::Albums(AlbumQuery { sort: AlbumSort::ByArtist, ..Default::default() })).unwrap();
    assert_eq!(by_artist.offsets[0], Some(0));
    assert_eq!(by_artist.offsets[1], Some(1));
    assert_eq!(by_artist.offsets[13], Some(2));
    assert_eq!(by_artist.offsets[26], Some(3));

    let filtered = alpha_index(&raw, &AlphaTarget::Albums(AlbumQuery { sort: AlbumSort::ByTitle, query: "bravo".into(), ..Default::default() })).unwrap();
    assert_eq!(filtered.offsets[2], Some(0));
    assert_eq!(filtered.offsets[0], None);
    assert_eq!(filtered.offsets[1], None);

    drop(raw);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn artists_by_name_index_buckets_and_non_alpha_returns_empty() {
    let dir = std::env::temp_dir().join(format!("orbis-alpha-artists-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (db, _store, raw) = crate::testing::open(&dir, "db.sqlite");
    let tracks = vec![mk("t1", "Al1", "99ers"), mk("t2", "Al2", "Bjork"), mk("t3", "Al3", "miles davis")];
    db.store(orbis_types::StoreWrite::UserTracks(tracks.clone())).unwrap();
    db.sync_display(std::sync::Arc::new(tracks)).unwrap();

    let idx = alpha_index(&raw, &AlphaTarget::Artists(ArtistQuery { sort: ArtistSort::ByName, ..Default::default() })).unwrap();
    assert_eq!(idx.offsets[0], Some(0));
    assert_eq!(idx.offsets[2], Some(1));
    assert_eq!(idx.offsets[13], Some(2));

    let non_alpha = alpha_index(&raw, &AlphaTarget::Artists(ArtistQuery { sort: ArtistSort::ByAlbums, ..Default::default() })).unwrap();
    assert_eq!(non_alpha, AlphaIndex::default());

    drop(raw);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tracks_alpha_index_covers_all_alpha_sorts_directions_and_filters() {
    let dir = std::env::temp_dir().join(format!("orbis-alpha-tracks-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (db, _store, raw) = crate::testing::open(&dir, "db.sqlite");
    let tracks = vec![
        mk_full("t1", "99 Balloons", "Zebra", "Miles", "Ambient", "WAV"),
        mk_full("t2", "Astral", "Bravo", "Bjork", "Jazz", "FLAC"),
        mk_full("t3", "Zulu", "Alpha", "100 gecs", "Electronic", "MP3"),
    ];
    db.store(orbis_types::StoreWrite::UserTracks(tracks.clone())).unwrap();
    db.sync_display(std::sync::Arc::new(tracks)).unwrap();

    let title_asc = alpha_index(&raw, &AlphaTarget::Tracks(LibraryQuery { sort: QuerySort::Title, asc: true, ..Default::default() })).unwrap();
    assert_eq!(title_asc.offsets[0], Some(0)); // 99 Balloons
    assert_eq!(title_asc.offsets[1], Some(1)); // Astral
    assert_eq!(title_asc.offsets[26], Some(2)); // Zulu

    let title_desc = alpha_index(&raw, &AlphaTarget::Tracks(LibraryQuery { sort: QuerySort::Title, asc: false, ..Default::default() })).unwrap();
    assert_eq!(title_desc.offsets[26], Some(0)); // Zulu
    assert_eq!(title_desc.offsets[1], Some(1)); // Astral
    assert_eq!(title_desc.offsets[0], Some(2)); // 99 Balloons

    let artist_asc = alpha_index(&raw, &AlphaTarget::Tracks(LibraryQuery { sort: QuerySort::Artist, asc: true, ..Default::default() })).unwrap();
    assert_eq!(artist_asc.offsets[0], Some(0)); // 100 gecs
    assert_eq!(artist_asc.offsets[2], Some(1)); // Bjork
    assert_eq!(artist_asc.offsets[13], Some(2)); // Miles

    let album_asc = alpha_index(&raw, &AlphaTarget::Tracks(LibraryQuery { sort: QuerySort::Album, asc: true, ..Default::default() })).unwrap();
    assert_eq!(album_asc.offsets[1], Some(0)); // Alpha
    assert_eq!(album_asc.offsets[2], Some(1)); // Bravo
    assert_eq!(album_asc.offsets[26], Some(2)); // Zebra

    let genre_asc = alpha_index(&raw, &AlphaTarget::Tracks(LibraryQuery { sort: QuerySort::Genre, asc: true, ..Default::default() })).unwrap();
    assert_eq!(genre_asc.offsets[1], Some(0)); // Ambient
    assert_eq!(genre_asc.offsets[5], Some(1)); // Electronic
    assert_eq!(genre_asc.offsets[10], Some(2)); // Jazz

    let fmt_asc = alpha_index(&raw, &AlphaTarget::Tracks(LibraryQuery { sort: QuerySort::Format, asc: true, ..Default::default() })).unwrap();
    assert_eq!(fmt_asc.offsets[6], Some(0)); // FLAC
    assert_eq!(fmt_asc.offsets[13], Some(1)); // MP3
    assert_eq!(fmt_asc.offsets[23], Some(2)); // WAV

    let filtered =
        alpha_index(&raw, &AlphaTarget::Tracks(LibraryQuery { sort: QuerySort::Title, asc: true, focus_genre: Some("jazz".into()), ..Default::default() }))
            .unwrap();
    assert_eq!(filtered.offsets[1], Some(0));
    assert_eq!(filtered.offsets[0], None);
    assert_eq!(filtered.offsets[26], None);

    let non_alpha = alpha_index(&raw, &AlphaTarget::Tracks(LibraryQuery { sort: QuerySort::Duration, ..Default::default() })).unwrap();
    assert_eq!(non_alpha, AlphaIndex::default());

    drop(raw);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn non_ascii_names_sorting_after_z_do_not_hijack_hash_bucket() {
    let dir = std::env::temp_dir().join(format!("orbis-alpha-unicode-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (db, _store, raw) = crate::testing::open(&dir, "db.sqlite");
    let tracks = vec![mk_full("t1", "Astral", "Al", "Ar", "Jazz", "FLAC"), mk_full("t2", "Đen Vâu", "Al", "Ar", "Jazz", "FLAC")];
    db.store(orbis_types::StoreWrite::UserTracks(tracks.clone())).unwrap();
    db.sync_display(std::sync::Arc::new(tracks)).unwrap();

    let idx = alpha_index(&raw, &AlphaTarget::Tracks(LibraryQuery { sort: QuerySort::Title, asc: true, ..Default::default() })).unwrap();
    assert_eq!(idx.offsets[0], None);
    assert_eq!(idx.offsets[1], Some(0));

    drop(raw);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn alpha_index_query_plans_use_indexes_without_unexpected_scans() {
    let dir = std::env::temp_dir().join(format!("orbis-alpha-plan-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (db, _store, raw) = crate::testing::open(&dir, "db.sqlite");
    let tracks: Vec<Track> = (0..400).map(|i| mk(&format!("t{i}"), &format!("Album {}", i % 37), &format!("Artist {}", i % 11))).collect();
    db.store(orbis_types::StoreWrite::UserTracks(tracks.clone())).unwrap();
    db.sync_display(std::sync::Arc::new(tracks)).unwrap();
    raw.execute_batch("ANALYZE").unwrap();

    for sort in [QuerySort::Title, QuerySort::Artist, QuerySort::Album, QuerySort::Genre, QuerySort::Format] {
        for asc in [true, false] {
            let q = LibraryQuery { sort, asc, ..Default::default() };
            let expr = alpha_expr(&AlphaTarget::Tracks(q.clone())).unwrap();
            let ord = Order::of(&Listing::Tracks(q));
            for sql in ord.statements(&format!("alpha_bucket_idx({expr})")) {
                let mut stmt = raw.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
                let mut rows = stmt.raw_query();
                let mut saw_cover = false;
                while let Some(row) = rows.next().unwrap() {
                    let detail: String = row.get(3).unwrap();
                    assert!(!detail.contains("TEMP B-TREE"), "{sort:?} asc={asc}: {detail}\n{sql}");
                    if detail.contains("COVERING INDEX idx_list_") {
                        saw_cover = true;
                    }
                }
                assert!(saw_cover, "{sort:?} asc={asc} missed covering index:\n{sql}");
            }
        }
    }

    drop(raw);
    let _ = std::fs::remove_dir_all(&dir);
}
