#![allow(clippy::unwrap_used)]

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc;

#[test]
fn next_job_streams_backfill_and_prioritizes_direct_tracks() {
    let dir = std::env::temp_dir().join(format!("orbis-an-next-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = orbis_db::OrbisDb::open(&dir.join("t.sqlite")).unwrap();
    let mk = |id: &str| orbis_db::IngestTrack {
        facts: Default::default(),
        track: orbis_types::Track {
            id: id.into(),
            title: id.into(),
            album: "A".into(),
            artist: "X".into(),
            genre: String::new(),
            duration: 1.0,
            sample_rate: 44_100,
            bit_depth: 16,
            format: "FLAC".into(),
            is_lossy: false,
            is_dsd: false,
            wave: Vec::new(),
            cover_path: None,
            audio_path: dir.join(format!("{id}.flac")),
        },
        label: String::new(),
        fingerprint_blake3: id.into(),
        curation: orbis_types::CurationState::Standard,
        credits: Vec::new(),
        year: None,
    };
    db.ingest_batch(vec![mk("t1"), mk("t2")]).unwrap();

    let (tx, rx) = mpsc::channel();
    let (mut cursor, mut buf, urgent) = (None, VecDeque::new(), super::Urgent::default());
    tx.send(super::Job::Backfill).unwrap();
    tx.send(super::Job::Track("direct".into(), PathBuf::from("direct.flac"))).unwrap();

    assert_eq!(super::next_job(&rx, &urgent, &db, &mut cursor, &mut buf).unwrap().0, "direct");
    assert_eq!(super::next_job(&rx, &urgent, &db, &mut cursor, &mut buf).unwrap().0, "t1");
    assert_eq!(super::next_job(&rx, &urgent, &db, &mut cursor, &mut buf).unwrap().0, "t2");
    urgent.lock().unwrap().push_back(("now".into(), PathBuf::from("now.flac")));
    tx.send(super::Job::Backfill).unwrap();
    assert_eq!(super::next_job(&rx, &urgent, &db, &mut cursor, &mut buf).unwrap().0, "now", "urgent jumps the backfill");
    drop(tx);
    assert!(super::next_job(&rx, &urgent, &db, &mut cursor, &mut buf).is_none());
    assert!(cursor.is_none(), "cursor resets once backfill finishes");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn undecodable_file_is_marked_failed_not_retried_at_boot() {
    let dir = std::env::temp_dir().join(format!("orbis-an-fail-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let bad = dir.join("bad.flac");
    std::fs::write(&bad, b"not audio at all").unwrap();
    let db = orbis_db::OrbisDb::open(&dir.join("t.sqlite")).unwrap();
    let track = orbis_types::Track {
        id: "b".into(),
        title: "B".into(),
        album: "A".into(),
        artist: "X".into(),
        genre: String::new(),
        duration: 1.0,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: Vec::new(),
        cover_path: None,
        audio_path: bad.clone(),
    };
    db.ingest_batch(vec![orbis_db::IngestTrack {
        facts: Default::default(),
        track,
        label: String::new(),
        fingerprint_blake3: "fp".into(),
        curation: orbis_types::CurationState::Standard,
        credits: Vec::new(),
        year: None,
    }])
    .unwrap();
    super::analyze_and_store(&db, "b", &bad);
    assert!(db.settled_analysis_ids(crate::EMBEDDING_DIM).unwrap().contains("b"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn waveform_spans_full_track_beyond_loudness_cap() {
    // 2 s WAV: first second silent, second second loud; loudness cap = 1 s.
    let wav = std::env::temp_dir().join(format!("orbis-wave-cap-{}.wav", std::process::id()));
    let frames = 2 * super::ANALYSIS_RATE;
    let mut b = Vec::new();
    for chunk in [
        &b"RIFF"[..],
        &(36 + frames * 4).to_le_bytes(),
        b"WAVEfmt ",
        &16_u32.to_le_bytes(),
        &1_u16.to_le_bytes(),
        &2_u16.to_le_bytes(),
        &super::ANALYSIS_RATE.to_le_bytes(),
        &(super::ANALYSIS_RATE * 4).to_le_bytes(),
        &4_u16.to_le_bytes(),
        &16_u16.to_le_bytes(),
        b"data",
        &(frames * 4).to_le_bytes(),
    ] {
        b.extend_from_slice(chunk);
    }
    for i in 0..frames {
        let s = if i < super::ANALYSIS_RATE {
            0
        } else if i % 50 < 25 {
            16_000_i16
        } else {
            -16_000
        };
        b.extend_from_slice(&s.to_le_bytes());
        b.extend_from_slice(&s.to_le_bytes());
    }
    std::fs::write(&wav, b).unwrap();
    let a = super::analyze_capped("t", &wav, super::ANALYSIS_RATE as usize * 2).unwrap();
    let _ = std::fs::remove_file(&wav);
    assert!(a.waveform_256[..120].iter().all(|&v| v < 10), "first half is silence");
    assert!(a.waveform_256[136..].iter().all(|&v| v > 200), "second half (past the cap) must be drawn");
}
