mod au_chain;
mod au_rack;
mod crossfade;
pub mod decoder;
mod engine_output;
mod engine_playback;
mod ledger;
mod live_stream;
mod rate_plan;
mod worker;
mod worker_helpers;

pub use au_chain::AuChainManager;
use cpal::traits::{DeviceTrait, HostTrait};
use engine_output::open_cpal_stream;
pub use live_stream::LiveStream;
use orbis_audio_mac::MacAudioHal;
pub use orbis_audio_mac::{AudioDeviceWatcher, default_output_target};
use orbis_dsp::MeterTap;
use orbis_types::DspConfig;
use rtrb::RingBuffer;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, RwLock};
use worker::{AudioCmd, RingFrame, SharedTelemetry, WorkerInit, spawn_audio_worker};
use worker_helpers::ring_frames_for;

pub struct AudioEngine {
    _stream: Option<cpal::Stream>,
    tx: Option<Sender<AudioCmd>>,
    worker_handle: Option<std::thread::JoinHandle<()>>,
    telemetry: Arc<SharedTelemetry>,
    meter_tap: Arc<MeterTap>,
    hal_state: Arc<RwLock<MacAudioHal>>,
    stream_paused: bool,
    pub device_name: String,
    pub device_rate: u32,
    au: AuChainManager,
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.telemetry.playing.store(false, Ordering::Relaxed);
        self._stream = None;
        self.tx = None;
        if let Some(h) = self.worker_handle.take() {
            let _ = h.join();
        }
    }
}

impl AudioEngine {
    pub fn start(initial_dsp: &DspConfig, initial_vol: f64) -> Self {
        let telemetry = Arc::new(SharedTelemetry::default());
        let (tx, rx) = mpsc::channel::<AudioCmd>();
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

        let mut producer = None;
        let cpal_stream = device.as_ref().and_then(|dev| open_cpal_stream(dev, Arc::clone(&telemetry))).map(|(s, rate, p)| {
            device_rate = rate;
            producer = Some(p);
            s
        });
        let producer = producer.unwrap_or_else(|| RingBuffer::<RingFrame>::new(ring_frames_for(device_rate)).0);

        let has_output = cpal_stream.is_some();
        let hal_state = Arc::new(RwLock::new(hal));
        let (meter_tap, worker_handle) = spawn_audio_worker(
            rx,
            producer,
            Arc::clone(&telemetry),
            WorkerInit { device_rate, init_cfg: initial_dsp.clone(), initial_vol, has_output, hal: Arc::clone(&hal_state) },
        );
        Self {
            _stream: cpal_stream,
            tx: Some(tx),
            worker_handle: Some(worker_handle),
            telemetry,
            meter_tap,
            hal_state,
            stream_paused: false,
            device_name,
            device_rate,
            au: AuChainManager::default(),
        }
    }

    /// Starts a headless engine without opening a local CoreAudio output stream (for `orbis --connect` Remote GPUI Client mode).
    pub fn start_headless(initial_dsp: &DspConfig, initial_vol: f64) -> Self {
        let telemetry = Arc::new(SharedTelemetry::default());
        let (tx, rx) = mpsc::channel::<AudioCmd>();
        let hal_state = Arc::new(RwLock::new(MacAudioHal::open_default()));
        let device_rate = 48_000;
        let (producer, _consumer) = RingBuffer::<RingFrame>::new(ring_frames_for(device_rate));
        let (meter_tap, worker_handle) = spawn_audio_worker(
            rx,
            producer,
            Arc::clone(&telemetry),
            WorkerInit { device_rate, init_cfg: initial_dsp.clone(), initial_vol, has_output: false, hal: Arc::clone(&hal_state) },
        );
        Self {
            _stream: None,
            tx: Some(tx),
            worker_handle: Some(worker_handle),
            telemetry,
            meter_tap,
            hal_state,
            stream_paused: false,
            device_name: "Remote Host".into(),
            device_rate,
            au: AuChainManager::default(),
        }
    }

    fn send_cmd(&self, cmd: AudioCmd) {
        if let Some(ref tx) = self.tx {
            let _ = tx.send(cmd);
        }
    }
}
