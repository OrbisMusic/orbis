use crate::au_rack::AuRack;
use crate::crossfade::{CrossfadeState, finish_crossfade, maybe_mix_smart_crossfade};
use crate::decoder::DecodedStream;
pub use crate::worker_helpers::{AudioCmd, RingFrame, SharedTelemetry, WorkerInit};
use crate::worker_helpers::{
    DirectHalChannel, DirectPump, DirectPumpCtx, can_gapless_swap, load_ir_channels, process_block, pump_direct_hal, update_telemetry,
};
use orbis_audio_mac::MacAudioHal;
use orbis_dsp::{DspProcessor, MeterTap};
use orbis_types::{DspConfig, StreamMode, VolumeMode};
use rtrb::Producer;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::Duration;

#[path = "worker_cmd.rs"]
mod worker_cmd;

struct WorkerState {
    dsp: DspProcessor,
    dsp_cfg: DspConfig,
    vol_mode: VolumeMode,
    vol_pct: u8,
    hal: Arc<RwLock<MacAudioHal>>,
    direct_hal: Option<DirectHalChannel>,
    active: Option<DecodedStream>,
    preloaded: Option<DecodedStream>,
    /// Next track being opened off-thread: a slow NAS/spun-down disk must not stall ring refills.
    pending_preload: Option<std::sync::mpsc::Receiver<Option<DecodedStream>>>,
    active_duration: f64,
    preloaded_duration: f64,
    preloaded_same_album: bool,
    crossfade: CrossfadeState,
    prev_rate: u32,
    prev_mode: StreamMode,
    stream_gen: u32,
    eof_pending: bool,
    device_rate: u32,
    /// Rate the shared cpal stream was built at; everything outside the Direct HAL path must run at it.
    shared_rate: u32,
    ir_path: Option<PathBuf>,
    /// IR being decoded off-thread during playback: `(path, rate it was resampled to, channels)`.
    pending_ir: Option<Receiver<IrLoad>>,
    au: AuRack,
}

type IrLoad = (PathBuf, u32, Option<(Vec<f64>, Vec<f64>)>);

impl WorkerState {
    fn resolve_mode(&self, is_dsd: bool, src_rate: u32) -> StreamMode {
        let muted = self.vol_pct == 0 && self.vol_mode == VolumeMode::Dsp64Bit;
        let mode = self.dsp_cfg.resolve_stream_mode_checked(is_dsd, self.vol_mode, self.vol_pct, muted, self.dsp.has_impulse_response() || self.au.is_active());
        // No user-confirmed DoP DAC (or no hog): DSD goes through the DSD -> PCM conversion path instead.
        let dop_ok = crate::rate_plan::dop_carrier_fits(src_rate) && self.hal.read().is_ok_and(|h| h.dop_allowed());
        if mode == StreamMode::BitPerfectDoP && !dop_ok { StreamMode::ActiveDspF64 } else { mode }
    }

    /// Applies a new device rate everywhere, re-resampling the convolution IR from its file at the new rate.
    fn set_device_rate(&mut self, rate: u32, tel: &SharedTelemetry) {
        if self.device_rate == rate {
            return;
        }
        self.device_rate = rate;
        tel.device_rate.store(rate, Ordering::Release);
        self.dsp.set_sample_rate(rate);
        self.au.set_rate(rate);
        // A plugin that rejects the new rate drops out; keep the ledger honest about it.
        tel.au_active.store(self.au.is_active(), Ordering::Release);
        if let Some(ref p) = self.ir_path
            && let Some((l, r)) = load_ir_channels(p, rate)
        {
            self.dsp.clear_impulse_response();
            self.dsp.load_impulse_response(&l, &r);
        }
    }

    /// Drops the Direct HAL stream and returns to the shared cpal stream at its own rate. A DSD source is
    /// retargeted in place (otherwise it would play at the DoP carrier rate: 4x slow); a preload that
    /// cannot be retargeted is dropped so the next track loads fresh.
    fn fall_back_to_shared(&mut self, tel: &SharedTelemetry) {
        self.direct_hal = None;
        let rate = self.shared_rate;
        self.set_device_rate(rate, tel);
        if let Some(ref mut dec) = self.active
            && dec.out_rate != rate
        {
            dec.set_out_rate(rate);
        }
        if self.preloaded.as_mut().is_some_and(|p| p.out_rate != rate && !p.set_out_rate(rate)) {
            self.preloaded = None;
        }
        self.sync_direct_flag(tel);
    }

    fn apply_ir(&mut self, path: PathBuf, (l, r): (Vec<f64>, Vec<f64>), tel: &SharedTelemetry) {
        self.dsp.load_impulse_response(&l, &r);
        self.ir_path = Some(path);
        tel.convolver_active.store(true, Ordering::Release);
        if self.direct_hal.as_ref().is_some_and(|h| h.is_dop && h.sdm.is_none()) {
            self.fall_back_to_shared(tel);
        }
    }

    fn sync_direct_flag(&self, tel: &SharedTelemetry) {
        tel.hal_direct_active.store(self.direct_hal.is_some(), Ordering::Release);
        tel.sdm_active.store(self.direct_hal.as_ref().is_some_and(|h| h.sdm.is_some()), Ordering::Release);
        tel.hal_changed.store(true, Ordering::Release);
    }

    fn try_gapless_swap(&mut self, tel: &SharedTelemetry) -> bool {
        if finish_crossfade(&mut self.active, &mut self.preloaded, &mut self.active_duration, &mut self.preloaded_duration, &mut self.crossfade) {
            tel.gapless_advanced.store(true, Ordering::Release);
            return true;
        }
        let (Some(cur), Some(next)) = (&self.active, &self.preloaded) else { return false };
        let (supported, can_dop) = self.hal.read().map(|h| (h.target.supported_rates.clone(), h.dop_allowed())).unwrap_or_default();
        let sdm_on = self.direct_hal.as_ref().is_some_and(|h| h.sdm.is_some());
        if !can_gapless_swap(
            cur.src_rate,
            cur.out_rate,
            next.src_rate,
            next.out_rate,
            next.is_dsd,
            self.prev_rate,
            self.prev_mode,
            self.resolve_mode(next.is_dsd, next.src_rate),
            sdm_on,
            &self.dsp_cfg,
            &supported,
            can_dop,
        ) {
            return false;
        }
        (self.active, self.active_duration, self.preloaded_duration) = (self.preloaded.take(), self.preloaded_duration, 0.0);
        self.crossfade.reset();
        tel.elapsed_bits.store(0.0_f64.to_bits(), Ordering::Relaxed);
        tel.gapless_advanced.store(true, Ordering::Release);
        true
    }
}

pub fn spawn_audio_worker(
    rx: Receiver<AudioCmd>,
    mut producer: Producer<RingFrame>,
    tel: Arc<SharedTelemetry>,
    init: WorkerInit,
) -> (Arc<MeterTap>, thread::JoinHandle<()>) {
    let dsp = DspProcessor::new(init.device_rate, &init.init_cfg, init.initial_vol);
    let meter_tap = dsp.meter_tap();
    tel.device_rate.store(init.device_rate, Ordering::Release);
    let handle = thread::spawn(move || {
        set_audio_qos();
        let WorkerInit { device_rate, init_cfg, mut has_output, hal, .. } = init;
        let mut st = WorkerState {
            dsp,
            dsp_cfg: init_cfg,
            vol_mode: VolumeMode::Dsp64Bit,
            vol_pct: 72,
            hal,
            direct_hal: None,
            active: None,
            preloaded: None,
            pending_preload: None,
            active_duration: 0.0,
            preloaded_duration: 0.0,
            preloaded_same_album: false,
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
        let (mut scratch, mut xfade_scratch, mut silence, mut dop_buf) = (vec![0.0_f32; 1_024], Vec::new(), vec![[0.0_f32; 2]; 256], Vec::with_capacity(2_048));
        let mut dop_gen = st.stream_gen;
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
            if let Some(rx) = &st.pending_preload
                && let Ok(next) = rx.try_recv()
            {
                st.preloaded = next;
                st.pending_preload = None;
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
                    if !st.try_gapless_swap(&tel) {
                        st.eof_pending = true;
                    }
                    continue;
                }
            }
            thread::sleep(Duration::from_millis(5));
        }
    });
    (meter_tap, handle)
}

fn dispatch_cmd(cmd: AudioCmd, st: &mut WorkerState, tel: &SharedTelemetry, producer: &mut Producer<RingFrame>, has_output: &mut bool) {
    if let AudioCmd::SwapOutput { producer: np, device_rate, has_output: no } = cmd {
        *producer = np;
        *has_output = no;
        st.crossfade.reset();
        st.stream_gen = tel.active_gen.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
        st.shared_rate = device_rate;
        st.fall_back_to_shared(tel);
    } else {
        st.apply_cmd(cmd, tel);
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
