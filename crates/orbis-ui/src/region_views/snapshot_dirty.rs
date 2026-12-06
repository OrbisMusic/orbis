//! A core snapshot applied as a diff against what the UI shows: each change redraws only the views that draw it.

use super::Dirty;
use crate::queue::view::QueueView;
use crate::render_counters::{LayerKind, ViewKey};
use crate::state::{ActiveNav, ModalKind, OrbisApp};
use gpui::Context;
use orbis_deck::NativeSlot;
use orbis_types::{AudioTargetInfo, CoreSnapshot, DspConfig, FidelityLedger, VolumeMode};
use std::time::Instant;

/// What the UI shows of the core's state, read just before a snapshot is applied.
pub(crate) struct SnapView<'a> {
    pub playing: bool,
    pub preview_active: bool,
    pub elapsed: f64,
    /// Of the current track (0 when none): sets how wide a seek-bar column is.
    pub duration: f64,
    /// Current track id and queue position, contents and undo.
    pub queue: &'a QueueView,
    pub volume: u8,
    pub muted: bool,
    pub volume_mode: VolumeMode,
    pub dsp: &'a DspConfig,
    pub ledger: Option<&'a FidelityLedger>,
    pub target: &'a AudioTargetInfo,
}

/// What `new` changes of `old`, as redraw reasons; empty when it shows nothing new.
pub(crate) fn snapshot_dirty(old: &SnapView<'_>, new: &CoreSnapshot) -> Vec<Dirty> {
    let q = old.queue;
    let mut out = Vec::new();
    if q.current.as_deref() != new.current_track.as_ref().map(|t| t.id.as_str()) {
        out.push(Dirty::Track);
    }
    if (old.playing, old.preview_active) != (new.playing, new.preview_active) {
        out.push(Dirty::Transport);
    }
    if (old.volume, old.muted, old.volume_mode) != (new.volume, new.muted, new.volume_mode) {
        out.push(Dirty::Volume);
    }
    let queue_moved = (q.rev, q.len, q.slot, q.can_undo) != (new.queue_rev, new.queue_len, new.slot as u64, new.queue_can_undo)
        || q.upcoming != new.upcoming
        || q.remaining_secs.to_bits() != new.remaining_secs.to_bits();
    if queue_moved {
        out.push(Dirty::Queue);
    }
    if *old.dsp != new.dsp || old.ledger != new.ledger.as_ref() || *old.target != new.target {
        out.push(Dirty::Fidelity);
    }
    out.extend(marks(old.elapsed, old.duration).changes(marks(new.elapsed, old.duration)));
    out
}

impl OrbisApp {
    fn snap_view(&self) -> SnapView<'_> {
        SnapView {
            playing: self.audio.is_playing(),
            preview_active: self.audio.preview_active,
            elapsed: self.session.elapsed,
            duration: self.current_track().map_or(0.0, |t| t.duration),
            queue: &self.queue,
            volume: self.session.volume,
            muted: self.session.muted,
            volume_mode: self.session.volume_mode,
            dsp: &self.session.dsp,
            ledger: self.audio.last_ledger.as_ref(),
            target: &self.audio.target,
        }
    }

    /// Applies a `StateChanged` snapshot and redraws only the views whose state it changed.
    pub(crate) fn apply_core_snapshot(&mut self, snap: CoreSnapshot, cx: &mut Context<'_, Self>) {
        let dirty = snapshot_dirty(&self.snap_view(), &snap);
        // The core's gapless join moves to the next track with no `TrackEnded`: close the old listen (counting it) while the old track is still current.
        let joined = self.history_view.active_track_id.as_deref().is_some_and(|id| snap.current_track.as_ref().is_some_and(|t| t.id != id));
        if joined {
            self.sync_active_history_progress(false);
            self.reset_active_history_session();
            self.mark_persist_dirty();
        }
        self.audio.apply_snapshot(&snap);
        if !snap.preview_active && matches!(self.search_view.preview, crate::search::PreviewStatus::Playing { .. }) {
            self.search_view.preview = crate::search::PreviewStatus::Idle;
            self.invalidate(Dirty::Local(ViewKey::Slot(NativeSlot::Stage)), cx);
        }
        self.exclusive_mode = snap.target.exclusive_hog;
        self.resync_delay_ms = snap.target.resync_delay_ms;
        self.session.elapsed = snap.elapsed;
        self.session.volume = snap.volume;
        self.session.volume_mode = snap.volume_mode;
        self.session.muted = snap.muted;
        self.sync_radio_volume();
        // The core owns the queue; every snapshot carries what the UI shows of it.
        self.queue.apply(&snap);
        if joined && snap.playing {
            self.record_history_start();
        }
        self.pages.cache.pin(snap.current_track.as_ref());
        self.session.dsp = snap.dsp;
        if !snap.active_deck.is_empty() && snap.active_deck != self.active_deck_id {
            self.load_deck_bundle(&snap.active_deck);
            self.invalidate(Dirty::All, cx);
        }
        if !dirty.is_empty() {
            self.notify_other_windows(cx);
        }
        for d in dirty {
            self.invalidate(d, cx);
        }
    }
}

/// What core reply callbacks often change besides their own state: transport, position, toasts, the open modal,
/// the page, catalog rows and the user's tags.
pub(crate) struct ReplyMark {
    playing: bool,
    elapsed: u64,
    toast: Option<(u64, Instant)>,
    modal: Option<ModalKind>,
    nav: ActiveNav,
    tracks_rev: u64,
    /// Tags and tagged tracks (store writes refresh them).
    user_tags: (usize, usize),
}

impl OrbisApp {
    /// Applies a reply's transport, output and queue (the UI owns volume and DSP until `StateChanged`).
    pub(crate) fn apply_queue_snapshot(&mut self, snap: &CoreSnapshot, cx: &mut Context<'_, Self>) {
        let dirty = snapshot_dirty(&self.snap_view(), snap);
        self.audio.apply_snapshot(snap);
        self.queue.apply(snap);
        self.pages.cache.pin(snap.current_track.as_ref());
        self.invalidate_applied(dirty, &[Dirty::Track, Dirty::Transport, Dirty::Queue, Dirty::Fidelity], cx);
    }

    /// Applies only a reply's transport and output.
    pub(crate) fn apply_audio_snapshot(&mut self, snap: &CoreSnapshot, cx: &mut Context<'_, Self>) {
        let dirty = snapshot_dirty(&self.snap_view(), snap);
        self.audio.apply_snapshot(snap);
        self.invalidate_applied(dirty, &[Dirty::Transport, Dirty::Fidelity], cx);
    }

    fn invalidate_applied(&mut self, dirty: Vec<Dirty>, applied: &[Dirty], cx: &mut Context<'_, Self>) {
        let applied: Vec<Dirty> = dirty.into_iter().filter(|d| applied.contains(d)).collect();
        if applied.is_empty() {
            return;
        }
        self.notify_other_windows(cx);
        for d in applied {
            self.invalidate(d, cx);
        }
    }

    pub(crate) fn reply_mark(&self) -> ReplyMark {
        ReplyMark {
            playing: self.is_playing(),
            elapsed: self.session.elapsed.to_bits(),
            toast: self.toasts.inbox.first().map(|e| (e.id, e.at)),
            modal: self.modal.clone(),
            nav: self.nav.clone(),
            tracks_rev: self.tracks_rev,
            user_tags: (self.user_tags_view.tags.len(), self.user_tags_view.tags.iter().map(|t| t.track_ids.len()).sum()),
        }
    }

    /// Redraws what changed of a [`ReplyMark`] taken before a reply callback ran.
    pub(crate) fn invalidate_since(&mut self, before: &ReplyMark, cx: &mut Context<'_, Self>) {
        let now = self.reply_mark();
        if now.playing != before.playing {
            self.invalidate(Dirty::Transport, cx);
            self.notify_other_windows(cx);
        }
        if now.elapsed != before.elapsed {
            self.invalidate(Dirty::ClockSecond, cx);
        }
        if now.toast != before.toast {
            self.invalidate(Dirty::Toast, cx);
        }
        // The sidebar marks the page only while no modal is open.
        if now.modal != before.modal {
            self.invalidate_each([Dirty::Layer(LayerKind::Modal), Dirty::Local(ViewKey::Slot(NativeSlot::Sidebar))], cx);
        }
        if now.nav != before.nav {
            self.invalidate(Dirty::Nav, cx);
        }
        // Edited or added catalog rows: the pages, and the player when it shows one of them.
        if now.tracks_rev != before.tracks_rev {
            self.invalidate_each([Dirty::Library, Dirty::Local(ViewKey::PlayerMeta)], cx);
        }
        if now.user_tags != before.user_tags {
            self.invalidate(Dirty::Library, cx);
        }
    }
}

/// What a position shows: the clock's second, the seek-bar head's column (one of up to `MAX_WAVE_COLS` bars) and
/// the whole percent played.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PositionMarks {
    second: u64,
    column: u16,
    percent: u8,
}

// Floored, non-negative and clamped first; a float-to-int `as` saturates past the range.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn marks(elapsed: f64, duration: f64) -> PositionMarks {
    let e = elapsed.max(0.0);
    let step = (duration / crate::wave_canvas::MAX_WAVE_COLS as f64).clamp(0.05, 1.0);
    let percent = if duration > 0.0 { (e / duration * 100.0).floor().min(100.0) } else { 0.0 };
    PositionMarks { second: e.floor() as u64, column: (e / step).floor() as u16, percent: percent as u8 }
}

impl PositionMarks {
    /// What moving from `self` to `new` redraws: a new second (which redraws the bar too), else a new column; and a
    /// new percent.
    pub(crate) fn changes(self, new: Self) -> impl Iterator<Item = Dirty> {
        let clock = if self.second != new.second {
            Some(Dirty::ClockSecond)
        } else if self.column != new.column {
            Some(Dirty::BarColumn)
        } else {
            None
        };
        clock.into_iter().chain((self.percent != new.percent).then_some(Dirty::PlayedPercent))
    }
}
