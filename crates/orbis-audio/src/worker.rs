use crate::decoder::DecodedStream;
use orbis_dsp::DspProcessor;
use orbis_types::DspConfig;
use rtrb::Producer;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::Duration;

pub enum AudioCmd {
    Load { path: PathBuf, start_sec: f64, autoplay: bool },
    SetPlaying(bool),
    Seek(f64),
    UpdateDsp { cfg: DspConfig, linear_vol: f64 },
}

pub struct SharedTelemetry {
    pub playing: AtomicBool,
    pub ended: AtomicBool,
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
            elapsed_bits: AtomicU64::new(0.0_f64.to_bits()),
            headroom_bits: AtomicU32::new(120.0_f32.to_bits()),
            clipped_samples: AtomicU64::new(0),
            peak_l_bits: AtomicU32::new(0),
            peak_r_bits: AtomicU32::new(0),
        }
    }
}

pub fn spawn_audio_worker(
    rx: Receiver<AudioCmd>,
    mut producer: Producer<f32>,
    tel: Arc<SharedTelemetry>,
    device_rate: u32,
    init_cfg: DspConfig,
    initial_vol: f64,
) {
    thread::spawn(move || {
        let mut dsp = DspProcessor::new(device_rate, &init_cfg);
        dsp.update_config(&init_cfg, initial_vol);
        let mut active: Option<DecodedStream> = None;
        let mut scratch = vec![0.0_f32; 1_024];

        loop {
            while let Ok(cmd) = rx.try_recv() {
                match cmd {
                    AudioCmd::Load { path, start_sec, autoplay } => {
                        match DecodedStream::open(&path, device_rate) {
                            Ok(mut dec) => {
                                if start_sec > 0.05 {
                                    dec.seek(start_sec);
                                }
                                tel.elapsed_bits.store(start_sec.to_bits(), Ordering::Relaxed);
                                tel.ended.store(false, Ordering::Relaxed);
                                tel.playing.store(autoplay, Ordering::Relaxed);
                                active = Some(dec);
                            }
                            Err(_) => tel.playing.store(false, Ordering::Relaxed),
                        }
                    }
                    AudioCmd::SetPlaying(play) => tel.playing.store(play, Ordering::Relaxed),
                    AudioCmd::Seek(sec) => {
                        if let Some(ref mut dec) = active {
                            dec.seek(sec);
                            tel.elapsed_bits.store(sec.to_bits(), Ordering::Relaxed);
                            tel.ended.store(false, Ordering::Relaxed);
                        }
                    }
                    AudioCmd::UpdateDsp { cfg, linear_vol } => dsp.update_config(&cfg, linear_vol),
                }
            }

            if tel.playing.load(Ordering::Relaxed)
                && producer.slots() >= scratch.len()
                && let Some(ref mut dec) = active
            {
                let frames = dec.fill_stereo(&mut scratch);
                if frames > 0 {
                    let samples = frames * 2;
                    dsp.process_stereo_f32(&mut scratch[..samples]);
                    for &s in &scratch[..samples] {
                        let _ = producer.push(s);
                    }
                    tel.elapsed_bits.store(dec.position_secs.to_bits(), Ordering::Relaxed);
                    tel.headroom_bits.store(dsp.last_headroom_x.to_bits(), Ordering::Relaxed);
                    tel.clipped_samples.store(dsp.clipped_samples, Ordering::Relaxed);
                    tel.peak_l_bits.store(dsp.peak_lr[0].to_bits(), Ordering::Relaxed);
                    tel.peak_r_bits.store(dsp.peak_lr[1].to_bits(), Ordering::Relaxed);
                    continue;
                } else if dec.ended {
                    tel.playing.store(false, Ordering::Relaxed);
                    tel.ended.store(true, Ordering::Relaxed);
                }
            }
            thread::sleep(Duration::from_millis(5));
        }
    });
}
