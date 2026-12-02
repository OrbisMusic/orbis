//! How many times each view rendered: lets tests prove a region is rebuilt only when something in it changed.

use gpui::SharedString;
use orbis_deck::NativeSlot;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

/// A view whose renders are counted.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ViewKey {
    Root,
    Slot(NativeSlot),
    PlayerBar,
    PlayerMeta,
    PlayerTransport,
    PlayerClock,
    PlayerRight,
    /// A mod block, by mount key.
    Mod(SharedString),
    Layer(LayerKind),
}

/// Overlay layers drawn above the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LayerKind {
    Titlebar,
    Toast,
    NotifPanel,
    Modal,
    SettingsModal,
    Menus,
    Drawers,
    Karaoke,
    VizOverlay,
    MiniPlayer,
}

/// Render counts per view, shared by the views of one window (UI thread only). One map bump per render.
#[derive(Clone, Default)]
pub struct RenderCounters(Rc<RefCell<HashMap<ViewKey, u32>>>);

impl RenderCounters {
    pub fn bump(&self, k: ViewKey) {
        *self.0.borrow_mut().entry(k).or_default() += 1;
    }

    #[must_use]
    pub fn snapshot(&self) -> HashMap<ViewKey, u32> {
        self.0.borrow().clone()
    }

    /// Renders since `before` (a [`Self::snapshot`]), only for the views that rendered.
    #[must_use]
    pub fn since(&self, before: &HashMap<ViewKey, u32>) -> BTreeMap<ViewKey, u32> {
        self.0
            .borrow()
            .iter()
            .filter_map(|(k, &n)| {
                let grew = n.saturating_sub(before.get(k).copied().unwrap_or(0));
                (grew > 0).then(|| (k.clone(), grew))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn since_lists_only_the_views_that_rendered() {
        let c = RenderCounters::default();
        c.bump(ViewKey::Root);
        c.bump(ViewKey::Slot(NativeSlot::Sidebar));
        let before = c.snapshot();
        c.bump(ViewKey::Root);
        c.bump(ViewKey::Layer(LayerKind::Toast));
        c.bump(ViewKey::Layer(LayerKind::Toast));
        let grew: Vec<_> = c.since(&before).into_iter().collect();
        assert_eq!(grew, [(ViewKey::Root, 1), (ViewKey::Layer(LayerKind::Toast), 2)]);
        assert_eq!(c.snapshot()[&ViewKey::Slot(NativeSlot::Sidebar)], 1);
    }
}
