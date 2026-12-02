//! Cached views around the heavy native slots (sidebar, stage/pages, player bar).
//!
//! GPUI reuses a cached view's last layout and paint until that view is notified. Every `OrbisApp`
//! notify still repaints every region (each `SlotView` observes the app), so no state can go stale;
//! only frames requested through [`OrbisApp::repaint`] for specific regions skip the others.

use crate::native_slots::{SlotSurface, classify_slot, render_native_slot};
use crate::render_counters::ViewKey;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, AnyView, App, AppContext, Context, Entity, IntoElement, ParentElement, Render, StyleRefinement, Styled, Subscription, WeakEntity, Window, div,
    px,
};
use orbis_deck::NativeSlot;
use std::collections::{HashMap, HashSet};

/// Region bits for [`OrbisApp::repaint`]. Any slot repaint also rebuilds the root pass (overlays, toasts).
pub mod region {
    pub const ROOT: u8 = 1;
    pub const PLAYER: u8 = 2;
    pub const SIDEBAR: u8 = 4;
    pub const STAGE: u8 = 8;
    pub const ALL: u8 = 0xff;
}

/// Which region a slot belongs to; `None` = rendered inline by the root pass.
pub fn slot_region(slot: NativeSlot) -> Option<u8> {
    match (slot, classify_slot(slot)) {
        (NativeSlot::Sidebar, _) => Some(region::SIDEBAR),
        (NativeSlot::PlayerBar, _) => Some(region::PLAYER),
        (_, SlotSurface::Stage | SlotSurface::Page(_) | SlotSurface::Playlist) => Some(region::STAGE),
        _ => None,
    }
}

pub struct SlotView {
    app: WeakEntity<OrbisApp>,
    slot: NativeSlot,
    _app_changed: Subscription,
}

impl Render for SlotView {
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

/// Empty view in the root pass: notifying it rebuilds the root (overlays) while every slot stays cached.
pub struct FrameTick;

impl Render for FrameTick {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        gpui::Empty
    }
}

#[derive(Default)]
pub struct SlotViews {
    views: HashMap<NativeSlot, Entity<SlotView>>,
    /// Slots placed this frame; a slot laid out twice renders inline the second time (one view, one place).
    placed: HashSet<NativeSlot>,
    tick: Option<Entity<FrameTick>>,
}

impl SlotViews {
    pub fn begin_frame(&mut self) {
        self.placed.clear();
    }

    pub fn tick_view(&mut self, cx: &mut App) -> AnyView {
        self.tick.get_or_insert_with(|| cx.new(|_| FrameTick)).clone().into()
    }

    /// Notifies the views covering `mask`; `false` when some requested region is not on screen as a view (caller repaints all).
    fn notify(&self, mask: u8, cx: &mut App) -> bool {
        if !covered(mask, &self.placed, self.tick.is_some()) {
            return false;
        }
        for (slot, view) in &self.views {
            if self.placed.contains(slot) && slot_region(*slot).is_some_and(|r| mask & r != 0) {
                view.update(cx, |_, cx| cx.notify());
            }
        }
        if let Some(tick) = self.tick.as_ref().filter(|_| mask & region::ROOT != 0) {
            tick.update(cx, |_, cx| cx.notify());
        }
        true
    }
}

/// Whether the views placed last frame (plus the root tick) can repaint every region in `mask`.
/// A view from an earlier layout, the mini player or a hidden sidebar does not count: its content now draws inline.
fn covered(mask: u8, placed: &HashSet<NativeSlot>, has_tick: bool) -> bool {
    if mask == region::ALL {
        return false;
    }
    let on_screen = placed.iter().filter_map(|s| slot_region(*s)).fold(if has_tick { region::ROOT } else { 0 }, |a, r| a | r);
    mask & !on_screen == 0
}

impl OrbisApp {
    /// The palette every native renderer draws with this frame.
    pub(crate) fn render_palette(&self) -> Palette {
        self.shell_palette().with_metrics(&self.engine_ui.theme_metrics)
    }

    /// Repaints only `mask` regions (see [`region`]); falls back to a full app notify when a region is not cached.
    pub(crate) fn repaint(&self, mask: u8, cx: &mut Context<'_, Self>) {
        if mask == 0 {
            return;
        }
        let ok = self.slot_views.borrow().notify(mask, cx);
        if !ok {
            cx.notify();
        }
    }

    /// The cached view for `slot`, or `None` when it renders inline (not a heavy slot, hidden, or already placed).
    pub(crate) fn slot_element(&self, slot: NativeSlot, p: Palette, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        slot_region(slot)?;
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
        let mut views = self.slot_views.borrow_mut();
        if !views.placed.insert(slot) {
            return None;
        }
        let app = cx.entity();
        let view = views
            .views
            .entry(slot)
            .or_insert_with(|| {
                cx.new(|cx| SlotView {
                    app: app.downgrade(),
                    slot,
                    // Any app notify repaints the region, exactly as before it was cached.
                    _app_changed: cx.observe(&app, |_, _, cx| cx.notify()),
                })
            })
            .clone();
        Some(AnyView::from(view).cached(style).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heavy_slots_map_to_regions() {
        assert_eq!(slot_region(NativeSlot::Sidebar), Some(region::SIDEBAR));
        assert_eq!(slot_region(NativeSlot::PlayerBar), Some(region::PLAYER));
        assert_eq!(slot_region(NativeSlot::Stage), Some(region::STAGE));
        assert_eq!(slot_region(NativeSlot::Albums), Some(region::STAGE));
        assert_eq!(slot_region(NativeSlot::Titlebar), None);
        assert_eq!(slot_region(NativeSlot::VuRack), None);
    }

    #[test]
    fn only_placed_views_cover_a_region() {
        let studio: HashSet<_> = [NativeSlot::Sidebar, NativeSlot::Stage, NativeSlot::PlayerBar].into();
        assert!(covered(region::PLAYER | region::ROOT, &studio, true));
        assert!(covered(region::STAGE, &studio, false));
        assert!(!covered(region::ROOT, &studio, false)); // no tick view yet
        assert!(!covered(region::ALL, &studio, true));
        // classic-amp / mini player: nothing placed, the player draws inline in the root pass.
        assert!(!covered(region::PLAYER, &HashSet::new(), true));
        assert!(covered(region::ROOT, &HashSet::new(), true));
        // Sidebar collapsed to the overlay drawer: logo pulse must repaint everything.
        let no_sidebar: HashSet<_> = [NativeSlot::Stage, NativeSlot::PlayerBar].into();
        assert!(!covered(region::SIDEBAR, &no_sidebar, true));
    }
}
