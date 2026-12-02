//! Small WAV files for tests here and in dependent crates (feature `test-support`).

/// A 16-bit PCM WAV at `rate` Hz holding `samples`, interleaved over `channels`.
pub fn wav(rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
    let data = u32::try_from(samples.len() * 2).unwrap_or(u32::MAX);
    let block = channels * 2;
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    for chunk in [&b"RIFF"[..], &(36 + data).to_le_bytes(), b"WAVEfmt ", &16_u32.to_le_bytes(), &1_u16.to_le_bytes(), &channels.to_le_bytes()] {
        out.extend_from_slice(chunk);
    }
    for chunk in [&rate.to_le_bytes()[..], &(rate * u32::from(block)).to_le_bytes(), &block.to_le_bytes(), &16_u16.to_le_bytes(), b"data", &data.to_le_bytes()]
    {
        out.extend_from_slice(chunk);
    }
    out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    out
}

/// Serves `bytes`, then fails with `fail` (a dropped NAS, an unplugged disk) or, with `None`, ends like a truncated file.
pub struct CutReader {
    bytes: std::io::Cursor<Vec<u8>>,
    fail: Option<std::io::ErrorKind>,
}

impl CutReader {
    pub fn new(bytes: Vec<u8>, fail: Option<std::io::ErrorKind>) -> Self {
        Self { bytes: std::io::Cursor::new(bytes), fail }
    }
}

impl std::io::Read for CutReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match (self.bytes.read(buf)?, self.fail) {
            (0, Some(kind)) => Err(kind.into()),
            (n, _) => Ok(n),
        }
    }
}
