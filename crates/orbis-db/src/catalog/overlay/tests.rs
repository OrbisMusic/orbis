use super::apply_online_overlay;
use orbis_types::catalog_keys::{Renames, artist_key};
use orbis_types::{AlbumMetadata, ArtistMetadata, OnlineTrackInfo, Track, TrackMetadata};
use std::collections::HashMap;
use std::path::PathBuf;

fn track(id: &str, title: &str, cover: Option<PathBuf>) -> Track {
    Track {
        id: id.into(),
        title: title.into(),
        album: "Kind of Blue".into(),
        artist: "Miles Davis".into(),
        genre: String::new(),
        duration: 1.0,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: vec![],
        cover_path: cover,
        audio_path: PathBuf::new(),
    }
}

#[test]
fn overlay_sets_canonical_titles_and_fills_only_missing_covers() {
    let dir = std::env::temp_dir().join(format!("orbis-overlay-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (online_cover, own_cover) = (dir.join("online.jpg"), dir.join("own.jpg"));
    std::fs::write(&online_cover, b"x").unwrap();
    std::fs::write(&own_cover, b"x").unwrap();

    let mut tracks = vec![track("a", "Track 01", None), track("b", "blue in green", Some(own_cover.clone())), track("c", "Flamenco", None)];
    let ck = tracks[0].cluster_key();
    let album = AlbumMetadata {
        cluster_key: ck.clone(),
        cover_path: Some(online_cover.to_string_lossy().into()),
        online_tracks: vec![OnlineTrackInfo { track_id: "a".into(), title: "So What".into(), ..Default::default() }],
        ..Default::default()
    };
    let tm = TrackMetadata { track_id: "b".into(), canonical_title: Some("Blue in Green".into()), ..Default::default() };
    let albums = HashMap::from([(ck, album)]);
    let metas = HashMap::from([("b".to_string(), tm)]);

    let none = HashMap::new();
    assert!(apply_online_overlay(&mut tracks, &albums, &metas, &none, &mut Renames::default()));
    assert_eq!(tracks[0].title, "So What", "album tracklist gives the canonical title");
    assert_eq!(tracks[1].title, "Blue in Green", "track metadata gives the canonical title");
    assert_eq!(tracks[2].title, "Flamenco", "unmatched track keeps its own title");
    assert_eq!(tracks[0].cover_path.as_ref(), Some(&online_cover));
    assert_eq!(tracks[1].cover_path.as_ref(), Some(&own_cover), "never replaces the user's own cover");
    assert!(!apply_online_overlay(&mut tracks, &albums, &metas, &none, &mut Renames::default()), "second pass changes nothing");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn file_numbers_beat_another_pressing_and_placeholder_titles_take_the_official_one() {
    // Real case: a 12-track CD rip named "NN - Title.wav"; the catalog matched a 10-track pressing in another order.
    let file = |id: &str, stem: &str| {
        let mut t = track(id, stem, None);
        t.audio_path = PathBuf::from(format!("/m/[2004] Giac Mo Co That/{stem}.wav"));
        t
    };
    let mut tracks =
        vec![file("q", "08 - Quen Mot Cuoc Tinh"), file("t", "03 - Tim Em La Cua Anh"), file("g", "01 - Giac Mo Co That"), file("c", "02 - Trang Chieu")];
    tracks[2].title = "Giấc Mơ Có Thật".into();
    let ck = tracks[0].cluster_key();
    let online = |id: &str, title: &str, n| OnlineTrackInfo { track_id: id.into(), title: title.into(), track_number: Some(n), ..Default::default() };
    let album = AlbumMetadata {
        online_tracks: vec![online("q", "Quên Một Cuộc Tình", 5), online("c", "Trăng Chiều", 9), online("g", "Giấc Mơ Có Thật", 2)],
        ..Default::default()
    };
    let ai_title = ("t".to_string(), TrackMetadata { track_id: "t".into(), canonical_title: Some("Tìm Em Là Của Anh".into()), ..Default::default() });
    let albums = HashMap::from([(ck, album)]);
    let metas = HashMap::from([ai_title]);
    let none = HashMap::new();
    assert!(apply_online_overlay(&mut tracks, &albums, &metas, &none, &mut Renames::default()));
    let got: Vec<&str> = tracks.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(got, ["Giấc Mơ Có Thật", "Trăng Chiều", "Tìm Em Là Của Anh", "Quên Một Cuộc Tình"]);
}

#[test]
fn two_disc_folders_and_apple_disc_names_do_not_interleave() {
    let at = |id: &str, path: &str| {
        let mut t = track(id, id, None);
        t.audio_path = PathBuf::from(path);
        t
    };
    let mut tracks = vec![
        at("b1", "/m/Album/CD2/01 - x.flac"),
        at("a2", "/m/Album/CD1/02 - y.flac"),
        at("b2", "/m/Album/CD2/02 - z.flac"),
        at("a1", "/m/Album/CD1/01 - w.flac"),
    ];
    apply_online_overlay(&mut tracks, &HashMap::new(), &HashMap::new(), &HashMap::new(), &mut Renames::default());
    let ids: Vec<&str> = tracks.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["a1", "a2", "b1", "b2"]);

    let mut apple = vec![at("d2t1", "/m/A/2-01 x.m4a"), at("d1t2", "/m/A/1-02 y.m4a"), at("d1t1", "/m/A/1-01 z.m4a")];
    apply_online_overlay(&mut apple, &HashMap::new(), &HashMap::new(), &HashMap::new(), &mut Renames::default());
    let ids: Vec<&str> = apple.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["d1t1", "d1t2", "d2t1"]);
}

#[test]
fn album_tracks_follow_release_order_without_leaving_their_slots() {
    let mut tracks =
        vec![track("c", "C", None), track("x", "Other album", None), track("u", "Unnumbered", None), track("a", "A", None), track("b", "B", None)];
    tracks[1].album = "Elsewhere".into();
    let ck = tracks[0].cluster_key();
    let num = |id: &str, n| (id.to_string(), TrackMetadata { track_id: id.into(), track_number: Some(n), ..Default::default() });
    // "u" is numbered on another release (a compilation hit): that number must not move it.
    let compilation =
        ("u".to_string(), TrackMetadata { track_id: "u".into(), track_number: Some(1), canonical_album: Some("Greatest Hits".into()), ..Default::default() });
    let metas = HashMap::from([num("c", 3), num("a", 1), compilation]);
    // "b" has no track metadata: its number comes from the album tracklist.
    let album = AlbumMetadata {
        tracklist: vec![OnlineTrackInfo { track_id: "b".into(), title: "B".into(), track_number: Some(2), ..Default::default() }],
        ..Default::default()
    };
    let albums = HashMap::from([(ck, album)]);
    let none = HashMap::new();
    assert!(apply_online_overlay(&mut tracks, &albums, &metas, &none, &mut Renames::default()));
    let ids: Vec<&str> = tracks.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["a", "x", "b", "c", "u"], "other album keeps its slot, unnumbered goes last");
    assert!(!apply_online_overlay(&mut tracks, &albums, &metas, &none, &mut Renames::default()), "idempotent");
}

#[test]
fn verified_names_rename_album_and_artist_and_report_moved_keys() {
    let mut tracks = vec![track("a", "Viva!", None), track("b", "Other", None)];
    for t in &mut tracks {
        t.artist = "BONDshineOficial".into();
        t.album = "Local Library".into();
    }
    let old_ck = tracks[0].cluster_key();
    // Only track "a" is on the verified tracklist, so only it moves to the real album.
    let album = AlbumMetadata {
        cluster_key: old_ck.clone(),
        canonical_title: Some("Born".into()),
        online_tracks: vec![OnlineTrackInfo { track_id: "a".into(), title: "Viva!".into(), ..Default::default() }],
        ..Default::default()
    };
    let alias = ArtistMetadata { artist_key: "bondshineoficial".into(), canonical_name: Some("Bond".into()), ..Default::default() };
    let (albums, artists) = (HashMap::from([(old_ck.clone(), album)]), HashMap::from([("bondshineoficial".to_string(), alias)]));
    let mut r = Renames::default();
    assert!(apply_online_overlay(&mut tracks, &albums, &HashMap::new(), &artists, &mut r));
    assert_eq!((tracks[0].artist.as_str(), tracks[0].album.as_str()), ("Bond", "Born"));
    assert_eq!(tracks[1].album, "Local Library", "unmatched track keeps its album");
    assert!(r.albums.iter().any(|m| m.old == old_ck && m.new == tracks[0].cluster_key() && m.title == "Born"));
    assert!(r.artists.iter().any(|m| m.old == "bondshineoficial" && m.new == "bond"));
    assert!(!apply_online_overlay(&mut tracks, &albums, &HashMap::new(), &artists, &mut Renames::default()), "idempotent");

    // A real album tag is kept even when the catalog hit names a compilation.
    let mut tagged = vec![track("c", "Viva!", None)];
    tagged[0].album = "Born".into();
    let tm = TrackMetadata { track_id: "c".into(), canonical_album: Some("Explosive: The Best of Bond".into()), ..Default::default() };
    apply_online_overlay(&mut tagged, &HashMap::new(), &HashMap::from([("c".to_string(), tm)]), &HashMap::new(), &mut Renames::default());
    assert_eq!(tagged[0].album, "Born");
}

#[test]
fn real_tags_win_over_catalog() {
    let mut tracks = vec![track("a", "Freddie Freeloader", None)];
    tracks[0].audio_path = PathBuf::from("/m/02 freddie.flac");
    let tm = TrackMetadata { track_id: "a".into(), canonical_title: Some("Freddie Freeloader (2009 Remaster)".into()), ..Default::default() };
    let alias = ArtistMetadata { artist_key: "miles davis".into(), canonical_name: Some("Miles Davis Sextet".into()), ..Default::default() };
    let (metas, artists) = (HashMap::from([("a".to_string(), tm)]), HashMap::from([(artist_key("Miles Davis"), alias)]));
    assert!(!apply_online_overlay(&mut tracks, &HashMap::new(), &metas, &artists, &mut Renames::default()));
    assert_eq!((tracks[0].title.as_str(), tracks[0].artist.as_str()), ("Freddie Freeloader", "Miles Davis"));

    // A title that is just the file name is a placeholder, so the catalog may fill it.
    tracks[0].title = "02 Freddie".into();
    assert!(apply_online_overlay(&mut tracks, &HashMap::new(), &metas, &HashMap::new(), &mut Renames::default()));
    assert_eq!(tracks[0].title, "Freddie Freeloader (2009 Remaster)");
}
