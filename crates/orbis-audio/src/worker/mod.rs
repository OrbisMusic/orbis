use crate::decoder::DecodedStream;
pub use crate::worker_helpers::{AudioCmd, RingFrame, SharedTelemetry, WorkerInit};
use crate::worker_helpers::{
    DirectHalChannel, DirectPump, load_ir_channels, pump_direct_hal, target_hw_rate,
    update_telemetry,
};
use orbis_audio_mac::{MacAudioHal, RateLockOutcome};
use orbis_dsp::{DspProcessor, MeterTap};
use orbis_types::{DspConfig, StreamMode, VolumeMode};
use rtrb::Producer;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::Duration;

struct WorkerState {
    dsp: DspProcessor,
    dsp_cfg: DspConfig,
    vol_mode: VolumeMode,
    vol_pct: u8,
    hal: Arc<RwLock<MacAudioHal>>,
    direct_hal: Option<DirectHalChannel>,
    active: Option<DecodedStream>,
    preloaded: Option<DecodedStream>,
    prev_rate: u32,
    prev_mode: StreamMode,
    stream_gen: u32,
    eof_pending: bool,
    device_rate: u32,
}

mod state;

pub fn spawn_audio_worker(
    rx: Receiver<AudioCmd>,
    mut producer: Producer<RingFrame>,
    tel: Arc<SharedTelemetry>,
    init: WorkerInit,
) -> Arc<MeterTap> {
    let dsp = DspProcessor::new(init.device_rate, &init.init_cfg, init.initial_vol);
    let meter_tap = dsp.meter_tap();
    tel.device_rate.store(init.device_rate, Ordering::Release);
    thread::spawn(move || {
        let WorkerInit {
            device_rate,
            init_cfg,
            ring_cap,
            mut has_output,
            hal,
            ..
        } = init;
        let mut st = WorkerState {
            dsp,
            dsp_cfg: init_cfg,
            vol_mode: VolumeMode::Dsp64Bit,
            vol_pct: 72,
            hal,
            direct_hal: None,
            active: None,
            preloaded: None,
            prev_rate: device_rate,
            prev_mode: StreamMode::BitPerfectPcm,
            stream_gen: 0,
            eof_pending: false,
            device_rate,
        };
        let (mut scratch, mut silence, mut dop_buf) = (
            vec![0.0_f32; 1_024],
            vec![[0.0_f32; 2]; 256],
            Vec::with_capacity(512),
        );
        loop {
            if (!tel.playing.load(Ordering::Relaxed) || st.active.is_none()) && !st.eof_pending {
                match rx.recv() {
                    Ok(cmd) => dispatch_cmd(cmd, &mut st, &tel, &mut producer, &mut has_output),
                    Err(_) => break,
                }
            }
            loop {
                match rx.try_recv() {
                    Ok(cmd) => dispatch_cmd(cmd, &mut st, &tel, &mut producer, &mut has_output),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            }
            if !tel.playing.load(Ordering::Relaxed) {
                continue;
            }
            if let Some(ref mut direct) = st.direct_hal {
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
            let barrier_rem = st
                .hal
                .read()
                .map(|h| h.barrier.remaining_frames())
                .unwrap_or(0);
            if barrier_rem > 0 && producer.slots() >= 256 {
                let n = st
                    .hal
                    .write()
                    .map(|mut h| h.barrier.emit_pcm_silence(&mut silence))
                    .unwrap_or(0);
                for &pair in &silence[..n] {
                    let _ = producer.push((st.stream_gen, pair));
                }
                continue;
            }
            if st.eof_pending {
                if !has_output || producer.slots() >= ring_cap {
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
                    st.dsp.process_stereo_f32(&mut scratch[..frames * 2]);
                    for pair in scratch[..frames * 2].as_chunks::<2>().0 {
                        let _ = producer.push((st.stream_gen, *pair));
                    }
                    let q_s = (ring_cap.saturating_sub(producer.slots()) as f64)
                        / f64::from(st.device_rate.max(8_000));
                    update_telemetry(&tel, dec.position_secs - q_s, &st.dsp);
                    continue;
                } else if dec.ended {
                    if !st.try_gapless_swap(&tel) {
                        st.eof_pending = true;
                    }
                    continue;
                }
            }
            thread::sleep(Duration::from_millis(5));
        }
    });
    meter_tap
}

fn dispatch_cmd(
    cmd: AudioCmd,
    st: &mut WorkerState,
    tel: &SharedTelemetry,
    producer: &mut Producer<RingFrame>,
    has_output: &mut bool,
) {
    if let AudioCmd::SwapOutput {
        producer: np,
        device_rate,
        has_output: no,
    } = cmd
    {
        *producer = np;
        *has_output = no;
        st.direct_hal = None;
        st.stream_gen = tel
            .active_gen
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1);
        if st.device_rate != device_rate {
            st.device_rate = device_rate;
            tel.device_rate.store(device_rate, Ordering::Release);
            st.dsp.set_sample_rate(device_rate);
        }
        st.sync_direct_flag(tel);
    } else {
        st.apply_cmd(cmd, tel);
    }
}
