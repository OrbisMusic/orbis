use crate::crossfade::{CrossfadeState, maybe_mix_smart_crossfade};
use crate::decoder::DecodedStream;
use orbis_audio_mac::{HalOutputStream, HalWordFrame, MacAudioHal, RateLockOutcome};
use orbis_dsp::{DoPPacker, DspProcessor, StereoSdm};
use orbis_types::{DspConfig, StreamMode, UpsampleMode, VolumeMode};
use rtrb::{Producer, RingBuffer};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

pub const HAL_RING_FRAMES: usize = 16_384;
const MAX_IR_FRAMES: usize = 131_072;

pub type RingFrame = (u32, [f32; 2]);

pub enum AudioCmd {
    Load { path: PathBuf, start_sec: f64, duration_secs: f64, autoplay: bool },
    PreloadNext { path: PathBuf, same_album: bool },
    SetPlaying(bool),
    Seek(f64),
    UpdateDsp { cfg: DspConfig, linear_vol: f64, loudness_db: f64, vol_mode: VolumeMode, vol_pct: u8 },
    LoadIr { path: PathBuf },
    ClearIr,
    ConfigureHal { device_rate: u32 },
    SwapOutput { producer: Producer<RingFrame>, device_rate: u32, has_output: bool },
}

pub struct SharedTelemetry {
    pub playing: Arc<AtomicBool>,
    pub ended: AtomicBool,
    pub gapless_advanced: AtomicBool,
    pub load_failed: AtomicBool,
    pub hal_direct_active: AtomicBool,
    pub hal_changed: AtomicBool,
    pub device_rate: AtomicU32,
    pub active_gen: Arc<AtomicU32>,
    pub elapsed_bits: AtomicU64,
    pub headroom_bits: Arc<AtomicU32>,
    pub clipped_samples: AtomicU64,
    pub peak_l_bits: AtomicU32,
    pub peak_r_bits: AtomicU32,
}

impl Default for SharedTelemetry {
    fn default() -> Self {
        Self {
            playing: Arc::new(AtomicBool::new(false)), ended: AtomicBool::new(false),
            gapless_advanced: AtomicBool::new(false), load_failed: AtomicBool::new(false),
            hal_direct_active: AtomicBool::new(false), hal_changed: AtomicBool::new(false),
            device_rate: AtomicU32::new(48_000), active_gen: Arc::new(AtomicU32::new(0)),
            elapsed_bits: AtomicU64::new(0.0_f64.to_bits()), headroom_bits: Arc::new(AtomicU32::new(120.0_f32.to_bits())),
            clipped_samples: AtomicU64::new(0), peak_l_bits: AtomicU32::new(0), peak_r_bits: AtomicU32::new(0),
        }
    }
}

pub struct WorkerInit {
    pub device_rate: u32,
    pub init_cfg: DspConfig,
    pub initial_vol: f64,
    pub ring_cap: usize,
    pub has_output: bool,
    pub hal: Arc<RwLock<MacAudioHal>>,
}

/// Decodes a WAV/FLAC/AIFF impulse response file into stereo `f64` channels for `PartitionedConvolver`.
pub fn load_ir_channels(path: &Path, sample_rate: u32) -> Option<(Vec<f64>, Vec<f64>)> {
    let mut dec = DecodedStream::open(path, sample_rate).ok()?;
    let (mut ir_l, mut ir_r, mut chunk) = (Vec::new(), Vec::new(), vec![0.0_f32; 4_096]);
    while !dec.ended && ir_l.len() < MAX_IR_FRAMES {
        let frames = dec.fill_stereo(&mut chunk);
        if frames == 0 { break; }
        for pair in chunk[..frames * 2].as_chunks::<2>().0 { ir_l.push(f64::from(pair[0])); ir_r.push(f64::from(pair[1])); }
    }
    (!ir_l.is_empty()).then_some((ir_l, ir_r))
}

/// Maps track source rate into hardware PCM carrier rate, supporting Max Power-of-2 PCM upsampling bounded by DAC rates.
pub fn target_hw_rate(src_rate: u32, is_dsd: bool, mode: StreamMode) -> u32 {
    if !is_dsd { return src_rate.clamp(8_000, 768_000); }
    if mode == StreamMode::BitPerfectDoP { (src_rate / 16).clamp(88_200, 768_000) } else { (src_rate / 32).clamp(44_100, 768_000) }
}

pub fn target_hw_rate_with_upsample(src_rate: u32, is_dsd: bool, mode: StreamMode, upsample: UpsampleMode, supported: &[u32]) -> u32 {
    let base = target_hw_rate(src_rate, is_dsd, mode);
    if is_dsd || upsample != UpsampleMode::MaxPcmPow2 || base == 0 { return base; }
    supported.iter().copied().filter(|&r| r >= base && r % base == 0 && (r / base).is_power_of_two()).max().unwrap_or(base)
}

/// Resolves hardware rate accounting for PCM -> DSD DoP modulation (when Exclusive + DoP DAC supports carrier) and Max Pow2 upsampling.
pub fn resolve_dsp_hw_rate(src_rate: u32, is_dsd: bool, mode: StreamMode, dsp: &DspConfig, supported: &[u32], can_dop: bool) -> (u32, bool) {
    if !is_dsd && can_dop && let Some(carrier) = dsp.dsd_modulator.dop_carrier_rate() && supported.contains(&carrier) {
        return (carrier, true);
    }
    (target_hw_rate_with_upsample(src_rate, is_dsd, mode, dsp.upsample_mode, supported), false)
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
    pub fn try_open(hal: &MacAudioHal, active_gen: Arc<AtomicU32>, playing: Arc<AtomicBool>, mode: StreamMode, expected_hw_rate: u32, pcm_to_dop: bool) -> Option<Self> {
        if !hal.target.exclusive_hog { return None; }
        let is_dop = mode == StreamMode::BitPerfectDoP || pcm_to_dop;
        if is_dop && (!hal.target.dop_capable || !matches!(hal.last_rate_lock, RateLockOutcome::LockedNative(r) if r == expected_hw_rate)) {
            return None;
        }
        let dev_id = hal.target.id.parse::<u32>().ok()?;
        let (producer, consumer) = RingBuffer::<HalWordFrame>::new(HAL_RING_FRAMES);
        let stream = HalOutputStream::open(dev_id, consumer, active_gen, playing, is_dop).ok()?;
        Some(Self { _stream: stream, producer, packer: DoPPacker::new(), sdm: pcm_to_dop.then(StereoSdm::new), is_dop })
    }

    pub fn push_dop_words(&mut self, stream_gen: u32, words: &[[u32; 2]]) -> usize {
        let mut pushed = 0_usize;
        for &[l, r] in words {
            if self.producer.push((stream_gen, [(l << 8) as i32, (r << 8) as i32])).is_err() { break; }
            pushed += 1;
        }
        pushed
    }

    pub fn push_pcm_f32(&mut self, stream_gen: u32, stereo: &[[f32; 2]]) -> usize {
        let mut pushed = 0_usize;
        for &[l, r] in stereo {
            if self.producer.push((stream_gen, [f32_to_i32_msb(l), f32_to_i32_msb(r)])).is_err() { break; }
            pushed += 1;
        }
        pushed
    }
}

#[inline]
pub fn f32_to_i32_msb(sample: f32) -> i32 {
    if !sample.is_finite() { return 0; }
    (f64::from(sample.clamp(-1.0, 1.0)) * 2_147_483_647.0).round() as i32
}

pub fn update_telemetry(tel: &SharedTelemetry, elapsed: f64, dsp: &DspProcessor) {
    tel.elapsed_bits.store(elapsed.max(0.0).to_bits(), Ordering::Relaxed);
    tel.headroom_bits.store(dsp.last_headroom_x.to_bits(), Ordering::Relaxed);
    tel.clipped_samples.store(dsp.clipped_samples, Ordering::Relaxed);
    tel.peak_l_bits.store(dsp.peak_lr[0].to_bits(), Ordering::Relaxed);
    tel.peak_r_bits.store(dsp.peak_lr[1].to_bits(), Ordering::Relaxed);
}

pub enum DirectPump { Busy, Ended, Idle }

pub struct DirectPumpCtx<'a> {
    pub preloaded: &'a mut Option<DecodedStream>,
    pub same_album: bool,
    pub crossfade_secs: u8,
    pub active_duration: f64,
    pub cf: &'a mut CrossfadeState,
    pub xfade_scratch: &'a mut Vec<f32>,
}

#[allow(clippy::too_many_arguments)]
pub fn pump_direct_hal(
    direct: &mut DirectHalChannel, hal_lock: &RwLock<MacAudioHal>, dsp: &mut DspProcessor,
    active: &mut Option<DecodedStream>, eof_pending: &mut bool, stream_gen: u32, device_rate: u32,
    tel: &SharedTelemetry, scratch: &mut [f32], silence: &mut [[f32; 2]], dop_buf: &mut Vec<[u32; 2]>,
    xf: DirectPumpCtx<'_>,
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
        if direct.producer.slots() >= HAL_RING_FRAMES {
            *eof_pending = false;
            tel.playing.store(false, Ordering::Relaxed);
            if let Ok(mut hal) = hal_lock.write() { hal.set_playback_active(false); }
            tel.ended.store(true, Ordering::Relaxed);
        }
        return DirectPump::Idle;
    }
    if direct.is_dop && direct.sdm.is_none() {
        if direct.producer.slots() >= 256 && let Some(dec) = active.as_mut() {
            dop_buf.clear();
            if dec.fill_dop(dop_buf, 512) > 0 {
                direct.push_dop_words(stream_gen, dop_buf);
                tel.elapsed_bits.store(dec.position_secs.to_bits(), Ordering::Relaxed);
                return DirectPump::Busy;
            } else if dec.ended { *eof_pending = true; return DirectPump::Busy; }
        }
    } else if direct.producer.slots() >= scratch.len() / 2 && let Some(dec) = active.as_mut() {
        let frames = dec.fill_stereo(scratch);
        if frames > 0 {
            let promoted = maybe_mix_smart_crossfade(
                active, xf.preloaded, xf.same_album, xf.crossfade_secs, xf.active_duration,
                device_rate, xf.cf, xf.xfade_scratch, &mut scratch[..frames * 2], frames,
            );
            dsp.process_stereo_f32(&mut scratch[..frames * 2]);
            if let Some(ref mut sdm) = direct.sdm {
                sdm.modulate_stereo_f32_to_dop(&scratch[..frames * 2], dop_buf);
                direct.push_dop_words(stream_gen, dop_buf);
            } else {
                direct.push_pcm_f32(stream_gen, scratch[..frames * 2].as_chunks::<2>().0);
            }
            let pos = active.as_ref().map(|d| d.position_secs).unwrap_or(0.0);
            let q_s = (HAL_RING_FRAMES.saturating_sub(direct.producer.slots()) as f64) / f64::from(device_rate.max(8_000));
            update_telemetry(tel, pos - q_s, dsp);
            if promoted { tel.gapless_advanced.store(true, Ordering::Release); }
            return DirectPump::Busy;
        } else if dec.ended { return DirectPump::Ended; }
    }
    DirectPump::Idle
}

#[cfg(test)]
mod tests {
    use super::{f32_to_i32_msb, resolve_dsp_hw_rate, target_hw_rate, target_hw_rate_with_upsample};
    use orbis_types::{DsdModulatorMode, DspConfig, StreamMode, UpsampleMode};

    #[test]
    fn f32_to_i32_msb_and_hw_carrier_rates_and_pow2_upsample_are_accurate() {
        assert_eq!(f32_to_i32_msb(0.0), 0); assert_eq!(f32_to_i32_msb(1.0), i32::MAX);
        assert_eq!(f32_to_i32_msb(-1.0), -i32::MAX); assert_eq!(f32_to_i32_msb(f32::NAN), 0);
        assert_eq!(target_hw_rate(96_000, false, StreamMode::BitPerfectPcm), 96_000);
        assert_eq!(target_hw_rate(2_822_400, true, StreamMode::BitPerfectDoP), 176_400);
        assert_eq!(target_hw_rate(5_644_800, true, StreamMode::BitPerfectDoP), 352_800);
        assert_eq!(target_hw_rate(2_822_400, true, StreamMode::ActiveDspF64), 88_200);
        let dac_rates = [44_100, 48_000, 88_200, 96_000, 176_400, 192_000, 352_800, 384_000];
        assert_eq!(target_hw_rate_with_upsample(44_100, false, StreamMode::ActiveDspF64, UpsampleMode::MaxPcmPow2, &dac_rates), 352_800);
        assert_eq!(target_hw_rate_with_upsample(48_000, false, StreamMode::ActiveDspF64, UpsampleMode::MaxPcmPow2, &dac_rates), 384_000);
        let mut sdm_cfg = DspConfig { dsd_modulator: DsdModulatorMode::Dsd64DoP, ..Default::default() };
        assert_eq!(resolve_dsp_hw_rate(44_100, false, StreamMode::ActiveDspF64, &sdm_cfg, &dac_rates, true), (176_400, true));
        assert_eq!(resolve_dsp_hw_rate(44_100, false, StreamMode::ActiveDspF64, &sdm_cfg, &dac_rates, false), (44_100, false));
        sdm_cfg.dsd_modulator = DsdModulatorMode::Dsd128DoP;
        assert_eq!(resolve_dsp_hw_rate(48_000, false, StreamMode::ActiveDspF64, &sdm_cfg, &dac_rates, true), (352_800, true));
    }
}
