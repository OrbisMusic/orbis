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
    resampler: SincResampler,
    out_frames: Vec<[f32; 2]>,
    out_idx: usize,
    /// The resampler tail has been pushed for this end of stream.
    flushed: bool,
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
                resampler: SincResampler::new(src_rate, out_rate),
                out_frames: Vec::new(),
                out_idx: 0,
                flushed: false,
                read_error: None,
            },
            src_rate,
        ))
    }

    pub(crate) fn seek(&mut self, safe: f64) -> bool {
        let whole = safe.floor() as u64;
        let frac = (safe - whole as f64).clamp(0.0, 0.999_999);
        let target = SeekTo::Time { time: Time::new(whole, frac), track_id: Some(self.track_id) };
        if self.reader.seek(SeekMode::Accurate, target).is_err() {
            return false;
        }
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
                self.resampler.flush(&mut self.out_frames);
                continue;
            };
            let (decoder, sample_buf, sample_spec, raw) = (&mut self.decoder, &mut self.sample_buf, &mut self.sample_spec, &mut self.raw_frames);
            let decoded = catch_unwind(AssertUnwindSafe(|| decoder.decode(&packet).map(|buf| extract_interleaved(sample_buf, sample_spec, buf, raw)))).ok()?;
            match decoded {
                Ok(()) => {
                    self.resampler.process_stereo_f32(&self.raw_frames, &mut self.out_frames);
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
/// R = FR + 0.707·(C + SR/BR); LFE and other channels are dropped.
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
    g
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use symphonia::core::audio::{AudioBuffer, Signal};

    #[test]
    fn five_one_folds_to_stereo_without_lfe() {
        let layout = Channels::FRONT_LEFT | Channels::FRONT_RIGHT | Channels::FRONT_CENTRE | Channels::LFE1 | Channels::REAR_LEFT | Channels::REAR_RIGHT;
        let mut buf = AudioBuffer::<f32>::new(1, SignalSpec::new(48_000, layout));
        buf.render_reserved(Some(1));
        // FL, FR, C, LFE, BL, BR
        for (i, v) in [0.1, 0.2, 0.3, 0.9, 0.4, 0.5].into_iter().enumerate() {
            buf.chan_mut(i)[0] = v;
        }
        let mut out = Vec::new();
        extract_interleaved(&mut None, &mut None, AudioBufferRef::F32(std::borrow::Cow::Borrowed(&buf)), &mut out);
        let h = std::f32::consts::FRAC_1_SQRT_2;
        let [l, r] = out[0];
        assert!((l - (0.1 + h * (0.3 + 0.4))).abs() < 1e-6 && (r - (0.2 + h * (0.3 + 0.5))).abs() < 1e-6, "{l} {r}");
    }

    #[test]
    fn empty_stereo_packet_yields_no_frames() {
        // Vorbis's first decoded packet is empty; it must not panic.
        let buf = AudioBuffer::<f32>::new(0, SignalSpec::new(44_100, Channels::FRONT_LEFT | Channels::FRONT_RIGHT));
        let mut out = vec![[1.0, 1.0]];
        extract_interleaved(&mut None, &mut None, AudioBufferRef::F32(std::borrow::Cow::Borrowed(&buf)), &mut out);
        assert!(out.is_empty());
    }
}
