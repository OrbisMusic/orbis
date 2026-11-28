use orbis_db::{IngestTrack, OrbisDb};
use orbis_library::{
    ArtworkStore, RgbaImage, apply_tag_patches, fingerprint_file, reconcile_online_volumes,
    scale_rgba_vimage,
};
use orbis_types::{CurationState, TagPatch, Track};
use std::fs;
use std::path::PathBuf;

#[test]
fn vimage_downscales_artwork_and_enforces_lru_cap() {
    let dir = std::env::temp_dir().join(format!("orbis-lib-art-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let src = RgbaImage {
        width: 640,
        height: 640,
        pixels: vec![200_u8; 640 * 640 * 4],
    };
    let scaled = scale_rgba_vimage(&src, 320, 320).expect("vImage scale");
    assert_eq!(scaled.width, 320);
    assert_eq!(scaled.height, 320);
    assert_eq!(scaled.pixels.len(), 320 * 320 * 4);

    let mut store = ArtworkStore::with_cap(&dir, 4096).expect("create artwork store");
    store.insert_lru("a".into(), vec![1_u8; 3000]);
    store.insert_lru("b".into(), vec![2_u8; 3000]);
    assert!(store.used_bytes() <= 4096);
    assert!(store.get_lru("a").is_none());
    assert!(store.get_lru("b").is_some());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn fingerprint_relinks_moved_track_preserves_offline_and_stages_dry_run_tags() {
    let dir = std::env::temp_dir().join(format!("orbis-lib-fp-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    let file_a = dir.join("orig.flac");
    fs::write(&file_a, vec![42_u8; 4096]).unwrap();
    let fp = fingerprint_file(&file_a).expect("fingerprint");

    let db = OrbisDb::open(&dir.join("lib.sqlite")).unwrap();
    let tr = Track {
        id: "t-move".into(),
        title: "Old Title".into(),
        album: "Album".into(),
        artist: "Artist".into(),
        genre: "Jazz".into(),
        duration: 180.0,
        sample_rate: 48_000,
        bit_depth: 24,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: vec![],
        cover_path: None,
        audio_path: file_a.clone(),
    };
    db.ingest_batch(vec![IngestTrack {
        track: tr.clone(),
        label: "".into(),
        fingerprint_blake3: fp.clone(),
        curation: CurationState::Favorite,
        credits: vec![],
    }])
    .unwrap();

    let file_b = dir.join("renamed.flac");
    fs::rename(&file_a, &file_b).unwrap();
    assert_eq!(fingerprint_file(&file_b).unwrap(), fp);
    assert!(db.relink_by_fingerprint(&fp, &file_b).unwrap());

    let offline_track = Track {
        audio_path: PathBuf::from("/Volumes/UnmountedSSD/missing.flac"),
        ..tr.clone()
    };
    assert_eq!(reconcile_online_volumes(&db, &[offline_track]).unwrap(), 1);

    let diffs = apply_tag_patches(
        &[tr.clone()],
        &[TagPatch {
            track_id: "t-move".into(),
            title: Some("New Title".into()),
            artist: None,
            album: None,
            genre: None,
        }],
        true,
    )
    .expect("dry-run tag patch");
    assert_eq!(diffs.len(), 1);
    assert_eq!(diffs[0].before, "Old Title");
    assert_eq!(diffs[0].after, "New Title");

    // Non-dry-run patch on a missing file must propagate an error instead of silently succeeding.
    let missing_err = apply_tag_patches(
        &[tr],
        &[TagPatch {
            track_id: "t-move".into(),
            title: Some("New Title".into()),
            artist: None,
            album: None,
            genre: None,
        }],
        false,
    );
    assert!(
        missing_err.is_err(),
        "non-dry-run tag write on missing file must return Err"
    );

    // vImage scaler rejects overflow / oversized image dimensions cleanly.
    let huge = RgbaImage {
        width: 0x8000_0000,
        height: 0x8000_0000,
        pixels: vec![0; 16],
    };
    assert!(scale_rgba_vimage(&huge, 320, 320).is_err());

    let _ = fs::remove_dir_all(&dir);
}
