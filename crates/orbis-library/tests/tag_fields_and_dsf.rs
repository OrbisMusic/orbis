#![allow(clippy::unwrap_used)]

use lofty::TextEncoding;
use lofty::config::{ParseOptions, WriteOptions};
use lofty::file::AudioFile;
use lofty::flac::FlacFile;
use lofty::id3::v2::{BinaryFrame, Frame, FrameId, Id3v2Tag};
use lofty::mpeg::MpegFile;
use lofty::tag::{Accessor, TagExt};
use orbis_library::{Error, TrackWriteOutcome, apply_tag_form_one, read_dsf_id3v2, read_file_tag_snapshot};
use orbis_types::{TagFieldId, TagFormPatch, Track};
use std::fs;
use std::path::PathBuf;

fn minimal_mp3() -> Vec<u8> {
    let mut frame = vec![0_u8; 417];
    frame[..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0x64]);
    frame.repeat(8)
}

fn minimal_flac() -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"fLaC");
    out.push(0x00); // STREAMINFO (not last)
    out.extend_from_slice(&[0, 0, 34]); // 34 bytes
    let mut info = [0_u8; 34];
    info[0..2].copy_from_slice(&4096_u16.to_be_bytes());
    info[2..4].copy_from_slice(&4096_u16.to_be_bytes());
    info[10] = 0x0A;
    info[11] = 0xC4;
    info[12] = 0x42;
    info[13] = 0xF0;
    out.extend_from_slice(&info);
    out.push(0x81); // last block: PADDING (1)
    out.extend_from_slice(&[0, 0, 4]);
    out.extend_from_slice(&[0, 0, 0, 0]);
    out
}

fn minimal_dsf(audio_fill: u8) -> Vec<u8> {
    let data = vec![audio_fill; 64];
    let audio_end = 28 + 52 + 12 + data.len() as u64;
    let mut out = Vec::new();
    out.extend_from_slice(b"DSD ");
    out.extend_from_slice(&28_u64.to_le_bytes());
    out.extend_from_slice(&audio_end.to_le_bytes());
    out.extend_from_slice(&0_u64.to_le_bytes()); // no metadata yet
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&52_u64.to_le_bytes());
    out.extend_from_slice(&1_u32.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.extend_from_slice(&2_u32.to_le_bytes());
    out.extend_from_slice(&2_u32.to_le_bytes());
    out.extend_from_slice(&2_822_400_u32.to_le_bytes());
    out.extend_from_slice(&1_u32.to_le_bytes());
    out.extend_from_slice(&256_u64.to_le_bytes());
    out.extend_from_slice(&4096_u32.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&((12 + data.len()) as u64).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

fn track_for(id: &str, format: &str, path: PathBuf) -> Track {
    Track {
        id: id.into(),
        title: "Old Title".into(),
        album: "Old Album".into(),
        artist: "Old Artist".into(),
        genre: "Jazz".into(),
        duration: 1.0,
        sample_rate: 44_100,
        bit_depth: 16,
        format: format.into(),
        is_lossy: format == "MP3",
        is_dsd: format.starts_with("DSD"),
        wave: vec![],
        cover_path: None,
        audio_path: path,
    }
}

#[test]
fn mp3_preserves_chap_while_writing_and_clearing_extended_fields() {
    let dir = std::env::temp_dir().join(format!("orbis-lib-ext-mp3-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mp3 = dir.join("song.mp3");
    fs::write(&mp3, minimal_mp3()).unwrap();

    let chap = vec![b'c', b'1', 0, 0, 0, 0, 1, 0, 0, 0, 2];
    let mut id3 = Id3v2Tag::default();
    id3.set_title("Old Title".into());
    id3.set_comment("Keep? No".into());
    id3.insert(Frame::Binary(BinaryFrame::new(FrameId::new("CHAP").unwrap(), chap.clone())));
    id3.save_to_path(&mp3, WriteOptions::default()).unwrap();

    let tr = track_for("m1", "MP3", mp3.clone());
    let mut form = TagFormPatch::default();
    form.set(TagFieldId::AlbumArtist, "Miles Davis Quartet");
    form.set(TagFieldId::Composer, "Bill Evans");
    form.set(TagFieldId::TrackNumber, "3");
    form.set(TagFieldId::TrackTotal, "9");
    form.set(TagFieldId::Year, "1959");
    form.set(TagFieldId::Producer, "Irving Townsend");
    form.set(TagFieldId::Lyrics, "Line one");
    form.clear(TagFieldId::Comment);

    let res: TrackWriteOutcome = apply_tag_form_one(&tr, &form, false).unwrap();
    assert!(!res.diffs.is_empty());

    let snap = read_file_tag_snapshot(&mp3).unwrap();
    assert_eq!(snap.fields.get(&TagFieldId::AlbumArtist).map(String::as_str), Some("Miles Davis Quartet"));
    assert_eq!(snap.fields.get(&TagFieldId::Composer).map(String::as_str), Some("Bill Evans"));
    assert_eq!(snap.fields.get(&TagFieldId::TrackNumber).map(String::as_str), Some("3"));
    assert_eq!(snap.fields.get(&TagFieldId::TrackTotal).map(String::as_str), Some("9"));
    assert_eq!(snap.fields.get(&TagFieldId::Year).map(String::as_str), Some("1959"));
    assert_eq!(snap.fields.get(&TagFieldId::Producer).map(String::as_str), Some("Irving Townsend"));
    assert_eq!(snap.fields.get(&TagFieldId::Lyrics).map(String::as_str), Some("Line one"));
    assert!(!snap.fields.contains_key(&TagFieldId::Comment));

    let mut f = fs::File::open(&mp3).unwrap();
    let mpeg = MpegFile::read_from(&mut f, ParseOptions::new()).unwrap();
    assert!(matches!(mpeg.id3v2().unwrap().get(&FrameId::new("CHAP").unwrap()), Some(Frame::Binary(b)) if b.data == chap));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn flac_round_trips_classical_and_production_tags_preserving_vendor() {
    let dir = std::env::temp_dir().join(format!("orbis-lib-ext-flac-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let flac = dir.join("work.flac");
    fs::write(&flac, minimal_flac()).unwrap();

    let tr = track_for("f1", "FLAC", flac.clone());
    let mut form = TagFormPatch::default();
    form.set(TagFieldId::Title, "vô hình");
    form.set(TagFieldId::Work, "Goldberg Variations");
    form.set(TagFieldId::Movement, "Aria");
    form.set(TagFieldId::MovementNumber, "1");
    form.set(TagFieldId::Label, "Sony Classical");
    form.set(TagFieldId::CatalogNumber, "SMK 52619");
    apply_tag_form_one(&tr, &form, false).unwrap();

    let snap = read_file_tag_snapshot(&flac).unwrap();
    assert_eq!(snap.fields.get(&TagFieldId::Title).map(String::as_str), Some("vô hình"));
    assert_eq!(snap.fields.get(&TagFieldId::Work).map(String::as_str), Some("Goldberg Variations"));
    assert_eq!(snap.fields.get(&TagFieldId::Movement).map(String::as_str), Some("Aria"));
    assert_eq!(snap.fields.get(&TagFieldId::MovementNumber).map(String::as_str), Some("1"));
    assert_eq!(snap.fields.get(&TagFieldId::Label).map(String::as_str), Some("Sony Classical"));
    assert_eq!(snap.fields.get(&TagFieldId::CatalogNumber).map(String::as_str), Some("SMK 52619"));

    let mut f = fs::File::open(&flac).unwrap();
    let parsed = FlacFile::read_from(&mut f, ParseOptions::new()).unwrap();
    assert!(parsed.vorbis_comments().is_some());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn dsf_writes_and_updates_id3v2_without_corrupting_dsd_audio() {
    let dir = std::env::temp_dir().join(format!("orbis-lib-dsf-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let dsf = dir.join("01 Track.dsf");
    let raw = minimal_dsf(0xA5);
    fs::write(&dsf, &raw).unwrap();

    assert!(read_dsf_id3v2(&dsf).unwrap().is_none());

    let tr = track_for("d1", "DSD64", dsf.clone());
    let mut f1 = TagFormPatch::default();
    f1.set(TagFieldId::Title, "Kind of Blue");
    f1.set(TagFieldId::Artist, "Miles Davis");
    f1.set(TagFieldId::TrackNumber, "1");
    apply_tag_form_one(&tr, &f1, false).unwrap();

    let mut f2 = TagFormPatch::default();
    f2.set(TagFieldId::Album, "1959 Remaster");
    apply_tag_form_one(&tr, &f2, false).unwrap();

    let tag = read_dsf_id3v2(&dsf).unwrap().expect("dsf id3v2 written");
    assert_eq!(tag.title().as_deref(), Some("Kind of Blue"));
    assert_eq!(tag.artist().as_deref(), Some("Miles Davis"));
    assert_eq!(tag.album().as_deref(), Some("1959 Remaster"));
    assert_eq!(tag.track(), Some(1));

    // Audio bytes 92..156 must stay byte-identical and DSF total_size == file len.
    let after = fs::read(&dsf).unwrap();
    let audio_end = 28 + 52 + 12 + 64;
    assert_eq!(&after[92..audio_end], &[0xA5; 64]);
    let hdr_total = u64::from_le_bytes(after[12..20].try_into().unwrap());
    let hdr_meta = u64::from_le_bytes(after[20..28].try_into().unwrap());
    assert_eq!(hdr_total, after.len() as u64);
    assert_eq!(hdr_meta, audio_end as u64);

    let dff = track_for("d2", "DSD64", dir.join("x.dff"));
    assert!(matches!(apply_tag_form_one(&dff, &f1, false), Err(Error::UnsupportedFormat(_))));

    // Reject invalid integer values cleanly without writing garbage to file/diffs.
    let mut bad_num = TagFormPatch::default();
    bad_num.set(TagFieldId::TrackNumber, "abc");
    assert!(matches!(apply_tag_form_one(&tr, &bad_num, true), Err(Error::InvalidFieldValue("track_number", _))));

    // Clear all written tags: DSF must truncate back to audio_end and reset metadata_offset = 0.
    let mut clear_all = TagFormPatch::default();
    clear_all.clear(TagFieldId::Title);
    clear_all.clear(TagFieldId::Artist);
    clear_all.clear(TagFieldId::Album);
    clear_all.clear(TagFieldId::TrackNumber);
    apply_tag_form_one(&tr, &clear_all, false).unwrap();
    assert!(read_dsf_id3v2(&dsf).unwrap().is_none());
    let truncated = fs::read(&dsf).unwrap();
    assert_eq!(truncated.len(), audio_end);
    assert_eq!(&truncated[92..audio_end], &[0xA5; 64]);
    assert_eq!(u64::from_le_bytes(truncated[12..20].try_into().unwrap()), audio_end as u64);
    assert_eq!(u64::from_le_bytes(truncated[20..28].try_into().unwrap()), 0);

    let _ = TextEncoding::UTF8;
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cover_edit_round_trips_mp3_and_flac() {
    use orbis_library::{apply_cover_edit_one, read_embedded_cover};
    use orbis_types::CoverEdit;

    let dir = std::env::temp_dir().join(format!("orbis-lib-cover-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let mp3 = dir.join("song.mp3");
    let flac = dir.join("song.flac");
    fs::write(&mp3, minimal_mp3()).unwrap();
    fs::write(&flac, minimal_flac()).unwrap();

    // Minimal valid 1x1 PNG header bytes (checked by probe & lofty Picture).
    let png = vec![
        0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 0x90, 0x77, 0x53, 0xDE,
        0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82,
    ];
    for (id, fmt, path) in [("m1", "MP3", mp3), ("f1", "FLAC", flac)] {
        let tr = track_for(id, fmt, path.clone());
        let rep = CoverEdit::Replace { bytes: png.clone(), mime: "image/png".into() };
        apply_cover_edit_one(&tr, &rep, false).unwrap();
        let (got, mime) = read_embedded_cover(&path).unwrap().expect("cover written");
        assert_eq!(got, png);
        assert_eq!(mime, "image/png");

        apply_cover_edit_one(&tr, &CoverEdit::Remove, false).unwrap();
        assert!(read_embedded_cover(&path).unwrap().is_none());
    }
    let mp3_other = dir.join("other_pic.mp3");
    fs::write(&mp3_other, minimal_mp3()).unwrap();
    let mut id3 = Id3v2Tag::default();
    let other = lofty::picture::Picture::new_unchecked(lofty::picture::PictureType::Other, Some(lofty::picture::MimeType::Png), None, png);
    let _ = id3.insert_picture(other);
    id3.save_to_path(&mp3_other, WriteOptions::default()).unwrap();
    let tr_other = track_for("m2", "MP3", mp3_other.clone());
    assert!(read_embedded_cover(&mp3_other).unwrap().is_some());
    apply_cover_edit_one(&tr_other, &CoverEdit::Remove, false).unwrap();
    assert!(read_embedded_cover(&mp3_other).unwrap().is_none());

    let wav = dir.join("song.wav");
    let mut wav_bytes = Vec::new();
    wav_bytes.extend_from_slice(b"RIFF");
    wav_bytes.extend_from_slice(&(36_u32 + 8).to_le_bytes());
    wav_bytes.extend_from_slice(b"WAVEfmt ");
    wav_bytes.extend_from_slice(&16_u32.to_le_bytes());
    wav_bytes.extend_from_slice(&1_u16.to_le_bytes());
    wav_bytes.extend_from_slice(&1_u16.to_le_bytes());
    wav_bytes.extend_from_slice(&44100_u32.to_le_bytes());
    wav_bytes.extend_from_slice(&88200_u32.to_le_bytes());
    wav_bytes.extend_from_slice(&2_u16.to_le_bytes());
    wav_bytes.extend_from_slice(&16_u16.to_le_bytes());
    wav_bytes.extend_from_slice(b"data");
    wav_bytes.extend_from_slice(&8_u32.to_le_bytes());
    wav_bytes.extend_from_slice(&[0_u8; 8]);
    fs::write(&wav, wav_bytes).unwrap();
    let tr_wav = track_for("w1", "WAV", wav.clone());
    let rep_wav = CoverEdit::Replace { bytes: vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 0x90, 0x77, 0x53, 0xDE, 0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82], mime: "image/png".into() };
    apply_cover_edit_one(&tr_wav, &rep_wav, false).unwrap();
    assert!(read_embedded_cover(&wav).unwrap().is_some());
    apply_cover_edit_one(&tr_wav, &CoverEdit::Remove, false).unwrap();
    assert!(read_embedded_cover(&wav).unwrap().is_none());
    let _ = fs::remove_dir_all(&dir);
}
