mod au_chain;
mod au_rack;
mod crossfade;
pub mod decoder;
mod ledger;
mod live_stream;
mod rate_plan;
mod worker;
mod worker_helpers;

pub use au_chain::AuChainManager;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use ledger::build_fidelity_ledger;
pub use live_stream::LiveStream;
pub use orbis_audio_mac::{AudioDeviceWatcher, default_output_target};
use orbis_audio_mac::{MacAudioHal, NowPlayingMetadata, list_output_devices, update_now_playing};
use orbis_dsp::MeterTap;
use orbis_types::{AudioTargetInfo, DspConfig, FidelityLedger, MeterTapSnapshot, Track, VolumeMode};
use rtrb::{Producer, RingBuffer};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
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

/// Opens the shared output at the device default rate with a ring sized for that rate.
fn open_cpal_stream(dev: &cpal::Device, tel_cb: Arc<SharedTelemetry>) -> Option<(cpal::Stream, u32, Producer<RingFrame>)> {
    let default_cfg = dev.default_output_config().ok()?;
    let device_rate = default_cfg.sample_rate().0;
    let (producer, mut consumer) = RingBuffer::<RingFrame>::new(ring_frames_for(device_rate));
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
                if !tel_cb.playing.load(Ordering::Relaxed) || tel_cb.hal_direct_active.load(Ordering::Acquire) {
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
    // A stream that never starts would play silence while the UI shows playback; report no output instead.
    if !orbis_audio_mac::retry_start(|| stream.play().is_ok()) {
        return None;
    }
    Some((stream, device_rate, producer))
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

    pub fn load(&self, path: PathBuf, start_sec: f64, duration_secs: f64, autoplay: bool) {
        self.telemetry.load_failed.store(false, Ordering::Relaxed);
        self.telemetry.ended.store(false, Ordering::Relaxed);
        self.send_cmd(AudioCmd::Load { path, start_sec, duration_secs, autoplay });
    }
    pub fn preload_next(&self, path: PathBuf, duration_secs: f64, same_album: bool) {
        self.send_cmd(AudioCmd::PreloadNext { path, duration_secs, same_album });
    }
    pub fn load_ir(&self, path: PathBuf) {
        self.send_cmd(AudioCmd::LoadIr { path });
    }
    pub fn clear_ir(&self) {
        self.send_cmd(AudioCmd::ClearIr);
    }
    pub fn list_au_plugins(&self) -> Vec<orbis_types::AuPluginInfo> {
        AuChainManager::list_plugins()
    }
    pub fn set_au_chain(&self, chain: orbis_types::AuChainConfig) {
        self.au.set_chain(chain, self.live_device_rate(), self.tx.clone());
    }
    pub fn capture_au_chain(&self, with_state: bool) -> (orbis_types::AuChainConfig, Vec<orbis_types::AuSlotStatus>) {
        self.au.capture(with_state)
    }
    pub fn open_au_editor(&self, slot_id: u64) -> bool {
        self.au.open_editor(slot_id)
    }
    pub fn set_playing(&self, playing: bool) {
        if !playing {
            self.telemetry.playing.store(false, Ordering::Relaxed);
        }
        self.send_cmd(AudioCmd::SetPlaying(playing));
    }
    pub fn seek(&self, seconds: f64) {
        let safe = if seconds.is_finite() { seconds.max(0.0) } else { 0.0 };
        self.telemetry.elapsed_bits.store(safe.to_bits(), Ordering::Relaxed);
        self.send_cmd(AudioCmd::Seek(safe));
    }
    pub fn update_dsp(&self, cfg: DspConfig, linear_vol: f64) {
        let vol_pct = (linear_vol.clamp(0.0, 1.0) * 100.0).round() as u8;
        self.send_cmd(AudioCmd::UpdateDsp { cfg, linear_vol, loudness_db: 0.0, vol_mode: VolumeMode::Dsp64Bit, vol_pct });
    }
    pub fn update_dsp_full(&self, cfg: DspConfig, linear_vol: f64, loudness_db: f64, vol_mode: VolumeMode, vol_pct: u8) {
        self.send_cmd(AudioCmd::UpdateDsp { cfg, linear_vol, loudness_db, vol_mode, vol_pct });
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
    pub fn list_targets(&self) -> Vec<AudioTargetInfo> {
        list_output_devices()
    }
    pub fn live_device_rate(&self) -> u32 {
        self.telemetry.device_rate.load(Ordering::Acquire).max(8_000)
    }
    pub fn current_target(&self) -> AudioTargetInfo {
        let mut info = self.hal_state.read().map(|h| h.target.clone()).unwrap_or_default();
        info.nominal_rate = self.live_device_rate();
        info
    }
    /// Synchronizes shared `cpal` stream pause/play with Exclusive Direct HAL IOProc state.
    pub fn sync_hal_output(&mut self) -> bool {
        let direct = self.telemetry.hal_direct_active.load(Ordering::Acquire);
        self.device_rate = self.live_device_rate();
        if let Some(ref stream) = self._stream {
            if direct && !self.stream_paused {
                let _ = stream.pause();
                self.stream_paused = true;
            } else if !direct && self.stream_paused {
                let _ = stream.play();
                self.stream_paused = false;
            }
        }
        self.telemetry.hal_changed.swap(false, Ordering::AcqRel)
    }

    pub fn select_target(&mut self, name: &str, exclusive: bool, resync_delay_ms: u16) -> AudioTargetInfo {
        if exclusive
            && let Some(ref stream) = self._stream
            && !self.stream_paused
        {
            // Pause shared cpal IOProc first so CoreAudio allows non-mixable Integer Mode & Hog acquisition.
            let _ = stream.pause();
            self.stream_paused = true;
        }
        let info = self.hal_state.write().map(|mut h| h.select_target(name, exclusive, resync_delay_ms)).unwrap_or_default();
        if !info.exclusive_hog
            && let Some(ref stream) = self._stream
            && self.stream_paused
        {
            let _ = stream.play();
            self.stream_paused = false;
        }
        self.device_rate = info.nominal_rate;
        self.send_cmd(AudioCmd::ConfigureHal);
        info
    }

    pub fn switch_output(&mut self, target_name: &str) -> Result<AudioTargetInfo, String> {
        let host = cpal::default_host();
        let devices: Vec<cpal::Device> = host.output_devices().map_err(|e| e.to_string())?.collect();
        let dev = devices
            .iter()
            .find(|d| d.name().ok().as_deref() == Some(target_name))
            .or_else(|| devices.iter().find(|d| d.name().ok().is_some_and(|n| n.eq_ignore_ascii_case(target_name))))
            .ok_or_else(|| format!("Output device not found: {target_name}"))?;
        let actual_name = dev.name().unwrap_or_else(|_| target_name.to_string());
        let (stream, actual_rate, producer) =
            open_cpal_stream(dev, Arc::clone(&self.telemetry)).ok_or_else(|| format!("Could not open stream on {actual_name}"))?;
        let (exclusive, resync_delay_ms) = self.hal_state.read().map(|h| (h.target.exclusive_hog, h.target.resync_delay_ms)).unwrap_or((false, 50));
        if exclusive {
            // Pause shared cpal IOProc before acquiring Hog/Integer mode on the new DAC.
            let _ = stream.pause();
        }
        let mut info = self.hal_state.write().map(|mut h| h.select_target(&actual_name, exclusive, resync_delay_ms)).unwrap_or_default();
        let paused = info.exclusive_hog;
        if exclusive && !paused {
            let _ = stream.play();
        }
        info.name = actual_name.clone();
        info.nominal_rate = actual_rate;
        self.send_cmd(AudioCmd::SwapOutput { producer, device_rate: actual_rate, has_output: true });
        self._stream = Some(stream);
        self.stream_paused = paused;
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
    pub fn headroom_atomic(&self) -> Arc<AtomicU32> {
        Arc::clone(&self.telemetry.headroom_bits)
    }
    pub fn is_playing(&self) -> bool {
        self.telemetry.playing.load(Ordering::Relaxed)
    }
    pub fn take_ended(&self) -> bool {
        self.telemetry.ended.swap(false, Ordering::Relaxed)
    }
    pub fn take_gapless_advanced(&self) -> bool {
        self.telemetry.gapless_advanced.swap(false, Ordering::AcqRel)
    }
    pub fn take_load_failed(&self) -> bool {
        self.telemetry.load_failed.swap(false, Ordering::Relaxed)
    }
    pub fn elapsed(&self) -> f64 {
        f64::from_bits(self.telemetry.elapsed_bits.load(Ordering::Relaxed))
    }
    pub fn headroom_x(&self) -> f32 {
        f32::from_bits(self.telemetry.headroom_bits.load(Ordering::Relaxed))
    }
    pub fn peaks(&self) -> [f32; 2] {
        [f32::from_bits(self.telemetry.peak_l_bits.load(Ordering::Relaxed)), f32::from_bits(self.telemetry.peak_r_bits.load(Ordering::Relaxed))]
    }

    pub fn build_ledger(&self, track: &Track, dsp: &DspConfig, vol_mode: VolumeMode, vol: u8) -> FidelityLedger {
        let guard = self.hal_state.read().ok();
        let direct = self.telemetry.hal_direct_active.load(Ordering::Acquire);
        let sdm = self.telemetry.sdm_active.load(Ordering::Acquire);
        let au_live = self.telemetry.au_active.load(Ordering::Acquire);
        let conv = self.telemetry.convolver_active.load(Ordering::Acquire) || au_live;
        let mut ledger = build_fidelity_ledger(
            guard.as_deref(),
            direct,
            sdm,
            conv,
            &self.device_name,
            self.live_device_rate(),
            self.headroom_x(),
            self.telemetry.clipped_samples.load(Ordering::Relaxed),
            track,
            dsp,
            vol_mode,
            vol,
        );
        if au_live && let Some((names, latency_ms)) = self.au.active_summary() {
            let at = ledger.stages.iter().position(|s| s.title.starts_with("64-Bit Matrix DSP")).map_or(ledger.stages.len(), |i| i + 1);
            ledger.stages.insert(
                at,
                orbis_types::ChainStage {
                    icon: "audio-lines".into(),
                    title: "Audio Unit Chain".into(),
                    detail: format!("{} · {:.1} ms latency · 32-bit float", names.join(" → "), latency_ms),
                    tier: orbis_types::IntegrityTier::StudioDsp64,
                },
            );
        }
        ledger
    }
}
