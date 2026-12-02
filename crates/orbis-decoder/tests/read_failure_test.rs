//! A read that fails mid-track (a dropped NAS, an unplugged disk) is kept as the track's read error; a file that just
//! ends early is not an error.
#![allow(clippy::unwrap_used)]

use orbis_decoder::AudioSource;
use std::io::{self, ErrorKind, Read};

const FRAMES: u32 = 48_000;

/// A 48 kHz stereo 16-bit WAV of `FRAMES` frames of silence.
fn wav() -> Vec<u8> {
    let data = FRAMES * 4;
    let mut out = Vec::new();
    for chunk in [&b"RIFF"[..], &(36 + data).to_le_bytes(), b"WAVEfmt ", &16_u32.to_le_bytes(), &1_u16.to_le_bytes(), &2_u16.to_le_bytes()] {
        out.extend_from_slice(chunk);
    }
    for chunk in [&48_000_u32.to_le_bytes()[..], &(48_000_u32 * 4).to_le_bytes(), &4_u16.to_le_bytes(), &16_u16.to_le_bytes(), b"data", &data.to_le_bytes()] {
        out.extend_from_slice(chunk);
    }
    out.resize(out.len() + data as usize, 0);
    out
}

/// Serves the first `cut` bytes of `data`, then fails with `kind`, or ends (`None`) like a truncated file.
struct CutReader {
    data: Vec<u8>,
    pos: usize,
    cut: usize,
    kind: Option<ErrorKind>,
}

impl Read for CutReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pos >= self.cut {
            return self.kind.map_or(Ok(0), |k| Err(k.into()));
        }
        let n = buf.len().min(self.cut - self.pos);
        buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

/// Plays the stream cut after a quarter of its audio to the end and returns the frames read.
fn play_cut(kind: Option<ErrorKind>) -> (AudioSource, usize) {
    let data = wav();
    let cut = 44 + (FRAMES as usize * 4) / 4;
    let mut source = AudioSource::open_stream(CutReader { data, pos: 0, cut, kind }, "wav", 48_000).unwrap();
    let (mut block, mut frames) = (vec![0.0_f32; 2_048], 0);
    loop {
        let n = source.fill_stereo(&mut block);
        if n == 0 {
            break;
        }
        frames += n;
    }
    (source, frames)
}

#[test]
fn io_error_mid_track_is_not_end_of_stream() {
    let (source, frames) = play_cut(Some(ErrorKind::BrokenPipe));
    assert!(source.ended, "the track still ends where the read failed");
    assert!(frames < FRAMES as usize, "{frames}");
    assert!(source.read_error().is_some_and(|e| !e.is_empty()));
}

#[test]
fn truncated_file_still_ends_silently() {
    let (source, frames) = play_cut(None);
    assert!(source.ended && frames > 0 && frames < FRAMES as usize, "{frames}");
    assert_eq!(source.read_error(), None);
}

#[test]
fn a_full_read_is_not_a_read_error() {
    let mut source = AudioSource::open_stream(io::Cursor::new(wav()), "wav", 48_000).unwrap();
    let mut block = vec![0.0_f32; 2_048];
    while source.fill_stereo(&mut block) > 0 {}
    assert_eq!(source.read_error(), None);
}
