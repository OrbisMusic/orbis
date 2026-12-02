use super::direct_hal::{f32_to_i32_msb, push_pending_dop};
use super::ring_frames_for;
use orbis_audio_mac::HalWordFrame;
use rtrb::RingBuffer;

#[test]
fn ir_tap_sum_does_not_scale_with_resample_ratio() {
    // 48 kHz stereo 16-bit WAV holding a single full-scale impulse mid-file.
    let frames = 4_000_u32;
    let mut wav = Vec::new();
    for chunk in [
        &b"RIFF"[..],
        &(36 + frames * 4).to_le_bytes(),
        b"WAVEfmt ",
        &16_u32.to_le_bytes(),
        &1_u16.to_le_bytes(),
        &2_u16.to_le_bytes(),
        &48_000_u32.to_le_bytes(),
        &(48_000_u32 * 4).to_le_bytes(),
        &4_u16.to_le_bytes(),
        &16_u16.to_le_bytes(),
        b"data",
        &(frames * 4).to_le_bytes(),
    ] {
        wav.extend_from_slice(chunk);
    }
    for i in 0..frames {
        let s: i16 = if i == 1_000 { i16::MAX } else { 0 };
        wav.extend_from_slice(&[s.to_le_bytes(), s.to_le_bytes()].concat());
    }
    let path = std::env::temp_dir().join(format!("orbis-ir-impulse-{}.wav", std::process::id()));
    std::fs::write(&path, wav).unwrap();
    for rate in [96_000, 24_000, 48_000] {
        let (ir_l, ir_r) = super::load_ir_channels(&path, rate).expect("load IR");
        let (sl, sr): (f64, f64) = (ir_l.iter().sum(), ir_r.iter().sum());
        assert!((sl - 1.0).abs() < 0.01 && (sr - 1.0).abs() < 0.01, "{rate} Hz: tap sum {sl}/{sr}");
    }
    let _ = std::fs::remove_file(&path);
}

#[test]
fn pending_dop_words_survive_a_full_ring() {
    let (mut prod, mut cons) = RingBuffer::<HalWordFrame>::new(300);
    let mut buf = Vec::new();
    let (mut next, mut got) = (0_u32, Vec::new());
    for _ in 0..20 {
        // DSF refills ~2048 words at once, far more than the ring holds.
        if buf.is_empty() {
            buf.extend((0..2048).map(|i| [next + i, next + i]));
            next += 2048;
        }
        push_pending_dop(&mut prod, 7, &mut buf);
        while let Ok((_, [l, _])) = cons.pop() {
            got.push((l as u32) >> 8);
        }
    }
    assert!(got.len() > 2048);
    assert!(got.iter().enumerate().all(|(i, &w)| w == i as u32), "DoP words lost or reordered");
}

#[test]
fn rings_hold_about_400ms_at_any_rate() {
    assert_eq!(ring_frames_for(352_800), 141_120);
    assert_eq!(ring_frames_for(192_000), 76_800);
    // Low rates keep the old floor.
    assert_eq!(ring_frames_for(8_000), 16_384);
}

#[test]
fn f32_to_i32_msb_scales_and_guards_nan() {
    assert_eq!(f32_to_i32_msb(0.0), 0);
    assert_eq!(f32_to_i32_msb(1.0), i32::MAX);
    assert_eq!(f32_to_i32_msb(-1.0), i32::MIN);
    // Every 16-bit code survives the decoder's f32 scaling bit-exactly.
    for s in i16::MIN..=i16::MAX {
        assert_eq!(f32_to_i32_msb(f32::from(s) / 32_768.0), i32::from(s) << 16, "sample {s}");
    }
    assert_eq!(f32_to_i32_msb(f32::NAN), 0);
}

#[test]
fn a_read_failure_is_reported_once_and_the_track_ends() {
    /// A WAV header promising a second of 48 kHz mono audio, then a dropped connection after a few bytes of it.
    struct Dropped(std::io::Cursor<Vec<u8>>);
    impl std::io::Read for Dropped {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            match self.0.read(buf)? {
                0 => Err(std::io::ErrorKind::BrokenPipe.into()),
                n => Ok(n),
            }
        }
    }
    let mut wav = [&b"RIFF"[..], &96_036_u32.to_le_bytes(), b"WAVEfmt ", &[16, 0, 0, 0, 1, 0, 1, 0], &48_000_u32.to_le_bytes()].concat();
    wav.extend_from_slice(&[&96_000_u32.to_le_bytes()[..], &[2, 0, 16, 0], b"data", &96_000_u32.to_le_bytes(), &[0; 4_000]].concat());
    let mut dec = crate::decoder::DecodedStream::open_stream(Dropped(std::io::Cursor::new(wav)), "wav", 48_000).unwrap();
    let mut block = vec![0.0_f32; 1_024];
    while dec.fill_stereo(&mut block) > 0 {}
    assert!(dec.ended, "the worker takes its usual end-of-track path");
    let tel = super::SharedTelemetry::default();
    super::report_read_error(&dec, &tel);
    assert!(tel.read_failed.lock().unwrap().take().is_some());
    assert_eq!(tel.read_failed.lock().unwrap().take(), None, "one failure, one report");
}
