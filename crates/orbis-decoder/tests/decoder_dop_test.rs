#![allow(clippy::unwrap_used)]

use orbis_decoder::{AudioSource, DsdContainer, DsdStream, probe_native_audio};
use orbis_dsp::{DOP_MARKER_EVEN, DOP_MARKER_ODD};
use std::fs;
use std::path::Path;

fn write_synthetic_dsf(path: &Path, block_bytes: usize, samples_per_ch: u64) {
    let mut bytes = Vec::new();
    let data_payload = block_bytes * 2;
    let total_size = (28 + 52 + 12 + data_payload) as u64;
    bytes.extend_from_slice(b"DSD ");
    bytes.extend_from_slice(&28_u64.to_le_bytes());
    bytes.extend_from_slice(&total_size.to_le_bytes());
    bytes.extend_from_slice(&0_u64.to_le_bytes());
    // fmt chunk (52 bytes)
    bytes.extend_from_slice(b"fmt ");
    bytes.extend_from_slice(&52_u64.to_le_bytes());
    bytes.extend_from_slice(&1_u32.to_le_bytes()); // format version
    bytes.extend_from_slice(&0_u32.to_le_bytes()); // format id = DSD raw
    bytes.extend_from_slice(&2_u32.to_le_bytes()); // stereo channel type
    bytes.extend_from_slice(&2_u32.to_le_bytes()); // channel num = 2
    bytes.extend_from_slice(&2_822_400_u32.to_le_bytes()); // DSD64
    bytes.extend_from_slice(&8_u32.to_le_bytes()); // MSB first
    bytes.extend_from_slice(&samples_per_ch.to_le_bytes());
    bytes.extend_from_slice(&(block_bytes as u32).to_le_bytes());
    bytes.extend_from_slice(&0_u32.to_le_bytes());
    // data chunk
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&((12 + data_payload) as u64).to_le_bytes());
    bytes.extend(vec![0xFF_u8; block_bytes]); // Left = +1.0
    bytes.extend(vec![0x00_u8; block_bytes]); // Right = -1.0
    fs::write(path, bytes).expect("write DSF");
}

fn write_synthetic_dff(path: &Path, payload_bytes: usize) {
    let mut prop = Vec::new();
    prop.extend_from_slice(b"SND ");
    prop.extend_from_slice(b"FS  ");
    prop.extend_from_slice(&4_u64.to_be_bytes());
    prop.extend_from_slice(&2_822_400_u32.to_be_bytes());
    prop.extend_from_slice(b"CHNL");
    prop.extend_from_slice(&2_u64.to_be_bytes());
    prop.extend_from_slice(&2_u16.to_be_bytes());

    let mut body = Vec::new();
    body.extend_from_slice(b"DSD ");
    body.extend_from_slice(b"PROP");
    body.extend_from_slice(&(prop.len() as u64).to_be_bytes());
    body.extend_from_slice(&prop);
    body.extend_from_slice(b"DSD ");
    body.extend_from_slice(&(payload_bytes as u64).to_be_bytes());
    body.extend(vec![0x69_u8; payload_bytes]);

    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"FRM8");
    bytes.extend_from_slice(&(body.len() as u64).to_be_bytes());
    bytes.extend_from_slice(&body);
    fs::write(path, bytes).expect("write DFF");
}

#[test]
fn dsf_and_dff_emit_valid_dop_markers_and_decimate_to_pcm() {
    let dir = std::env::temp_dir().join(format!("orbis-dec-test-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    let dsf = dir.join("test.dsf");
    let dff = dir.join("test.dff");
    write_synthetic_dsf(&dsf, 4096, 4096 * 8);
    write_synthetic_dff(&dff, 1024);

    let mut s = DsdStream::open(&dsf).expect("open DSF");
    assert_eq!(s.meta.container, DsdContainer::Dsf);
    let mut dop = Vec::new();
    let n = s.fill_dop(&mut dop, 4096);
    assert_eq!(n, 2048);
    assert_eq!((dop[0][0] >> 16) as u8, DOP_MARKER_EVEN);
    assert_eq!((dop[1][0] >> 16) as u8, DOP_MARKER_ODD);
    assert_eq!((dop[0][0] & 0xFFFF) as u16, 0xFFFF);
    assert_eq!((dop[0][1] & 0xFFFF) as u16, 0x0000);

    let mut src = AudioSource::open(&dsf, 48_000).expect("open DSF via AudioSource");
    assert!(src.is_dsd);
    let mut pcm = vec![0.0_f32; 512];
    let frames = src.fill_stereo(&mut pcm);
    assert!(frames > 0);
    assert!(pcm[..frames * 2].iter().all(|v| v.is_finite()));

    let mut dff_s = DsdStream::open(&dff).expect("open DFF");
    assert_eq!(dff_s.meta.container, DsdContainer::Dff);
    let mut dff_dop = Vec::new();
    assert!(dff_s.fill_dop(&mut dff_dop, 256) > 0);
    assert_eq!((dff_dop[0][0] & 0xFFFF) as u16, 0x6969);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn dff_skips_pad_byte_after_odd_sized_chunk() {
    let path = std::env::temp_dir().join(format!("orbis-dff-pad-{}.dff", std::process::id()));
    let mut body = Vec::new();
    body.extend_from_slice(b"DSD ");
    body.extend_from_slice(b"COMT");
    body.extend_from_slice(&3_u64.to_be_bytes());
    body.extend_from_slice(b"abc\0"); // 3 data bytes + 1 pad byte not counted in the size
    body.extend_from_slice(b"DSD ");
    body.extend_from_slice(&512_u64.to_be_bytes());
    body.extend(vec![0x69_u8; 512]);
    let mut bytes = b"FRM8".to_vec();
    bytes.extend_from_slice(&(body.len() as u64).to_be_bytes());
    bytes.extend_from_slice(&body);
    fs::write(&path, bytes).unwrap();
    let s = DsdStream::open(&path).expect("odd chunk + pad must not shift the next header");
    assert_eq!(s.meta.data_bytes, 512);
    let _ = fs::remove_file(&path);
}

#[test]
fn dsf_last_block_padding_is_never_output() {
    let dsf = std::env::temp_dir().join(format!("orbis-dsf-pad-{}.dsf", std::process::id()));
    // 1001 real bytes per channel (last byte partial), the rest of the 4096-byte block is padding.
    write_synthetic_dsf(&dsf, 4096, 1001 * 8 - 5);
    let mut s = DsdStream::open(&dsf).expect("open DSF");
    assert!((s.meta.duration_secs() - 1001.0 * 8.0 / 2_822_400.0).abs() < 1e-9);
    let mut dop = Vec::new();
    assert_eq!(s.fill_dop(&mut dop, 4096), 500);
    assert_eq!(s.fill_dop(&mut dop, 4096), 0);
    assert!(s.ended);
    let _ = fs::remove_file(&dsf);
}

#[test]
fn audio_toolbox_probes_wav_on_macos() {
    let wav = std::env::temp_dir().join(format!("orbis-at-{}.wav", std::process::id()));
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&44_u32.to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&2_u16.to_le_bytes());
    bytes.extend_from_slice(&48_000_u32.to_le_bytes());
    bytes.extend_from_slice(&(48_000_u32 * 4).to_le_bytes());
    bytes.extend_from_slice(&4_u16.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&8_u32.to_le_bytes());
    bytes.extend_from_slice(&[0_u8; 8]);
    fs::write(&wav, bytes).expect("write wav");

    #[cfg(target_os = "macos")]
    {
        let info = probe_native_audio(&wav).expect("AudioToolbox should probe WAV on macOS");
        assert_eq!(info.sample_rate, 48_000);
        assert_eq!(info.channels, 2);
    }
    let _ = fs::remove_file(&wav);
}

#[test]
fn malformed_dsf_dff_are_rejected_safely() {
    let dir = std::env::temp_dir().join(format!("orbis-dec-sec-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);

    // Malformed DSF with huge block_per_ch (u32::MAX) must fail cleanly without OOM.
    let bad_dsf = dir.join("bad.dsf");
    let mut dsf = Vec::new();
    dsf.extend_from_slice(b"DSD ");
    dsf.extend_from_slice(&28_u64.to_le_bytes());
    dsf.extend_from_slice(&92_u64.to_le_bytes());
    dsf.extend_from_slice(&0_u64.to_le_bytes());
    dsf.extend_from_slice(b"fmt ");
    dsf.extend_from_slice(&52_u64.to_le_bytes());
    dsf.extend_from_slice(&1_u32.to_le_bytes());
    dsf.extend_from_slice(&0_u32.to_le_bytes());
    dsf.extend_from_slice(&2_u32.to_le_bytes());
    dsf.extend_from_slice(&2_u32.to_le_bytes());
    dsf.extend_from_slice(&2_822_400_u32.to_le_bytes());
    dsf.extend_from_slice(&8_u32.to_le_bytes());
    dsf.extend_from_slice(&0_u64.to_le_bytes());
    dsf.extend_from_slice(&u32::MAX.to_le_bytes());
    dsf.extend_from_slice(&0_u32.to_le_bytes());
    dsf.extend_from_slice(b"data");
    dsf.extend_from_slice(&12_u64.to_le_bytes());
    fs::write(&bad_dsf, dsf).unwrap();
    assert!(DsdStream::open(&bad_dsf).is_err());

    // Malformed DFF with u64::MAX chunk size must fail cleanly without wrapping/hanging.
    let bad_dff = dir.join("bad.dff");
    let mut dff = Vec::new();
    dff.extend_from_slice(b"FRM8");
    dff.extend_from_slice(&32_u64.to_be_bytes());
    dff.extend_from_slice(b"DSD ");
    dff.extend_from_slice(b"PROP");
    dff.extend_from_slice(&u64::MAX.to_be_bytes());
    fs::write(&bad_dff, dff).unwrap();
    assert!(DsdStream::open(&bad_dff).is_err());

    let _ = fs::remove_dir_all(&dir);
}
