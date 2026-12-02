use anyhow::{Result, bail};
use orbis_decoder::AudioSource;
use orbis_dsp::convolution::{Complex64, fft_radix2};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

pub const SPECTRO_FFT: usize = 4096;
pub const DB_FLOOR: f32 = -120.0;

/// Full-track spectrogram at the file's native rate. `db` is column-major, row 0 = 0 Hz,
/// 0 = `DB_FLOOR` dBFS, 255 = 0 dBFS (full-scale sine).
#[derive(Debug, Clone)]
pub struct Spectrogram {
    pub sample_rate: u32,
    pub duration_s: f32,
    pub cols: usize,
    pub rows: usize,
    pub db: Vec<u8>,
    /// Every decoded sample is an exact 16-bit value (and the file isn't silent): a "24-bit" file that is padded 16-bit.
    pub fits_16bit: bool,
}

impl Spectrogram {
    pub fn at(&self, col: usize, row: usize) -> u8 {
        self.db[col * self.rows + row]
    }
}

/// DSD decodes to 88.2 kHz PCM; analysing higher would only upsample (an empty band that reads as a fake cutoff).
pub fn analysis_rate(src_rate: u32, is_dsd: bool) -> u32 {
    if is_dsd { 88_200 } else { src_rate }
}

/// Streams the file once: Hann-windowed FFTs of L and R (per-bin max, so side-only content survives),
/// mean power per time column, max-folded into `rows`. Memory is O(cols*rows + FFT), not track length.
/// `on_column(col, rows)` fires as each column is finished (columns arrive in order; gap-filled ones are not reported).
pub fn compute_spectrogram(
    path: &Path,
    duration_s: f64,
    cols: usize,
    rows: usize,
    cancel: &AtomicBool,
    mut on_column: impl FnMut(usize, &[u8]),
) -> Result<Spectrogram> {
    let (cols, rows) = (cols.max(1), rows.max(1));
    if !(duration_s.is_finite() && duration_s > 0.0) {
        bail!("unknown track duration");
    }
    let probe = AudioSource::open(path, 44_100)?;
    let rate = analysis_rate(probe.src_rate, probe.is_dsd);
    drop(probe);
    let mut src = AudioSource::open(path, rate)?;

    let total = ((duration_s * f64::from(rate)) as usize).max(1);
    let hop = (total / cols).clamp(256, SPECTRO_FFT);
    let mut acc = Accumulator::new(cols, rows);
    let (mut buf_l, mut buf_r) = (Vec::with_capacity(SPECTRO_FFT * 2), Vec::with_capacity(SPECTRO_FFT * 2));
    let mut start = 0_usize; // frame index of buf[0]
    let mut chunk = vec![0.0_f32; 8_192];
    let (mut all_16bit, mut any_signal) = (true, false);
    loop {
        if cancel.load(Ordering::Relaxed) {
            bail!("cancelled");
        }
        let frames = src.fill_stereo(&mut chunk);
        if frames == 0 {
            break;
        }
        for &x in &chunk[..frames * 2] {
            all_16bit &= (x * 32_768.0).fract() == 0.0;
            any_signal |= x != 0.0;
        }
        for f in chunk[..frames * 2].as_chunks::<2>().0 {
            buf_l.push(f[0]);
            buf_r.push(f[1]);
        }
        while buf_l.len() >= SPECTRO_FFT {
            if let Some(done) = acc.add_window(&buf_l[..SPECTRO_FFT], &buf_r[..SPECTRO_FFT], (start * cols / total).min(cols - 1)) {
                on_column(done, acc.column(done));
            }
            buf_l.drain(..hop);
            buf_r.drain(..hop);
            start += hop;
        }
    }
    // Tail (and files shorter than one window): zero-pad windows that are at least half real audio,
    // so the last columns hold the track's ending rather than copies; the first window always counts.
    let decoded = start + buf_l.len();
    while start < decoded && (acc.windows == 0 || decoded - start >= SPECTRO_FFT / 2) {
        buf_l.resize(SPECTRO_FFT.max(buf_l.len()), 0.0);
        buf_r.resize(SPECTRO_FFT.max(buf_r.len()), 0.0);
        if let Some(done) = acc.add_window(&buf_l[..SPECTRO_FFT], &buf_r[..SPECTRO_FFT], (start * cols / total).min(cols - 1)) {
            on_column(done, acc.column(done));
        }
        buf_l.drain(..hop);
        buf_r.drain(..hop);
        start += hop;
    }
    let fits_16bit = all_16bit && any_signal;
    Ok(Spectrogram { sample_rate: rate, duration_s: duration_s as f32, cols, rows, db: acc.finish(&mut on_column), fits_16bit })
}

const BINS: usize = SPECTRO_FFT / 2;

struct Accumulator {
    cols: usize,
    rows: usize,
    window: Vec<f64>,
    fft_l: Vec<Complex64>,
    fft_r: Vec<Complex64>,
    power: Vec<f64>, // mean-power sum for the current column
    count: usize,
    col: Option<usize>,
    filled: Vec<bool>,
    db: Vec<u8>,
    windows: usize,
}

impl Accumulator {
    fn new(cols: usize, rows: usize) -> Self {
        let n = SPECTRO_FFT as f64;
        Self {
            cols,
            rows,
            window: (0..SPECTRO_FFT).map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos()).collect(),
            fft_l: vec![Complex64::default(); SPECTRO_FFT],
            fft_r: vec![Complex64::default(); SPECTRO_FFT],
            power: vec![0.0; BINS],
            count: 0,
            col: None,
            filled: vec![false; cols],
            db: vec![0; cols * rows],
            windows: 0,
        }
    }

    /// Returns the column that just completed, if `col` starts a new one.
    fn add_window(&mut self, l: &[f32], r: &[f32], col: usize) -> Option<usize> {
        let done = if self.col.is_some_and(|c| c != col) { self.flush() } else { None };
        self.col = Some(col);
        for (i, w) in self.window.iter().enumerate() {
            self.fft_l[i] = Complex64 { re: f64::from(l[i]) * w, im: 0.0 };
            self.fft_r[i] = Complex64 { re: f64::from(r[i]) * w, im: 0.0 };
        }
        fft_radix2(&mut self.fft_l, false);
        fft_radix2(&mut self.fft_r, false);
        for (b, p) in self.power.iter_mut().enumerate() {
            let (a, c) = (self.fft_l[b], self.fft_r[b]);
            *p += (a.re * a.re + a.im * a.im).max(c.re * c.re + c.im * c.im);
        }
        self.count += 1;
        self.windows += 1;
        done
    }

    fn column(&self, col: usize) -> &[u8] {
        &self.db[col * self.rows..(col + 1) * self.rows]
    }

    fn flush(&mut self) -> Option<usize> {
        let col = self.col.take()?;
        // Hann-windowed full-scale sine peaks at |X| = N/4 -> 0 dBFS.
        let reference = (SPECTRO_FFT as f64 / 4.0).powi(2) * self.count.max(1) as f64;
        for row in 0..self.rows {
            let lo = row * BINS / self.rows;
            let hi = ((row + 1) * BINS / self.rows).max(lo + 1).min(BINS);
            let p = self.power[lo..hi].iter().copied().fold(0.0, f64::max);
            let db = (10.0 * (p / reference).max(1e-30).log10()) as f32;
            let v = ((db.clamp(DB_FLOOR, 0.0) - DB_FLOOR) / -DB_FLOOR * 255.0).round() as u8;
            self.db[col * self.rows + row] = v;
        }
        self.filled[col] = true;
        self.power.fill(0.0);
        self.count = 0;
        Some(col)
    }

    /// Columns no window landed in (short tracks) copy their neighbour, so the image has no gaps.
    fn finish(mut self, on_column: &mut impl FnMut(usize, &[u8])) -> Vec<u8> {
        if let Some(c) = self.flush() {
            on_column(c, self.column(c));
        }
        let rows = self.rows;
        let Some(first) = self.filled.iter().position(|&f| f) else { return self.db };
        for c in 0..self.cols {
            if !self.filled[c] {
                let src = if c < first { first } else { c - 1 };
                self.db.copy_within(src * rows..(src + 1) * rows, c * rows);
            }
        }
        self.db
    }
}

#[cfg(test)]
mod tests {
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
        assert!(r.is_err());
    }

    #[test]
    fn unknown_duration_is_an_error() {
        let wav = write_wav("nodur", 44_100, 44_100, |_| (0, 0));
        let r = compute_spectrogram(&wav, 0.0, 200, 64, &AtomicBool::new(false), |_, _| {});
        let _ = std::fs::remove_file(&wav);
        assert!(r.is_err(), "duration 0 would smear the whole track into one column");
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
}
