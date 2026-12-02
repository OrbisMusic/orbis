mod album;
mod options;

pub use album::render_album_detail_body;
pub use options::render_track_options_body;

use super::choice_btn;
use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::i18n::t;
use crate::library_logic::tracks_in_album;
use crate::region_views::Dirty;
use crate::state::{ConfirmAction, ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::track_list::render_track_row;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, rgba,
};
use orbis_types::ListenLaterKind;
