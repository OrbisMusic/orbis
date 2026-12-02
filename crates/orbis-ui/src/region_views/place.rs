//! Where the root pass puts each cached view, and with which outer box.

use super::{RegionView, is_view_slot};
use crate::native_slots::{SlotSurface, classify_slot};
use crate::render_counters::{LayerKind, ViewKey};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, AnyView, AppContext, Context, IntoElement, ParentElement, SharedString, StyleRefinement, Styled, div, px};
use orbis_deck::{BlockContent, NativeSlot};
use orbis_shell::{UiNodeKind, UiNodeSpec};

/// The outer box of a view that fills its slot or block (pages, and widgets and mods in a sized block).
fn fill() -> StyleRefinement {
    StyleRefinement::default().flex_1().size_full().min_w(px(0.0)).min_h(px(0.0))
}

/// A mod tree that embeds a native slot draws that slot's state too; it stays inline in the root pass.
fn hosts_native_slot(root: &UiNodeSpec) -> bool {
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        if matches!(n.kind, UiNodeKind::NativeSlot { .. }) {
            return true;
        }
        stack.extend(n.children.iter());
    }
    false
}

impl OrbisApp {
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
            _ => fill(),
        };
        self.place(ViewKey::Slot(slot), style, cx)
    }

    /// The cached view of a widget or mod block whose box does not depend on its content (`fill`); `None` draws it
    /// inline. A view's outer box is fixed before its content renders, so a content-sized block cannot be one.
    pub(crate) fn block_element(&self, content: &BlockContent, key: &str, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        let view = match content {
            BlockContent::Native { native } if classify_slot(*native) == SlotSurface::Widget => ViewKey::Slot(*native),
            BlockContent::Mod { .. } if self.shell.trees.get(key).is_some_and(|t| !hosts_native_slot(t)) => ViewKey::Mod(SharedString::from(key.to_owned())),
            _ => return None,
        };
        self.place(view, fill(), cx)
    }

    /// Overlay layer `l`, over the whole window (the mini player fills it instead).
    pub(crate) fn layer_element(&self, l: LayerKind, p: Palette, cx: &mut Context<'_, Self>) -> AnyElement {
        let style = if l == LayerKind::MiniPlayer { StyleRefinement::default().size_full() } else { StyleRefinement::default().absolute().inset_0() };
        // Layers are placed once per frame, so the inline branch only guards a second placement.
        self.place(ViewKey::Layer(l), style, cx).unwrap_or_else(|| div().children(crate::layers::render_layer(self, l, p, cx)).into_any_element())
    }

    /// Places the view `key` this frame (`None` if it already is). A view that shows a mod tree which changed during
    /// this root pass renders uncached this once: it was notified before the tree changed, and a notify inside the
    /// draw lands only on the next one.
    fn place(&self, key: ViewKey, style: StyleRefinement, cx: &mut Context<'_, Self>) -> Option<AnyElement> {
        let mut views = self.region_views.borrow_mut();
        if !views.placed.insert(key.clone()) {
            return None;
        }
        let reads_trees = matches!(key, ViewKey::Mod(_) | ViewKey::Layer(LayerKind::MiniPlayer) | ViewKey::Slot(NativeSlot::MiniPlayer));
        let fresh = reads_trees && self.shell.trees_changed;
        let app = cx.entity();
        let view = views
            .views
            .entry(key.clone())
            .or_insert_with(|| {
                cx.new(|cx| RegionView {
                    app: app.downgrade(),
                    key,
                    // Any raw app notify repaints the region, exactly as before it was cached.
                    _app_changed: cx.observe(&app, |_, _, cx| cx.notify()),
                })
            })
            .clone();
        let view = AnyView::from(view);
        Some(if fresh {
            let mut outer = div();
            *outer.style() = style;
            outer.child(view).into_any_element()
        } else {
            view.cached(style).into_any_element()
        })
    }
}
