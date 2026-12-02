#![allow(clippy::unwrap_used)]
use orbis_db::{IngestTrack, OrbisDb};
use orbis_library::{ArtworkStore, RgbaImage, apply_tag_patches, fingerprint_file, reconcile_online_volumes, scale_rgba_vimage};
use orbis_types::{CurationState, TagPatch, Track};
use std::fs;
use std::path::PathBuf;

#[test]
fn vimage_downscales_artwork_and_enforces_lru_cap() {
    let dir = std::env::temp_dir().join(format!("orbis-lib-art-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let src = RgbaImage { width: 640, height: 640, pixels: vec![200_u8; 640 * 640 * 4] };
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
        facts: Default::default(),
        track: tr.clone(),
        label: "".into(),
        fingerprint_blake3: fp.clone(),
        curation: CurationState::Favorite,
        credits: vec![],
        year: None,
    }])
    .unwrap();

    let file_b = dir.join("renamed.flac");
    fs::rename(&file_a, &file_b).unwrap();
    assert_eq!(fingerprint_file(&file_b).unwrap(), fp);
    assert!(db.relink_by_fingerprint(&fp, &file_b).unwrap());

    let offline_track = Track { audio_path: PathBuf::from("/Volumes/UnmountedSSD/missing.flac"), ..tr.clone() };
    assert_eq!(reconcile_online_volumes(&db, &[offline_track]).unwrap(), 1);

    let (diffs, failures) = apply_tag_patches(
        std::slice::from_ref(&tr),
        &[TagPatch { track_id: "t-move".into(), title: Some("New Title".into()), artist: None, album: None, genre: None }],
        true,
    );
    assert!(failures.is_empty());
    assert_eq!(diffs.len(), 1);
    assert_eq!(diffs[0].before, "Old Title");
    assert_eq!(diffs[0].after, "New Title");

    // Non-dry-run patch on a missing file must be reported as a failure, never as an applied diff.
    let (applied, failures) =
        apply_tag_patches(&[tr], &[TagPatch { track_id: "t-move".into(), title: Some("New Title".into()), artist: None, album: None, genre: None }], false);
    assert!(applied.is_empty() && failures.len() == 1, "non-dry-run tag write on missing file must fail");

    // vImage scaler rejects overflow / oversized image dimensions cleanly.
    let huge = RgbaImage { width: 0x8000_0000, height: 0x8000_0000, pixels: vec![0; 16] };
    assert!(scale_rgba_vimage(&huge, 320, 320).is_err());

    let _ = fs::remove_dir_all(&dir);
}

fn minimal_wav() -> Vec<u8> {
    let data = vec![0_u8; 4410 * 2];
    let mut v = Vec::new();
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16_u32.to_le_bytes());
    v.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    v.extend_from_slice(&1_u16.to_le_bytes()); // mono
    v.extend_from_slice(&44_100_u32.to_le_bytes());
    v.extend_from_slice(&(44_100_u32 * 2).to_le_bytes());
    v.extend_from_slice(&2_u16.to_le_bytes());
    v.extend_from_slice(&16_u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&(data.len() as u32).to_le_bytes());
    v.extend_from_slice(&data);
    v
}

#[cfg(unix)]
#[test]
fn tag_batch_continues_past_failures_and_preserves_file_mode() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("orbis-lib-tagperm-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let wav = dir.join("song.wav");
    fs::write(&wav, minimal_wav()).unwrap();
    fs::set_permissions(&wav, fs::Permissions::from_mode(0o644)).unwrap();

    let base = Track {
        id: "ok".into(),
        title: "Old".into(),
        album: "A".into(),
        artist: "B".into(),
        genre: "".into(),
        duration: 0.1,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "WAV".into(),
        is_lossy: false,
        is_dsd: false,
        wave: vec![],
        cover_path: None,
        audio_path: wav.clone(),
    };
    let missing = Track { id: "gone".into(), audio_path: dir.join("missing.wav"), ..base.clone() };
    let cue = Track { id: "cue".into(), format: "CUE".into(), ..base.clone() };
    let patch = |id: &str| TagPatch { track_id: id.into(), title: Some("New".into()), artist: None, album: None, genre: None };
    // The failing patch comes first: the batch must still write the good file afterwards.
    let (diffs, failures) = apply_tag_patches(&[missing, base, cue], &[patch("gone"), patch("ok"), patch("cue")], false);
    assert_eq!(failures.len(), 2, "{failures:?}");
    assert!(failures.iter().any(|f| f.starts_with("cue:")));
    assert_eq!(diffs.len(), 1);
    assert_eq!(diffs[0].track_id, "ok");
    assert_eq!(fs::metadata(&wav).unwrap().permissions().mode() & 0o777, 0o644);
    let reread = orbis_db::scanner::read_track_from_path(&wav).unwrap();
    assert_eq!(reread.title, "New");
    let _ = fs::remove_dir_all(&dir);
}

/// Silent MPEG-1 Layer III 128 kbps 44.1 kHz frames, enough for lofty to probe the file as MP3.
fn minimal_mp3() -> Vec<u8> {
    let mut frame = vec![0_u8; 417];
    frame[..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0x64]);
    frame.repeat(8)
}

#[test]
fn tag_edit_keeps_frames_the_editor_does_not_touch() {
    use lofty::TextEncoding;
    use lofty::config::WriteOptions;
    use lofty::id3::v2::{BinaryFrame, CommentFrame, Frame, FrameId, Id3v2Tag, PrivateFrame};
    use lofty::tag::{Accessor, TagExt};

    let dir = std::env::temp_dir().join(format!("orbis-lib-tagframes-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mp3 = dir.join("song.mp3");
    fs::write(&mp3, minimal_mp3()).unwrap();

    let chap = [b"ch1\0".as_slice(), &0_u32.to_be_bytes(), &1000_u32.to_be_bytes(), &[0xFF; 8]].concat();
    let sylt = [&[0_u8][..], b"eng", &[2, 1], b"\0", b"la\0", &500_u32.to_be_bytes()].concat();
    let mut tag = Id3v2Tag::default();
    tag.set_title("Old".into());
    tag.insert(Frame::Binary(BinaryFrame::new(FrameId::new("CHAP").unwrap(), chap.clone())));
    tag.insert(Frame::Binary(BinaryFrame::new(FrameId::new("SYLT").unwrap(), sylt.clone())));
    tag.insert(Frame::Private(PrivateFrame::new("com.example".into(), vec![1, 2, 3])));
    tag.insert(Frame::Comment(CommentFrame::new(TextEncoding::UTF8, *b"deu", "note".into(), "hallo".into())));
    tag.save_to_path(&mp3, WriteOptions::default()).unwrap();

    let tr = Track {
        id: "mp3".into(),
        title: "Old".into(),
        album: "A".into(),
        artist: "B".into(),
        genre: "".into(),
        duration: 0.2,
        sample_rate: 44_100,
        bit_depth: 16,
        format: "MP3".into(),
        is_lossy: true,
        is_dsd: false,
        wave: vec![],
        cover_path: None,
        audio_path: mp3.clone(),
    };
    let patch = TagPatch { track_id: "mp3".into(), title: Some("New".into()), artist: None, album: None, genre: None };
    let (diffs, failures) = apply_tag_patches(&[tr], &[patch], false);
    assert!(failures.is_empty(), "{failures:?}");
    assert_eq!(diffs.len(), 1);

    let mut f = fs::File::open(&mp3).unwrap();
    let file = <lofty::mpeg::MpegFile as lofty::file::AudioFile>::read_from(&mut f, lofty::config::ParseOptions::new()).unwrap();
    let tag = file.id3v2().expect("id3v2 kept");
    assert_eq!(tag.title().as_deref(), Some("New"));
    let binary = |id: &str| match tag.get(&FrameId::new(id).unwrap()) {
        Some(Frame::Binary(b)) => b.data.clone(),
        other => panic!("{id} lost: {other:?}"),
    };
    assert_eq!(binary("CHAP"), chap);
    assert_eq!(binary("SYLT"), sylt);
    assert!(tag.into_iter().any(|fr| matches!(fr, Frame::Private(p) if p.owner == "com.example" && p.private_data == [1, 2, 3])), "PRIV lost");
    assert!(tag.into_iter().any(|fr| matches!(fr, Frame::Comment(c) if c.language == *b"deu" && c.description == "note")), "COMM language lost");
    let _ = fs::remove_dir_all(&dir);
}
