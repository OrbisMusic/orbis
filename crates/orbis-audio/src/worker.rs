use crate::decoder::DecodedStream;
use orbis_dsp::DspProcessor;
use orbis_types::DspConfig;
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
    SetPlaying(bool),
    Seek(f64),
    UpdateDsp { cfg: DspConfig, linear_vol: f64 },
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
    active: Option<DecodedStream>,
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
                tel.clipped_samples.store(0, Ordering::Relaxed);
                tel.peak_l_bits.store(0, Ordering::Relaxed);
                tel.peak_r_bits.store(0, Ordering::Relaxed);
                match DecodedStream::open(&path, self.device_rate) {
                    Ok(mut dec) => {
                        let safe_start = if start_sec.is_finite() { start_sec.max(0.0) } else { 0.0 };
                        if safe_start > 0.05 {
                            dec.seek(safe_start);
                        }
                        tel.elapsed_bits.store(dec.position_secs.to_bits(), Ordering::Relaxed);
                        tel.ended.store(false, Ordering::Relaxed);
                        tel.load_failed.store(false, Ordering::Relaxed);
                        tel.playing.store(autoplay, Ordering::Relaxed);
                        self.active = Some(dec);
                    }
                    Err(_) => {
                        self.active = None;
                        tel.elapsed_bits.store(0.0_f64.to_bits(), Ordering::Relaxed);
                        tel.ended.store(false, Ordering::Relaxed);
                        tel.playing.store(false, Ordering::Relaxed);
                        tel.load_failed.store(true, Ordering::Relaxed);
                    }
                }
            }
            AudioCmd::SetPlaying(play) => {
                let effective = play && self.active.is_some();
                tel.playing.store(effective, Ordering::Relaxed);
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
            AudioCmd::UpdateDsp { cfg, linear_vol } => self.dsp.update_config(&cfg, linear_vol),
        }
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
) {
    thread::spawn(move || {
        let WorkerInit { device_rate, init_cfg, initial_vol, ring_cap, has_output } = init;
        let mut st = WorkerState {
            dsp: DspProcessor::new(device_rate, &init_cfg, initial_vol),
            active: None,
            stream_gen: 0,
            eof_pending: false,
            device_rate,
        };
        let mut scratch = vec![0.0_f32; 1_024];

        loop {
            let idle = !tel.playing.load(Ordering::Relaxed) || st.active.is_none();
            if idle && !st.eof_pending {
                match rx.recv() {
                    Ok(cmd) => st.apply_cmd(cmd, &tel),
                    Err(_) => break,
                }
            }
            loop {
                match rx.try_recv() {
                    Ok(cmd) => st.apply_cmd(cmd, &tel),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            }

            if !tel.playing.load(Ordering::Relaxed) {
                continue;
            }
            if st.eof_pending {
                if !has_output || producer.slots() >= ring_cap {
                    st.eof_pending = false;
                    tel.playing.store(false, Ordering::Relaxed);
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
                    st.eof_pending = true;
                    continue;
                }
            }
            thread::sleep(Duration::from_millis(5));
        }
    });
}
