mod output;

use crate::state::OrbisApp;
use gpui::{AsyncApp, Context, WeakEntity};
use orbis_control::CoreHandle;
use orbis_types::{
    AudioTargetInfo, ChainStage, CoreSnapshot, DspConfig, FidelityLedger, IntegrityTier, MeterTapSnapshot, OrbisCommand, OrbisResponse, Track, VolumeMode,
};
use std::cell::Cell;
use std::time::Instant;

/// GPUI-side facade talking strictly to `orbis-control::CoreHandle` (in-process or remote WSS).
/// Keeps zero direct `AudioEngine` / CoreAudio / Tokio coupling inside `orbis-ui`.
/// The UI never waits on the core: `dispatch` posts and forgets, `request` hands the reply to the UI later.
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
    /// The root entity and the app's async context, once bound (`bind_ui`).
    ui: Option<(WeakEntity<OrbisApp>, AsyncApp)>,
    /// Sequence number of the last `request`, and of the newest snapshot reply applied.
    issued: Cell<u64>,
    applied: u64,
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
            ui: None,
            issued: Cell::new(0),
            applied: 0,
        };
        // The one wait allowed: the first snapshot, before the window exists.
        if !is_remote && let OrbisResponse::Snapshot(snap) = me.core.send_blocking(OrbisCommand::GetSnapshot) {
            me.apply_snapshot(&snap);
        }
        me
    }

    pub fn handle(&self) -> CoreHandle {
        self.core.clone()
    }
    pub fn is_remote(&self) -> bool {
        self.is_remote
    }

    /// Posts `cmd` and returns at once; any state it changes comes back as a `CoreEvent`.
    /// Remote cores are driven through `RemoteBridge`, so nothing is sent from here.
    pub fn dispatch(&self, cmd: OrbisCommand) {
        if !self.is_remote {
            drop(self.core.post(cmd));
        }
    }

    /// Lets `request` run its replies on the UI thread; called once the root entity exists.
    pub fn bind_ui(&mut self, cx: &Context<'_, OrbisApp>) {
        self.ui = Some((cx.weak_entity(), cx.to_async()));
    }

    /// Posts `cmd` and runs `then` on the UI thread when the reply lands; a snapshot reply older than one already
    /// applied is dropped. Remote cores get `Ok "dispatched"` without a send, as before.
    pub fn request(&self, cmd: OrbisCommand, then: impl FnOnce(&mut OrbisApp, OrbisResponse, &mut Context<'_, OrbisApp>) + 'static) {
        let seq = self.issued.get() + 1;
        self.issued.set(seq);
        let reply = (!self.is_remote).then(|| self.core.post(cmd));
        let Some((this, ui)) = self.ui.clone() else { return };
        ui.spawn(async move |cx| {
            let resp = match reply {
                Some(rx) => rx.recv().await.unwrap_or_else(|_| OrbisResponse::Error { code: "dropped".into(), message: "OrbisCore dropped reply".into() }),
                None => OrbisResponse::Ok { message: "dispatched".into() },
            };
            let _ = this.update(cx, |app, cx| {
                if matches!(resp, OrbisResponse::Snapshot(_)) && !app.audio.accept_snapshot_reply(seq) {
                    return;
                }
                then(app, resp, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// False for a snapshot reply to a request older than the one whose snapshot was applied last.
    fn accept_snapshot_reply(&mut self, seq: u64) -> bool {
        if seq < self.applied {
            return false;
        }
        self.applied = seq;
        true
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

    pub fn set_playing(&mut self, playing: bool) {
        self.playing = playing;
        self.elapsed_anchor = Instant::now();
        self.dispatch(if playing { OrbisCommand::Play } else { OrbisCommand::Pause });
    }

    pub fn stop_preview(&mut self) {
        self.preview_active = false;
        self.dispatch(OrbisCommand::StopPreview);
    }

    pub fn seek(&mut self, seconds: f64) {
        let safe = if seconds.is_finite() { seconds.max(0.0) } else { 0.0 };
        self.elapsed = safe;
        self.elapsed_anchor = Instant::now();
        self.dispatch(OrbisCommand::Seek { seconds: safe });
    }

    pub fn sync_dsp(&mut self, cfg: DspConfig, vol_mode: VolumeMode, volume: u8, muted: bool) {
        self.dispatch(OrbisCommand::SetVolumeMode { mode: vol_mode });
        self.dispatch(OrbisCommand::SetMute { muted });
        if !muted && matches!(vol_mode, VolumeMode::Dsp64Bit) {
            self.dispatch(OrbisCommand::SetVolume { volume });
        }
        self.dispatch(OrbisCommand::ApplyDsp { config: cfg });
    }

    /// Sends only `ApplyDsp` (1 RPC instead of 4) for interactive PEQ/DSP/Speaker updates.
    pub fn apply_dsp_only(&mut self, cfg: DspConfig) {
        self.dispatch(OrbisCommand::ApplyDsp { config: cfg });
    }

    pub fn set_volume_mode(&mut self, mode: VolumeMode) {
        self.dispatch(OrbisCommand::SetVolumeMode { mode });
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    pub fn elapsed(&self) -> f64 {
        if self.playing { self.elapsed + self.elapsed_anchor.elapsed().as_secs_f64() } else { self.elapsed }
    }

    pub fn meter_snapshot(&self) -> MeterTapSnapshot {
        self.core.meter_snapshot_fast().unwrap_or_else(|| self.last_meter.clone())
    }

    pub fn pcm_since(&self, cursor: &mut u64, out: &mut Vec<f32>) {
        self.core.meter_pcm_since(cursor, out);
    }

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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    /// A local facade on a request channel of one slot that nobody reads.
    fn unread_facade() -> (CoreAudioFacade, async_channel::Receiver<orbis_control::RpcRequest>) {
        let (tx, rx) = async_channel::bounded(1);
        let mut facade = CoreAudioFacade::from_handle(CoreHandle::from_channel(tx, Arc::new(Mutex::new(Vec::new()))), true);
        facade.is_remote = false;
        (facade, rx)
    }

    #[test]
    fn dispatch_never_blocks() {
        let (facade, rx) = unread_facade();
        let start = Instant::now();
        for _ in 0..1000 {
            facade.dispatch(OrbisCommand::Play);
        }
        assert!(start.elapsed() < Duration::from_secs(1));
        assert_eq!(rx.len(), 1, "the first command is queued; the full queue refuses the rest without waiting");
    }

    #[test]
    fn stale_reply_is_ignored_after_newer_snapshot() {
        let (mut facade, _rx) = unread_facade();
        // Requests 1 and 2 are in flight; 2's snapshot lands first.
        assert!(facade.accept_snapshot_reply(2));
        assert!(!facade.accept_snapshot_reply(1));
        assert!(facade.accept_snapshot_reply(3));
    }
}
