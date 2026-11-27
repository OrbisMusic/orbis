use anyhow::{Context, Result};
use std::f64::consts::PI;
use std::fs::File;
use std::path::Path;
use symphonia::core::audio::{AudioBufferRef, SampleBuffer, SignalSpec};
use symphonia::core::codecs::{CODEC_TYPE_NULL, Decoder, DecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

/// 2nd-order Butterworth low-pass anti-aliasing filter for decimation (`src_rate > out_rate`).
#[derive(Debug, Clone, Copy)]
struct AntiAliasLpf {
    b0: f64, b1: f64, b2: f64, a1: f64, a2: f64,
    z1: [f64; 2],
    z2: [f64; 2],
}

impl AntiAliasLpf {
    fn new(src_rate: u32, out_rate: u32) -> Option<Self> {
        if src_rate <= out_rate { return None; }
        let cutoff = (f64::from(out_rate) * 0.45).min(f64::from(src_rate) * 0.48);
        let w0 = 2.0 * PI * cutoff / f64::from(src_rate);
        let alpha = w0.sin() / (2.0 * std::f64::consts::FRAC_1_SQRT_2);
        let (cos_w0, a0) = (w0.cos(), 1.0 + alpha);
        Some(Self {
            b0: ((1.0 - cos_w0) * 0.5) / a0,
            b1: (1.0 - cos_w0) / a0,
            b2: ((1.0 - cos_w0) * 0.5) / a0,
            a1: (-2.0 * cos_w0) / a0,
            a2: (1.0 - alpha) / a0,
            z1: [0.0; 2],
            z2: [0.0; 2],
        })
    }

    #[inline]
    fn reset(&mut self) { self.z1 = [0.0; 2]; self.z2 = [0.0; 2]; }

    #[inline]
    fn process(&mut self, frame: [f32; 2]) -> [f32; 2] {
        let mut out = [0.0_f32; 2];
        for ch in 0..2 {
            let x = if frame[ch].is_finite() { f64::from(frame[ch]) } else { 0.0 };
            let y = self.b0 * x + self.z1[ch];
            let z1 = self.b1 * x - self.a1 * y + self.z2[ch];
            let z2 = self.b2 * x - self.a2 * y;
            if y.is_finite() && z1.is_finite() && z2.is_finite() {
                (self.z1[ch], self.z2[ch], out[ch]) = (z1, z2, y as f32);
            } else {
                (self.z1[ch], self.z2[ch]) = (0.0, 0.0);
            }
        }
        out
    }
}

struct FrameExtractor {
    aa_filter: Option<AntiAliasLpf>,
    sample_buf: Option<SampleBuffer<f32>>,
    sample_spec: Option<(u64, SignalSpec)>,
    frames: Vec<[f32; 2]>,
    idx: usize,
}

impl FrameExtractor {
    fn new(src_rate: u32, out_rate: u32) -> Self {
        Self { aa_filter: AntiAliasLpf::new(src_rate, out_rate), sample_buf: None, sample_spec: None, frames: Vec::new(), idx: 0 }
    }

    fn reset(&mut self) {
        self.frames.clear();
        self.idx = 0;
        if let Some(ref mut lpf) = self.aa_filter { lpf.reset(); }
    }

    fn extract(&mut self, buf: AudioBufferRef<'_>) {
        let spec = *buf.spec();
        let channels = spec.channels.count().max(1);
        let frames = buf.frames();
        let needed = frames as u64;
        let needs_new = !matches!(self.sample_spec, Some((cap, prev)) if cap >= needed && prev == spec);
        if needs_new {
            self.sample_buf = Some(SampleBuffer::<f32>::new(needed, spec));
            self.sample_spec = Some((needed, spec));
        }
        let sample_buf = self.sample_buf.as_mut().expect("sample_buf initialized");
        sample_buf.copy_interleaved_ref(buf);
        self.frames.clear();
        self.frames.reserve(frames);
        for chunk in sample_buf.samples().chunks(channels) {
            let l = chunk.first().copied().unwrap_or(0.0);
            let r = chunk.get(1).copied().unwrap_or(l);
            let pair = self.aa_filter.as_mut().map_or([l, r], |lpf| lpf.process([l, r]));
            self.frames.push(pair);
        }
        self.idx = 0;
    }
}

pub struct DecodedStream {
    reader: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    pub src_rate: u32,
    out_rate: u32,
    resample_pos: f64,
    prev_pair: [f32; 2],
    ext: FrameExtractor,
    pub position_secs: f64,
    pub ended: bool,
}

impl DecodedStream {
    pub fn open(path: &Path, out_rate: u32) -> Result<Self> {
        let file = File::open(path).with_context(|| format!("open {}", path.display()))?;
        let mss = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }
        let probed = symphonia::default::get_probe().format(
            &hint,
            mss,
            &FormatOptions { enable_gapless: true, ..Default::default() },
            &MetadataOptions::default(),
        )?;
        let reader = probed.format;
        let track = reader
            .tracks()
            .iter()
            .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
            .context("no supported audio track")?;
        let track_id = track.id;
        let src_rate = track.codec_params.sample_rate.unwrap_or(44_100).max(8_000);
        let out_rate = out_rate.max(8_000);
        let decoder = symphonia::default::get_codecs()
            .make(&track.codec_params, &DecoderOptions::default())?;

        Ok(Self {
            reader,
            decoder,
            track_id,
            src_rate,
            out_rate,
            resample_pos: 0.0,
            prev_pair: [0.0; 2],
            ext: FrameExtractor::new(src_rate, out_rate),
            position_secs: 0.0,
            ended: false,
        })
    }

    pub fn seek(&mut self, seconds: f64) -> bool {
        let safe = if seconds.is_finite() { seconds.max(0.0) } else { 0.0 };
        let whole = safe.floor() as u64;
        let frac = (safe - whole as f64).clamp(0.0, 0.999_999);
        let target = SeekTo::Time { time: Time::new(whole, frac), track_id: Some(self.track_id) };
        if self.reader.seek(SeekMode::Accurate, target).is_err() {
            return false;
        }
        self.decoder.reset();
        self.ext.reset();
        self.resample_pos = 0.0;
        self.prev_pair = [0.0; 2];
        self.position_secs = safe;
        self.ended = false;
        true
    }

    fn decode_next_packet(&mut self) -> bool {
        loop {
            let packet = match self.reader.next_packet() {
                Ok(pkt) => pkt,
                Err(_) => {
                    self.ended = true;
                    return false;
                }
            };
            if packet.track_id() != self.track_id {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(audio_buf) => {
                    self.ext.extract(audio_buf);
                    if !self.ext.frames.is_empty() {
                        return true;
                    }
                }
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(_) => {
                    self.ended = true;
                    return false;
                }
            }
        }
    }

    /// Fills `out` with interleaved stereo `f32` samples at `out_rate`, returning frames written.
    pub fn fill_stereo(&mut self, out: &mut [f32]) -> usize {
        if self.ended {
            return 0;
        }
        let ratio = f64::from(self.src_rate) / f64::from(self.out_rate);
        let mut written_frames = 0;

        for pair_out in out.as_chunks_mut::<2>().0 {
            while self.ext.idx >= self.ext.frames.len() {
                if !self.decode_next_packet() {
                    self.position_secs += (written_frames as f64) / f64::from(self.out_rate);
                    return written_frames;
                }
            }
            if self.src_rate == self.out_rate {
                let frame = self.ext.frames[self.ext.idx];
                self.prev_pair = frame;
                self.ext.idx += 1;
                *pair_out = frame;
            } else {
                let next = self.ext.frames[self.ext.idx];
                let t = self.resample_pos as f32;
                pair_out[0] = self.prev_pair[0] + t * (next[0] - self.prev_pair[0]);
                pair_out[1] = self.prev_pair[1] + t * (next[1] - self.prev_pair[1]);
                self.resample_pos += ratio;
                while self.resample_pos >= 1.0 {
                    self.resample_pos -= 1.0;
                    self.prev_pair = self.ext.frames.get(self.ext.idx).copied().unwrap_or(self.prev_pair);
                    self.ext.idx += 1;
                    if self.ext.idx >= self.ext.frames.len() && !self.decode_next_packet() {
                        break;
                    }
                }
            }
            written_frames += 1;
        }

        self.position_secs += (written_frames as f64) / f64::from(self.out_rate);
        written_frames
    }
}
