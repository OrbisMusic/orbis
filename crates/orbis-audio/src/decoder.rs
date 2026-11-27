use anyhow::{Context, Result};
use std::fs::File;
use std::path::Path;
use symphonia::core::audio::{AudioBufferRef, SampleBuffer};
use symphonia::core::codecs::{CODEC_TYPE_NULL, Decoder, DecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

pub struct DecodedStream {
    reader: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    pub src_rate: u32,
    out_rate: u32,
    resample_pos: f64,
    prev_pair: [f32; 2],
    cur_frames: Vec<[f32; 2]>,
    cur_idx: usize,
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
        let decoder = symphonia::default::get_codecs()
            .make(&track.codec_params, &DecoderOptions::default())?;

        Ok(Self {
            reader,
            decoder,
            track_id,
            src_rate,
            out_rate: out_rate.max(8_000),
            resample_pos: 0.0,
            prev_pair: [0.0; 2],
            cur_frames: Vec::new(),
            cur_idx: 0,
            position_secs: 0.0,
            ended: false,
        })
    }

    pub fn seek(&mut self, seconds: f64) {
        let whole = seconds.max(0.0).floor() as u64;
        let frac = (seconds.max(0.0) - whole as f64).clamp(0.0, 0.999_999);
        let _ = self.reader.seek(
            SeekMode::Accurate,
            SeekTo::Time { time: Time::new(whole, frac), track_id: Some(self.track_id) },
        );
        self.decoder.reset();
        self.cur_frames.clear();
        self.cur_idx = 0;
        self.resample_pos = 0.0;
        self.position_secs = seconds.max(0.0);
        self.ended = false;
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
                    Self::extract_stereo_frames(&mut self.cur_frames, &mut self.cur_idx, audio_buf);
                    if !self.cur_frames.is_empty() {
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

    fn extract_stereo_frames(cur_frames: &mut Vec<[f32; 2]>, cur_idx: &mut usize, buf: AudioBufferRef<'_>) {
        let spec = *buf.spec();
        let channels = spec.channels.count().max(1);
        let frames = buf.frames();
        let mut sample_buf = SampleBuffer::<f32>::new(frames as u64, spec);
        sample_buf.copy_interleaved_ref(buf);
        let raw = sample_buf.samples();
        cur_frames.clear();
        cur_frames.reserve(frames);
        for chunk in raw.chunks(channels) {
            let l = chunk.first().copied().unwrap_or(0.0);
            let r = chunk.get(1).copied().unwrap_or(l);
            cur_frames.push([l, r]);
        }
        *cur_idx = 0;
    }

    /// Fills `out` with interleaved stereo `f32` samples at `out_rate`, returning frames written.
    pub fn fill_stereo(&mut self, out: &mut [f32]) -> usize {
        if self.ended {
            return 0;
        }
        let ratio = f64::from(self.src_rate) / f64::from(self.out_rate);
        let mut written_frames = 0;

        for pair_out in out.chunks_exact_mut(2) {
            while self.cur_idx >= self.cur_frames.len() {
                if !self.decode_next_packet() {
                    return written_frames;
                }
            }
            if self.src_rate == self.out_rate {
                let frame = self.cur_frames[self.cur_idx];
                self.prev_pair = frame;
                self.cur_idx += 1;
                pair_out[0] = frame[0];
                pair_out[1] = frame[1];
            } else {
                let next_frame = self.cur_frames[self.cur_idx];
                let t = self.resample_pos as f32;
                pair_out[0] = self.prev_pair[0] + t * (next_frame[0] - self.prev_pair[0]);
                pair_out[1] = self.prev_pair[1] + t * (next_frame[1] - self.prev_pair[1]);
                self.resample_pos += ratio;
                while self.resample_pos >= 1.0 {
                    self.resample_pos -= 1.0;
                    self.prev_pair = self.cur_frames.get(self.cur_idx).copied().unwrap_or(self.prev_pair);
                    self.cur_idx += 1;
                    if self.cur_idx >= self.cur_frames.len() && !self.decode_next_packet() {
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
