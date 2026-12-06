#![allow(clippy::unwrap_used)]

use lofty::config::WriteOptions;
use lofty::id3::v2::Id3v2Tag;
use lofty::tag::{Accessor, TagExt};
use orbis_db::OrbisDb;
use orbis_db::scanner::read_track_from_path;
use orbis_db::tag_credits::extract_file_tag_graph;
use orbis_db::tag_undo::{TagUndoPayload, TagUndoTrackOp};
use orbis_types::catalog_keys::Renames;
use orbis_types::{TagFacts, TagFieldId, TagTarget, Track, TrackMetadata};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;

fn sample_track(id: &str, title: &str, album: &str, artist: &str, path: PathBuf) -> Track {
    Track {
        id: id.into(),
        title: title.into(),
        album: album.into(),
        artist: artist.into(),
        genre: "Jazz".into(),
        duration: 180.0,
        sample_rate: 48_000,
        bit_depth: 24,
        format: "FLAC".into(),
        is_lossy: false,
        is_dsd: false,
        wave: vec![],
        cover_path: None,
        audio_path: path,
    }
}

#[test]
fn user_case_edit_survives_display_refresh_and_online_overlay() {
    let dir = std::env::temp_dir().join(format!("orbis-db-case-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let db = OrbisDb::open(&dir.join("lib.sqlite")).unwrap();

    let t = sample_track("t1", "vô hình", "Blue Album", "Miles Davis", dir.join("01.flac"));
    db.store(orbis_types::StoreWrite::UserTracks(vec![t])).unwrap();
    db.mark_user_tag_edits(vec![("t1".into(), vec![TagFieldId::Title])]).unwrap();

    let mut tm = TrackMetadata { track_id: "t1".into(), canonical_title: Some("Vô Hình (Online)".into()), ..Default::default() };
    tm.field_sources.insert("title".into(), "user".into());
    db.store(orbis_types::StoreWrite::TrackMetadata(tm)).unwrap();

    let store = db.open_store(dir.clone()).unwrap();
    let rows = store.rows(&["t1".into()]).unwrap();
    assert_eq!(rows[0].title, "vô hình");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn partial_split_vs_full_rename_detection() {
    let dir = std::env::temp_dir().join(format!("orbis-db-split-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let db = OrbisDb::open(&dir.join("lib.sqlite")).unwrap();

    let t1 = sample_track("t1", "A", "Kind of Blue", "Miles", dir.join("1.flac"));
    let t2 = sample_track("t2", "B", "Kind of Blue", "Miles", dir.join("2.flac"));
    db.store(orbis_types::StoreWrite::UserTracks(vec![t1.clone(), t2.clone()])).unwrap();
    let old_ck = t1.cluster_key();

    // Split only t1 into a new album while t2 stays on old_ck: must NOT trigger full album rename.
    let moved_one = sample_track("t1", "A", "Split Album", "Miles", dir.join("1.flac"));
    db.store(orbis_types::StoreWrite::UserTracks(vec![moved_one.clone()])).unwrap();
    let split = db.detect_full_renames(&[(old_ck.clone(), vec!["t1".into()])], &[]).unwrap();
    assert!(split.albums.is_empty());

    // Now move t2 to the same new album: 0 tracks remain on old_ck -> full rename!
    let moved_two = sample_track("t2", "B", "Split Album", "Miles", dir.join("2.flac"));
    db.store(orbis_types::StoreWrite::UserTracks(vec![moved_two.clone()])).unwrap();
    let full = db.detect_full_renames(&[(old_ck, vec!["t1".into(), "t2".into()])], &[]).unwrap();
    assert_eq!(full.albums.len(), 1);

    // Multi-album rename in a single batch must detect each album independently.
    let a1 = sample_track("m1", "X", "Old One", "Artist X", dir.join("m1.flac"));
    let a2 = sample_track("m2", "Y", "Old Two", "Artist Y", dir.join("m2.flac"));
    db.store(orbis_types::StoreWrite::UserTracks(vec![a1.clone(), a2.clone()])).unwrap();
    let n1 = sample_track("m1", "X", "New One", "Artist X", dir.join("m1.flac"));
    let n2 = sample_track("m2", "Y", "New Two", "Artist Y", dir.join("m2.flac"));
    db.store(orbis_types::StoreWrite::UserTracks(vec![n1, n2])).unwrap();
    let multi = db.detect_full_renames(&[(a1.cluster_key(), vec!["m1".into()]), (a2.cluster_key(), vec!["m2".into()])], &[]).unwrap();
    assert_eq!(multi.albums.len(), 2);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn undo_stack_caps_at_twenty_transactions() {
    let dir = std::env::temp_dir().join(format!("orbis-db-undo-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let db = OrbisDb::open(&dir.join("lib.sqlite")).unwrap();
    for i in 0..25 {
        let op = TagUndoTrackOp {
            track_id: "t1".into(),
            audio_path: dir.join("a.flac"),
            prev_fields: vec![(TagFieldId::Title, Some(format!("T{i}")))],
            prev_extended: Vec::new(),
            post_stamp: None,
        };
        let payload = TagUndoPayload { ops: vec![op], renames: Renames::default() };
        db.record_tag_undo(&format!("tx-{i:02}"), &format!("Edit {i}"), 1, &payload).unwrap();
    }
    let store = db.open_store(dir.clone()).unwrap();
    let latest = store.load_latest_tag_undo().unwrap();
    assert_eq!(latest.tx_id, "tx-24");
    for n in 0..20 {
        let popped = db.pop_tag_undo().unwrap();
        assert!(popped.is_some(), "expected undo entry #{n}");
    }
    assert!(db.pop_tag_undo().unwrap().is_none());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn dsf_scanner_and_tag_facts_read_embedded_id3v2() {
    let dir = std::env::temp_dir().join(format!("orbis-db-dsf-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let dsf = dir.join("song.dsf");

    let audio = vec![0x55_u8; 64];
    let audio_end = 28 + 52 + 12 + audio.len() as u64;
    let mut tag = Id3v2Tag::default();
    tag.set_title("So What".into());
    tag.set_artist("Miles Davis".into());
    tag.set_album("Kind of Blue".into());
    tag.set_track(1);
    tag.set_disk(1);
    let mut id3_bytes = Vec::new();
    tag.dump_to(&mut id3_bytes, WriteOptions::default()).unwrap();

    let mut raw = Vec::new();
    raw.extend_from_slice(b"DSD ");
    raw.extend_from_slice(&28_u64.to_le_bytes());
    raw.extend_from_slice(&(audio_end + id3_bytes.len() as u64).to_le_bytes());
    raw.extend_from_slice(&audio_end.to_le_bytes());
    raw.extend_from_slice(b"fmt ");
    raw.extend_from_slice(&52_u64.to_le_bytes());
    raw.extend_from_slice(&1_u32.to_le_bytes());
    raw.extend_from_slice(&0_u32.to_le_bytes());
    raw.extend_from_slice(&2_u32.to_le_bytes());
    raw.extend_from_slice(&2_u32.to_le_bytes());
    raw.extend_from_slice(&2_822_400_u32.to_le_bytes());
    raw.extend_from_slice(&1_u32.to_le_bytes());
    raw.extend_from_slice(&256_u64.to_le_bytes());
    raw.extend_from_slice(&4096_u32.to_le_bytes());
    raw.extend_from_slice(&0_u32.to_le_bytes());
    raw.extend_from_slice(b"data");
    raw.extend_from_slice(&((12 + audio.len()) as u64).to_le_bytes());
    raw.extend_from_slice(&audio);
    raw.extend_from_slice(&id3_bytes);
    fs::write(&dsf, &raw).unwrap();

    let tr = read_track_from_path(&dsf).unwrap();
    assert_eq!(tr.title, "So What");
    assert_eq!(tr.artist, "Miles Davis");
    assert_eq!(tr.album, "Kind of Blue");

    let graph = extract_file_tag_graph(&tr.id, &tr.artist, &tr.title, &dsf);
    assert_eq!(graph.facts.track_number, Some(1));
    assert_eq!(graph.facts.disc_number, Some(1));
    let _ = TagFacts::default();
    let _ = TagTarget::Album { cluster_key: "x".into() };
    let _ = (BTreeMap::<String, String>::new(), HashMap::<String, String>::new());
    let _ = fs::remove_dir_all(&dir);
}
