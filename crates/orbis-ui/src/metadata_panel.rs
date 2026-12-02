use crate::assets::{icon_svg, render_spinner};
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_types::{AlbumMetadata, MatchConfidence};

mod chips;
mod dossier;
mod header;
mod parts;
mod picker;
#[cfg(test)]
mod tests;

pub(crate) use chips::{display_generator_label, meta_chip, meta_credit_pill, meta_stat_cell};
pub use dossier::render_album_metadata_section;
pub use picker::render_release_picker_body;
