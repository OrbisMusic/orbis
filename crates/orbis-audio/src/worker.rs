use crate::decoder::DecodedStream;
pub use crate::worker_helpers::{AudioCmd, RingFrame, SharedTelemetry, WorkerInit};
use crate::worker_helpers::{DopHalChannel, load_ir_channels};
use orbis_audio_mac::MacAudioHal;
use orbis_dsp::{DspProcessor, MeterTap};
use orbis_types::{DspConfig, StreamMode, VolumeMode};
use rtrb::Producer;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::thread;
use std::time::Duration;

struct WorkerState {
    dsp: DspProcessor,
    dsp_cfg: DspConfig,
    vol_mode: VolumeMode,
    vol_pct: u8,
    hal: MacAudioHal,
    dop_hal: Option<DopHalChannel>,
    active: Option<DecodedStream>,
    preloaded: Option<DecodedStream>,
    prev_rate: u32,
    prev_mode: StreamMode,
    stream_gen: u32,
    eof_pending: bool,
    device_rate: u32,
}

impl WorkerState {
    fn resolve_mode(&self, is_dsd: bool) -> StreamMode {
        self.dsp_cfg.resolve_stream_mode(is_dsd, self.vol_mode, self.vol_pct)
    }

    fn apply_cmd(&mut self, cmd: AudioCmd, tel: &SharedTelemetry) {
        match cmd {
            AudioCmd::Load { path, start_sec, autoplay } => {
                self.stream_gen = tel.active_gen.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
                self.dsp.reset_stream_state();
                self.preloaded = None;
                self.dop_hal = None;
                self.eof_pending = false;
                tel.clipped_samples.store(0, Ordering::Relaxed);
                tel.peak_l_bits.store(0, Ordering::Relaxed);
                tel.peak_r_bits.store(0, Ordering::Relaxed);
                match DecodedStream::open(&path, self.device_rate) {
                    Ok(mut dec) => {
                        let next_mode = self.resolve_mode(dec.is_dsd);
                        let _ = self.hal.prepare_stream(self.prev_rate, dec.src_rate, self.prev_mode, next_mode);
                        self.dop_hal = DopHalChannel::try_open(&self.hal, Arc::clone(&tel.active_gen), Arc::clone(&tel.playing), next_mode);
                        self.prev_rate = dec.src_rate;
                        self.prev_mode = next_mode;
                        let safe_start = if start_sec.is_finite() { start_sec.max(0.0) } else { 0.0 };
                        if safe_start > 0.05 { dec.seek(safe_start); }
                        tel.elapsed_bits.store(dec.position_secs.to_bits(), Ordering::Relaxed);
                        tel.ended.store(false, Ordering::Relaxed);
                        tel.load_failed.store(false, Ordering::Relaxed);
                        tel.playing.store(autoplay, Ordering::Relaxed);
                        self.hal.set_playback_active(autoplay);
                        self.active = Some(dec);
                    }
                    Err(_) => {
                        self.active = None;
                        self.hal.set_playback_active(false);
                        tel.elapsed_bits.store(0.0_f64.to_bits(), Ordering::Relaxed);
                        tel.ended.store(false, Ordering::Relaxed);
                        tel.playing.store(false, Ordering::Relaxed);
                        tel.load_failed.store(true, Ordering::Relaxed);
                    }
                }
            }
            AudioCmd::PreloadNext { path } => self.preloaded = DecodedStream::open(&path, self.device_rate).ok(),
            AudioCmd::SetPlaying(play) => {
                let eff = play && self.active.is_some();
                tel.playing.store(eff, Ordering::Relaxed);
                self.hal.set_playback_active(eff);
            }
            AudioCmd::Seek(sec) => {
                if let Some(ref mut dec) = self.active {
                    self.stream_gen = tel.active_gen.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
                    self.dsp.reset_stream_state();
                    self.eof_pending = false;
                    dec.seek(sec);
                    tel.elapsed_bits.store(dec.position_secs.to_bits(), Ordering::Relaxed);
                    tel.ended.store(false, Ordering::Relaxed);
                }
            }
            AudioCmd::UpdateDsp { cfg, linear_vol, loudness_db, vol_mode, vol_pct } => {
                self.dsp_cfg = cfg.clone();
                self.vol_mode = vol_mode;
                self.vol_pct = vol_pct;
                if let Some(ref dec) = self.active && dec.is_dsd && self.resolve_mode(true) != StreamMode::BitPerfectDoP {
                    // Hardware safety interlock: drop raw DoP immediately when DSP/software volume activates.
                    self.dop_hal = None;
                }
                self.dsp.set_loudness_gain_db(loudness_db);
                self.dsp.update_config(&cfg, linear_vol);
            }
            AudioCmd::LoadIr { path } => {
                if let Some((l, r)) = load_ir_channels(&path, self.device_rate) {
                    self.dsp.load_impulse_response(&l, &r);
                }
            }
            AudioCmd::ClearIr => self.dsp.clear_impulse_response(),
            AudioCmd::ConfigureHal { target, exclusive, resync_delay_ms } => {
                let info = self.hal.select_target(&target, exclusive, resync_delay_ms);
                self.device_rate = info.nominal_rate;
            }
            AudioCmd::SwapOutput { .. } => {}
        }
    }

    fn try_gapless_swap(&mut self, tel: &SharedTelemetry) -> bool {
        let Some(ref cur) = self.active else { return false };
        let Some(ref next) = self.preloaded else { return false };
        let next_mode = self.resolve_mode(next.is_dsd);
        if cur.src_rate != next.src_rate || self.prev_mode != next_mode {
            return false;
        }
        self.active = self.preloaded.take();
        tel.elapsed_bits.store(0.0_f64.to_bits(), Ordering::Relaxed);
        tel.gapless_advanced.store(true, Ordering::Release);
        true
    }
}

pub fn spawn_audio_worker(rx: Receiver<AudioCmd>, mut producer: Producer<RingFrame>, tel: Arc<SharedTelemetry>, init: WorkerInit) -> Arc<MeterTap> {
    let dsp = DspProcessor::new(init.device_rate, &init.init_cfg, init.initial_vol);
    let meter_tap = dsp.meter_tap();
    thread::spawn(move || {
        let WorkerInit { device_rate, init_cfg, ring_cap, mut has_output, .. } = init;
        let mut st = WorkerState {
            dsp, dsp_cfg: init_cfg, vol_mode: VolumeMode::Dsp64Bit, vol_pct: 72,
            hal: MacAudioHal::open_default(), dop_hal: None, active: None, preloaded: None,
            prev_rate: device_rate, prev_mode: StreamMode::BitPerfectPcm, stream_gen: 0, eof_pending: false, device_rate,
        };
        let (mut scratch, mut silence, mut dop_buf) = (vec![0.0_f32; 1_024], vec![[0.0_f32; 2]; 256], Vec::with_capacity(512));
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
            if !tel.playing.load(Ordering::Relaxed) { continue; }
            if let Some(ref mut dop) = st.dop_hal {
                if st.hal.barrier.remaining_frames() > 0 && dop.producer.slots() >= 256 {
                    dop_buf.clear();
                    st.hal.barrier.emit_dop_silence(&mut dop.packer, 256, &mut dop_buf);
                    dop.push_dop_words(st.stream_gen, &dop_buf);
                    continue;
                }
                if dop.producer.slots() >= 256 && let Some(ref mut dec) = st.active {
                    dop_buf.clear();
                    if dec.fill_dop(&mut dop_buf, 512) > 0 {
                        dop.push_dop_words(st.stream_gen, &dop_buf);
                        tel.elapsed_bits.store(dec.position_secs.to_bits(), Ordering::Relaxed);
                        continue;
                    } else if dec.ended { st.eof_pending = true; continue; }
                }
                thread::sleep(Duration::from_millis(4));
                continue;
            }
            if st.hal.barrier.remaining_frames() > 0 && producer.slots() >= 256 {
                let n = st.hal.barrier.emit_pcm_silence(&mut silence);
                for &pair in &silence[..n] { let _ = producer.push((st.stream_gen, pair)); }
                continue;
            }
            if st.eof_pending {
                if !has_output || producer.slots() >= ring_cap {
                    st.eof_pending = false;
                    tel.playing.store(false, Ordering::Relaxed);
                    st.hal.set_playback_active(false);
                    tel.ended.store(true, Ordering::Relaxed);
                } else { thread::sleep(Duration::from_millis(5)); }
                continue;
            }
            if producer.slots() >= scratch.len() / 2 && let Some(ref mut dec) = st.active {
                let frames = dec.fill_stereo(&mut scratch);
                if frames > 0 {
                    st.dsp.process_stereo_f32(&mut scratch[..frames * 2]);
                    for pair in scratch[..frames * 2].as_chunks::<2>().0 { let _ = producer.push((st.stream_gen, *pair)); }
                    let q_s = (ring_cap.saturating_sub(producer.slots()) as f64) / f64::from(st.device_rate.max(8_000));
                    tel.elapsed_bits.store((dec.position_secs - q_s).max(0.0).to_bits(), Ordering::Relaxed);
                    tel.headroom_bits.store(st.dsp.last_headroom_x.to_bits(), Ordering::Relaxed);
                    tel.clipped_samples.store(st.dsp.clipped_samples, Ordering::Relaxed);
                    tel.peak_l_bits.store(st.dsp.peak_lr[0].to_bits(), Ordering::Relaxed);
                    tel.peak_r_bits.store(st.dsp.peak_lr[1].to_bits(), Ordering::Relaxed);
                    continue;
                } else if dec.ended {
                    if !st.try_gapless_swap(&tel) { st.eof_pending = true; }
                    continue;
                }
            }
            thread::sleep(Duration::from_millis(5));
        }
    });
    meter_tap
}

fn dispatch_cmd(cmd: AudioCmd, st: &mut WorkerState, tel: &SharedTelemetry, producer: &mut Producer<RingFrame>, has_output: &mut bool) {
    if let AudioCmd::SwapOutput { producer: np, target, device_rate, has_output: no, exclusive, resync_delay_ms } = cmd {
        *producer = np;
        *has_output = no;
        st.stream_gen = tel.active_gen.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
        st.hal.select_target(&target, exclusive, resync_delay_ms);
        if st.device_rate != device_rate {
            st.device_rate = device_rate;
            st.dsp.set_sample_rate(device_rate);
        }
    } else {
        st.apply_cmd(cmd, tel);
    }
}
