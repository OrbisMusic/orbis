//! Demand-driven render loop: 120Hz vsync frames only while something moves, 0Hz when idle.

use crate::region_views::{Dirty, Region};
use crate::render_counters::{LayerKind, ViewKey};
use crate::shell_host::tree_has_slot;
use crate::state::{ActiveNav, OrbisApp};
use async_channel::{Receiver, Sender};
use futures_util::future::{Either, select};
use gpui::{Context, Timer};
use orbis_deck::NativeSlot;
use orbis_shell::{AnimSpec, UiNodeKind, UiNodeSpec};
use std::pin::pin;
use std::time::{Duration, Instant};

/// Everything that can make the next vsync frame worth painting.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrameDemand {
    pub playing: bool,
    /// A 120Hz audio primitive (VU, spectrum, waveform, mini player) is on screen.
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

/// `(has_looping_animations, has_audio_meters, longest_transition_ms)` for a mounted mod tree. A zero period never
/// moves, and a transition stops after its duration, so neither keeps frames coming once it is still.
pub fn tree_motion(root: &UiNodeSpec) -> (bool, bool, u32) {
    let (mut anims, mut meters, mut transition_ms) = (false, false, 0);
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        for a in &n.anims {
            match *a {
                AnimSpec::Frames { period_ms, .. } | AnimSpec::Spin { period_ms } | AnimSpec::Loop { period_ms, .. } => anims |= period_ms > 0,
                AnimSpec::Transition { duration_ms, .. } => transition_ms = transition_ms.max(duration_ms),
            }
        }
        meters |= matches!(n.kind, UiNodeKind::VuMeter { .. } | UiNodeKind::Spectrum { .. } | UiNodeKind::Waveform { .. });
        stack.extend(n.children.iter());
    }
    (anims, meters, transition_ms)
}

impl OrbisApp {
    pub(crate) fn frame_demand(&self, transient: bool) -> FrameDemand {
        let root = &self.shell.workspace.layout.root;
        let native_meter = [NativeSlot::VuRack, NativeSlot::Spectrum, NativeSlot::Waveform].into_iter().any(|s| tree_has_slot(root, s));
        FrameDemand {
            playing: self.is_playing() || self.audio.preview_active,
            meter_visible: native_meter || self.shell.tree_meters || self.mini_player.active,
            // Transitions are sampled from the shell's start (`apply_anims`).
            native_anim: self.shell.tree_anims || self.shell.started.elapsed().as_millis() < u128::from(self.shell.tree_transition_ms),
            transient,
            dragging: self.wave_dragging
                || self.vol_ui.dragging
                || self.search_view.selecting
                || self.resizing_sidebar
                || self.shell.drag.is_some()
                || self.engine_ui.peq_dragging_band.is_some()
                || self.engine_ui.hs_drag.is_some(),
        }
    }

    /// Steps every running animation (once per root pass); returns the views the next vsync frame must redraw.
    pub(crate) fn animate(&mut self, now: Instant) -> Region {
        let on = |moving: bool, r: Region| if moving { r } else { Region::NONE };
        let layer = |l: LayerKind| Region::of(&ViewKey::Layer(l));
        let vol_moving = self.vol_ui.step(if self.session.muted { 0 } else { self.session.volume });
        let picker = on(self.output_picker.step().1, layer(LayerKind::Menus));
        let spectro = on(self.spectro_drawer.step().1, layer(LayerKind::Drawers));
        let tag_drawer = on(self.engine_ui.tag_inspector.step_anim(now).1, layer(LayerKind::Drawers));
        let toasts = on(self.toasts.step(now), layer(LayerKind::Toast) | layer(LayerKind::NotifPanel));
        // The titlebar's bell swings while it rings and fades the karaoke controls with the glide.
        let bell = on(self.toasts.ring_secs(now).is_some(), layer(LayerKind::Titlebar));
        // The hero never hears the pointer leave when its page goes away under it.
        self.hero_hovered &= self.nav == ActiveNav::Home;
        // Scrolling Home past its hero swaps the titlebar's colours.
        let on_photo = self.titlebar_on_photo();
        let bar = on(std::mem::replace(&mut self.bar_on_photo, on_photo) != on_photo, layer(LayerKind::Titlebar));
        let layers = picker
            | spectro
            | tag_drawer
            | toasts
            | bell
            | bar
            | on(self.step_mini_knob(now) | self.tick_mini_marquee(now), layer(LayerKind::MiniPlayer))
            | on(self.step_karaoke_glide(now), layer(LayerKind::Karaoke) | layer(LayerKind::Titlebar))
            | on(self.step_viz_bar(now), layer(LayerKind::VizOverlay));
        let wizard_anim = self.wizard.step_phase(now, self.importing);
        let alpha_anim = self.step_alpha_bar(now);
        self.frame_regions(layers, vol_moving, self.ui_spinners_active() || wizard_anim || alpha_anim)
    }

    /// The views the next vsync frame must rebuild; empty = idle (0Hz). `layers` are the overlays mid-animation.
    pub(crate) fn frame_regions(&self, layers: Region, player_anim: bool, stage_anim: bool) -> Region {
        let d = self.frame_demand(!layers.is_empty() || player_anim || stage_anim);
        if !should_request_next_frame(d) {
            return Region::NONE;
        }
        if self.resizing_sidebar || self.shell.drag.is_some() || (self.wizard.active && stage_anim) {
            return Region::ALL;
        }
        let mut r = layers;
        if d.playing && d.meter_visible {
            r |= self.dirty_regions(Dirty::Meter);
        }
        if d.native_anim {
            r |= Region::MOD_ALL;
        }
        // The volume morph springs in the titlebar; a volume drag or a scrub also redraws what shows the volume or
        // the position. Pages follow on release.
        if player_anim {
            r |= Region::of(&ViewKey::Layer(LayerKind::Titlebar));
        }
        if self.vol_ui.dragging {
            r |= self.dirty_regions(Dirty::Volume).without(Region::stage());
        }
        if self.wave_dragging {
            r |= self.dirty_regions(Dirty::ClockSecond).without(Region::stage());
        }
        // Spinners sit on pages, the metadata modal, karaoke's lyrics fetch and settings; the EQ also shows in a widget.
        if stage_anim || self.search_view.selecting || self.engine_ui.peq_dragging_band.is_some() || self.engine_ui.hs_drag.is_some() {
            let overlays = [LayerKind::Modal, LayerKind::SettingsModal, LayerKind::Karaoke, LayerKind::Menus, LayerKind::Drawers];
            r |= overlays.into_iter().fold(Region::stage() | Region::of(&ViewKey::Slot(NativeSlot::Peq)), |r, l| r | Region::of(&ViewKey::Layer(l)));
        }
        if r.is_empty() { Region::ALL } else { r }
    }

    /// Debounces config-home file events (~80ms) and hot-reloads keeping last good versions.
    pub(crate) fn poll_home_changes(&mut self, now: Instant) -> bool {
        if let Some(w) = &self.shell.watcher {
            let changes = w.drain_classified();
            if !changes.is_empty() {
                self.shell.pending.extend(changes);
                self.shell.reload_due = Some(now + Duration::from_millis(80));
            }
        }
        if self.shell.reload_due.is_none_or(|due| now < due) {
            return false;
        }
        self.shell.reload_due = None;
        let changes = std::mem::take(&mut self.shell.pending);
        let snap = self.shell_snapshot();
        self.shell.apply_changes(&changes, &snap);
        self.sync_theme_metrics();
        true
    }

    /// Spinners that animate every frame while their work is in flight.
    pub(crate) fn ui_spinners_active(&self) -> bool {
        self.engine_ui.ai_busy
            || (self.nav == crate::state::ActiveNav::Settings && crate::visualizer::presets_busy())
            || self.search_view.has_active_spinners()
            || !self.engine_ui.meta.busy_albums.is_empty()
            || !self.engine_ui.meta.busy_tracks.is_empty()
    }

    /// Next timer wake for host bookkeeping; `None` sleeps until a core or file event arrives.
    pub(crate) fn next_tick_delay(&self) -> Option<Duration> {
        let playing = self.is_playing() || self.audio.preview_active || self.radio_player.active_id().is_some();
        let busy = self.shell.reload_due.is_some()
            || self.remote_bridge.is_booting()
            || self.persist_dirty
            || self.toasts.animating()
            || self.mini_player.hud_until.is_some()
            || self.output_picker.open
            || self.spectro.is_pending()
            // Karaoke word colours read fine at 30Hz; only the line-to-line glide asks for 120Hz (step_karaoke_glide).
            || (playing && self.karaoke_open)
            // The logo orbit/ripple is slow; 30Hz ticks suffice. At 120Hz it forced a full-window relayout every vsync.
            || (playing && self.session.slots.logo_pulse && self.layout.sidebar_shown());
        if busy {
            Some(Duration::from_millis(33))
        } else if playing || self.visualizer.open {
            // The visualizer rotates presets while paused too; its titlebar label follows at 5Hz.
            Some(Duration::from_millis(200))
        } else {
            None
        }
    }
}

/// Runs `on_tick` whenever the core or the config watcher wakes us, or the tick deadline passes.
pub(crate) fn spawn_event_loop(cx: &mut Context<'_, OrbisApp>, core_events: Receiver<orbis_types::CoreEvent>, wake_tx: Sender<()>, wake_rx: Receiver<()>) {
    crate::bg_cache::set_waker(wake_tx.clone());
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
                // Headless tests drive `on_tick` deterministically; a wall-clock timer races `settle` under load.
                match delay.filter(|_| !cfg!(test)) {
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
