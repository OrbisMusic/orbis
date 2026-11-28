//! Demand-driven render loop: 120Hz vsync frames only while something moves, 0Hz when idle.

use crate::shell_host::tree_has_slot;
use crate::state::OrbisApp;
use async_channel::{Receiver, Sender};
use futures_util::future::{Either, select};
use gpui::{Context, Timer};
use orbis_deck::NativeSlot;
use orbis_shell::{UiNodeKind, UiNodeSpec};
use std::pin::pin;
use std::time::Duration;

/// Everything that can make the next vsync frame worth painting.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrameDemand {
    pub playing: bool,
    /// A 120Hz audio primitive (VU, spectrum, waveform, karaoke, mini player) is on screen.
    pub meter_visible: bool,
    /// A mod tree declares a native animation (`.spin()`, frames, loops, transitions).
    pub native_anim: bool,
    /// A toast, drawer, or popover transition is mid-flight.
    pub transient: bool,
    /// Pointer drag or scrub in progress.
    pub dragging: bool,
}

/// `true` only when the next frame shows motion; idle and paused states paint nothing (0Hz).
pub fn should_request_next_frame(d: FrameDemand) -> bool {
    (d.playing && d.meter_visible) || d.native_anim || d.transient || d.dragging
}

/// `(has_animations, has_audio_meters)` for a mounted mod tree.
pub fn tree_motion(root: &UiNodeSpec) -> (bool, bool) {
    let (mut anims, mut meters) = (false, false);
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        anims |= !n.anims.is_empty();
        meters |= matches!(
            n.kind,
            UiNodeKind::VuMeter { .. } | UiNodeKind::Spectrum { .. } | UiNodeKind::Waveform { .. }
        );
        stack.extend(n.children.iter());
    }
    (anims, meters)
}

impl OrbisApp {
    pub(crate) fn frame_demand(&self, transient: bool) -> FrameDemand {
        let root = &self.shell.workspace.layout.root;
        let native_meter = [
            NativeSlot::VuRack,
            NativeSlot::Spectrum,
            NativeSlot::Waveform,
        ]
        .into_iter()
        .any(|s| tree_has_slot(root, s));
        FrameDemand {
            playing: self.is_playing(),
            meter_visible: native_meter
                || self.shell.tree_meters
                || self.session.slots.show_vu_strip
                || self.mini_player.active
                || self.karaoke_open,
            native_anim: self.shell.tree_anims,
            transient,
            dragging: self.wave_dragging
                || self.resizing_sidebar
                || self.shell.drag.is_some()
                || self.engine_ui.peq_dragging_band.is_some(),
        }
    }

    /// Next timer wake for host bookkeeping; `None` sleeps until a core or file event arrives.
    pub(crate) fn next_tick_delay(&self) -> Option<Duration> {
        let playing = self.is_playing();
        // shortcut: mod timers poll at 33ms instead of exposing per-timer deadlines from orbis-shell.
        let busy = self.shell.has_pending_work()
            || self.shell.reload_due.is_some()
            || self.remote_bridge.is_booting()
            || self.persist_dirty
            || !self.toasts.is_empty()
            || self.mini_player.hud_until.is_some()
            || self.output_picker.open
            || (playing && self.session.slots.show_menubar_marquee);
        if busy {
            Some(Duration::from_millis(33))
        } else if playing {
            Some(Duration::from_millis(200))
        } else {
            None
        }
    }
}

/// Runs `on_tick` whenever the core or the config watcher wakes us, or the tick deadline passes.
pub(crate) fn spawn_event_loop(
    cx: &mut Context<OrbisApp>,
    core_events: Receiver<orbis_types::CoreEvent>,
    wake_tx: Sender<()>,
    wake_rx: Receiver<()>,
) {
    cx.background_executor()
        .spawn(async move {
            while core_events.recv().await.is_ok() {
                let _ = wake_tx.try_send(());
            }
        })
        .detach();
    cx.spawn(async move |this, cx| {
        loop {
            let Ok(delay) = this.update(cx, |app, cx| app.on_tick(cx)) else {
                break;
            };
            let timer = async move {
                match delay {
                    Some(d) => {
                        Timer::after(d).await;
                    }
                    None => std::future::pending::<()>().await,
                }
            };
            if let Either::Right((Err(_), _)) = select(pin!(timer), pin!(wake_rx.recv())).await {
                break;
            }
        }
    })
    .detach();
}
