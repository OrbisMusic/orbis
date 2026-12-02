use super::cache::LocalLibraryIndex;
use super::state::{SearchViewState, SourceFilter};
use orbis_catalog::{AudioFormat, OnlineItem, OnlineLicense, OnlineSource, build_download_path};
use orbis_types::Track;
use std::collections::HashMap;
use std::path::PathBuf;

fn mk_track(id: &str, artist: &str, title: &str, path: PathBuf) -> Track {
    Track {
        id: id.into(),
        title: title.into(),
        album: "Alb".into(),
        artist: artist.into(),
        genre: "Classical".into(),
        duration: 180.0,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: vec![],
        cover_path: None,
        audio_path: path,
    }
}

#[test]
fn stale_generation_and_album_threshold_guards_work() {
    let mut st = SearchViewState { request_gen: 4, ..Default::default() };
    assert!(st.is_stale_gen(3));
    assert!(!st.is_stale_gen(4));
    st.request_gen += 1;
    assert!(st.is_stale_gen(4));
    assert!(!SearchViewState::needs_album_confirm(500 * 1024 * 1024));
    assert!(SearchViewState::needs_album_confirm(1_200 * 1024 * 1024));
}

#[test]
fn library_matching_detects_downloaded_path_and_normalized_title() {
    let base = PathBuf::from("/tmp/orbis-test-dl");
    let expected = build_download_path(&base, "Bach", "Goldberg", "Aria", Some(1), "flac").unwrap();
    let tracks = vec![mk_track("t1", "Bach", "Aria", expected), mk_track("t2", "Quantum Jazz", "Jingle Jazz", PathBuf::from("/other/file.mp3"))];
    let idx = LocalLibraryIndex::from_tracks(&tracks, base.clone(), 0);
    assert_eq!(idx.find_existing("Bach", "Goldberg", "Aria", Some(1), &AudioFormat::Flac), Some("t1"));
    assert_eq!(idx.find_existing("quantum jazz", "Other", "Jingle-Jazz!", None, &AudioFormat::Mp3), Some("t2"));
}

#[test]
fn filtered_online_items_respects_source_and_lossless_filters() {
    let mut st = SearchViewState::default();
    let lic = OnlineLicense { label: "CC BY".into(), url: None, attribution: None };
    st.online_items = vec![
        OnlineItem {
            id: "ia:1".into(),
            source: OnlineSource::InternetArchive,
            is_release: true,
            title: "A".into(),
            artist: "B".into(),
            album: "A".into(),
            genre: "G".into(),
            duration_sec: None,
            format: AudioFormat::Flac,
            file_size_bytes: None,
            license: lic.clone(),
            cover_url: None,
            download_url: None,
            preview_url: None,
            ia_identifier: Some("1".into()),
        },
        OnlineItem {
            id: "ov:2".into(),
            source: OnlineSource::Jamendo,
            is_release: false,
            title: "C".into(),
            artist: "D".into(),
            album: "E".into(),
            genre: "G".into(),
            duration_sec: Some(120.0),
            format: AudioFormat::Mp3,
            file_size_bytes: None,
            license: lic,
            cover_url: None,
            download_url: Some("https://prod-1.storage.jamendo.com/?trackid=1".into()),
            preview_url: Some("https://prod-1.storage.jamendo.com/?trackid=1".into()),
            ia_identifier: None,
        },
    ];
    st.lossless_only = true;
    assert_eq!(st.filtered_online_items().len(), 1);
    st.lossless_only = false;
    st.source = SourceFilter::Jamendo;
    assert_eq!(st.filtered_online_items().len(), 1);
}

#[test]
fn sync_caches_and_clear_query_stay_consistent() {
    let tracks = vec![
        mk_track("t1", "Johann Sebastian Bach", "Goldberg Aria", PathBuf::from("/music/a.flac")),
        mk_track("t2", "Miles Davis", "So What", PathBuf::from("/music/b.flac")),
    ];
    let index: HashMap<String, usize> = tracks.iter().enumerate().map(|(i, t)| (t.id.clone(), i)).collect();
    let mut st = SearchViewState { query: "bach".into(), committed_query: "bach".into(), confirm_album_id: Some("ia:1".into()), ..Default::default() };
    let lib = std::sync::Arc::new(tracks.clone());
    st.sync_caches(&lib, &index, 1);

    assert_eq!(&*st.offline_cache.track_ids, ["t1"]);
    assert_eq!(st.offline_cache.albums.len(), 1);
    let find = |st: &SearchViewState| st.local_index.find_existing("Miles Davis", "Alb", "So What", None, &AudioFormat::Flac).map(str::to_string);
    assert_eq!(find(&st), None, "no online results: the library index is not built");
    st.local_index.sync(&tracks, 1);
    assert_eq!(find(&st).as_deref(), Some("t2"));
    st.local_index.release();
    assert_eq!(find(&st), None, "leaving Search drops the index");

    st.clear_query();
    assert!(st.query.is_empty());
    assert!(st.committed_query.is_empty());
    assert!(st.offline_cache.track_ids.is_empty());
    assert!(st.confirm_album_id.is_none());
}
