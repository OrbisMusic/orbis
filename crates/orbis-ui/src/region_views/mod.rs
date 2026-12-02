//! Cached views around the heavy native slots (sidebar, stage/pages, player bar), and how state changes reach them.
//!
//! GPUI reuses a cached view's last layout and paint until that view is notified. A change names what it touched
//! ([`Dirty`]); [`OrbisApp::invalidate`] notifies only the views placed last frame that draw it, and the root pass
//! (which renders on every drawn frame) covers whatever draws inline. A raw `cx.notify()` on the app still repaints
//! every view (each `RegionView` observes the app), so a change not yet named can never leave a view stale.

mod dirty;
mod snapshot_dirty;
#[cfg(test)]
mod harness_tests;
#[cfg(test)]
mod tests;

pub use dirty::{Dirty, Region};
pub(crate) use snapshot_dirty::elapsed_moved;

use crate::native_slots::render_native_slot;
use crate::render_counters::ViewKey;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, AnyView, App, AppContext, Context, Entity, IntoElement, ParentElement, Render, StyleRefinement, Styled, Subscription, WeakEntity, Window, div,
    px,
};
use orbis_deck::NativeSlot;
use std::collections::{HashMap, HashSet};

/// Whether `slot` renders as its own cached view; the others draw inline in the root pass.
fn is_view_slot(slot: NativeSlot) -> bool {
    matches!(slot, NativeSlot::Sidebar | NativeSlot::PlayerBar) || Region::stage().contains(&ViewKey::Slot(slot))
}

/// What the placed view of `slot` draws: its own slot, and for the player bar its four parts.
fn hosted_by(slot: NativeSlot) -> Region {
    if slot == NativeSlot::PlayerBar { Region::PLAYER } else { Region::of(&ViewKey::Slot(slot)) }
}

/// The part of `r` no placed view draws: the root pass draws it inline (overlays, widgets, mods, the mini player, the
/// sidebar drawer, or a slot whose view is not placed).
fn inline_part(r: Region, placed: &HashSet<NativeSlot>) -> Region {
    placed.iter().fold(r, |r, s| r.without(hosted_by(*s)))
}

pub struct RegionView {
    app: WeakEntity<OrbisApp>,
    slot: NativeSlot,
    _app_changed: Subscription,
}

impl Render for RegionView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let slot = self.slot;
        let body = self
            .app
            .update(cx, |app, cx| {
                app.counters.bump(ViewKey::Slot(slot));
                let meter = app.audio.meter_snapshot();
                render_native_slot(app, slot, app.render_palette(), &meter, cx)
            })
            .ok()
            .flatten();
        div().size_full().flex().flex_col().children(body)
    }
}

/// Empty view in the root pass: notifying it rebuilds the root (overlays) while every placed view stays cached.
pub struct FrameTick;

impl Render for FrameTick {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        gpui::Empty
    }
}

#[derive(Default)]
pub struct RegionViews {
    views: HashMap<NativeSlot, Entity<RegionView>>,
    /// Slots placed this frame; a slot laid out twice renders inline the second time (one view, one place).
    placed: HashSet<NativeSlot>,
    tick: Option<Entity<FrameTick>>,
}

impl RegionViews {
    pub fn begin_frame(&mut self) {
        self.placed.clear();
    }

    pub fn tick_view(&mut self, cx: &mut App) -> AnyView {
        self.tick.get_or_insert_with(|| cx.new(|_| FrameTick)).clone().into()
    }

    /// Notifies the views placed last frame that draw part of `r`, and the root pass for the rest; `false` for
    /// [`Region::ALL`] or before the first frame (the caller notifies the app).
    fn notify(&self, r: Region, cx: &mut App) -> bool {
        let Some(tick) = self.tick.as_ref().filter(|_| r != Region::ALL) else {
            return false;
        };
        for (slot, view) in &self.views {
            if self.placed.contains(slot) && r.intersects(hosted_by(*slot)) {
                view.update(cx, |_, cx| cx.notify());
            }
        }
        if !inline_part(r, &self.placed).is_empty() {
            tick.update(cx, |_, cx| cx.notify());
        }
        true
    }
}

impl OrbisApp {
    /// The palette every native renderer draws with this frame.
    pub(crate) fn render_palette(&self) -> Palette {
        self.shell_palette().with_metrics(&self.engine_ui.theme_metrics)
    }

    /// Redraws only the views that draw what `d` changed (see [`OrbisApp::dirty_regions`]).
    pub(crate) fn invalidate(&mut self, d: Dirty, cx: &mut Context<'_, Self>) {
        let r = self.dirty_regions(d);
        self.notify_region(r, cx);
    }

    /// [`OrbisApp::invalidate`] for each reason of one change.
    pub(crate) fn invalidate_each<const N: usize>(&mut self, reasons: [Dirty; N], cx: &mut Context<'_, Self>) {
        for d in reasons {
            self.invalidate(d, cx);
        }
    }

    /// Redraws the views of `r`; the whole app for [`Region::ALL`] or before the first frame.
    pub(crate) fn notify_region(&self, r: Region, cx: &mut Context<'_, Self>) {
        if r.is_empty() {
            return;
        }
        let ok = self.region_views.borrow().notify(r, cx);
        if !ok {
            cx.notify();
        }
    }

    /// Repaints the app's other windows (desktop widgets, Spotlight): they show the playing track and its state, and
    /// follow only raw app notifies. Called for the core changes that used to notify the whole app.
    pub(crate) fn notify_other_windows(&self, cx: &mut Context<'_, Self>) {
        let me = cx.entity_id();
        for window in cx.windows() {
            // The main window fails here while it is being updated; it is not one of the others anyway.
            let _ = window.update(cx, |root, _, cx| {
                if root.entity_id() != me {
                    cx.notify(root.entity_id());
                }
            });
        }
    }

    /// The cached view for `slot`, or `None` when it renders inline (not a heavy slot, hidden, or already placed).
    pub(crate) fn slot_element(&self, slot: NativeSlot, p: Palette, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        if !is_view_slot(slot) {
            return None;
        }
        let style = match slot {
            NativeSlot::Sidebar => {
                if !self.layout.sidebar_pinned() {
                    return None;
                }
                StyleRefinement::default().w(p.px(self.layout.sidebar_w)).h_full().flex_shrink_0()
            }
            NativeSlot::PlayerBar => StyleRefinement::default().h(p.px(self.layout.player_h)).w_full(),
            _ => StyleRefinement::default().flex_1().size_full().min_w(px(0.0)).min_h(px(0.0)),
        };
        let mut views = self.region_views.borrow_mut();
        if !views.placed.insert(slot) {
            return None;
        }
        let app = cx.entity();
        let view = views
            .views
            .entry(slot)
            .or_insert_with(|| {
                cx.new(|cx| RegionView {
                    app: app.downgrade(),
                    slot,
                    // Any raw app notify repaints the region, exactly as before it was cached.
                    _app_changed: cx.observe(&app, |_, _, cx| cx.notify()),
                })
            })
            .clone();
        Some(AnyView::from(view).cached(style).into_any_element())
    }
}
