use crate::au_rack::AuRack;
use crate::crossfade::{CrossfadeState, finish_crossfade};
use crate::decoder::DecodedStream;
pub use crate::worker_helpers::{AudioCmd, RingFrame, SharedTelemetry, WorkerInit};
use crate::worker_helpers::{DirectHalChannel, can_gapless_swap, load_ir_channels};
use orbis_audio_mac::MacAudioHal;
use orbis_dsp::DspProcessor;
use orbis_types::{DspConfig, StreamMode, VolumeMode};
use rtrb::Producer;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, RwLock};

mod run;
#[path = "worker_cmd.rs"]
mod worker_cmd;

pub use run::spawn_audio_worker;

struct WorkerState {
    dsp: DspProcessor,
    dsp_cfg: DspConfig,
    vol_mode: VolumeMode,
    vol_pct: u8,
    linear_vol: f64,
    hal: Arc<RwLock<MacAudioHal>>,
    direct_hal: Option<DirectHalChannel>,
    active: Option<DecodedStream>,
    preloaded: Option<DecodedStream>,
    /// Next track being opened off-thread: a slow NAS/spun-down disk must not stall ring refills.
    pending_preload: Option<std::sync::mpsc::Receiver<Option<DecodedStream>>>,
    active_duration: f64,
    preloaded_duration: f64,
    preloaded_same_album: bool,
    /// Normalisation gain the preloaded track plays with once it becomes the active one.
    preloaded_loudness_db: f64,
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
    /// Runs one command; an output swap also moves the ring producer and the shared-rate fallback.
    fn dispatch(&mut self, cmd: AudioCmd, tel: &SharedTelemetry, producer: &mut Producer<RingFrame>, has_output: &mut bool) {
        if let AudioCmd::SwapOutput { producer: np, device_rate, has_output: no } = cmd {
            *producer = np;
            *has_output = no;
            self.crossfade.reset();
            self.stream_gen = tel.active_gen.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
            self.shared_rate = device_rate;
            self.fall_back_to_shared(tel);
        } else {
            self.apply_cmd(cmd, tel);
        }
    }

    fn resolve_mode(&self, is_dsd: bool, src_rate: u32) -> StreamMode {
        let muted = self.linear_vol <= 0.0 || (self.vol_pct == 0 && self.vol_mode == VolumeMode::Dsp64Bit);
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
        if let Some(ref p) = self.ir_path {
            self.dsp.clear_impulse_response();
            match load_ir_channels(p, rate) {
                Some((l, r)) => self.dsp.load_impulse_response(&l, &r),
                // Unreadable now (file moved, volume gone): an IR tuned for the old rate must not keep running.
                None => {
                    self.ir_path = None;
                    tel.convolver_active.store(false, Ordering::Release);
                }
            }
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
            self.dsp.set_loudness_gain_db(self.preloaded_loudness_db);
            tel.gapless_advanced.store(true, Ordering::Release);
            return true;
        }
        let (Some(cur), Some(next)) = (&self.active, &self.preloaded) else { return false };
        // A preload opened before the device moved renders at the old rate: it would play at the wrong speed.
        if next.out_rate != self.device_rate {
            return false;
        }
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
        let mut prev = self.active.take();
        if let (Some(next), Some(prev)) = (self.preloaded.as_mut(), prev.as_mut()) {
            next.continue_from(prev);
        }
        (self.active, self.active_duration, self.preloaded_duration) = (self.preloaded.take(), self.preloaded_duration, 0.0);
        self.crossfade.reset();
        self.dsp.set_loudness_gain_db(self.preloaded_loudness_db);
        tel.elapsed_bits.store(0.0_f64.to_bits(), Ordering::Relaxed);
        tel.gapless_advanced.store(true, Ordering::Release);
        true
    }
}
