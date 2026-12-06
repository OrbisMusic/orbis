#![allow(clippy::unwrap_used)]

use lofty::config::WriteOptions;
use lofty::id3::v2::Id3v2Tag;
use lofty::tag::TagExt;
use orbis_library::{apply_cover_edit_one, read_embedded_cover};
use orbis_types::{CoverEdit, Track};
use std::fs;
use std::path::PathBuf;

// Minimal valid 1x1 PNG bytes (checked by probe & lofty Picture).
const TINY_PNG: &[u8] = &[
    0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13, b'I', b'H', b'D', b'R', 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 0x90, 0x77, 0x53, 0xDE, 0, 0,
    0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82,
];

fn minimal_mp3() -> Vec<u8> {
    let mut frame = vec![0_u8; 417];
    frame[..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0x64]);
    frame.repeat(8)
}

fn minimal_flac() -> Vec<u8> {
    let mut out = vec![b'f', b'L', b'a', b'C', 0x00, 0, 0, 34];
    let mut info = [0_u8; 34];
    info[0..2].copy_from_slice(&4096_u16.to_be_bytes());
    info[2..4].copy_from_slice(&4096_u16.to_be_bytes());
    info[10..14].copy_from_slice(&[0x0A, 0xC4, 0x42, 0xF0]);
    out.extend_from_slice(&info);
    out.extend_from_slice(&[0x81, 0, 0, 4, 0, 0, 0, 0]);
    out
}

fn minimal_wav() -> Vec<u8> {
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36_u32 + 8).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&44_100_u32.to_le_bytes());
    wav.extend_from_slice(&88_200_u32.to_le_bytes());
    wav.extend_from_slice(&2_u16.to_le_bytes());
    wav.extend_from_slice(&16_u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&8_u32.to_le_bytes());
    wav.extend_from_slice(&[0_u8; 8]);
    wav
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
        is_dsd: false,
        wave: vec![],
        cover_path: None,
        audio_path: path,
    }
}

#[test]
fn cover_edit_round_trips_mp3_flac_and_wav() {
    let dir = std::env::temp_dir().join(format!("orbis-lib-cover-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let png = TINY_PNG.to_vec();

    for (id, fmt, name, bytes) in
        [("m1", "MP3", "song.mp3", minimal_mp3()), ("f1", "FLAC", "song.flac", minimal_flac()), ("w1", "WAV", "song.wav", minimal_wav())]
    {
        let path = dir.join(name);
        fs::write(&path, bytes).unwrap();
        let tr = track_for(id, fmt, path.clone());
        apply_cover_edit_one(&tr, &CoverEdit::Replace { bytes: png.clone(), mime: "image/png".into() }, false).unwrap();
        let (got, mime) = read_embedded_cover(&path).unwrap().expect("cover written");
        assert_eq!((got, mime), (png.clone(), "image/png".into()));
        apply_cover_edit_one(&tr, &CoverEdit::Remove, false).unwrap();
        assert!(read_embedded_cover(&path).unwrap().is_none(), "cover removed for {fmt}");
    }

    let mp3_other = dir.join("other_pic.mp3");
    fs::write(&mp3_other, minimal_mp3()).unwrap();
    let mut id3 = Id3v2Tag::default();
    let _ = id3.insert_picture(lofty::picture::Picture::new_unchecked(lofty::picture::PictureType::Other, Some(lofty::picture::MimeType::Png), None, png));
    id3.save_to_path(&mp3_other, WriteOptions::default()).unwrap();
    let tr_other = track_for("m2", "MP3", mp3_other.clone());
    assert!(read_embedded_cover(&mp3_other).unwrap().is_some());
    apply_cover_edit_one(&tr_other, &CoverEdit::Remove, false).unwrap();
    assert!(read_embedded_cover(&mp3_other).unwrap().is_none());
    let _ = fs::remove_dir_all(&dir);
}
