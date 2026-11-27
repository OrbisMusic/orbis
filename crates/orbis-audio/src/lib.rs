pub mod decoder;
mod worker;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use orbis_types::{
    ChainStage, DspConfig, FidelityLedger, IntegrityTier, StreamMode, Track, VolumeMode,
};
use rtrb::RingBuffer;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Sender};
use worker::{AudioCmd, SharedTelemetry, spawn_audio_worker};

pub struct AudioEngine {
    tx: Sender<AudioCmd>,
    telemetry: Arc<SharedTelemetry>,
    _stream: Option<cpal::Stream>,
    pub device_name: String,
    pub device_rate: u32,
}

impl AudioEngine {
    pub fn start(initial_dsp: &DspConfig, initial_vol: f64) -> Self {
        let telemetry = Arc::new(SharedTelemetry::default());
        let (tx, rx) = mpsc::channel::<AudioCmd>();
        let (producer, mut consumer) = RingBuffer::<f32>::new(32_768);

        let host = cpal::default_host();
        let device = host.default_output_device();
        let mut device_name = String::from("Mac System Audio");
        let mut device_rate = 48_000_u32;
        let mut out_channels = 2_usize;

        if let Some(ref dev) = device {
            if let Ok(name) = dev.name() {
                device_name = name;
            }
            if let Ok(cfg) = dev.default_output_config() {
                device_rate = cfg.sample_rate().0;
                out_channels = usize::from(cfg.channels());
            }
        }

        let tel_cb = Arc::clone(&telemetry);
        let cpal_stream = device.and_then(|dev| {
            let cfg = dev.default_output_config().ok()?.into();
            let s = dev
                .build_output_stream(
                    &cfg,
                    move |data: &mut [f32], _| {
                        if !tel_cb.playing.load(Ordering::Relaxed) {
                            data.fill(0.0);
                            return;
                        }
                        for frame in data.chunks_mut(out_channels.max(1)) {
                            let l = consumer.pop().unwrap_or(0.0);
                            let r = consumer.pop().unwrap_or(l);
                            if let Some(s0) = frame.get_mut(0) {
                                *s0 = l;
                            }
                            if let Some(s1) = frame.get_mut(1) {
                                *s1 = r;
                            }
                            for extra in frame.iter_mut().skip(2) {
                                *extra = 0.0;
                            }
                        }
                    },
                    |_| {},
                    None,
                )
                .ok()?;
            let _ = s.play();
            Some(s)
        });

        spawn_audio_worker(rx, producer, Arc::clone(&telemetry), device_rate, initial_dsp.clone(), initial_vol);
        Self { tx, telemetry, _stream: cpal_stream, device_name, device_rate }
    }

    pub fn load(&self, path: PathBuf, start_sec: f64, autoplay: bool) {
        let _ = self.tx.send(AudioCmd::Load { path, start_sec, autoplay });
    }

    pub fn set_playing(&self, playing: bool) {
        self.telemetry.playing.store(playing, Ordering::Relaxed);
        let _ = self.tx.send(AudioCmd::SetPlaying(playing));
    }

    pub fn seek(&self, seconds: f64) {
        self.telemetry.elapsed_bits.store(seconds.to_bits(), Ordering::Relaxed);
        let _ = self.tx.send(AudioCmd::Seek(seconds));
    }

    pub fn update_dsp(&self, cfg: DspConfig, linear_vol: f64) {
        let _ = self.tx.send(AudioCmd::UpdateDsp { cfg, linear_vol });
    }

    pub fn is_playing(&self) -> bool {
        self.telemetry.playing.load(Ordering::Relaxed)
    }

    pub fn take_ended(&self) -> bool {
        self.telemetry.ended.swap(false, Ordering::Relaxed)
    }

    pub fn elapsed(&self) -> f64 {
        f64::from_bits(self.telemetry.elapsed_bits.load(Ordering::Relaxed))
    }

    pub fn peaks(&self) -> [f32; 2] {
        [
            f32::from_bits(self.telemetry.peak_l_bits.load(Ordering::Relaxed)),
            f32::from_bits(self.telemetry.peak_r_bits.load(Ordering::Relaxed)),
        ]
    }

    pub fn build_ledger(&self, track: &Track, dsp: &DspConfig, vol_mode: VolumeMode, vol: u8) -> FidelityLedger {
        let src_tier = if track.is_lossy { IntegrityTier::LossyDecoded } else { IntegrityTier::BitPerfect };
        let mut stages = vec![ChainStage {
            icon: "disc-3".into(),
            title: format!("{} Source", track.format),
            detail: format!("{}-bit · {:.1} kHz · Stereo", track.bit_depth, f64::from(track.sample_rate) / 1000.0),
            tier: src_tier,
        }];
        if dsp.resolve_stream_mode(track.is_dsd, vol_mode, vol) == StreamMode::ActiveDspF64 {
            stages.push(ChainStage {
                icon: "audio-lines".into(),
                title: format!("64-Bit Matrix DSP ({})", dsp.preset_name),
                detail: format!("IEEE-754 f64 · Preamp {:+.1} dB{}", dsp.preamp_db, if dsp.crossfeed_enabled { " · BS2B" } else { "" }),
                tier: IntegrityTier::StudioDsp64,
            });
        }
        if track.sample_rate != self.device_rate {
            stages.push(ChainStage {
                icon: "audio-lines".into(),
                title: "Rate Synchronization".into(),
                detail: format!("{:.1} kHz → {:.1} kHz CoreAudio Bus", f64::from(track.sample_rate) / 1000.0, f64::from(self.device_rate) / 1000.0),
                tier: IntegrityTier::StudioDsp64,
            });
        }
        stages.push(ChainStage {
            icon: "speaker".into(),
            title: self.device_name.clone(),
            detail: format!("CoreAudio HAL · {:.1} kHz", f64::from(self.device_rate) / 1000.0),
            tier: IntegrityTier::BitPerfect,
        });
        FidelityLedger {
            stages,
            compute_headroom_x: f32::from_bits(self.telemetry.headroom_bits.load(Ordering::Relaxed)),
            clipped_samples: self.telemetry.clipped_samples.load(Ordering::Relaxed),
        }
    }
}
