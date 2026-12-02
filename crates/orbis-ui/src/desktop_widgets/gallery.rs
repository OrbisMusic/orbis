//! Gallery catalog: labels and categories for each widget kind.

use super::model::{WidgetKind, WidgetSize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    All,
    Playback,
    Meters,
    Library,
}

pub fn kind_label_key(kind: WidgetKind) -> &'static str {
    match kind {
        WidgetKind::NowPlaying => "widgets.kind_now_playing",
        WidgetKind::Vu => "widgets.kind_vu",
        WidgetKind::Spectrum => "widgets.kind_spectrum",
        WidgetKind::UpNext => "widgets.kind_up_next",
        WidgetKind::Lyrics => "widgets.kind_lyrics",
        WidgetKind::Fidelity => "widgets.kind_fidelity",
        WidgetKind::OrbitRadio => "widgets.kind_orbit_radio",
        WidgetKind::AlbumWall => "widgets.kind_album_wall",
    }
}

pub fn category(kind: WidgetKind) -> Category {
    match kind {
        WidgetKind::NowPlaying | WidgetKind::UpNext | WidgetKind::Lyrics => Category::Playback,
        WidgetKind::Vu | WidgetKind::Spectrum | WidgetKind::Fidelity => Category::Meters,
        WidgetKind::OrbitRadio | WidgetKind::AlbumWall => Category::Library,
    }
}

/// Size a widget gets when first added from the gallery.
pub fn default_size(kind: WidgetKind) -> WidgetSize {
    match kind {
        WidgetKind::Vu | WidgetKind::Fidelity | WidgetKind::OrbitRadio => WidgetSize::S,
        WidgetKind::AlbumWall => WidgetSize::L,
        _ => WidgetSize::M,
    }
}
