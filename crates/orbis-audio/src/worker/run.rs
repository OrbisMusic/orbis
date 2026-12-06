// `set_audio_qos` calls pthread_set_qos_class_self_np (OS API).
#![allow(unsafe_code)]

use super::WorkerState;
use crate::au_rack::AuRack;
use crate::crossfade::{CrossfadeState, maybe_mix_smart_crossfade};
use crate::worker_helpers::{
    AudioCmd, DirectPump, DirectPumpCtx, RingFrame, SharedTelemetry, WorkerInit, process_block, pump_direct_hal, report_read_error, update_telemetry,
};
use orbis_dsp::{DspProcessor, MeterTap};
use orbis_types::{StreamMode, VolumeMode};
use rtrb::Producer;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::thread;
use std::time::Duration;

pub fn spawn_audio_worker(
    rx: Receiver<AudioCmd>,
    producer: Producer<RingFrame>,
    tel: Arc<SharedTelemetry>,
    init: WorkerInit,
) -> (Arc<MeterTap>, thread::JoinHandle<()>) {
    let dsp = DspProcessor::new(init.device_rate, &init.init_cfg, init.initial_vol);
    let meter_tap = dsp.meter_tap();
    tel.device_rate.store(init.device_rate, Ordering::Release);
    // A panic on malformed file data must show as a failed load, not leave `playing` true over a ring that drains to silence.
    let handle = thread::spawn(move || {
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_worker(rx, producer, &tel, init, dsp))).is_err() {
            tel.playing.store(false, Ordering::Relaxed);
            tel.load_failed.store(true, Ordering::Relaxed);
        }
    });
    (meter_tap, handle)
}

/// One command; a panic in it fails the load and leaves the worker running (an unwound worker thread would leave audio dead until the app restarts).
fn dispatch_guarded(st: &mut WorkerState, cmd: AudioCmd, tel: &Arc<SharedTelemetry>, producer: &mut Producer<RingFrame>, has_output: &mut bool) {
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| st.dispatch(cmd, tel, producer, has_output))).is_err() {
        st.preloaded = None;
        st.pending_preload = None;
        st.direct_hal = None;
        st.fail_load(tel);
    }
}

fn run_worker(rx: Receiver<AudioCmd>, mut producer: Producer<RingFrame>, tel: &Arc<SharedTelemetry>, init: WorkerInit, dsp: DspProcessor) {
    set_audio_qos();
    let WorkerInit { device_rate, init_cfg, mut has_output, hal, .. } = init;
    let mut st = WorkerState {
        dsp,
        dsp_cfg: init_cfg,
        vol_mode: VolumeMode::Dsp64Bit,
        vol_pct: 72,
        linear_vol: 1.0,
        hal,
        direct_hal: None,
        active: None,
        preloaded: None,
        pending_preload: None,
        active_duration: 0.0,
        preloaded_duration: 0.0,
        preloaded_same_album: false,
        preloaded_loudness_db: 0.0,
        crossfade: CrossfadeState::default(),
        prev_rate: device_rate,
        prev_mode: StreamMode::BitPerfectPcm,
        stream_gen: 0,
        eof_pending: false,
        device_rate,
        shared_rate: device_rate,
        ir_path: None,
        pending_ir: None,
        au: AuRack::default(),
    };
    let (mut scratch, mut xfade_scratch, mut silence, mut dop_buf, mut dop_gen) =
        (vec![0.0_f32; 1_024], Vec::new(), vec![[0.0_f32; 2]; 256], Vec::with_capacity(2_048), st.stream_gen);
    loop {
        if should_wait_for_cmd(tel.playing.load(Ordering::Relaxed), st.active.is_some(), st.eof_pending) {
            match rx.recv() {
                Ok(cmd) => dispatch_guarded(&mut st, cmd, tel, &mut producer, &mut has_output),
                Err(_) => break,
            }
        }
        loop {
            match rx.try_recv() {
                Ok(cmd) => dispatch_guarded(&mut st, cmd, tel, &mut producer, &mut has_output),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
        if let Some(rx) = &st.pending_preload
            && let Ok(next) = rx.try_recv()
        {
            st.preloaded = next;
            st.pending_preload = None;
            if let Some(active) = st.active.as_mut() {
                active.hold_tail(st.preloaded.is_some());
            }
        }
        if let Some(rx) = &st.pending_ir
            && let Ok((path, rate, ir)) = rx.try_recv()
        {
            st.pending_ir = None;
            // The device rate moved while it loaded: resample again for the new rate.
            if rate != st.device_rate {
                st.apply_cmd(AudioCmd::LoadIr { path }, &tel);
            } else if let Some(ir) = ir {
                st.apply_ir(path, ir, &tel);
            }
        }
        if !tel.playing.load(Ordering::Relaxed) {
            continue;
        }
        if let Some(ref mut direct) = st.direct_hal {
            // Leftover DoP words belong to the previous load/seek; never replay them under the new generation.
            if dop_gen != st.stream_gen {
                dop_buf.clear();
                dop_gen = st.stream_gen;
            }
            let xf = DirectPumpCtx {
                preloaded: &mut st.preloaded,
                same_album: st.preloaded_same_album,
                crossfade_secs: st.dsp_cfg.crossfade_secs,
                active_duration: &mut st.active_duration,
                preloaded_duration: &mut st.preloaded_duration,
                cf: &mut st.crossfade,
                xfade_scratch: &mut xfade_scratch,
            };
            match pump_direct_hal(
                direct,
                &st.hal,
                &mut st.dsp,
                &mut st.active,
                &mut st.eof_pending,
                st.stream_gen,
                st.device_rate,
                &tel,
                &mut scratch,
                &mut silence,
                &mut dop_buf,
                xf,
                &mut st.au,
            ) {
                DirectPump::Busy => continue,
                DirectPump::Ended => {
                    if !st.try_gapless_swap(&tel) {
                        st.eof_pending = true;
                    }
                    continue;
                }
                DirectPump::Idle => {
                    thread::sleep(Duration::from_millis(4));
                    continue;
                }
            }
        }
        if st.hal.read().map(|h| h.barrier.remaining_frames()).unwrap_or(0) > 0 && producer.slots() >= 256 {
            let n = st.hal.write().map(|mut h| h.barrier.emit_pcm_silence(&mut silence)).unwrap_or(0);
            for &pair in &silence[..n] {
                let _ = producer.push((st.stream_gen, pair));
            }
            continue;
        }
        if st.eof_pending {
            if !has_output || producer.slots() >= producer.buffer().capacity() {
                st.eof_pending = false;
                tel.playing.store(false, Ordering::Relaxed);
                if let Ok(mut hal) = st.hal.write() {
                    hal.set_playback_active(false);
                }
                tel.ended.store(true, Ordering::Relaxed);
            } else {
                thread::sleep(Duration::from_millis(5));
            }
            continue;
        }
        if producer.slots() >= scratch.len() / 2
            && let Some(ref mut dec) = st.active
        {
            let frames = dec.fill_stereo(&mut scratch);
            if frames > 0 {
                let promoted = maybe_mix_smart_crossfade(
                    &mut st.active,
                    &mut st.preloaded,
                    st.preloaded_same_album,
                    st.dsp_cfg.crossfade_secs,
                    &mut st.active_duration,
                    &mut st.preloaded_duration,
                    st.device_rate,
                    &mut st.crossfade,
                    &mut xfade_scratch,
                    &mut scratch[..frames * 2],
                    frames,
                );
                process_block(&mut st.dsp, &mut st.au, &mut scratch[..frames * 2]);
                for pair in scratch[..frames * 2].as_chunks::<2>().0 {
                    let _ = producer.push((st.stream_gen, *pair));
                }
                let pos = st.active.as_ref().map(|d| d.position_secs).unwrap_or(0.0);
                let q_s = (producer.buffer().capacity().saturating_sub(producer.slots()) as f64) / f64::from(st.device_rate.max(8_000));
                update_telemetry(&tel, pos - q_s, &st.dsp);
                if promoted {
                    tel.gapless_advanced.store(true, Ordering::Release);
                }
                continue;
            } else if dec.ended {
                report_read_error(dec, &tel);
                if !st.try_gapless_swap(&tel) {
                    st.eof_pending = true;
                }
                continue;
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
}

/// Keeps the refill loop out of App Nap timer coalescing so its short sleeps stay short.
#[cfg(target_os = "macos")]
fn set_audio_qos() {
    const QOS_CLASS_USER_INTERACTIVE: u32 = 0x21;
    unsafe extern "C" {
        fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
    }
    // SAFETY: only changes the calling thread's QoS class; no pointers involved.
    unsafe {
        let _ = pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0);
    }
}

#[cfg(not(target_os = "macos"))]
fn set_audio_qos() {}

fn should_wait_for_cmd(playing: bool, has_active: bool, eof_pending: bool) -> bool {
    !playing || (!has_active && !eof_pending)
}

#[cfg(test)]
mod tests {
    use super::should_wait_for_cmd;

    #[test]
    fn paused_worker_blocks_even_when_eof_pending() {
        assert!(should_wait_for_cmd(false, true, true));
        assert!(should_wait_for_cmd(false, false, true));
        assert!(!should_wait_for_cmd(true, true, true));
        assert!(!should_wait_for_cmd(true, false, true));
        assert!(should_wait_for_cmd(true, false, false));
    }
}
