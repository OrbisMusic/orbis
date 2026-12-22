//! Cached views around the window's regions (sidebar, stage/pages, player bar, widgets, mod blocks, overlay layers),
//! and how state changes reach them.
//!
//! GPUI reuses a cached view's last layout and paint until that view is notified. A change names what it touched
//! ([`Dirty`]); [`OrbisApp::invalidate`] notifies only the views placed last frame that draw it, and the root pass
//! (which renders on every drawn frame) covers whatever draws inline. A raw `cx.notify()` on the app still repaints
//! every view (each `RegionView` observes the app), so a change not yet named can never leave a view stale.

#[cfg(test)]
mod chrome_tests;
mod dirty;
mod dirty_sets;
#[cfg(test)]
mod harness_tests;
#[cfg(test)]
mod layer_tests;
#[cfg(test)]
mod page_tests;
mod place;
#[cfg(test)]
mod player_tests;
mod snapshot_dirty;
#[cfg(test)]
mod tests;

pub use dirty::{Dirty, Region};
pub(crate) use snapshot_dirty::marks;

use crate::native_slots::render_native_slot;
use crate::render_counters::ViewKey;
use crate::shell_materializer::render_mod;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, AnyView, App, AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Subscription, WeakEntity, Window, div};
use orbis_deck::NativeSlot;
use std::collections::{HashMap, HashSet};

/// Whether `slot` renders as its own cached view wherever it is laid out (widgets do only in a sized block; the
/// player bar is a row of the root pass around four part views).
fn is_view_slot(slot: NativeSlot) -> bool {
    slot == NativeSlot::Sidebar || Region::stage().contains(&ViewKey::Slot(slot))
}

/// What the placed view `k` draws: its own key, or for a mod block every mod.
fn hosted_by(k: &ViewKey) -> Region {
    if matches!(k, ViewKey::Mod(_)) { Region::MOD_ALL } else { Region::of(k) }
}

/// The part of `r` no placed view draws: the root pass draws it inline (a slot, widget or mod whose view is not
/// placed, or a layer that is closed or about to open).
fn inline_part(r: Region, placed: &HashSet<ViewKey>) -> Region {
    placed.iter().fold(r, |r, k| r.without(hosted_by(k)))
}

pub struct RegionView {
    app: WeakEntity<OrbisApp>,
    key: ViewKey,
    _app_changed: Subscription,
}

impl Render for RegionView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let key = self.key.clone();
        let body = self.app.update(cx, |app, cx| render_region(app, &key, cx)).unwrap_or_default();
        div().size_full().flex().flex_col().children(body)
    }
}

/// The body of the view `key`, drawn with the app's state.
fn render_region(app: &OrbisApp, key: &ViewKey, cx: &mut Context<'_, OrbisApp>) -> Vec<AnyElement> {
    app.counters.bump(key.clone());
    let p = app.render_palette();
    match key {
        ViewKey::Slot(slot) => render_native_slot(app, *slot, p, &app.audio.meter_snapshot(), cx).into_iter().collect(),
        ViewKey::Mod(k) => render_mod(app, p, &app.audio.meter_snapshot(), k.as_str(), cx).into_iter().collect(),
        ViewKey::Layer(l) => crate::layers::render_layer(app, *l, p, cx),
        ViewKey::PlayerMeta | ViewKey::PlayerTransport | ViewKey::PlayerClock | ViewKey::PlayerRight => {
            crate::player_bar::render_part(app, key, p, cx).into_iter().collect()
        }
        ViewKey::Root | ViewKey::PlayerBar => Vec::new(),
    }
}

/// Empty view in the root pass: notifying it rebuilds the root (and what draws inline) while every placed view stays cached.
pub struct FrameTick;

impl Render for FrameTick {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        gpui::Empty
    }
}

#[derive(Default)]
pub struct RegionViews {
    views: HashMap<ViewKey, Entity<RegionView>>,
    /// Views placed this frame; a slot laid out twice renders inline the second time (one view, one place).
    placed: HashSet<ViewKey>,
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
    /// [`Region::ALL`] or before the first frame (the caller notifies the app). `lively` tells the mods that move from
    /// those that stand still: [`Region::MOD_LIVE`] is the former only.
    fn notify(&self, r: Region, lively: impl Fn(&str) -> bool, cx: &mut App) -> bool {
        let Some(tick) = self.tick.as_ref().filter(|_| r != Region::ALL) else {
            return false;
        };
        for (key, view) in &self.views {
            let moves = matches!(key, ViewKey::Mod(k) if r.intersects(Region::MOD_LIVE) && lively(k));
            if self.placed.contains(key) && (moves || r.intersects(hosted_by(key))) {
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
        // A page that opened or closed a detail on its own moved the titlebar's arrows and bookmark star (and history).
        let moved = matches!(d, Dirty::Local(_) | Dirty::Pages | Dirty::Library | Dirty::Layer(_)) && !self.nav_history.is_current(&self.current_location());
        self.amp_follow(&d, cx);
        let r = self.dirty_regions(d) | if moved { self.dirty_regions(Dirty::Nav) } else { Region::NONE };
        self.notify_region(r, cx);
    }

    /// [`OrbisApp::invalidate`] for each reason of one change.
    pub(crate) fn invalidate_each<const N: usize>(&mut self, reasons: [Dirty; N], cx: &mut Context<'_, Self>) {
        for d in reasons {
            self.invalidate(d, cx);
        }
    }

    /// Redraws the views of `r` and those that mirror them; the whole app for [`Region::ALL`] or before the first frame.
    pub(crate) fn notify_region(&self, r: Region, cx: &mut Context<'_, Self>) {
        if r.is_empty() {
            return;
        }
        let ok = self.region_views.borrow().notify(r.with_mirrors(), |key| self.shell.is_lively(key), cx);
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
}
