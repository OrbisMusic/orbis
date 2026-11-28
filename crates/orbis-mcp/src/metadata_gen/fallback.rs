use orbis_types::{AlbumMetadata, Track, TrackMetadata, format_clock};

pub(super) fn fallback_album_metadata(tracks: &[Track]) -> AlbumMetadata {
    let lead = &tracks[0];
    let total_sec: f64 = tracks.iter().map(|t| t.duration).sum();
    let spec = format!(
        "{} {}-bit / {:.1} kHz",
        lead.format,
        lead.bit_depth,
        f64::from(lead.sample_rate) / 1000.0
    );
    AlbumMetadata {
        album_title: lead.album.clone(),
        artist: lead.artist.clone(),
        edition_notes: Some(format!(
            "{spec} · {} tracks ({})",
            tracks.len(),
            format_clock(total_sec)
        )),
        genres: if lead.genre.trim().is_empty() {
            Vec::new()
        } else {
            vec![lead.genre.clone()]
        },
        review_summary: format!(
            "{} by {} — {spec} across {} tracks. Configure an AI Engine in Settings to enrich full liner notes and credits.",
            lead.album,
            lead.artist,
            tracks.len()
        ),
        generated_by: "Local Audio Inspector".into(),
        ..Default::default()
    }
}

pub(super) fn fallback_track_metadata(track: &Track, source: &str) -> TrackMetadata {
    let spec = format!(
        "{} {}-bit / {:.1} kHz",
        track.format,
        track.bit_depth,
        f64::from(track.sample_rate) / 1000.0
    );
    TrackMetadata {
        track_id: track.id.clone(), title: track.title.clone(), artist: track.artist.clone(), album: track.album.clone(),
        genre: (!track.genre.trim().is_empty()).then(|| track.genre.clone()),
        sonic_profile: format!("{spec} · {} ({})", if track.is_lossy { "Lossy" } else { "Bit-exact lossless" }, format_clock(track.duration)),
        liner_notes: "Configure an AI Engine in Settings -> AI Engine to generate detailed musicological notes, BPM, key, and credits.".into(),
        generated_by: source.into(),
        ..Default::default()
    }
}
