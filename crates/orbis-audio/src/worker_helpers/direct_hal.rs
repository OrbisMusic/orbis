use super::{SharedTelemetry, ring_frames_for};
use crate::crossfade::{CrossfadeState, maybe_mix_smart_crossfade};
use crate::decoder::DecodedStream;
use orbis_audio_mac::{HalOutputStream, HalWordFrame, MacAudioHal, RateLockOutcome};
use orbis_dsp::{DoPPacker, DspProcessor, StereoSdm};
use orbis_types::StreamMode;
use rtrb::{Producer, RingBuffer};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, RwLock};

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
    ) -> orbis_audio_mac::Result<Self> {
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
pub(super) fn push_pending_dop(producer: &mut Producer<HalWordFrame>, stream_gen: u32, dop_buf: &mut Vec<[u32; 2]>) {
    let n = push_dop_words(producer, stream_gen, dop_buf);
    dop_buf.drain(..n);
}

#[inline]
pub(super) fn f32_to_i32_msb(sample: f32) -> i32 {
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
                super::report_read_error(dec, tel);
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
            super::report_read_error(dec, tel);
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
