use orbis_control::CoreHandle;
use orbis_types::{
    AudioTargetInfo, ChainStage, CoreSnapshot, DspConfig, FidelityLedger, IntegrityTier,
    MeterTapSnapshot, OrbisCommand, OrbisResponse, Track, VolumeMode,
};
use std::path::PathBuf;
use std::time::Instant;

/// GPUI-side facade talking strictly to `orbis-control::CoreHandle` (in-process or remote WSS).
/// Keeps zero direct `AudioEngine` / CoreAudio / Tokio coupling inside `orbis-ui`.
pub struct CoreAudioFacade {
    core: CoreHandle,
    is_remote: bool,
    pub device_name: String,
    pub device_rate: u32,
    pub target: AudioTargetInfo,
    pub playing: bool,
    pub preview_active: bool,
    pub elapsed: f64,
    elapsed_anchor: Instant,
    pub last_ledger: Option<FidelityLedger>,
    pub last_meter: MeterTapSnapshot,
    pub active_ir: Option<String>,
}

impl CoreAudioFacade {
    pub fn from_handle(core: CoreHandle, is_remote: bool) -> Self {
        let mut me = Self {
            core,
            is_remote,
            device_name: AudioTargetInfo::default().name,
            device_rate: AudioTargetInfo::default().nominal_rate,
            target: AudioTargetInfo::default(),
            playing: false,
            preview_active: false,
            elapsed: 0.0,
            elapsed_anchor: Instant::now(),
            last_ledger: None,
            last_meter: MeterTapSnapshot::default(),
            active_ir: None,
        };
        if !is_remote && let OrbisResponse::Snapshot(snap) = me.core.send_blocking(OrbisCommand::GetSnapshot) {
            me.apply_snapshot(&snap);
        }
        me
    }

    pub fn handle(&self) -> CoreHandle { self.core.clone() }
    pub fn is_remote(&self) -> bool { self.is_remote }

    pub fn send(&self, cmd: OrbisCommand) -> OrbisResponse {
        if self.is_remote {
            // Remote calls never block the GPUI thread; callers use RemoteBridge::send_async or sync cache.
            OrbisResponse::Ok { message: "dispatched".into() }
        } else {
            self.core.send_blocking(cmd)
        }
    }

    pub fn apply_snapshot(&mut self, snap: &CoreSnapshot) {
        self.playing = snap.playing;
        self.preview_active = snap.preview_active;
        self.elapsed = snap.elapsed;
        self.elapsed_anchor = Instant::now();
        self.target = snap.target.clone();
        self.device_name = snap.target.name.clone();
        self.device_rate = snap.target.nominal_rate;
        self.last_ledger = snap.ledger.clone();
    }

    pub fn set_queue(&mut self, queue_ids: Vec<String>, slot: usize, autoplay: bool, start_sec: f64) {
        self.playing = autoplay && !queue_ids.is_empty();
        self.elapsed = start_sec;
        self.elapsed_anchor = Instant::now();
        if let OrbisResponse::Snapshot(s) = self.send(OrbisCommand::SetQueue { queue_ids, slot, autoplay, start_sec }) {
            self.apply_snapshot(&s);
        }
    }

    pub fn set_playing(&mut self, playing: bool) {
        self.playing = playing;
        self.elapsed_anchor = Instant::now();
        let cmd = if playing { OrbisCommand::Play } else { OrbisCommand::Pause };
        if let OrbisResponse::Snapshot(s) = self.send(cmd) {
            self.apply_snapshot(&s);
        }
    }

    pub fn preview_file(&mut self, path: &std::path::Path) -> Result<(), String> {
        match self.send(OrbisCommand::PreviewFile { path: path.display().to_string() }) {
            OrbisResponse::Snapshot(s) => { self.apply_snapshot(&s); Ok(()) }
            OrbisResponse::Error { message, .. } => Err(message),
            _ => Ok(()),
        }
    }

    pub fn stop_preview(&mut self) {
        if let OrbisResponse::Snapshot(s) = self.send(OrbisCommand::StopPreview) {
            self.apply_snapshot(&s);
        } else {
            self.preview_active = false;
        }
    }

    pub fn seek(&mut self, seconds: f64) {
        let safe = if seconds.is_finite() { seconds.max(0.0) } else { 0.0 };
        self.elapsed = safe;
        self.elapsed_anchor = Instant::now();
        if let OrbisResponse::Snapshot(s) = self.send(OrbisCommand::Seek { seconds: safe }) {
            self.apply_snapshot(&s);
        }
    }

    pub fn sync_dsp(&mut self, cfg: DspConfig, vol_mode: VolumeMode, volume: u8, muted: bool) {
        let _ = self.send(OrbisCommand::SetVolumeMode { mode: vol_mode });
        let _ = self.send(OrbisCommand::SetMute { muted });
        if !muted && matches!(vol_mode, VolumeMode::Dsp64Bit) {
            let _ = self.send(OrbisCommand::SetVolume { volume });
        }
        if let OrbisResponse::Snapshot(s) = self.send(OrbisCommand::ApplyDsp { config: cfg }) {
            self.apply_snapshot(&s);
        }
    }

    /// Sends only `ApplyDsp` (1 RPC instead of 4) for interactive PEQ/DSP/Speaker updates.
    pub fn apply_dsp_only(&mut self, cfg: DspConfig) {
        if let OrbisResponse::Snapshot(s) = self.send(OrbisCommand::ApplyDsp { config: cfg }) {
            self.apply_snapshot(&s);
        }
    }

    pub fn set_volume_mode(&mut self, mode: VolumeMode) {
        if let OrbisResponse::Snapshot(s) = self.send(OrbisCommand::SetVolumeMode { mode }) {
            self.apply_snapshot(&s);
        }
    }

    /// Installed Audio Unit effects; empty in remote mode (plugins run on the host).
    pub fn au_plugins(&self) -> Vec<orbis_types::AuPluginInfo> {
        match self.send(OrbisCommand::ListAuPlugins) { OrbisResponse::AuPlugins(list) => list, _ => Vec::new() }
    }

    /// Applies the chain; `Err` carries the engine's refusal (e.g. the DoP interlock).
    pub fn set_au_chain(&self, chain: orbis_types::AuChainConfig) -> Result<Vec<orbis_types::AuSlotStatus>, String> {
        match self.send(OrbisCommand::SetAuChain { chain }) {
            OrbisResponse::AuChain { slots, .. } => Ok(slots),
            OrbisResponse::Error { message, .. } => Err(message),
            _ => Ok(Vec::new()),
        }
    }

    /// The live chain (with fresh plugin state unless `status_only`) and per-slot status.
    pub fn capture_au_chain(&self, status_only: bool) -> Option<(orbis_types::AuChainConfig, Vec<orbis_types::AuSlotStatus>)> {
        match self.send(OrbisCommand::CaptureAuChain { status_only }) { OrbisResponse::AuChain { chain, slots } => Some((chain, slots)), _ => None }
    }

    pub fn open_au_editor(&self, slot_id: u64) -> bool {
        !matches!(self.send(OrbisCommand::OpenAuEditor { slot_id }), OrbisResponse::Error { .. })
    }

    pub fn load_ir(&mut self, path: Option<PathBuf>) -> bool {
        let path_str = path.map(|p| p.to_string_lossy().into_owned());
        let ok = !matches!(self.send(OrbisCommand::LoadIr { path: path_str.clone() }), OrbisResponse::Error { .. });
        if ok {
            self.active_ir = path_str;
        }
        ok
    }

    pub fn list_targets(&self) -> Vec<AudioTargetInfo> {
        match self.send(OrbisCommand::ListTargets) {
            OrbisResponse::Targets(list) => list,
            _ => vec![self.target.clone()],
        }
    }

    pub fn current_target(&self) -> AudioTargetInfo { self.target.clone() }

    pub fn select_target(&mut self, name: &str, exclusive: bool, resync_delay_ms: u16) -> AudioTargetInfo {
        if let OrbisResponse::Targets(list) = self.send(OrbisCommand::SelectTarget {
            name: name.to_string(),
            exclusive,
            resync_delay_ms,
        }) && let Some(info) = list.into_iter().next()
        {
            self.target = info.clone();
            self.device_name = info.name.clone();
            self.device_rate = info.nominal_rate;
            return info;
        }
        self.target.clone()
    }

    pub fn switch_output(&mut self, target_name: &str) -> Result<Option<CoreSnapshot>, String> {
        match self.send(OrbisCommand::SwitchOutput { name: target_name.to_string() }) {
            OrbisResponse::Targets(list) => {
                let info = list.into_iter().next().unwrap_or_default();
                self.target = info.clone();
                self.device_name = info.name.clone();
                self.device_rate = info.nominal_rate;
                if let OrbisResponse::Snapshot(snap) = self.send(OrbisCommand::GetSnapshot) {
                    self.apply_snapshot(&snap);
                    return Ok(Some(snap));
                }
                Ok(None)
            }
            OrbisResponse::Error { message, .. } => Err(message),
            _ => Ok(None),
        }
    }

    pub fn is_playing(&self) -> bool { self.playing }

    pub fn elapsed(&self) -> f64 {
        if self.playing {
            self.elapsed + self.elapsed_anchor.elapsed().as_secs_f64()
        } else {
            self.elapsed
        }
    }

    pub fn meter_snapshot(&self) -> MeterTapSnapshot {
        self.core.meter_snapshot_fast().unwrap_or_else(|| self.last_meter.clone())
    }

    pub fn pcm_since(&self, cursor: &mut u64, out: &mut Vec<f32>) { self.core.meter_pcm_since(cursor, out); }


    pub fn build_ledger(&self, track: &Track, dsp: &DspConfig, vol_mode: VolumeMode, vol: u8) -> FidelityLedger {
        if let Some(ref l) = self.last_ledger {
            return l.clone();
        }
        let tier = if track.is_lossy {
            IntegrityTier::LossyDecoded
        } else if dsp.resolve_stream_mode(track.is_dsd, vol_mode, vol) == orbis_types::StreamMode::ActiveDspF64 {
            IntegrityTier::StudioDsp64
        } else {
            IntegrityTier::BitPerfect
        };
        FidelityLedger {
            stages: vec![ChainStage {
                icon: "disc-3".into(),
                title: format!("{} Source", track.format),
                detail: format!("{}-bit · {:.1} kHz", track.bit_depth, f64::from(track.sample_rate) / 1000.0),
                tier,
            }],
            compute_headroom_x: 120.0,
            clipped_samples: 0,
        }
    }
}
