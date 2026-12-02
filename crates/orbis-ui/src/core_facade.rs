mod output;

use crate::state::OrbisApp;
use gpui::{AsyncApp, Context, WeakEntity};
use orbis_control::CoreHandle;
use orbis_types::{
    AudioTargetInfo, ChainStage, CoreSnapshot, DspConfig, FidelityLedger, IntegrityTier, MeterTapSnapshot, OrbisCommand, OrbisResponse, Track, VolumeMode,
};
use std::future::Future;
use std::time::{Duration, Instant};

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
    /// The constructor's snapshot, until `OrbisApp::new` shows its queue.
    boot: Option<CoreSnapshot>,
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
            boot: None,
        };
        // The one wait allowed: the first snapshot, before the window exists.
        if !is_remote && let OrbisResponse::Snapshot(snap) = me.core.send_blocking(OrbisCommand::GetSnapshot) {
            me.apply_snapshot(&snap);
            me.boot = Some(snap);
        }
        me
    }

    /// The snapshot taken when the facade was built (`None` for a remote core, or once taken).
    pub fn take_boot_snapshot(&mut self) -> Option<CoreSnapshot> {
        self.boot.take()
    }

    /// Quitting only: waits at most `limit` for the answer, so a stuck core cannot hang Cmd-Q.
    pub fn wait_at_quit(&self, cmd: OrbisCommand, limit: Duration) -> Option<OrbisResponse> {
        let rx = self.core.post(cmd);
        let start = Instant::now();
        loop {
            match rx.try_recv() {
                Ok(resp) => return Some(resp),
                Err(e) if e.is_empty() && start.elapsed() < limit => std::thread::sleep(Duration::from_millis(2)),
                Err(_) => return None,
            }
        }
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

    /// Posts `cmd` and runs `then` on the UI thread when the reply lands. Remote cores get `Ok "dispatched"`
    /// without a send, as before.
    pub fn request(&self, cmd: OrbisCommand, then: impl FnOnce(&mut OrbisApp, OrbisResponse, &mut Context<'_, OrbisApp>) + 'static) {
        let reply = (!self.is_remote).then(|| self.core.post(cmd));
        self.when(
            async move {
                match reply {
                    Some(rx) => rx.recv().await.unwrap_or_else(|_| OrbisResponse::Error { code: "dropped".into(), message: "OrbisCore dropped reply".into() }),
                    None => OrbisResponse::Ok { message: "dispatched".into() },
                }
            },
            then,
        );
    }

    /// Runs `then` on the UI thread with what `fut` yields (dropped if the window is gone). `then` redraws what it
    /// changes (`OrbisApp::invalidate`); transport, position, toast, modal, page and catalog changes redraw here.
    pub fn when<T: 'static>(&self, fut: impl Future<Output = T> + 'static, then: impl FnOnce(&mut OrbisApp, T, &mut Context<'_, OrbisApp>) + 'static) {
        let Some((this, ui)) = self.ui.clone() else { return };
        ui.spawn(async move |cx| {
            let value = fut.await;
            let _ = this.update(cx, |app, cx| {
                let mark = app.reply_mark();
                then(app, value, cx);
                app.invalidate_since(&mark, cx);
            });
        })
        .detach();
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
    fn quit_wait_gives_up_on_a_stuck_core() {
        let (facade, _rx) = unread_facade();
        let start = Instant::now();
        assert!(facade.wait_at_quit(OrbisCommand::FlushQueue, Duration::from_millis(50)).is_none());
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
