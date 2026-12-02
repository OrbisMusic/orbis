#![allow(clippy::unwrap_used)]

use super::state::{SearchViewState, SourceFilter};
use orbis_catalog::{AudioFormat, OnlineItem, OnlineLicense, OnlineSource, build_download_path};
use std::path::PathBuf;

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
fn a_download_is_found_by_the_id_its_file_gets() {
    let base = PathBuf::from("/tmp/orbis-test-dl");
    let path = build_download_path(&base, "Bach", "Goldberg", "Aria", Some(1), "flac").unwrap();
    // The scanner names the downloaded file's track after its path: the same online result always maps to it.
    let again = build_download_path(&base, "Bach", "Goldberg", "Aria", Some(1), "flac").unwrap();
    assert_eq!(orbis_types::track_id_for_path(&path), orbis_types::track_id_for_path(&again));
    assert_ne!(path, build_download_path(&base, "Bach", "Goldberg", "Aria", Some(2), "flac").unwrap());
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
fn clear_query_resets_the_query_and_the_album_confirm() {
    let mut st = SearchViewState { query: "bach".into(), committed_query: "bach".into(), confirm_album_id: Some("ia:1".into()), ..Default::default() };
    st.clear_query();
    assert!(st.query.is_empty());
    assert!(st.committed_query.is_empty());
    assert!(st.confirm_album_id.is_none());
}
