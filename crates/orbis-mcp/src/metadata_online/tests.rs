#[test]
fn plausible_respects_tag_total_partial_albums_and_year() {
    use super::{MatchHints, plausible};
    let partial = MatchHints { local_tracks: 3, tag_total: None, year: None };
    assert!(plausible(Some(12), None, &partial), "3 of 12 files still match the 12-track release");
    assert!(!plausible(Some(2), None, &partial), "a 2-track single cannot hold 3 files");
    let tagged = MatchHints { local_tracks: 3, tag_total: Some(12), year: Some(1959) };
    assert!(plausible(Some(13), Some(1960), &tagged), "±1 bonus track and ±1 year");
    assert!(!plausible(Some(20), Some(1959), &tagged));
    assert!(!plausible(Some(12), Some(1997), &tagged), "a 1997 reissue is not the 1959 release");
    assert!(plausible(None, None, &tagged), "unknown values never reject");
}

use super::*;

#[test]
fn concurrent_saves_keep_each_file_matching_its_hash() {
    let dir = std::env::temp_dir().join(format!("orbis-ca-{}", std::process::id()));
    let blobs: Vec<Vec<u8>> = (0..16u8).map(|i| vec![i; 64 * 1024]).collect();
    let paths: Vec<PathBuf> = std::thread::scope(|s| {
        let hs: Vec<_> = blobs.iter().map(|b| s.spawn(|| save_content_addressed(b, "jpg", &dir).unwrap())).collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for p in &paths {
        let stem = p.file_stem().unwrap().to_str().unwrap();
        assert_eq!(blake3::hash(&std::fs::read(p).unwrap()).to_hex().as_str(), stem);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn acoustid_picks_best_confident_uuid() {
    let good = "b1a9c0e9-d987-4042-ae91-78d6a3267d69";
    let found = serde_json::json!({"status": "ok", "results": [
        {"score": 0.95, "recordings": [{"id": good}]},
        {"score": 0.99, "recordings": [{"id": "../../evil?x=1"}]},
        {"score": 0.97},
        {"score": 0.5, "recordings": [{"id": "c1a9c0e9-d987-4042-ae91-78d6a3267d69"}]},
    ]});
    // Highest score has a non-UUID id -> rejected rather than falling back to a weaker match.
    assert_eq!(acoustid_best_recording(&found), None);
    let found = serde_json::json!({"results": [{"score": 0.95, "recordings": [{"id": good}]}, {"score": 0.4, "recordings": [{"id": good}]}]});
    assert_eq!(acoustid_best_recording(&found).as_deref(), Some(good));
    assert_eq!(acoustid_best_recording(&serde_json::json!({"status": "error"})), None);
}

#[test]
fn mb_relation_credits_maps_roles_and_dedupes() {
    let rels = serde_json::json!([
        {"type": "producer", "artist": {"name": "Teo Macero"}, "attributes": []},
        {"type": "label", "label": {"name": "Columbia"}},
        {"type": "instrument", "artist": {"name": "Bill Evans"}, "attributes": ["guest", "piano"]},
        {"type": "producer", "artist": {"name": "teo macero"}},
        {"type": "vocal", "artist": {"name": "Singer"}, "attributes": []}
    ]);
    let got: Vec<(String, String, Option<String>)> = mb_relation_credits(Some(&rels)).into_iter().map(|c| (c.name, c.role, c.instrument)).collect();
    assert_eq!(
        got,
        vec![
            ("Teo Macero".into(), "producer".into(), None),
            ("Bill Evans".into(), "performer".into(), Some("piano".into())),
            ("Singer".into(), "performer".into(), Some("vocals".into())),
        ]
    );
    assert!(mb_relation_credits(None).is_empty());
}

fn tr(title: &str, dur: f64) -> Track {
    Track {
        id: title.into(),
        title: title.into(),
        album: String::new(),
        artist: String::new(),
        genre: String::new(),
        duration: dur,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: vec![],
        cover_path: None,
        audio_path: std::path::PathBuf::new(),
    }
}

fn ot(title: &str, dur: f64) -> OnlineTrack {
    OnlineTrack { title: title.into(), duration_secs: Some(dur), ..Default::default() }
}

#[test]
fn norm_ignores_case_brackets_and_remaster_suffix() {
    assert_eq!(norm("So What (Remastered 2009)"), "sowhat");
    assert_eq!(norm("So What - 2011 Remaster"), "sowhat");
    assert_eq!(norm("Hạ Trắng [Live]"), "hatrang");
    assert_eq!(norm("03 - Tim Em La Cua Anh"), norm("Tìm Em Là Của Anh"));
    assert_eq!(norm("09 - Thu Xa (Song Ca Voi Tuong Van)"), "thuxa");
    assert_eq!(norm("1999 - Remaster"), "1999", "a year is not a track number");
    assert_eq!(norm("1-03 So What"), "sowhat");
    assert_eq!(similarity("Kind of Blue (Legacy Edition)", "kind of blue"), 2);
    assert_eq!(similarity("Blue", "Kind of Blue"), 1);
    assert_eq!(similarity("Fire", "Water"), 0);
}

#[test]
fn tracks_match_by_title_and_fall_back_to_position_and_duration() {
    let local = [tr("so what", 545.0), tr("Track 02", 566.0), tr("Blue in Green", 337.0)];
    let online = [ot("So What", 545.6), ot("Freddie Freeloader", 566.2), ot("Blue in Green", 337.4)];
    assert_eq!(match_tracks(&local, &online), vec![Some(0), Some(1), Some(2)]);
    // Placeholder title with a wrong duration and no position hint stays unmatched.
    let lone = [tr("Track 09", 100.0)];
    assert_eq!(match_tracks(&lone, &online), vec![None]);
}

#[test]
fn ripped_artist_title_is_split_into_query_candidates() {
    let c = super::track_query_candidates("BONDshineOficial", "Bond - viva!");
    assert_eq!(c[1], ("Bond".to_string(), "viva!".to_string()));
    assert_eq!(c[2], ("viva!".to_string(), "Bond".to_string()));
    assert_eq!(super::track_query_candidates("Radiohead", "Karma Police").len(), 1);
}

#[test]
fn only_catalog_hosts_are_reachable() {
    for ok in [
        "https://itunes.apple.com/search",
        "https://is1-ssl.mzstatic.com/a.jpg",
        "https://ia800.us.archive.org/x",
        "https://en.wikipedia.org/api",
        "https://thumb.wikimedia.org/x.jpg",
    ] {
        assert!(url_allowed(&reqwest::Url::parse(ok).unwrap()), "{ok}");
    }
    for bad in ["http://itunes.apple.com/search", "https://evil.com/x", "https://mzstatic.com.evil.com/x", "https://127.0.0.1/"] {
        assert!(!url_allowed(&reqwest::Url::parse(bad).unwrap()), "{bad}");
    }
}
