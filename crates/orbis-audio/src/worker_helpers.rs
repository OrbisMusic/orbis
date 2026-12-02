use crate::crossfade::{CrossfadeState, maybe_mix_smart_crossfade};
use crate::decoder::DecodedStream;
pub use crate::rate_plan::{can_gapless_swap, resolve_dsp_hw_rate};
use orbis_audio_mac::{HalOutputStream, HalWordFrame, MacAudioHal, RateLockOutcome};
use orbis_dsp::{DoPPacker, DspProcessor, StereoSdm};
use orbis_types::{DspConfig, StreamMode, VolumeMode};
use rtrb::{Producer, RingBuffer};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

/// Rings hold ~400 ms at the stream rate (a fixed frame count is only 46 ms at 352.8 kHz),
/// covering worker stalls from NAS reads and IR loads.
pub fn ring_frames_for(rate: u32) -> usize {
    (rate as usize * 2 / 5).max(16_384)
}
const MAX_IR_FRAMES: usize = 131_072;

pub type RingFrame = (u32, [f32; 2]);

pub enum AudioCmd {
    Load { path: PathBuf, start_sec: f64, duration_secs: f64, autoplay: bool },
    PreloadNext { path: PathBuf, duration_secs: f64, same_album: bool },
    SetPlaying(bool),
    Seek(f64),
    UpdateDsp { cfg: DspConfig, linear_vol: f64, loudness_db: f64, vol_mode: VolumeMode, vol_pct: u8 },
    LoadIr { path: PathBuf },
    ClearIr,
    ConfigureHal,
    SwapOutput { producer: Producer<RingFrame>, device_rate: u32, has_output: bool },
    SetAuChain { entries: Vec<crate::au_rack::RackEntry> },
}

pub struct SharedTelemetry {
    pub playing: Arc<AtomicBool>,
    pub ended: AtomicBool,
    pub gapless_advanced: AtomicBool,
    pub load_failed: AtomicBool,
    pub hal_direct_active: AtomicBool,
    pub sdm_active: AtomicBool,
    pub hal_changed: AtomicBool,
    pub device_rate: AtomicU32,
    pub active_gen: Arc<AtomicU32>,
    pub elapsed_bits: AtomicU64,
    pub headroom_bits: Arc<AtomicU32>,
    pub clipped_samples: AtomicU64,
    pub peak_l_bits: AtomicU32,
    pub peak_r_bits: AtomicU32,
    pub convolver_active: AtomicBool,
    pub au_active: AtomicBool,
}

impl Default for SharedTelemetry {
    fn default() -> Self {
        Self {
            playing: Arc::new(AtomicBool::new(false)),
            ended: AtomicBool::new(false),
            gapless_advanced: AtomicBool::new(false),
            load_failed: AtomicBool::new(false),
            hal_direct_active: AtomicBool::new(false),
            sdm_active: AtomicBool::new(false),
            hal_changed: AtomicBool::new(false),
            device_rate: AtomicU32::new(48_000),
            active_gen: Arc::new(AtomicU32::new(0)),
            elapsed_bits: AtomicU64::new(0.0_f64.to_bits()),
            headroom_bits: Arc::new(AtomicU32::new(120.0_f32.to_bits())),
            clipped_samples: AtomicU64::new(0),
            peak_l_bits: AtomicU32::new(0),
            peak_r_bits: AtomicU32::new(0),
            convolver_active: AtomicBool::new(false),
            au_active: AtomicBool::new(false),
        }
    }
}

pub struct WorkerInit {
    pub device_rate: u32,
    pub init_cfg: DspConfig,
    pub initial_vol: f64,
    pub has_output: bool,
    pub hal: Arc<RwLock<MacAudioHal>>,
}

/// Decodes a WAV/FLAC/AIFF impulse response file into stereo `f64` channels for `PartitionedConvolver`.
pub fn load_ir_channels(path: &Path, sample_rate: u32) -> Option<(Vec<f64>, Vec<f64>)> {
    let mut dec = DecodedStream::open(path, sample_rate).ok()?;
    let (mut ir_l, mut ir_r, mut chunk) = (Vec::new(), Vec::new(), vec![0.0_f32; 4_096]);
    while !dec.ended && ir_l.len() < MAX_IR_FRAMES {
        let frames = dec.fill_stereo(&mut chunk);
        if frames == 0 {
            break;
        }
        for pair in chunk[..frames * 2].as_chunks::<2>().0 {
            ir_l.push(f64::from(pair[0]));
            ir_r.push(f64::from(pair[1]));
        }
    }
    // The resampler keeps DC gain 1 per output sample, so the tap sum grows by out/src; undo that.
    let k = f64::from(dec.src_rate) / f64::from(dec.out_rate);
    ir_l.iter_mut().chain(ir_r.iter_mut()).for_each(|s| *s *= k);
    (!ir_l.is_empty()).then_some((ir_l, ir_r))
}

/// Manages direct CoreAudio HAL IOProc stream for Exclusive Integer PCM, raw DoP v1.1, and real-time PCM -> DSD DoP.
pub struct DirectHalChannel {
    pub _stream: HalOutputStream,
    pub producer: Producer<HalWordFrame>,
    pub packer: DoPPacker,
    pub sdm: Option<StereoSdm>,
    pub is_dop: bool,
}

impl DirectHalChannel {
    /// Under the HAL lock: `(device id, is_dop)` when an exclusive stream should open. Clears `direct_error`.
    pub fn plan(hal: &mut MacAudioHal, mode: StreamMode, expected_hw_rate: u32, pcm_to_dop: bool) -> Option<(u32, bool)> {
        hal.direct_error = None;
        if !hal.target.exclusive_hog {
            return None;
        }
        let is_dop = mode == StreamMode::BitPerfectDoP || pcm_to_dop;
        if is_dop && (!hal.target.dop_capable || !matches!(hal.last_rate_lock, RateLockOutcome::LockedNative(r) if r == expected_hw_rate)) {
            return None;
        }
        Some((hal.target.id.parse::<u32>().ok()?, is_dop))
    }

    /// Opens the planned stream. Call it with no HAL lock held: a refusing device is retried for up to 0.3 s.
    pub fn open(
        dev_id: u32,
        is_dop: bool,
        pcm_to_dop: bool,
        expected_hw_rate: u32,
        active_gen: Arc<AtomicU32>,
        playing: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        let (producer, consumer) = RingBuffer::<HalWordFrame>::new(ring_frames_for(expected_hw_rate));
        let stream = HalOutputStream::open(dev_id, consumer, active_gen, playing, is_dop)?;
        Ok(Self { _stream: stream, producer, packer: DoPPacker::new(), sdm: pcm_to_dop.then(StereoSdm::new), is_dop })
    }

    pub fn push_dop_words(&mut self, stream_gen: u32, words: &[[u32; 2]]) -> usize {
        push_dop_words(&mut self.producer, stream_gen, words)
    }

    pub fn push_pcm_f32(&mut self, stream_gen: u32, stereo: &[[f32; 2]]) -> usize {
        let mut pushed = 0_usize;
        for &[l, r] in stereo {
            if self.producer.push((stream_gen, [f32_to_i32_msb(l), f32_to_i32_msb(r)])).is_err() {
                break;
            }
            pushed += 1;
        }
        pushed
    }
}

fn push_dop_words(producer: &mut Producer<HalWordFrame>, stream_gen: u32, words: &[[u32; 2]]) -> usize {
    let mut pushed = 0_usize;
    for &[l, r] in words {
        if producer.push((stream_gen, [(l << 8) as i32, (r << 8) as i32])).is_err() {
            break;
        }
        pushed += 1;
    }
    pushed
}

/// Pushes the pending DoP words; `dop_buf` keeps whatever did not fit so no DSD word is ever dropped.
fn push_pending_dop(producer: &mut Producer<HalWordFrame>, stream_gen: u32, dop_buf: &mut Vec<[u32; 2]>) {
    let n = push_dop_words(producer, stream_gen, dop_buf);
    dop_buf.drain(..n);
}

#[inline]
pub fn f32_to_i32_msb(sample: f32) -> i32 {
    if !sample.is_finite() {
        return 0;
    }
    // 2^31 (not 2^31-1) so decoder samples `s / 2^31` map back to `s` exactly; `as` saturates +1.0 to i32::MAX.
    (f64::from(sample.clamp(-1.0, 1.0)) * 2_147_483_648.0).round() as i32
}

pub fn update_telemetry(tel: &SharedTelemetry, elapsed: f64, dsp: &DspProcessor) {
    tel.elapsed_bits.store(elapsed.max(0.0).to_bits(), Ordering::Relaxed);
    tel.headroom_bits.store(dsp.last_headroom_x.to_bits(), Ordering::Relaxed);
    tel.clipped_samples.store(dsp.clipped_samples, Ordering::Relaxed);
    tel.peak_l_bits.store(dsp.peak_lr[0].to_bits(), Ordering::Relaxed);
    tel.peak_r_bits.store(dsp.peak_lr[1].to_bits(), Ordering::Relaxed);
}

pub enum DirectPump {
    Busy,
    Ended,
    Idle,
}

pub struct DirectPumpCtx<'a> {
    pub preloaded: &'a mut Option<DecodedStream>,
    pub same_album: bool,
    pub crossfade_secs: u8,
    pub active_duration: &'a mut f64,
    pub preloaded_duration: &'a mut f64,
    pub cf: &'a mut CrossfadeState,
    pub xfade_scratch: &'a mut Vec<f32>,
}

#[allow(clippy::too_many_arguments)]
pub fn pump_direct_hal(
    direct: &mut DirectHalChannel,
    hal_lock: &RwLock<MacAudioHal>,
    dsp: &mut DspProcessor,
    active: &mut Option<DecodedStream>,
    eof_pending: &mut bool,
    stream_gen: u32,
    device_rate: u32,
    tel: &SharedTelemetry,
    scratch: &mut [f32],
    silence: &mut [[f32; 2]],
    dop_buf: &mut Vec<[u32; 2]>,
    xf: DirectPumpCtx<'_>,
    rack: &mut crate::au_rack::AuRack,
) -> DirectPump {
    if hal_lock.read().map(|h| h.barrier.remaining_frames()).unwrap_or(0) > 0 && direct.producer.slots() >= 256 {
        if let Ok(mut hal) = hal_lock.write() {
            if direct.is_dop {
                dop_buf.clear();
                hal.barrier.emit_dop_silence(&mut direct.packer, 256, dop_buf);
                direct.push_dop_words(stream_gen, dop_buf);
            } else {
                let n = hal.barrier.emit_pcm_silence(silence);
                direct.push_pcm_f32(stream_gen, &silence[..n]);
            }
        }
        return DirectPump::Busy;
    }
    if *eof_pending {
        if direct.producer.slots() >= direct.producer.buffer().capacity() {
            *eof_pending = false;
            tel.playing.store(false, Ordering::Relaxed);
            if let Ok(mut hal) = hal_lock.write() {
                hal.set_playback_active(false);
            }
            tel.ended.store(true, Ordering::Relaxed);
        }
        return DirectPump::Idle;
    }
    if direct.is_dop && direct.sdm.is_none() {
        if direct.producer.slots() >= 256
            && let Some(dec) = active.as_mut()
        {
            if dop_buf.is_empty() {
                dec.fill_dop(dop_buf, 512);
            }
            if !dop_buf.is_empty() {
                push_pending_dop(&mut direct.producer, stream_gen, dop_buf);
                tel.elapsed_bits.store(dec.position_secs.to_bits(), Ordering::Relaxed);
                return DirectPump::Busy;
            } else if dec.ended {
                return DirectPump::Ended;
            }
        }
    } else if direct.producer.slots() >= scratch.len() / 2
        && let Some(dec) = active.as_mut()
    {
        let frames = dec.fill_stereo(scratch);
        if frames > 0 {
            let promoted = maybe_mix_smart_crossfade(
                active,
                xf.preloaded,
                xf.same_album,
                xf.crossfade_secs,
                xf.active_duration,
                xf.preloaded_duration,
                device_rate,
                xf.cf,
                xf.xfade_scratch,
                &mut scratch[..frames * 2],
                frames,
            );
            process_block(dsp, rack, &mut scratch[..frames * 2]);
            if let Some(ref mut sdm) = direct.sdm {
                sdm.modulate_stereo_f32_to_dop(&scratch[..frames * 2], &mut direct.packer, dop_buf);
                direct.push_dop_words(stream_gen, dop_buf);
            } else {
                direct.push_pcm_f32(stream_gen, scratch[..frames * 2].as_chunks::<2>().0);
            }
            let pos = active.as_ref().map(|d| d.position_secs).unwrap_or(0.0);
            let q_s = (direct.producer.buffer().capacity().saturating_sub(direct.producer.slots()) as f64) / f64::from(device_rate.max(8_000));
            update_telemetry(tel, pos - q_s, dsp);
            if promoted {
                tel.gapless_advanced.store(true, Ordering::Release);
            }
            return DirectPump::Busy;
        } else if dec.ended {
            return DirectPump::Ended;
        }
    }
    DirectPump::Idle
}

/// DSP for one block, routing through the Audio Unit rack when it is active.
pub fn process_block(dsp: &mut DspProcessor, rack: &mut crate::au_rack::AuRack, buf: &mut [f32]) {
    if rack.is_active() {
        dsp.process_stereo_f32_with(buf, &mut |b| rack.process(b));
    } else {
        dsp.process_stereo_f32(buf);
    }
}

#[cfg(test)]
mod tests {
    use super::{f32_to_i32_msb, push_pending_dop, ring_frames_for};
    use orbis_audio_mac::HalWordFrame;
    use rtrb::RingBuffer;

    #[test]
    fn ir_tap_sum_does_not_scale_with_resample_ratio() {
        // 48 kHz stereo 16-bit WAV holding a single full-scale impulse mid-file.
        let frames = 4_000_u32;
        let mut wav = Vec::new();
        for chunk in [
            &b"RIFF"[..],
            &(36 + frames * 4).to_le_bytes(),
            b"WAVEfmt ",
            &16_u32.to_le_bytes(),
            &1_u16.to_le_bytes(),
            &2_u16.to_le_bytes(),
            &48_000_u32.to_le_bytes(),
            &(48_000_u32 * 4).to_le_bytes(),
            &4_u16.to_le_bytes(),
            &16_u16.to_le_bytes(),
            b"data",
            &(frames * 4).to_le_bytes(),
        ] {
            wav.extend_from_slice(chunk);
        }
        for i in 0..frames {
            let s: i16 = if i == 1_000 { i16::MAX } else { 0 };
            wav.extend_from_slice(&[s.to_le_bytes(), s.to_le_bytes()].concat());
        }
        let path = std::env::temp_dir().join(format!("orbis-ir-impulse-{}.wav", std::process::id()));
        std::fs::write(&path, wav).unwrap();
        for rate in [96_000, 24_000, 48_000] {
            let (ir_l, ir_r) = super::load_ir_channels(&path, rate).expect("load IR");
            let (sl, sr): (f64, f64) = (ir_l.iter().sum(), ir_r.iter().sum());
            assert!((sl - 1.0).abs() < 0.01 && (sr - 1.0).abs() < 0.01, "{rate} Hz: tap sum {sl}/{sr}");
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn pending_dop_words_survive_a_full_ring() {
        let (mut prod, mut cons) = RingBuffer::<HalWordFrame>::new(300);
        let mut buf = Vec::new();
        let (mut next, mut got) = (0_u32, Vec::new());
        for _ in 0..20 {
            // DSF refills ~2048 words at once, far more than the ring holds.
            if buf.is_empty() {
                buf.extend((0..2048).map(|i| [next + i, next + i]));
                next += 2048;
            }
            push_pending_dop(&mut prod, 7, &mut buf);
            while let Ok((_, [l, _])) = cons.pop() {
                got.push((l as u32) >> 8);
            }
        }
        assert!(got.len() > 2048);
        assert!(got.iter().enumerate().all(|(i, &w)| w == i as u32), "DoP words lost or reordered");
    }

    #[test]
    fn rings_hold_about_400ms_at_any_rate() {
        assert_eq!(ring_frames_for(352_800), 141_120);
        assert_eq!(ring_frames_for(192_000), 76_800);
        // Low rates keep the old floor.
        assert_eq!(ring_frames_for(8_000), 16_384);
    }

    #[test]
    fn f32_to_i32_msb_scales_and_guards_nan() {
        assert_eq!(f32_to_i32_msb(0.0), 0);
        assert_eq!(f32_to_i32_msb(1.0), i32::MAX);
        assert_eq!(f32_to_i32_msb(-1.0), i32::MIN);
        // Every 16-bit code survives the decoder's f32 scaling bit-exactly.
        for s in i16::MIN..=i16::MAX {
            assert_eq!(f32_to_i32_msb(f32::from(s) / 32_768.0), i32::from(s) << 16, "sample {s}");
        }
        assert_eq!(f32_to_i32_msb(f32::NAN), 0);
    }
}
