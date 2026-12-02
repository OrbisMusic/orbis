mod audio_toolbox_dec;
mod dsd_parse;
pub mod dsf_dff;
mod error;
mod symphonia_dec;

pub use audio_toolbox_dec::{AudioToolboxInfo, ExtAudioDecoder, probe_native_audio};
pub use dsf_dff::{DsdContainer, DsdMeta, DsdStream};
pub use error::{Error, Result};

use orbis_dsp::SincResampler;
use std::path::Path;
use symphonia_dec::SymphoniaInner;

#[allow(clippy::large_enum_variant)] // one value per open track, never moved in a hot path
enum SourceKind {
    Symphonia(SymphoniaInner),
    AudioToolbox(ExtAudioDecoder),
    Dsd { stream: DsdStream, resampler: SincResampler, scratch: Vec<f32>, out_frames: Vec<[f32; 2]>, out_idx: usize },
}

pub struct AudioSource {
    kind: SourceKind,
    pub src_rate: u32,
    pub out_rate: u32,
    pub is_dsd: bool,
    pub position_secs: f64,
    pub ended: bool,
}

impl AudioSource {
    /// Opens a live, unseekable stream (e.g. Ogg FLAC internet radio); `ext` is the container hint.
    pub fn open_stream<R: std::io::Read + Send + Sync + 'static>(reader: R, ext: &str, out_rate: u32) -> Result<Self> {
        let out_rate = out_rate.max(8_000);
        let source = Box::new(symphonia::core::io::ReadOnlySource::new(reader));
        let (inner, src_rate) = SymphoniaInner::open_stream(source, ext, out_rate)?;
        Ok(Self { kind: SourceKind::Symphonia(inner), src_rate, out_rate, is_dsd: false, position_secs: 0.0, ended: false })
    }

    pub fn open(path: &Path, out_rate: u32) -> Result<Self> {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        let out_rate = out_rate.max(8_000);
        if matches!(ext.as_str(), "dsf" | "dff") {
            let stream = DsdStream::open(path)?;
            let pcm_rate = stream.pcm_output_rate();
            let dsd_rate = stream.meta.dsd_rate;
            return Ok(Self {
                kind: SourceKind::Dsd {
                    stream,
                    resampler: SincResampler::new(pcm_rate, out_rate),
                    scratch: vec![0.0; 2048],
                    out_frames: Vec::new(),
                    out_idx: 0,
                },
                src_rate: dsd_rate,
                out_rate,
                is_dsd: true,
                position_secs: 0.0,
                ended: false,
            });
        }
        match SymphoniaInner::open(path, &ext, out_rate) {
            Ok((inner, src_rate)) => Ok(Self { kind: SourceKind::Symphonia(inner), src_rate, out_rate, is_dsd: false, position_secs: 0.0, ended: false }),
            Err(sym_err) => {
                let dec = ExtAudioDecoder::open(path, out_rate).map_err(|_| sym_err)?;
                let src_rate = dec.src_rate;
                Ok(Self { kind: SourceKind::AudioToolbox(dec), src_rate, out_rate, is_dsd: false, position_secs: 0.0, ended: false })
            }
        }
    }

    pub fn seek(&mut self, seconds: f64) -> bool {
        let safe = if seconds.is_finite() { seconds.max(0.0) } else { 0.0 };
        let ok = match &mut self.kind {
            SourceKind::Symphonia(s) => s.seek(safe),
            SourceKind::AudioToolbox(at) => at.seek(safe),
            SourceKind::Dsd { stream, resampler, out_frames, out_idx, .. } => {
                resampler.reset();
                out_frames.clear();
                *out_idx = 0;
                stream.seek(safe)
            }
        };
        if ok {
            self.position_secs = safe;
            self.ended = false;
        }
        ok
    }

    /// Why the file could not be read to its end, if it could not: the first I/O error other than an early end of
    /// file. The stream has ended there; a successful seek forgets it.
    pub fn read_error(&self) -> Option<&str> {
        match &self.kind {
            SourceKind::Symphonia(s) => s.read_error.as_deref(),
            SourceKind::AudioToolbox(at) => at.read_error.as_deref(),
            SourceKind::Dsd { stream, .. } => stream.read_error.as_deref(),
        }
    }

    /// Retargets a DSD source's PCM output rate in place (e.g. DoP dropped back to the shared PCM stream).
    /// Returns `false` for PCM sources, whose decoders fix their output rate at open.
    pub fn set_out_rate(&mut self, out_rate: u32) -> bool {
        let out_rate = out_rate.max(8_000);
        let SourceKind::Dsd { stream, resampler, out_frames, out_idx, .. } = &mut self.kind else { return false };
        *resampler = SincResampler::new(stream.pcm_output_rate(), out_rate);
        out_frames.clear();
        *out_idx = 0;
        self.out_rate = out_rate;
        true
    }

    pub fn fill_dop(&mut self, out: &mut Vec<[u32; 2]>, max_bytes_per_ch: usize) -> usize {
        match &mut self.kind {
            SourceKind::Dsd { stream, .. } => {
                let n = stream.fill_dop(out, max_bytes_per_ch);
                self.position_secs = stream.position_secs;
                self.ended = stream.ended;
                n
            }
            SourceKind::Symphonia(_) | SourceKind::AudioToolbox(_) => 0,
        }
    }

    pub fn fill_stereo(&mut self, out: &mut [f32]) -> usize {
        if self.ended {
            return 0;
        }
        if let SourceKind::AudioToolbox(ref mut at) = self.kind {
            let max_samples = (out.len() / 2) * 2;
            let n = at.fill_stereo(&mut out[..max_samples]);
            if n == 0 {
                self.ended = true;
            }
            self.position_secs += (n as f64) / f64::from(self.out_rate);
            return n;
        }
        let mut written = 0_usize;
        for pair in out.as_chunks_mut::<2>().0 {
            let next_frame = match &mut self.kind {
                SourceKind::Symphonia(s) => s.next_frame(),
                SourceKind::AudioToolbox(_) => None,
                SourceKind::Dsd { stream, resampler, scratch, out_frames, out_idx } => next_dsd_pcm_frame(stream, resampler, scratch, out_frames, out_idx),
            };
            match next_frame {
                Some(f) => {
                    *pair = f;
                    written += 1;
                }
                None => {
                    self.ended = true;
                    break;
                }
            }
        }
        self.position_secs += (written as f64) / f64::from(self.out_rate);
        written
    }
}

fn next_dsd_pcm_frame(
    stream: &mut DsdStream,
    resampler: &mut SincResampler,
    scratch: &mut [f32],
    out_frames: &mut Vec<[f32; 2]>,
    out_idx: &mut usize,
) -> Option<[f32; 2]> {
    while *out_idx >= out_frames.len() {
        out_frames.clear();
        *out_idx = 0;
        let n = stream.fill_pcm_f32(scratch);
        if n == 0 {
            return None;
        }
        resampler.process_stereo_f32(scratch[..n * 2].as_chunks::<2>().0, out_frames);
    }
    let f = out_frames[*out_idx];
    *out_idx += 1;
    Some(f)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_seek_forgets_the_read_error() {
        // 48 kHz mono 16-bit WAV holding one second of silence.
        let mut wav = [&b"RIFF"[..], &96_036_u32.to_le_bytes(), b"WAVEfmt ", &[16, 0, 0, 0, 1, 0, 1, 0], &48_000_u32.to_le_bytes()].concat();
        wav.extend_from_slice(&[&96_000_u32.to_le_bytes()[..], &[2, 0, 16, 0], b"data", &96_000_u32.to_le_bytes(), &[0; 96_000]].concat());
        let path = std::env::temp_dir().join(format!("orbis-dec-seek-{}.wav", std::process::id()));
        std::fs::write(&path, wav).unwrap();
        let mut source = AudioSource::open(&path, 48_000).unwrap();
        let _ = std::fs::remove_file(&path);
        let SourceKind::Symphonia(s) = &mut source.kind else { panic!("WAV opens with Symphonia") };
        s.read_error = Some("host is down".into());
        assert!(source.seek(0.0));
        assert_eq!(source.read_error(), None);
    }
}
