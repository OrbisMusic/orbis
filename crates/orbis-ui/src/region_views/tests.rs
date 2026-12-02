//! The region bits, which views draw them, and the snapshot diff.

use super::snapshot_dirty::{SnapView, elapsed_moved, snapshot_dirty};
use super::{Dirty, Region, hosted_by, inline_part, is_view_slot};
use crate::queue::view::QueueView;
use crate::render_counters::{LayerKind, ViewKey};
use crate::state::test_boot::synthetic_track;
use orbis_deck::NativeSlot;
use orbis_types::{AudioTargetInfo, CoreSnapshot, DspConfig, VolumeMode};
use std::collections::HashSet;

fn snap() -> CoreSnapshot {
    CoreSnapshot {
        playing: true,
        preview_active: false,
        elapsed: 10.2,
        volume: 72,
        volume_mode: VolumeMode::default(),
        muted: false,
        current_track: None,
        slot: 0,
        active_deck: "studio-reference".into(),
        dsp: DspConfig::default(),
        ledger: None,
        target: AudioTargetInfo::default(),
        protocol: 2,
        queue_len: 3,
        queue_rev: 1,
        upcoming: vec!["t002".into()],
        remaining_secs: 200.0,
        queue_can_undo: false,
        rejected: 0,
    }
}

/// `snapshot_dirty` for a UI that shows `old` (a 600 s track) and receives `new`.
fn diff(old: &CoreSnapshot, new: &CoreSnapshot) -> Vec<Dirty> {
    let mut queue = QueueView::default();
    queue.apply(old);
    let view = SnapView {
        playing: old.playing,
        preview_active: old.preview_active,
        elapsed: old.elapsed,
        duration: 600.0,
        queue: &queue,
        volume: old.volume,
        muted: old.muted,
        volume_mode: old.volume_mode,
        dsp: &old.dsp,
        ledger: old.ledger.as_ref(),
        target: &old.target,
    };
    snapshot_dirty(&view, new)
}

#[test]
fn snapshot_dirty_volume_only() {
    assert_eq!(diff(&snap(), &CoreSnapshot { volume: 40, ..snap() }), [Dirty::Volume]);
}

#[test]
fn snapshot_dirty_queue_rev_only() {
    assert_eq!(diff(&snap(), &CoreSnapshot { queue_rev: 2, ..snap() }), [Dirty::Queue]);
}

#[test]
fn snapshot_dirty_track_change() {
    assert!(diff(&snap(), &CoreSnapshot { current_track: Some(synthetic_track(1)), ..snap() }).contains(&Dirty::Track));
}

#[test]
fn snapshot_dirty_identical_is_empty() {
    assert!(diff(&snap(), &snap()).is_empty());
}

#[test]
fn snapshot_dirty_transport_output_and_position() {
    assert_eq!(diff(&snap(), &CoreSnapshot { playing: false, ..snap() }), [Dirty::Transport]);
    let dac = AudioTargetInfo { name: "DAC".into(), ..AudioTargetInfo::default() };
    assert_eq!(diff(&snap(), &CoreSnapshot { target: dac, ..snap() }), [Dirty::Fidelity]);
    assert_eq!(diff(&snap(), &CoreSnapshot { elapsed: 30.0, ..snap() }), [Dirty::ClockSecond]);
    // Same second, same seek-bar column: nothing to redraw.
    assert!(diff(&snap(), &CoreSnapshot { elapsed: 10.9, ..snap() }).is_empty());
}

#[test]
fn repaints_only_on_visible_steps() {
    assert!(!elapsed_moved(10.1, 10.9, 600.0)); // long track: same second, same bar
    assert!(elapsed_moved(10.9, 11.0, 600.0)); // clock ticks
    assert!(elapsed_moved(1.0, 1.12, 26.0)); // short track: head crosses a 0.1s bar
    assert!(elapsed_moved(5.0, 2.0, 0.0)); // seek back, unknown duration
}

#[test]
fn heavy_slots_are_views() {
    for s in [NativeSlot::Sidebar, NativeSlot::PlayerBar, NativeSlot::Stage, NativeSlot::Albums, NativeSlot::Playlist] {
        assert!(is_view_slot(s), "{s:?}");
    }
    assert!(!is_view_slot(NativeSlot::Titlebar));
    assert!(!is_view_slot(NativeSlot::VuRack));
}

#[test]
fn placed_views_draw_their_slots_and_the_root_draws_the_rest() {
    let slot = |s: NativeSlot| ViewKey::Slot(s);
    let studio: HashSet<_> = [slot(NativeSlot::Sidebar), slot(NativeSlot::Stage), slot(NativeSlot::PlayerBar)].into();
    assert!(hosted_by(&slot(NativeSlot::PlayerBar)).contains(&ViewKey::PlayerClock));
    assert!(inline_part(Region::PLAYER, &studio).is_empty());
    // Mini player / classic-amp: nothing placed, the player draws inline in the root pass.
    let clock = Region::of(&ViewKey::PlayerClock);
    assert_eq!(inline_part(clock, &HashSet::new()), clock);
    // Sidebar collapsed to the overlay drawer: the root pass draws it.
    let sidebar = Region::of(&slot(NativeSlot::Sidebar));
    assert_eq!(inline_part(sidebar, &[slot(NativeSlot::Stage), slot(NativeSlot::PlayerBar)].into()), sidebar);
    // A closed layer draws nothing yet; the root pass places it once it opens.
    let toast = Region::of(&ViewKey::Layer(LayerKind::Toast));
    assert_eq!(inline_part(toast | clock, &studio), toast);
    let with_toast: HashSet<_> = studio.iter().cloned().chain([ViewKey::Layer(LayerKind::Toast)]).collect();
    assert!(inline_part(toast | clock, &with_toast).is_empty());
    // One placed mod block takes every mod notify.
    let mods: HashSet<_> = [ViewKey::Mod("block:clock".into())].into();
    assert!(inline_part(Region::MOD_ALL, &mods).is_empty());
}

#[test]
fn views_that_draw_another_views_content_follow_it() {
    let of = |k: ViewKey| Region::of(&k);
    let mirrored = |k: ViewKey| of(k).with_mirrors();
    assert!(mirrored(ViewKey::Slot(NativeSlot::Sidebar)).contains(&ViewKey::Layer(LayerKind::Drawers)));
    assert!(mirrored(ViewKey::Slot(NativeSlot::Settings)).contains(&ViewKey::Layer(LayerKind::SettingsModal)));
    assert!(Region::MOD_ALL.with_mirrors().contains(&ViewKey::Slot(NativeSlot::MiniPlayer)));
    assert!(mirrored(ViewKey::Layer(LayerKind::MiniPlayer)).contains(&ViewKey::Slot(NativeSlot::MiniPlayer)));
    // Nothing else is drawn twice.
    for k in [ViewKey::Slot(NativeSlot::Stage), ViewKey::PlayerClock, ViewKey::Layer(LayerKind::Toast), ViewKey::Layer(LayerKind::Modal)] {
        assert_eq!(mirrored(k.clone()), of(k));
    }
    assert_eq!(Region::ALL.with_mirrors(), Region::ALL);
}

#[test]
fn every_view_has_its_own_bit() {
    let layers = [
        LayerKind::Titlebar,
        LayerKind::Toast,
        LayerKind::NotifPanel,
        LayerKind::Modal,
        LayerKind::SettingsModal,
        LayerKind::Menus,
        LayerKind::Drawers,
        LayerKind::Karaoke,
        LayerKind::VizOverlay,
        LayerKind::MiniPlayer,
    ];
    let fixed = [ViewKey::Root, ViewKey::PlayerBar, ViewKey::PlayerMeta, ViewKey::PlayerTransport, ViewKey::PlayerClock, ViewKey::PlayerRight];
    let keys: Vec<ViewKey> = NativeSlot::ALL
        .iter()
        .map(|s| ViewKey::Slot(*s))
        .chain(fixed)
        .chain(layers.map(ViewKey::Layer))
        .chain([ViewKey::Mod("a".into())])
        .collect();
    let all = keys.iter().fold(Region::NONE, |all, k| {
        assert!(!all.contains(k), "{k:?} shares a bit");
        all | Region::of(k)
    });
    assert!(all.contains(&ViewKey::Mod("b".into())) && all != Region::ALL);
}
