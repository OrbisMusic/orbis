use super::*;

fn track(id: &str, album: &str) -> Track {
    Track {
        id: id.into(),
        title: format!("Track {id}"),
        album: album.into(),
        artist: "Artist".into(),
        genre: "Pop".into(),
        duration: 180.0,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: Vec::new(),
        cover_path: None,
        audio_path: format!("/music/{id}.flac").into(),
    }
}

#[test]
fn buffer_evicts_oldest_album_past_cap() {
    let mut buf = Vec::new();
    assert!(buffer_track(&mut buf, &track("1", "A"), 2).is_none());
    assert!(buffer_track(&mut buf, &track("2", "A"), 2).is_none());
    assert!(buffer_track(&mut buf, &track("3", "B"), 2).is_none());
    let evicted = buffer_track(&mut buf, &track("4", "C"), 2).expect("oldest album evicted");
    assert_eq!(evicted.1.len(), 2);
    assert_eq!(buf.len(), 2);
}

#[test]
fn a_known_album_gets_a_lyrics_job_and_tracks_with_saved_lyrics_are_dropped() {
    let mut meta = MetadataUiState::default();
    let mut seen = HashSet::new();
    let t1 = track("1", "Alb");
    let t2 = track("2", "Alb");
    let ck = t1.cluster_key();
    meta.album_meta.insert(ck.clone(), AlbumMetadata { cluster_key: ck.clone(), online_source: Some("iTunes".into()), ..Default::default() });
    let Some(EnrichJob::AlbumLyrics { tracks_needing_meta, .. }) = build_album_job(&meta, &mut seen, ck, vec![t1, t2]) else {
        panic!("expected AlbumLyrics job for an album already looked up");
    };
    let saved = HashMap::from([("1".to_string(), TrackMetadata { track_id: "1".into(), lyrics_lrc: Some("[00:01.00] hi".into()), ..Default::default() })]);
    let left: Vec<String> = needing_lyrics(tracks_needing_meta, &saved).into_iter().map(|t| t.id).collect();
    assert_eq!(left, vec!["2".to_string()]);
}

#[test]
fn build_album_job_avoids_duplicate_catalog_lookup_when_split_across_batches() {
    let meta = MetadataUiState::default();
    let mut seen = HashSet::new();
    let t1 = track("1", "Split");
    let t2 = track("2", "Split");
    let ck = t1.cluster_key();
    assert!(matches!(build_album_job(&meta, &mut seen, ck.clone(), vec![t1]), Some(EnrichJob::Album { .. })));
    assert!(matches!(build_album_job(&meta, &mut seen, ck, vec![t2]), Some(EnrichJob::AlbumLyrics { .. })));
}

#[test]
fn build_album_job_skips_catalog_lookup_for_placeholder_albums() {
    let meta = MetadataUiState::default();
    let mut seen = HashSet::new();
    let t = track("1", "Local Library");
    assert!(matches!(build_album_job(&meta, &mut seen, t.cluster_key(), vec![t]), Some(EnrichJob::AlbumLyrics { .. })));
}
