use crate::decoder::DecodedStream;
use orbis_audio_mac::MacAudioHal;
use orbis_dsp::{DspProcessor, MeterTap};
use orbis_types::{DspConfig, StreamMode};
use rtrb::Producer;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::thread;
use std::time::Duration;

pub type RingFrame = (u32, [f32; 2]);

pub enum AudioCmd {
    Load { path: PathBuf, start_sec: f64, autoplay: bool },
    QueueNext(PathBuf),
    SetPlaying(bool),
    Seek(f64),
    UpdateDsp { cfg: DspConfig, linear_vol: f64, loudness_db: f64 },
    ConfigureHal { target: String, exclusive: bool, resync_delay_ms: u16 },
    SwapOutput { producer: Producer<RingFrame>, target: String, device_rate: u32, has_output: bool },
}

pub struct SharedTelemetry {
    pub playing: AtomicBool,
    pub ended: AtomicBool,
    pub load_failed: AtomicBool,
    pub active_gen: AtomicU32,
    pub elapsed_bits: AtomicU64,
    pub headroom_bits: AtomicU32,
    pub clipped_samples: AtomicU64,
    pub peak_l_bits: AtomicU32,
    pub peak_r_bits: AtomicU32,
}

impl Default for SharedTelemetry {
    fn default() -> Self {
        Self {
            playing: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            load_failed: AtomicBool::new(false),
            active_gen: AtomicU32::new(0),
            elapsed_bits: AtomicU64::new(0.0_f64.to_bits()),
            headroom_bits: AtomicU32::new(120.0_f32.to_bits()),
            clipped_samples: AtomicU64::new(0),
            peak_l_bits: AtomicU32::new(0),
            peak_r_bits: AtomicU32::new(0),
        }
    }
}

struct WorkerState {
    dsp: DspProcessor,
    hal: MacAudioHal,
    active: Option<DecodedStream>,
    queued_next: Option<DecodedStream>,
    prev_rate: u32,
    prev_mode: StreamMode,
    stream_gen: u32,
    eof_pending: bool,
    device_rate: u32,
}

impl WorkerState {
    fn apply_cmd(&mut self, cmd: AudioCmd, tel: &SharedTelemetry) {
        match cmd {
            AudioCmd::Load { path, start_sec, autoplay } => {
                self.stream_gen = tel.active_gen.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
                self.dsp.reset_stream_state();
                self.eof_pending = false;
                self.queued_next = None;
                tel.clipped_samples.store(0, Ordering::Relaxed);
                tel.peak_l_bits.store(0, Ordering::Relaxed);
                tel.peak_r_bits.store(0, Ordering::Relaxed);
                match DecodedStream::open(&path, self.device_rate) {
                    Ok(mut dec) => {
                        let next_mode = if dec.is_dsd { StreamMode::ActiveDspF64 } else { StreamMode::BitPerfectPcm };
                        let _ = self.hal.prepare_stream(self.prev_rate, dec.src_rate, self.prev_mode, next_mode);
                        self.prev_rate = dec.src_rate;
                        self.prev_mode = next_mode;
                        let safe_start = if start_sec.is_finite() { start_sec.max(0.0) } else { 0.0 };
                        if safe_start > 0.05 {
                            dec.seek(safe_start);
                        }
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
            AudioCmd::QueueNext(path) => {
                self.queued_next = DecodedStream::open(&path, self.device_rate).ok();
            }
            AudioCmd::SetPlaying(play) => {
                let effective = play && self.active.is_some();
                tel.playing.store(effective, Ordering::Relaxed);
                self.hal.set_playback_active(effective);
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
            AudioCmd::UpdateDsp { cfg, linear_vol, loudness_db } => {
                self.dsp.set_loudness_gain_db(loudness_db);
                self.dsp.update_config(&cfg, linear_vol);
            }
            AudioCmd::ConfigureHal { target, exclusive, resync_delay_ms } => {
                let info = self.hal.select_target(&target, exclusive, resync_delay_ms);
                self.device_rate = info.nominal_rate;
            }
            AudioCmd::SwapOutput { .. } => {}
        }
    }
}

fn handle_cmd(
    cmd: AudioCmd,
    st: &mut WorkerState,
    tel: &SharedTelemetry,
    producer: &mut Producer<RingFrame>,
    has_output: &mut bool,
) {
    match cmd {
        AudioCmd::SwapOutput { producer: next_prod, target, device_rate, has_output: next_out } => {
            *producer = next_prod;
            *has_output = next_out;
            st.stream_gen = tel.active_gen.fetch_add(1, Ordering::AcqRel).wrapping_add(1);
            st.hal.select_target(&target, false, 50);
            if st.device_rate != device_rate {
                st.device_rate = device_rate;
                st.dsp.set_sample_rate(device_rate);
            }
        }
        other => st.apply_cmd(other, tel),
    }
}

pub struct WorkerInit {
    pub device_rate: u32,
    pub init_cfg: DspConfig,
    pub initial_vol: f64,
    pub ring_cap: usize,
    pub has_output: bool,
}

pub fn spawn_audio_worker(
    rx: Receiver<AudioCmd>,
    mut producer: Producer<RingFrame>,
    tel: Arc<SharedTelemetry>,
    init: WorkerInit,
) -> Arc<MeterTap> {
    let dsp = DspProcessor::new(init.device_rate, &init.init_cfg, init.initial_vol);
    let meter_tap = dsp.meter_tap();
    thread::spawn(move || {
        let WorkerInit { device_rate, ring_cap, mut has_output, .. } = init;
        let mut st = WorkerState {
            dsp,
            hal: MacAudioHal::open_default(),
            active: None,
            queued_next: None,
            prev_rate: device_rate,
            prev_mode: StreamMode::BitPerfectPcm,
            stream_gen: 0,
            eof_pending: false,
            device_rate,
        };
        let mut scratch = vec![0.0_f32; 1_024];
        let mut silence = vec![[0.0_f32; 2]; 256];

        loop {
            let idle = !tel.playing.load(Ordering::Relaxed) || st.active.is_none();
            if idle && !st.eof_pending {
                match rx.recv() {
                    Ok(cmd) => handle_cmd(cmd, &mut st, &tel, &mut producer, &mut has_output),
                    Err(_) => break,
                }
            }
            loop {
                match rx.try_recv() {
                    Ok(cmd) => handle_cmd(cmd, &mut st, &tel, &mut producer, &mut has_output),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            }
            if !tel.playing.load(Ordering::Relaxed) {
                continue;
            }
            if st.hal.barrier.remaining_frames() > 0 && producer.slots() >= 256 {
                let n = st.hal.barrier.emit_pcm_silence(&mut silence);
                for &pair in &silence[..n] {
                    let _ = producer.push((st.stream_gen, pair));
                }
                continue;
            }
            if st.eof_pending {
                if !has_output || producer.slots() >= ring_cap {
                    st.eof_pending = false;
                    tel.playing.store(false, Ordering::Relaxed);
                    st.hal.set_playback_active(false);
                    tel.ended.store(true, Ordering::Relaxed);
                } else {
                    thread::sleep(Duration::from_millis(5));
                }
                continue;
            }
            let chunk_frames = scratch.len() / 2;
            if producer.slots() >= chunk_frames
                && let Some(ref mut dec) = st.active
            {
                let frames = dec.fill_stereo(&mut scratch);
                if frames > 0 {
                    let samples = frames * 2;
                    st.dsp.process_stereo_f32(&mut scratch[..samples]);
                    for pair in scratch[..samples].as_chunks::<2>().0 {
                        let _ = producer.push((st.stream_gen, *pair));
                    }
                    let queued_secs = (ring_cap.saturating_sub(producer.slots()) as f64)
                        / f64::from(st.device_rate.max(8_000));
                    let audible_secs = (dec.position_secs - queued_secs).max(0.0);
                    tel.elapsed_bits.store(audible_secs.to_bits(), Ordering::Relaxed);
                    tel.headroom_bits.store(st.dsp.last_headroom_x.to_bits(), Ordering::Relaxed);
                    tel.clipped_samples.store(st.dsp.clipped_samples, Ordering::Relaxed);
                    tel.peak_l_bits.store(st.dsp.peak_lr[0].to_bits(), Ordering::Relaxed);
                    tel.peak_r_bits.store(st.dsp.peak_lr[1].to_bits(), Ordering::Relaxed);
                    continue;
                } else if dec.ended {
                    if let Some(next_dec) = st.queued_next.take() && next_dec.src_rate == st.prev_rate {
                        // Sample-accurate 0ms gapless splice for matching-rate tracks.
                        st.active = Some(next_dec);
                        tel.ended.store(true, Ordering::Relaxed);
                    } else {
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
