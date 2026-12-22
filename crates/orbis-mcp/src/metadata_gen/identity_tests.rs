use super::*;
use orbis_types::{PinnedRelease, TagFacts};

const A: &str = "f5093c06-23e3-404f-aeaa-40f72885ee3a";
const B: &str = "0b6b4ba0-d36f-47bd-b4ea-6a5b91842d29";

fn facts(v: Vec<Option<&str>>) -> HashMap<String, TagFacts> {
    v.into_iter().enumerate().map(|(i, r)| (i.to_string(), TagFacts { mb_release: r.map(str::to_string), ..Default::default() })).collect()
}

fn keys() -> crate::keychain::AcoustIdKeys {
    crate::keychain::AcoustIdKeys { app: "a".into(), user: "u".into() }
}

#[test]
fn majority_release_needs_strict_majority() {
    assert_eq!(majority_release(&facts(vec![Some(A), Some(A), Some(B)])).as_deref(), Some(A));
    assert_eq!(majority_release(&facts(vec![Some(A), Some(B)])), None, "a tie is not exact");
    assert_eq!(majority_release(&facts(vec![Some(A), None, None])).as_deref(), Some(A), "untagged tracks do not vote");
    assert_eq!(majority_release(&facts(vec![None])), None);
}

#[test]
fn a_pin_is_the_only_rung_so_a_dead_pin_never_falls_back_to_text() {
    let pinned = AlbumIdentity {
        pinned: Some(PinnedRelease { source: "musicbrainz".into(), id: A.into() }),
        acoustid_keys: Some(keys()),
        facts: facts(vec![Some(B)]),
        year: None,
    };
    assert_eq!(rungs(&pinned), vec![Rung::Pinned(PinnedRelease { source: "musicbrainz".into(), id: A.into() })]);
    let tagged = AlbumIdentity { pinned: None, acoustid_keys: Some(keys()), facts: facts(vec![Some(B), Some(B)]), year: None };
    assert_eq!(rungs(&tagged), vec![Rung::TagMbid(B.into()), Rung::Fingerprint, Rung::Text]);
    let bare = AlbumIdentity::default();
    assert_eq!(rungs(&bare), vec![Rung::Text], "no key: no fingerprint request");
}

#[test]
fn tracks_follow_a_confident_album_match_only() {
    let mut album = AlbumMetadata {
        canonical_title: Some("Kind of Blue".into()),
        online_source: Some("MusicBrainz".into()),
        match_confidence: Some(MatchConfidence::Exact),
        musicbrainz_release_id: Some(A.into()),
        online_tracks: vec![OnlineTrackInfo {
            track_id: "t2".into(),
            title: "Freddie Freeloader".into(),
            track_number: Some(2),
            disc_number: Some(1),
            isrc: Some("USSM15900114".into()),
        }],
        ..Default::default()
    };
    let (ot, rel, conf) = album_track_match(&album, "t2").expect("matched track");
    assert_eq!((ot.title.as_str(), ot.track_number, ot.isrc.as_deref()), ("Freddie Freeloader", Some(2), Some("USSM15900114")));
    assert_eq!((rel.album_title.as_str(), rel.source, rel.mb_release_id.as_deref()), ("Kind of Blue", "MusicBrainz", Some(A)));
    assert_eq!(conf, MatchConfidence::Exact);
    assert!(album_track_match(&album, "t9").is_none(), "track not on the matched tracklist");
    album.match_confidence = Some(MatchConfidence::Text);
    assert!(album_track_match(&album, "t2").is_none(), "a text match is not strong enough to bind its tracks");
}

#[test]
fn sources_follow_trust_order() {
    let mut a = AlbumMetadata { record_label: Some("AI Label".into()), awards: vec!["Grammy".into()], review_summary: "Great.".into(), ..Default::default() };
    stamp_ai_album(&mut a);
    assert_eq!(a.source_of("review_summary"), None, "prose is not a fact field");
    let rel = OnlineRelease { source: "MusicBrainz", label: Some("Columbia".into()), ..Default::default() };
    apply_release(&mut a, &rel, None, &[]);
    assert_eq!((a.record_label.as_deref(), a.source_of("record_label")), (Some("Columbia"), Some("musicbrainz")));
    assert_eq!(a.source_of("awards"), Some("ai"), "uncorroborated AI fact stays labelled AI");
    let facts = HashMap::from([("t".to_string(), TagFacts { catalog_number: Some("CK 40579".into()), label: Some("Legacy".into()), ..Default::default() })]);
    apply_tag_facts(&mut a, &facts);
    assert_eq!((a.catalog_number.as_deref(), a.source_of("catalog_number")), (Some("CK 40579"), Some("tags")));
    assert_eq!((a.record_label.as_deref(), a.source_of("record_label")), (Some("Legacy"), Some("tags")), "tags beat the catalog");
    assert!(orbis_types::is_verified_source("musicbrainz") && !orbis_types::is_verified_source("ai"));
}

#[test]
fn track_sources_mark_ai_guesses_and_catalog_numbers() {
    let mut m = TrackMetadata { composers: vec!["Miles Davis".into()], bpm: Some(136.0), release_year: Some(1958), ..Default::default() };
    stamp_ai_track(&mut m);
    assert_eq!((m.source_of("composers"), m.source_of("bpm"), m.source_of("release_year")), (Some("ai"), Some("ai"), Some("ai")));
    let info =
        OnlineTrackInfo { track_id: "t".into(), title: "So What".into(), track_number: Some(1), disc_number: Some(1), isrc: Some("USSM15900113".into()) };
    apply_online_track(&mut m, &info, Some("MusicBrainz"));
    assert_eq!((m.source_of("track_number"), m.source_of("isrc")), (Some("musicbrainz"), Some("musicbrainz")));
    assert_eq!(m.source_of("composers"), Some("ai"));
}

fn file(id: &str, path: &str) -> Track {
    Track {
        id: id.into(),
        title: "T".into(),
        album: "Kind of Blue".into(),
        artist: "Miles Davis".into(),
        genre: String::new(),
        duration: 300.0,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: vec![],
        cover_path: None,
        audio_path: path.into(),
    }
}

#[test]
fn two_editions_count_as_one_set_of_positions() {
    let cd: Vec<Track> = (1..=5).map(|n| file(&format!("cd{n}"), &format!("/cd/0{n} Song.flac"))).collect();
    let both: Vec<Track> = cd.iter().cloned().chain((1..=5).map(|n| file(&format!("dsd{n}"), &format!("/dsd/0{n} Song.dsf")))).collect();
    assert_eq!(local_track_count(&both), 5, "CD + DSD edition of a 5-track album is 5 positions, not 10 files");
    assert_eq!(local_track_count(&[file("a", "/x/Song.flac"), file("b", "/x/Other.flac")]), 2, "no positions: file count");
}

#[test]
fn fingerprint_release_must_be_this_album() {
    let rel = |title: &str| OnlineRelease { album_title: title.into(), total_tracks: Some(5), ..Default::default() };
    let hints = MatchHints { local_tracks: 5, ..Default::default() };
    assert!(fingerprint_release_fits(&rel("Kind of Blue (Legacy Edition)"), "Kind of Blue", &hints));
    assert!(!fingerprint_release_fits(&rel("The Best of Miles Davis"), "Kind of Blue", &hints), "a compilation holding the recording is not the album");
}

#[test]
fn per_disc_track_totals_are_not_album_totals() {
    let mut f = facts(vec![Some(A), Some(A)]);
    for v in f.values_mut() {
        v.total_tracks = Some(10);
        v.total_discs = Some(2);
    }
    let ident = AlbumIdentity { facts: f.clone(), ..Default::default() };
    assert_eq!(ident.hints(20).tag_total, None, "TOTALTRACKS is per disc on a 2-disc set");
    let mut a = AlbumMetadata::default();
    apply_tag_facts(&mut a, &f);
    assert_eq!((a.total_tracks, a.source_of("total_tracks")), (None, None));
    assert_eq!(a.total_discs, Some(2));
}

#[test]
fn hints_come_from_tags() {
    let mut f = facts(vec![Some(A), Some(A), None]);
    for (i, v) in f.values_mut().enumerate() {
        v.total_tracks = Some(if i == 0 { 9 } else { 12 });
    }
    let ident = AlbumIdentity { facts: f, year: Some(1959), ..Default::default() };
    let h = ident.hints(3);
    assert_eq!((h.local_tracks, h.tag_total, h.year), (3, Some(12), Some(1959)), "most common TOTALTRACKS");
}
