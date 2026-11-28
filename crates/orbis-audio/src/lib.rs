mod cpal_output;
pub mod decoder;
mod engine_output;
mod engine_telemetry;
mod ledger;
mod worker;
mod worker_helpers;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use ledger::build_fidelity_ledger;
use orbis_audio_mac::{MacAudioHal, NowPlayingMetadata, list_output_devices, update_now_playing};
use orbis_dsp::MeterTap;
use orbis_types::{
    AudioTargetInfo, DspConfig, FidelityLedger, MeterTapSnapshot, Track, VolumeMode,
};
use rtrb::RingBuffer;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, RwLock};
use worker::{AudioCmd, RingFrame, SharedTelemetry, WorkerInit, spawn_audio_worker};

const RING_CAPACITY_FRAMES: usize = 16_384;

pub struct AudioEngine {
    tx: Sender<AudioCmd>,
    telemetry: Arc<SharedTelemetry>,
    meter_tap: Arc<MeterTap>,
    hal_state: Arc<RwLock<MacAudioHal>>,
    _stream: Option<cpal::Stream>,
    stream_paused: bool,
    pub device_name: String,
    pub device_rate: u32,
}

use cpal_output::open_cpal_stream;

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

        let cpal_stream = device
            .as_ref()
            .and_then(|dev| open_cpal_stream(dev, Arc::clone(&telemetry), consumer))
            .map(|(s, rate)| {
                device_rate = rate;
                s
            });

        let has_output = cpal_stream.is_some();
        let hal_state = Arc::new(RwLock::new(hal));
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
                hal: Arc::clone(&hal_state),
            },
        );
        Self {
            tx,
            telemetry,
            meter_tap,
            hal_state,
            _stream: cpal_stream,
            stream_paused: false,
            device_name,
            device_rate,
        }
    }

    /// Starts a headless engine without opening a local CoreAudio output stream (for `orbis --connect` Remote GPUI Client mode).
    pub fn start_headless(initial_dsp: &DspConfig, initial_vol: f64) -> Self {
        let telemetry = Arc::new(SharedTelemetry::default());
        let (tx, rx) = mpsc::channel::<AudioCmd>();
        let (producer, _consumer) = RingBuffer::<RingFrame>::new(RING_CAPACITY_FRAMES);
        let hal_state = Arc::new(RwLock::new(MacAudioHal::open_default()));
        let device_rate = 48_000;
        let meter_tap = spawn_audio_worker(
            rx,
            producer,
            Arc::clone(&telemetry),
            WorkerInit {
                device_rate,
                init_cfg: initial_dsp.clone(),
                initial_vol,
                ring_cap: RING_CAPACITY_FRAMES,
                has_output: false,
                hal: Arc::clone(&hal_state),
            },
        );
        Self {
            tx,
            telemetry,
            meter_tap,
            hal_state,
            _stream: None,
            stream_paused: false,
            device_name: "Remote Host".into(),
            device_rate,
        }
    }

    pub fn load(&self, path: PathBuf, start_sec: f64, autoplay: bool) {
        self.telemetry.load_failed.store(false, Ordering::Relaxed);
        self.telemetry.ended.store(false, Ordering::Relaxed);
        let _ = self.tx.send(AudioCmd::Load {
            path,
            start_sec,
            autoplay,
        });
    }
    pub fn preload_next(&self, path: PathBuf) {
        let _ = self.tx.send(AudioCmd::PreloadNext { path });
    }
    pub fn load_ir(&self, path: PathBuf) {
        let _ = self.tx.send(AudioCmd::LoadIr { path });
    }
    pub fn clear_ir(&self) {
        let _ = self.tx.send(AudioCmd::ClearIr);
    }

    pub fn set_playing(&self, playing: bool) {
        if !playing {
            self.telemetry.playing.store(false, Ordering::Relaxed);
        }
        let _ = self.tx.send(AudioCmd::SetPlaying(playing));
    }

    pub fn seek(&self, seconds: f64) {
        let safe = if seconds.is_finite() {
            seconds.max(0.0)
        } else {
            0.0
        };
        self.telemetry
            .elapsed_bits
            .store(safe.to_bits(), Ordering::Relaxed);
        let _ = self.tx.send(AudioCmd::Seek(safe));
    }

    pub fn update_dsp(&self, cfg: DspConfig, linear_vol: f64) {
        let vol_pct = (linear_vol.clamp(0.0, 1.0) * 100.0).round() as u8;
        let _ = self.tx.send(AudioCmd::UpdateDsp {
            cfg,
            linear_vol,
            loudness_db: 0.0,
            vol_mode: VolumeMode::Dsp64Bit,
            vol_pct,
        });
    }

    pub fn update_dsp_full(
        &self,
        cfg: DspConfig,
        linear_vol: f64,
        loudness_db: f64,
        vol_mode: VolumeMode,
        vol_pct: u8,
    ) {
        let _ = self.tx.send(AudioCmd::UpdateDsp {
            cfg,
            linear_vol,
            loudness_db,
            vol_mode,
            vol_pct,
        });
    }

    pub fn update_now_playing(&self, track: &Track, elapsed: f64, playing: bool) {
        update_now_playing(&NowPlayingMetadata {
            title: track.title.clone(),
            artist: track.artist.clone(),
            album: track.album.clone(),
            duration_secs: track.duration,
            elapsed_secs: elapsed,
            playing,
        });
    }
}
