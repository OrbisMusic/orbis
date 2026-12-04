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
fn build_album_job_skips_completed_album_and_uses_lyrics_only_when_needed() {
    let mut meta = MetadataUiState::default();
    let mut seen = HashSet::new();
    let t1 = track("1", "Alb");
    let t2 = track("2", "Alb");
    let ck = t1.cluster_key();
    meta.album_meta.insert(ck.clone(), AlbumMetadata { cluster_key: ck.clone(), online_source: Some("iTunes".into()), ..Default::default() });
    meta.track_meta.insert("1".into(), TrackMetadata { track_id: "1".into(), lyrics_lrc: Some("[00:01.00] hi".into()), ..Default::default() });

    match build_album_job(&meta, &mut seen, ck.clone(), vec![t1.clone(), t2.clone()]) {
        Some(EnrichJob::AlbumLyrics { tracks_needing_meta, .. }) => assert_eq!(tracks_needing_meta.len(), 1),
        _ => panic!("expected AlbumLyrics job for newly added track"),
    }
    meta.track_meta.insert("2".into(), TrackMetadata { track_id: "2".into(), lyrics_lrc: Some("[00:02.00] yo".into()), ..Default::default() });
    assert!(build_album_job(&meta, &mut seen, ck, vec![t1]).is_none());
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
