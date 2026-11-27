pub mod decoder;
mod worker;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use orbis_audio_mac::{MacAudioHal, list_output_devices};
use orbis_dsp::MeterTap;
use orbis_types::{
    AudioTargetInfo, ChainStage, DspConfig, FidelityLedger, IntegrityTier, MeterTapSnapshot,
    StreamMode, Track, VolumeMode,
};
use rtrb::RingBuffer;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, RwLock};
use worker::{AudioCmd, RingFrame, SharedTelemetry, WorkerInit, spawn_audio_worker};

const RING_CAPACITY_FRAMES: usize = 16_384;

pub struct AudioEngine {
    tx: Sender<AudioCmd>,
    telemetry: Arc<SharedTelemetry>,
    meter_tap: Arc<MeterTap>,
    hal_state: RwLock<MacAudioHal>,
    _stream: Option<cpal::Stream>,
    pub device_name: String,
    pub device_rate: u32,
}

fn open_cpal_stream(
    dev: &cpal::Device,
    tel_cb: Arc<SharedTelemetry>,
    mut consumer: rtrb::Consumer<RingFrame>,
) -> Option<(cpal::Stream, u32)> {
    let default_cfg = dev.default_output_config().ok()?;
    let device_rate = default_cfg.sample_rate().0;
    let out_channels = usize::from(default_cfg.channels()).max(1);
    let cfg = default_cfg.into();
    let stream = dev
        .build_output_stream(
            &cfg,
            move |data: &mut [f32], _| {
                let want_gen = tel_cb.active_gen.load(Ordering::Acquire);
                while let Ok((g, _)) = consumer.peek() {
                    if *g != want_gen {
                        let _ = consumer.pop();
                    } else {
                        break;
                    }
                }
                if !tel_cb.playing.load(Ordering::Relaxed) {
                    data.fill(0.0);
                    return;
                }
                for frame in data.chunks_mut(out_channels) {
                    let [l, r] = loop {
                        match consumer.pop() {
                            Ok((g, pair)) if g == want_gen => break pair,
                            Ok(_) => continue,
                            Err(_) => break [0.0, 0.0],
                        }
                    };
                    if let Some(s0) = frame.get_mut(0) { *s0 = l; }
                    if let Some(s1) = frame.get_mut(1) { *s1 = r; }
                    for extra in frame.iter_mut().skip(2) { *extra = 0.0; }
                }
            },
            |_| {},
            None,
        )
        .ok()?;
    let _ = stream.play();
    Some((stream, device_rate))
}

impl AudioEngine {
    pub fn start(initial_dsp: &DspConfig, initial_vol: f64) -> Self {
        let telemetry = Arc::new(SharedTelemetry::default());
        let (tx, rx) = mpsc::channel::<AudioCmd>();
        let (producer, consumer) = RingBuffer::<RingFrame>::new(RING_CAPACITY_FRAMES);
        let hal = MacAudioHal::open_default();

        let host = cpal::default_host();
        let device = host.default_output_device();
        let mut device_name = hal.target.name.clone();
        let mut device_rate = hal.target.nominal_rate;

        if let Some(ref dev) = device
            && let Ok(name) = dev.name()
        {
            device_name = name;
        }

        let opened = device.as_ref().and_then(|dev| open_cpal_stream(dev, Arc::clone(&telemetry), consumer));
        let cpal_stream = opened.map(|(s, rate)| {
            device_rate = rate;
            s
        });

        let has_output = cpal_stream.is_some();
        let meter_tap = spawn_audio_worker(
            rx,
            producer,
            Arc::clone(&telemetry),
            WorkerInit {
                device_rate,
                init_cfg: initial_dsp.clone(),
                initial_vol,
                ring_cap: RING_CAPACITY_FRAMES,
                has_output,
            },
        );
        Self {
            tx,
            telemetry,
            meter_tap,
            hal_state: RwLock::new(hal),
            _stream: cpal_stream,
            device_name,
            device_rate,
        }
    }

    pub fn load(&self, path: PathBuf, start_sec: f64, autoplay: bool) {
        let _ = self.tx.send(AudioCmd::Load { path, start_sec, autoplay });
    }

    pub fn queue_next(&self, path: PathBuf) {
        let _ = self.tx.send(AudioCmd::QueueNext(path));
    }

    pub fn set_playing(&self, playing: bool) {
        if !playing {
            self.telemetry.playing.store(false, Ordering::Relaxed);
        }
        let _ = self.tx.send(AudioCmd::SetPlaying(playing));
    }

    pub fn seek(&self, seconds: f64) {
        let safe = if seconds.is_finite() { seconds.max(0.0) } else { 0.0 };
        self.telemetry.elapsed_bits.store(safe.to_bits(), Ordering::Relaxed);
        let _ = self.tx.send(AudioCmd::Seek(safe));
    }

    pub fn update_dsp(&self, cfg: DspConfig, linear_vol: f64) {
        let _ = self.tx.send(AudioCmd::UpdateDsp { cfg, linear_vol, loudness_db: 0.0 });
    }

    pub fn update_dsp_with_loudness(&self, cfg: DspConfig, linear_vol: f64, loudness_db: f64) {
        let _ = self.tx.send(AudioCmd::UpdateDsp { cfg, linear_vol, loudness_db });
    }

    pub fn list_targets(&self) -> Vec<AudioTargetInfo> {
        list_output_devices()
    }

    pub fn current_target(&self) -> AudioTargetInfo {
        self.hal_state.read().map(|h| h.target.clone()).unwrap_or_default()
    }

    pub fn select_target(&self, name: &str, exclusive: bool, resync_delay_ms: u16) -> AudioTargetInfo {
        let info = if let Ok(mut h) = self.hal_state.write() {
            h.select_target(name, exclusive, resync_delay_ms)
        } else {
            AudioTargetInfo::default()
        };
        let _ = self.tx.send(AudioCmd::ConfigureHal {
            target: name.to_string(),
            exclusive,
            resync_delay_ms,
        });
        info
    }

    pub fn switch_output(&mut self, target_name: &str) -> Result<AudioTargetInfo, String> {
        let host = cpal::default_host();
        let devices: Vec<cpal::Device> = host
            .output_devices()
            .map_err(|e| e.to_string())?
            .collect();
        let dev = devices
            .iter()
            .find(|d| d.name().ok().as_deref() == Some(target_name))
            .or_else(|| devices.iter().find(|d| d.name().ok().is_some_and(|n| n.eq_ignore_ascii_case(target_name))))
            .ok_or_else(|| format!("Output device not found: {target_name}"))?;

        let actual_name = dev.name().unwrap_or_else(|_| target_name.to_string());
        let (producer, consumer) = RingBuffer::<RingFrame>::new(RING_CAPACITY_FRAMES);
        let (stream, actual_rate) = open_cpal_stream(dev, Arc::clone(&self.telemetry), consumer)
            .ok_or_else(|| format!("Could not open stream on {actual_name}"))?;

        let mut info = if let Ok(mut h) = self.hal_state.write() {
            h.select_target(&actual_name, false, 50)
        } else {
            AudioTargetInfo::default()
        };
        info.name = actual_name.clone();
        info.nominal_rate = actual_rate;

        let _ = self.tx.send(AudioCmd::SwapOutput {
            producer,
            target: actual_name.clone(),
            device_rate: actual_rate,
            has_output: true,
        });
        self._stream = Some(stream);
        self.device_name = actual_name;
        self.device_rate = actual_rate;
        Ok(info)
    }

    pub fn meter_tap(&self) -> Arc<MeterTap> {
        Arc::clone(&self.meter_tap)
    }

    pub fn meter_snapshot(&self) -> MeterTapSnapshot {
        self.meter_tap.snapshot()
    }

    pub fn is_playing(&self) -> bool { self.telemetry.playing.load(Ordering::Relaxed) }
    pub fn take_ended(&self) -> bool { self.telemetry.ended.swap(false, Ordering::Relaxed) }
    pub fn take_load_failed(&self) -> bool { self.telemetry.load_failed.swap(false, Ordering::Relaxed) }
    pub fn elapsed(&self) -> f64 { f64::from_bits(self.telemetry.elapsed_bits.load(Ordering::Relaxed)) }
    pub fn headroom_x(&self) -> f32 { f32::from_bits(self.telemetry.headroom_bits.load(Ordering::Relaxed)) }

    pub fn peaks(&self) -> [f32; 2] {
        [
            f32::from_bits(self.telemetry.peak_l_bits.load(Ordering::Relaxed)),
            f32::from_bits(self.telemetry.peak_r_bits.load(Ordering::Relaxed)),
        ]
    }

    pub fn build_ledger(&self, track: &Track, dsp: &DspConfig, vol_mode: VolumeMode, vol: u8) -> FidelityLedger {
        let src_tier = if track.is_lossy { IntegrityTier::LossyDecoded } else { IntegrityTier::BitPerfect };
        let stream_mode = dsp.resolve_stream_mode(track.is_dsd, vol_mode, vol);
        let mut stages = vec![ChainStage {
            icon: "disc-3".into(),
            title: format!("{} Source", track.format),
            detail: format!("{}-bit · {:.1} kHz · Stereo", track.bit_depth, f64::from(track.sample_rate) / 1000.0),
            tier: src_tier,
        }];
        if track.is_dsd && stream_mode == StreamMode::ActiveDspF64 {
            stages.push(ChainStage {
                icon: "audio-lines".into(),
                title: "DsdToPcm64 Interlock".into(),
                detail: "Hardware-Safe DSD -> 64-Bit f64 PCM Decimation".into(),
                tier: IntegrityTier::StudioDsp64,
            });
        }
        if stream_mode == StreamMode::ActiveDspF64 {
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
                title: "64-Bit Polyphase Sinc Resampler".into(),
                detail: format!("{:.1} kHz -> {:.1} kHz Kaiser FIR", f64::from(track.sample_rate) / 1000.0, f64::from(self.device_rate) / 1000.0),
                tier: IntegrityTier::StudioDsp64,
            });
        }
        let out_stage = self
            .hal_state
            .read()
            .map(|h| h.build_output_stage(stream_mode))
            .unwrap_or(ChainStage {
                icon: "speaker".into(),
                title: self.device_name.clone(),
                detail: format!("CoreAudio Shared Bus · {:.1} kHz", f64::from(self.device_rate) / 1000.0),
                tier: IntegrityTier::SystemResampled,
            });
        stages.push(out_stage);
        FidelityLedger {
            stages,
            compute_headroom_x: self.headroom_x(),
            clipped_samples: self.telemetry.clipped_samples.load(Ordering::Relaxed),
        }
    }
}
