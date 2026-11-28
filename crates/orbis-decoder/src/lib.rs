pub mod audio_toolbox;
mod audio_toolbox_dec;
pub mod cue;
mod dsd_parse;
pub mod dsf_dff;
mod symphonia_dec;

pub use audio_toolbox::{AudioToolboxInfo, probe_native_audio};
pub use audio_toolbox_dec::ExtAudioDecoder;
pub use cue::{CueTrack, parse_cue_sheet};
pub use dsf_dff::{DsdContainer, DsdMeta, DsdStream};

use anyhow::Result;
use orbis_dsp::SincResampler;
use std::path::Path;
use symphonia_dec::SymphoniaInner;

enum SourceKind {
    Symphonia(SymphoniaInner),
    AudioToolbox(ExtAudioDecoder),
    Dsd {
        stream: DsdStream,
        resampler: SincResampler,
        scratch: Vec<f32>,
        out_frames: Vec<[f32; 2]>,
        out_idx: usize,
    },
}

pub struct AudioSource {
    kind: SourceKind,
    pub src_rate: u32,
    pub out_rate: u32,
    pub is_dsd: bool,
    pub slice_end_secs: Option<f64>,
    pub position_secs: f64,
    pub ended: bool,
}

impl AudioSource {
    pub fn open(path: &Path, out_rate: u32) -> Result<Self> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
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
                slice_end_secs: None,
                position_secs: 0.0,
                ended: false,
            });
        }
        match SymphoniaInner::open(path, &ext, out_rate) {
            Ok((inner, src_rate)) => Ok(Self {
                kind: SourceKind::Symphonia(inner),
                src_rate,
                out_rate,
                is_dsd: false,
                slice_end_secs: None,
                position_secs: 0.0,
                ended: false,
            }),
            Err(sym_err) => {
                let dec = ExtAudioDecoder::open(path, out_rate).map_err(|_| sym_err)?;
                let src_rate = dec.src_rate;
                Ok(Self {
                    kind: SourceKind::AudioToolbox(dec),
                    src_rate,
                    out_rate,
                    is_dsd: false,
                    slice_end_secs: None,
                    position_secs: 0.0,
                    ended: false,
                })
            }
        }
    }

    pub fn open_cue_slice(cue: &CueTrack, out_rate: u32) -> Result<Self> {
        let mut src = Self::open(&cue.audio_path, out_rate)?;
        if cue.start_secs > 0.0 {
            src.seek(cue.start_secs);
        }
        src.slice_end_secs = cue.end_secs;
        Ok(src)
    }

    pub fn seek(&mut self, seconds: f64) -> bool {
        let safe = if seconds.is_finite() {
            seconds.max(0.0)
        } else {
            0.0
        };
        let ok = match &mut self.kind {
            SourceKind::Symphonia(s) => s.seek(safe),
            SourceKind::AudioToolbox(at) => at.seek(safe),
            SourceKind::Dsd {
                stream,
                resampler,
                out_frames,
                out_idx,
                ..
            } => {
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
            let mut max_frames = out.len() / 2;
            if let Some(end) = self.slice_end_secs {
                let rem = ((end - self.position_secs).max(0.0) * f64::from(self.out_rate)).floor()
                    as usize;
                max_frames = max_frames.min(rem);
                if max_frames == 0 {
                    self.ended = true;
                    return 0;
                }
            }
            let n = at.fill_stereo(&mut out[..max_frames * 2]);
            if n == 0 {
                self.ended = true;
            }
            self.position_secs += (n as f64) / f64::from(self.out_rate);
            return n;
        }
        let mut written = 0_usize;
        for pair in out.as_chunks_mut::<2>().0 {
            if let Some(end) = self.slice_end_secs
                && self.position_secs + (written as f64 / f64::from(self.out_rate)) >= end
            {
                self.ended = true;
                break;
            }
            let next_frame = match &mut self.kind {
                SourceKind::Symphonia(s) => s.next_frame(),
                SourceKind::AudioToolbox(_) => None,
                SourceKind::Dsd {
                    stream,
                    resampler,
                    scratch,
                    out_frames,
                    out_idx,
                } => next_dsd_pcm_frame(stream, resampler, scratch, out_frames, out_idx),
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
        let pairs: Vec<[f32; 2]> = scratch[..n * 2].as_chunks::<2>().0.to_vec();
        resampler.process_stereo_f32(&pairs, out_frames);
    }
    let f = out_frames[*out_idx];
    *out_idx += 1;
    Some(f)
}
