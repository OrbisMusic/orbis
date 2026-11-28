use super::{HAL_RING_FRAMES, SharedTelemetry};
use crate::decoder::DecodedStream;
use orbis_audio_mac::{HalOutputStream, HalWordFrame, MacAudioHal, RateLockOutcome};
use orbis_dsp::{DoPPacker, DspProcessor};
use orbis_types::StreamMode;
use rtrb::{Producer, RingBuffer};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, RwLock};

/// Manages direct CoreAudio HAL IOProc stream for Exclusive Integer PCM and DoP v1.1 output.
pub struct DirectHalChannel {
    pub _stream: HalOutputStream,
    pub producer: Producer<HalWordFrame>,
    pub packer: DoPPacker,
    pub is_dop: bool,
}

impl DirectHalChannel {
    pub fn try_open(
        hal: &MacAudioHal,
        active_gen: Arc<AtomicU32>,
        playing: Arc<AtomicBool>,
        mode: StreamMode,
        expected_hw_rate: u32,
    ) -> Option<Self> {
        if !hal.target.exclusive_hog {
            return None;
        }
        let is_dop = mode == StreamMode::BitPerfectDoP;
        if is_dop
            && (!hal.target.dop_capable
                || !matches!(hal.last_rate_lock, RateLockOutcome::LockedNative(r) if r == expected_hw_rate))
        {
            return None;
        }
        let dev_id = hal.target.id.parse::<u32>().ok()?;
        let (producer, consumer) = RingBuffer::<HalWordFrame>::new(HAL_RING_FRAMES);
        let stream = HalOutputStream::open(dev_id, consumer, active_gen, playing, is_dop).ok()?;
        Some(Self {
            _stream: stream,
            producer,
            packer: DoPPacker::new(),
            is_dop,
        })
    }

    pub fn push_dop_words(&mut self, stream_gen: u32, words: &[[u32; 2]]) -> usize {
        let mut pushed = 0_usize;
        for &[l, r] in words {
            if self
                .producer
                .push((stream_gen, [(l << 8) as i32, (r << 8) as i32]))
                .is_err()
            {
                break;
            }
            pushed += 1;
        }
        pushed
    }

    pub fn push_pcm_f32(&mut self, stream_gen: u32, stereo: &[[f32; 2]]) -> usize {
        let mut pushed = 0_usize;
        for &[l, r] in stereo {
            if self
                .producer
                .push((stream_gen, [f32_to_i32_msb(l), f32_to_i32_msb(r)]))
                .is_err()
            {
                break;
            }
            pushed += 1;
        }
        pushed
    }
}

#[inline]
pub fn f32_to_i32_msb(sample: f32) -> i32 {
    if !sample.is_finite() {
        return 0;
    }
    (f64::from(sample.clamp(-1.0, 1.0)) * 2_147_483_647.0).round() as i32
}

pub fn update_telemetry(tel: &SharedTelemetry, elapsed: f64, dsp: &DspProcessor) {
    tel.elapsed_bits
        .store(elapsed.max(0.0).to_bits(), Ordering::Relaxed);
    tel.headroom_bits
        .store(dsp.last_headroom_x.to_bits(), Ordering::Relaxed);
    tel.clipped_samples
        .store(dsp.clipped_samples, Ordering::Relaxed);
    tel.peak_l_bits
        .store(dsp.peak_lr[0].to_bits(), Ordering::Relaxed);
    tel.peak_r_bits
        .store(dsp.peak_lr[1].to_bits(), Ordering::Relaxed);
}

pub enum DirectPump {
    Busy,
    Ended,
    Idle,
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
) -> DirectPump {
    if hal_lock
        .read()
        .map(|h| h.barrier.remaining_frames())
        .unwrap_or(0)
        > 0
        && direct.producer.slots() >= 256
    {
        if let Ok(mut hal) = hal_lock.write() {
            if direct.is_dop {
                dop_buf.clear();
                hal.barrier
                    .emit_dop_silence(&mut direct.packer, 256, dop_buf);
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
            if let Ok(mut hal) = hal_lock.write() {
                hal.set_playback_active(false);
            }
            tel.ended.store(true, Ordering::Relaxed);
        }
        return DirectPump::Idle;
    }
    if direct.is_dop {
        if direct.producer.slots() >= 256
            && let Some(dec) = active.as_mut()
        {
            dop_buf.clear();
            if dec.fill_dop(dop_buf, 512) > 0 {
                direct.push_dop_words(stream_gen, dop_buf);
                tel.elapsed_bits
                    .store(dec.position_secs.to_bits(), Ordering::Relaxed);
                return DirectPump::Busy;
            } else if dec.ended {
                *eof_pending = true;
                return DirectPump::Busy;
            }
        }
    } else if direct.producer.slots() >= scratch.len() / 2
        && let Some(dec) = active.as_mut()
    {
        let frames = dec.fill_stereo(scratch);
        if frames > 0 {
            dsp.process_stereo_f32(&mut scratch[..frames * 2]);
            direct.push_pcm_f32(stream_gen, scratch[..frames * 2].as_chunks::<2>().0);
            let q_s = (HAL_RING_FRAMES.saturating_sub(direct.producer.slots()) as f64)
                / f64::from(device_rate.max(8_000));
            update_telemetry(tel, dec.position_secs - q_s, dsp);
            return DirectPump::Busy;
        } else if dec.ended {
            return DirectPump::Ended;
        }
    }
    DirectPump::Idle
}
