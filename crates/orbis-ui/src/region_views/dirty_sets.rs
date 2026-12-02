//! Named reasons for features whose state more than one view draws.

use super::Dirty;
use crate::render_counters::{LayerKind, ViewKey};
use orbis_deck::NativeSlot;

impl Dirty {
    /// The Settings page; the settings modal mirrors it.
    pub(crate) fn settings_page() -> Self {
        Self::Local(ViewKey::Slot(NativeSlot::Settings))
    }

    /// The Queue page's own state (menus, history, paging).
    pub(crate) fn queue_page() -> Self {
        Self::Local(ViewKey::Slot(NativeSlot::Queue))
    }

    /// The stage router: pages that have no slot of their own, such as Radio.
    pub(crate) fn stage_page() -> Self {
        Self::Local(ViewKey::Slot(NativeSlot::Stage))
    }

    /// The player bar's right cluster, where the visualizer and spectrogram buttons light up.
    pub(crate) fn player_right() -> Self {
        Self::Local(ViewKey::PlayerRight)
    }

    /// A modal opened, closed or changed; the sidebar marks the page only while none is open.
    pub(crate) fn modal() -> [Self; 2] {
        [Self::Layer(LayerKind::Modal), Self::Local(ViewKey::Slot(NativeSlot::Sidebar))]
    }

    /// The Facet Lens, shown by its modal and its widget.
    pub(crate) fn lens() -> [Self; 2] {
        [Self::Layer(LayerKind::Modal), Self::Local(ViewKey::Slot(NativeSlot::LensDrawer))]
    }

    /// The selected EQ band and the curve drag: the Peq widget and the Settings page.
    pub(crate) fn peq() -> [Self; 2] {
        [Self::Local(ViewKey::Slot(NativeSlot::Peq)), Self::settings_page()]
    }

    /// Metadata generation (busy marks, lyrics, release picker, saved results): pages and modals read the catalog, the karaoke
    /// view reads the lyrics, and every run toasts.
    pub(crate) fn meta() -> [Self; 3] {
        [Self::Library, Self::Layer(LayerKind::Karaoke), Self::Toast]
    }
}
