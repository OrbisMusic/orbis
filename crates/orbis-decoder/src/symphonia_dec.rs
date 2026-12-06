use crate::error::keep_read_error;
use crate::probe_native_audio;
use crate::{Error, Result};
use orbis_dsp::SincResampler;
use std::fs::File;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use symphonia::core::audio::{AudioBufferRef, Channels, SampleBuffer, SignalSpec};
use symphonia::core::codecs::{CODEC_TYPE_NULL, Decoder, DecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

pub(crate) struct SymphoniaInner {
    reader: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    sample_buf: Option<SampleBuffer<f32>>,
    sample_spec: Option<(u64, SignalSpec)>,
    raw_frames: Vec<[f32; 2]>,
    /// Source frames between where the reader landed after a seek (a packet start) and the requested time.
    skip_frames: u64,
    resampler: SincResampler,
    src_rate: u32,
    out_rate: u32,
    out_frames: Vec<[f32; 2]>,
    out_idx: usize,
    /// The resampler tail has been pushed for this end of stream.
    flushed: bool,
    /// A gapless successor will take over this resampler's history, so the end of the stream pushes no zero tail.
    pub(crate) hold_tail: bool,
    /// The first read failure, which ended the stream.
    pub(crate) read_error: Option<String>,
}

impl SymphoniaInner {
    /// Symphonia can panic on malformed files; a panic here would kill the audio worker thread for good,
    /// so it becomes an ordinary open error (the core then reports "could not decode").
    pub(crate) fn open(path: &Path, ext: &str, out_rate: u32) -> Result<(Self, u32)> {
        catch_unwind(|| Self::open_inner(path, ext, out_rate)).unwrap_or_else(|_| Err(Error::Panicked(path.display().to_string())))
    }

    fn open_inner(path: &Path, ext: &str, out_rate: u32) -> Result<(Self, u32)> {
        let file = File::open(path).map_err(|source| Error::Open { path: path.to_path_buf(), source })?;
        Self::open_mss(MediaSourceStream::new(Box::new(file), Default::default()), ext, out_rate, || probe_native_audio(path).map(|i| i.sample_rate))
    }

    /// Opens a live, unseekable byte stream (internet radio); the probe runs on the caller's thread.
    pub(crate) fn open_stream(source: Box<dyn MediaSource>, ext: &str, out_rate: u32) -> Result<(Self, u32)> {
        let mss = MediaSourceStream::new(source, Default::default());
        catch_unwind(AssertUnwindSafe(|| Self::open_mss(mss, ext, out_rate, || None))).unwrap_or_else(|_| Err(Error::Panicked("stream".into())))
    }

    fn open_mss(mss: MediaSourceStream, ext: &str, out_rate: u32, fallback_rate: impl FnOnce() -> Option<u32>) -> Result<(Self, u32)> {
        let mut hint = Hint::new();
        if !ext.is_empty() {
            hint.with_extension(ext);
        }
        let probed =
            symphonia::default::get_probe().format(&hint, mss, &FormatOptions { enable_gapless: true, ..Default::default() }, &MetadataOptions::default())?;
        let reader = probed.format;
        let track = reader.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL).ok_or(Error::NoAudioTrack)?;
        let track_id = track.id;
        let src_rate = track.codec_params.sample_rate.or_else(fallback_rate).unwrap_or(44_100).clamp(8_000, 768_000);
        let decoder = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default())?;
        Ok((
            Self {
                reader,
                decoder,
                track_id,
                sample_buf: None,
                sample_spec: None,
                raw_frames: Vec::new(),
                skip_frames: 0,
                resampler: SincResampler::new(src_rate, out_rate),
                src_rate,
                out_rate,
                out_frames: Vec::new(),
                out_idx: 0,
                flushed: false,
                hold_tail: false,
                read_error: None,
            },
            src_rate,
        ))
    }

    /// Takes over `prev`'s resampler (its last input frames and phase), so this track continues the signal instead of
    /// starting from a zero ramp. Only before the first frame was produced.
    pub(crate) fn continue_from(&mut self, prev: &mut Self) -> bool {
        if self.out_idx != 0
            || !self.out_frames.is_empty()
            || self.resampler.is_passthrough()
            || prev.src_rate != self.src_rate
            || prev.out_rate != self.out_rate
        {
            return false;
        }
        std::mem::swap(&mut self.resampler, &mut prev.resampler);
        true
    }

    pub(crate) fn seek(&mut self, safe: f64) -> bool {
        let whole = safe.floor() as u64;
        let frac = (safe - whole as f64).clamp(0.0, 0.999_999);
        let target = SeekTo::Time { time: Time::new(whole, frac), track_id: Some(self.track_id) };
        let Ok(landed) = self.reader.seek(SeekMode::Accurate, target) else { return false };
        // Track timestamps are in source frames for the audio formats we play.
        self.skip_frames = landed.required_ts.saturating_sub(landed.actual_ts);
        self.decoder.reset();
        self.resampler.reset();
        self.out_frames.clear();
        self.out_idx = 0;
        self.flushed = false;
        self.read_error = None;
        true
    }

    fn keep_read_error(&mut self, error: &SymphoniaError) {
        if let SymphoniaError::IoError(e) = error {
            keep_read_error(&mut self.read_error, e);
        }
    }

    pub(crate) fn next_frame(&mut self) -> Option<[f32; 2]> {
        while self.out_idx >= self.out_frames.len() {
            self.out_frames.clear();
            self.out_idx = 0;
            // A panic mid-file (malformed packet) ends the track instead of killing the audio worker.
            let packet = loop {
                match catch_unwind(AssertUnwindSafe(|| self.reader.next_packet())) {
                    Ok(Ok(pkt)) if pkt.track_id() == self.track_id => break Some(pkt),
                    Ok(Ok(_)) => continue,
                    // A chained Ogg (radio) starts a new logical stream here: reopen the codec and go on instead of ending the track.
                    Ok(Err(SymphoniaError::ResetRequired)) => match self.handle_reset_required() {
                        Ok(()) => continue,
                        Err(e) => {
                            self.read_error = Some(e.to_string());
                            break None;
                        }
                    },
                    Ok(Err(e)) => {
                        self.keep_read_error(&e);
                        break None;
                    }
                    Err(_) => break None,
                }
            };
            let Some(packet) = packet else {
                if self.flushed {
                    return None;
                }
                self.flushed = true;
                if !self.hold_tail {
                    self.resampler.flush(&mut self.out_frames);
                }
                continue;
            };
            let (decoder, sample_buf, sample_spec, raw) = (&mut self.decoder, &mut self.sample_buf, &mut self.sample_spec, &mut self.raw_frames);
            let decoded = catch_unwind(AssertUnwindSafe(|| decoder.decode(&packet).map(|buf| extract_interleaved(sample_buf, sample_spec, buf, raw)))).ok()?;
            match decoded {
                Ok(()) => {
                    let cut = usize::try_from(self.skip_frames).unwrap_or(usize::MAX).min(self.raw_frames.len());
                    self.raw_frames.drain(..cut);
                    self.skip_frames -= cut as u64;
                    self.resampler.process_stereo_f32(&self.raw_frames, &mut self.out_frames);
                }
                Err(SymphoniaError::ResetRequired) => {
                    if let Err(e) = self.handle_reset_required() {
                        self.read_error = Some(e.to_string());
                        return None;
                    }
                    continue;
                }
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(e) => {
                    self.keep_read_error(&e);
                    return None;
                }
            }
        }
        let f = self.out_frames[self.out_idx];
        self.out_idx += 1;
        Some(f)
    }

    fn handle_reset_required(&mut self) -> Result<()> {
        let track = self.reader.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL).ok_or(Error::NoAudioTrack)?;
        self.track_id = track.id;
        self.decoder = symphonia::default::get_codecs().make(&track.codec_params, &DecoderOptions::default())?;
        if let Some(sr) = track.codec_params.sample_rate {
            let new_rate = sr.clamp(8_000, 768_000);
            if new_rate != self.src_rate {
                self.src_rate = new_rate;
                self.resampler = SincResampler::new(new_rate, self.out_rate);
            }
        }
        self.sample_buf = None;
        self.sample_spec = None;
        self.raw_frames.clear();
        Ok(())
    }
}

fn extract_interleaved(
    sample_buf: &mut Option<SampleBuffer<f32>>,
    sample_spec: &mut Option<(u64, SignalSpec)>,
    buf: AudioBufferRef<'_>,
    out: &mut Vec<[f32; 2]>,
) {
    let spec = *buf.spec();
    let channels = spec.channels.count().max(1);
    let frames = buf.frames();
    out.clear();
    // Vorbis's first packet decodes to 0 frames; a 0-capacity SampleBuffer panics in copy_interleaved.
    if frames == 0 {
        return;
    }
    let needed = frames as u64;
    if !matches!(*sample_spec, Some((cap, prev)) if cap >= needed && prev == spec) {
        *sample_buf = Some(SampleBuffer::<f32>::new(needed, spec));
        *sample_spec = Some((needed, spec));
    }
    let sb = sample_buf.get_or_insert_with(|| SampleBuffer::<f32>::new(needed, spec));
    sb.copy_interleaved_ref(buf);
    out.reserve(frames);
    if channels > 2 {
        let g = downmix_gains(spec.channels);
        for chunk in sb.samples().chunks(channels) {
            out.push(chunk.iter().zip(&g).fold([0.0, 0.0], |[l, r], (s, [gl, gr])| [l + s * gl, r + s * gr]));
        }
        return;
    }
    for chunk in sb.samples().chunks(channels) {
        let l = chunk.first().copied().unwrap_or(0.0);
        out.push([l, chunk.get(1).copied().unwrap_or(l)]);
    }
}

/// (L, R) gain per interleaved channel (Symphonia orders channels by flag bit): L = FL + 0.707·(C + SL/BL),
/// R = FR + 0.707·(C + SR/BR), both divided by the larger sum so the mix cannot clip; LFE and other channels are dropped.
fn downmix_gains(layout: Channels) -> [[f32; 2]; 32] {
    const H: f32 = std::f32::consts::FRAC_1_SQRT_2;
    let mut g = [[0.0; 2]; 32];
    for (slot, ch) in g.iter_mut().zip(layout.iter()) {
        *slot = match ch {
            Channels::FRONT_LEFT => [1.0, 0.0],
            Channels::FRONT_RIGHT => [0.0, 1.0],
            Channels::FRONT_CENTRE => [H, H],
            Channels::SIDE_LEFT | Channels::REAR_LEFT => [H, 0.0],
            Channels::SIDE_RIGHT | Channels::REAR_RIGHT => [0.0, H],
            _ => [0.0, 0.0],
        };
    }
    // Scaled so a full-scale signal in every channel cannot exceed full scale in the stereo output (5.1: 2.41 -> 1.0).
    let peak = g.iter().map(|x| x[0]).sum::<f32>().max(g.iter().map(|x| x[1]).sum::<f32>()).max(1.0);
    g.iter_mut().flatten().for_each(|x| *x /= peak);
    g
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "symphonia_dec_tests.rs"]
mod tests;
