use orbis_db::{IngestTrack, OrbisDb};
use orbis_types::{
    Credit, CreditRole, CurationState, LensCriteria, LoudnessNormMode, Movement, Track,
    TrackAnalysis, Work,
};
use std::fs;
use std::path::PathBuf;
use std::thread;

fn mk_track(
    id: &str,
    album: &str,
    artist: &str,
    genre: &str,
    format: &str,
    sr: u32,
    bd: u8,
    dsd: bool,
) -> Track {
    Track {
        id: id.into(),
        title: format!("Title {id}"),
        album: album.into(),
        artist: artist.into(),
        genre: genre.into(),
        duration: 210.0,
        sample_rate: sr,
        bit_depth: bd,
        format: format.into(),
        is_lossy: format == "MP3",
        is_dsd: dsd,
        wave: vec![128; 16],
        cover_path: None,
        audio_path: PathBuf::from(format!("/tmp/{id}.flac")),
    }
}

#[test]
fn writer_actor_handles_concurrent_writes_editions_and_facet_lens_histograms() {
    let dir = std::env::temp_dir().join(format!("orbis-graph-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let db = OrbisDb::open(&dir.join("graph.sqlite")).expect("open OrbisDb");

    let mut handles = Vec::new();
    for worker in 0..4 {
        let db_c = db.clone();
        handles.push(thread::spawn(move || {
            let item = IngestTrack {
                track: mk_track(
                    &format!("conc-{worker}"),
                    "Kind of Blue",
                    "Miles Davis",
                    "Jazz",
                    "FLAC",
                    96_000,
                    24,
                    false,
                ),
                label: "Columbia".into(),
                fingerprint_blake3: format!("fp-{worker}"),
                curation: CurationState::Favorite,
                credits: vec![Credit {
                    track_id: format!("conc-{worker}"),
                    person: "Teo Macero".into(),
                    role: CreditRole::Producer,
                }],
            };
            db_c.ingest_batch(vec![item]).expect("concurrent ingest");
        }));
    }
    for h in handles {
        h.join().unwrap();
    }

    // Add CD + DSD editions of same album plus a low-DR MP3 to verify Facet Lens filtering.
    let seq = db
        .ingest_batch(vec![
            IngestTrack {
                track: mk_track(
                    "ed-cd",
                    "Kind of Blue (1997 CD)",
                    "Miles Davis",
                    "Jazz",
                    "FLAC",
                    44_100,
                    16,
                    false,
                ),
                label: "Columbia".into(),
                fingerprint_blake3: "fp-cd".into(),
                curation: CurationState::Standard,
                credits: vec![],
            },
            IngestTrack {
                track: mk_track(
                    "ed-dsd",
                    "Kind of Blue [DSD64]",
                    "Miles Davis",
                    "Jazz",
                    "DSF",
                    2_822_400,
                    1,
                    true,
                ),
                label: "MoFi".into(),
                fingerprint_blake3: "fp-dsd".into(),
                curation: CurationState::Standard,
                credits: vec![],
            },
            IngestTrack {
                track: mk_track(
                    "mp3-loud", "Pop Hit", "Various", "Jazz", "MP3", 44_100, 16, false,
                ),
                label: "Indie".into(),
                fingerprint_blake3: "fp-mp3".into(),
                curation: CurationState::Standard,
                credits: vec![],
            },
        ])
        .expect("ingest editions");
    assert!(seq >= 7);

    db.save_analysis(TrackAnalysis {
        track_id: "ed-cd".into(),
        integrated_lufs: -16.0,
        true_peak_dbtp: -1.2,
        loudness_range_lu: 14.5,
        waveform_256: vec![100; 256],
        mel_64: vec![0.1; 64],
    })
    .unwrap();
    db.save_analysis(TrackAnalysis {
        track_id: "mp3-loud".into(),
        integrated_lufs: -7.0,
        true_peak_dbtp: 0.0,
        loudness_range_lu: 4.0,
        waveform_256: vec![200; 256],
        mel_64: vec![0.2; 64],
    })
    .unwrap();

    let editions = db.list_album_editions().expect("list editions");
    let kob: Vec<_> = editions
        .iter()
        .filter(|e| e.artist == "Miles Davis")
        .collect();
    assert_eq!(
        kob.len(),
        3,
        "should cluster 3 distinct editions (Hi-Res, CD, DSD)"
    );

    let criteria = LensCriteria {
        include_genres: vec!["Jazz".into()],
        exclude_formats: vec!["MP3".into()],
        min_lra: Some(12.0),
        exclude_hidden: true,
        online_only: true,
        ..Default::default()
    };
    let lens = db.query_lens(&criteria).expect("query lens");
    assert_eq!(lens.total_tracks, 1);
    assert_eq!(lens.track_ids, vec!["ed-cd".to_string()]);
    assert_eq!(lens.formats[0].label, "FLAC");

    // Re-ingesting an already-analyzed track must preserve LUFS/LRA/mel_json (ON CONFLICT DO UPDATE).
    db.ingest_batch(vec![IngestTrack {
        track: mk_track(
            "ed-cd",
            "Kind of Blue (1997 CD)",
            "Miles Davis",
            "Jazz",
            "FLAC",
            44_100,
            16,
            false,
        ),
        label: "Columbia".into(),
        fingerprint_blake3: "fp-cd".into(),
        curation: CurationState::Standard,
        credits: vec![],
    }])
    .expect("re-ingest analyzed track");
    let lens_after = db
        .query_lens(&criteria)
        .expect("query lens after re-ingest");
    assert_eq!(
        lens_after.track_ids,
        vec!["ed-cd".to_string()],
        "re-ingest must preserve LRA"
    );
    let embs = db.list_tracks_with_embeddings().unwrap();
    let cd_emb = embs
        .iter()
        .find(|(id, _, _, _)| id == "ed-cd")
        .expect("ed-cd row");
    assert_eq!(
        cd_emb.3.len(),
        64,
        "re-ingest must preserve 64-D Mel embedding"
    );

    // Verify EBU R128 loudness normalization (Off / Track / Album) and Classical Works/Credits graph.
    assert_eq!(db.track_loudness_db("ed-cd", LoudnessNormMode::Off), None);
    let trk_gain = db
        .track_loudness_db("ed-cd", LoudnessNormMode::Track)
        .expect("track gain");
    assert!(
        (trk_gain - (-2.0)).abs() < 0.05,
        "expected -18 - (-16) = -2 dB, got {trk_gain}"
    );
    let loud_gain = db
        .track_loudness_db("mp3-loud", LoudnessNormMode::Track)
        .expect("loud gain");
    assert!(
        (loud_gain - (-11.0)).abs() < 0.05,
        "expected -18 - (-7) = -11 dB, got {loud_gain}"
    );
    let alb_gain = db
        .track_loudness_db("ed-cd", LoudnessNormMode::Album)
        .expect("album gain");
    assert!((alb_gain - (-2.0)).abs() < 0.05);

    db.save_work(
        Work {
            id: "w-beeth-5".into(),
            title: "Symphony No. 5".into(),
            composer: "Beethoven".into(),
            catalog_no: Some("Op. 67".into()),
        },
        vec![Movement {
            work_id: "w-beeth-5".into(),
            index: 1,
            title: "Allegro con brio".into(),
            track_id: "conc-0".into(),
        }],
    )
    .unwrap();
    let graph = db.album_graph(&["conc-0".into()]).unwrap();
    assert_eq!(graph.works.len(), 1);
    assert_eq!(graph.works[0].1.len(), 1);
    assert!(graph.credits.iter().any(|c| c.person == "Teo Macero"));

    let _ = fs::remove_dir_all(&dir);
}
