use super::*;
use std::f64::consts::TAU;

fn write_wav(name: &str, sr: u32, frames: u32, f: impl Fn(u32) -> (i16, i16)) -> std::path::PathBuf {
    let wav = std::env::temp_dir().join(format!("orbis-spectro-{name}-{}.wav", std::process::id()));
    let mut b = Vec::new();
    for chunk in [
        &b"RIFF"[..],
        &(36 + frames * 4).to_le_bytes(),
        b"WAVEfmt ",
        &16_u32.to_le_bytes(),
        &1_u16.to_le_bytes(),
        &2_u16.to_le_bytes(),
        &sr.to_le_bytes(),
        &(sr * 4).to_le_bytes(),
        &4_u16.to_le_bytes(),
        &16_u16.to_le_bytes(),
        b"data",
        &(frames * 4).to_le_bytes(),
    ] {
        b.extend_from_slice(chunk);
    }
    for i in 0..frames {
        let (l, r) = f(i);
        b.extend_from_slice(&l.to_le_bytes());
        b.extend_from_slice(&r.to_le_bytes());
    }
    std::fs::write(&wav, b).unwrap();
    wav
}

fn sine(i: u32, hz: f64, sr: u32) -> i16 {
    (16_384.0 * (TAU * hz * f64::from(i) / f64::from(sr)).sin()) as i16
}

fn row_of(hz: f64, nyquist: f64, rows: usize) -> usize {
    (hz / nyquist * rows as f64) as usize
}

#[test]
fn tone_lands_in_its_row_and_ultrasonic_is_dark() {
    let wav = write_wav("tone", 96_000, 192_000, |i| {
        let s = sine(i, 1_000.0, 96_000);
        (s, s)
    });
    let s = compute_spectrogram(&wav, 2.0, 200, 512, &AtomicBool::new(false), |_, _| {}).unwrap();
    let _ = std::fs::remove_file(&wav);
    assert_eq!(s.sample_rate, 96_000);
    let row_1k = row_of(1_000.0, 48_000.0, 512);
    let col = 100;
    let brightest = (0..512).max_by_key(|&r| s.at(col, r)).unwrap();
    assert!(brightest.abs_diff(row_1k) <= 1, "brightest row {brightest}, expected ~{row_1k}");
    assert!(s.at(col, brightest) > 230, "0.5 FS sine ≈ -6 dBFS, got {}", s.at(col, brightest));
    let row_22k = row_of(22_050.0, 48_000.0, 512);
    assert!((row_22k..512).all(|r| s.at(col, r) < 40), "ultrasonic band must be near the floor");
}

#[test]
fn side_only_content_is_not_cancelled() {
    let wav = write_wav("side", 48_000, 96_000, |i| {
        let s = sine(i, 5_000.0, 48_000);
        (s, -s)
    });
    let s = compute_spectrogram(&wav, 2.0, 100, 256, &AtomicBool::new(false), |_, _| {}).unwrap();
    let _ = std::fs::remove_file(&wav);
    let row_5k = row_of(5_000.0, 24_000.0, 256);
    assert!(s.at(50, row_5k) > 200, "side-only tone got {}", s.at(50, row_5k));
}

#[test]
fn short_file_fills_every_column() {
    let wav = write_wav("short", 44_100, 2_205, |i| {
        let s = sine(i, 1_000.0, 44_100);
        (s, s)
    });
    let s = compute_spectrogram(&wav, 0.05, 1200, 512, &AtomicBool::new(false), |_, _| {}).unwrap();
    let _ = std::fs::remove_file(&wav);
    assert_eq!(s.db.len(), 1200 * 512);
    let row_1k = row_of(1_000.0, 22_050.0, 512);
    assert!((0..1200).all(|c| s.at(c, row_1k) > 150), "tone must show in every column");
}

#[test]
fn cancel_returns_error() {
    let wav = write_wav("cancel", 44_100, 44_100, |_| (0, 0));
    let r = compute_spectrogram(&wav, 1.0, 200, 64, &AtomicBool::new(true), |_, _| {});
    let _ = std::fs::remove_file(&wav);
    assert!(matches!(r, Err(crate::Error::Cancelled)));
}

#[test]
fn unknown_duration_is_an_error() {
    let wav = write_wav("nodur", 44_100, 44_100, |_| (0, 0));
    let r = compute_spectrogram(&wav, 0.0, 200, 64, &AtomicBool::new(false), |_, _| {});
    let _ = std::fs::remove_file(&wav);
    assert!(matches!(r, Err(crate::Error::UnknownDuration)), "duration 0 would smear the whole track into one column");
}

fn write_wav24(name: &str, sr: u32, frames: u32, f: impl Fn(u32) -> i32) -> std::path::PathBuf {
    let wav = std::env::temp_dir().join(format!("orbis-spectro24-{name}-{}.wav", std::process::id()));
    let mut b = Vec::new();
    for chunk in [
        &b"RIFF"[..],
        &(36 + frames * 6).to_le_bytes(),
        b"WAVEfmt ",
        &16_u32.to_le_bytes(),
        &1_u16.to_le_bytes(),
        &2_u16.to_le_bytes(),
        &sr.to_le_bytes(),
        &(sr * 6).to_le_bytes(),
        &6_u16.to_le_bytes(),
        &24_u16.to_le_bytes(),
        b"data",
        &(frames * 6).to_le_bytes(),
    ] {
        b.extend_from_slice(chunk);
    }
    for i in 0..frames {
        let v = f(i).to_le_bytes();
        b.extend_from_slice(&v[..3]);
        b.extend_from_slice(&v[..3]);
    }
    std::fs::write(&wav, b).unwrap();
    wav
}

fn fits16(name: &str, f: impl Fn(u32) -> i32) -> bool {
    let wav = write_wav24(name, 96_000, 9_600, f);
    let s = compute_spectrogram(&wav, 0.1, 10, 16, &AtomicBool::new(false), |_, _| {}).unwrap();
    let _ = std::fs::remove_file(&wav);
    s.fits_16bit
}

#[test]
fn padded_24bit_wav_fits_16bit() {
    assert!(fits16("padded", |i| i32::from(sine(i, 1_000.0, 96_000)) << 8));
}

#[test]
fn true_24bit_wav_does_not_fit_16bit() {
    assert!(!fits16("true24", |i| (i32::from(sine(i, 1_000.0, 96_000)) << 8) + (i as i32 % 7) - 3));
}

#[test]
fn silent_file_is_not_flagged_16bit() {
    assert!(!fits16("silent", |_| 0));
}

#[test]
fn on_column_reports_every_column_in_order() {
    let wav = write_wav("cols", 44_100, 88_200, |i| {
        let s = sine(i, 1_000.0, 44_100);
        (s, s)
    });
    let mut seen = Vec::new();
    let s = compute_spectrogram(&wav, 2.0, 50, 32, &AtomicBool::new(false), |c, rows| {
        assert_eq!(rows.len(), 32);
        seen.push(c);
    })
    .unwrap();
    let _ = std::fs::remove_file(&wav);
    assert!(seen.windows(2).all(|w| w[0] < w[1]), "in order");
    assert!(seen.len() >= 48, "the tail is analysed too, got {} of 50", seen.len());
    assert_eq!(s.cols, 50);
}

#[test]
fn dsd_analysis_rate() {
    assert_eq!(analysis_rate(2_822_400, true), 88_200);
    assert_eq!(analysis_rate(96_000, false), 96_000);
}
