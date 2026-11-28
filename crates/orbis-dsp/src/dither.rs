/// Decorrelated PRNG 2-LSB Triangular PDF (TPDF) dither at 24-bit quantization (Vanderkooy & Lipshitz, 1984).
#[derive(Debug, Clone)]
pub struct TpdfDither24 {
    state: u64,
}

impl Default for TpdfDither24 {
    fn default() -> Self {
        Self {
            state: 0x9E37_79B9_7F4A_7C15,
        }
    }
}

impl TpdfDither24 {
    #[inline]
    pub fn next_sample(&mut self) -> f64 {
        let mut step = || {
            self.state ^= self.state << 13;
            self.state ^= self.state >> 7;
            self.state ^= self.state << 17;
            (self.state as f64 / u64::MAX as f64) - 0.5
        };
        (step() + step()) * (1.0 / 8_388_608.0)
    }
}
