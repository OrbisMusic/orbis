//! A track's spectrogram as the Spectrogram drawer shows it (`orbis-analysis` computes it).

/// The level row value 0 stands for (dBFS).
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
