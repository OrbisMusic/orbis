//! Smart playlists: a playlist whose tracks come from rules (rating, plays, genre, ...) instead of hand-picking.
//! The rules live on `Playlist::smart`; `songs` is re-derived from them whenever the playlist is opened or played.

mod editor;
mod eval;
pub mod logic;
mod rules_ui;
mod widgets;

pub use editor::render_smart_body;

use crate::assets::icon_svg;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{Div, ParentElement, Styled, div, rgb, rgba};
use logic::{ICONS, SWATCHES, cond, cond_at};
use orbis_types::{RuleField, RuleGroup, RuleOp, SmartRules};

/// Locale keys the editor uses besides the field / op / sort / preset tables (checked by a test).
#[cfg(test)]
pub(crate) const UI_KEYS: [&str; 16] = [
    "smart.title",
    "smart.badge",
    "smart.name_placeholder",
    "smart.presets",
    "smart.matches",
    "smart.match_all",
    "smart.match_any",
    "smart.add_condition",
    "smart.add_group",
    "smart.limit_to",
    "smart.sorted_by",
    "smart.limit_hint",
    "smart.n_match",
    "smart.create",
    "smart.edit_rules",
    "smart.toast_saved",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Focus {
    Name,
    Limit,
    /// A condition's value, by its path in the rule tree.
    Value(Vec<usize>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmartEditor {
    /// The playlist being edited; `None` creates a new one.
    pub key: Option<String>,
    pub name: String,
    pub rules: SmartRules,
    pub limit: String,
    pub focus: Focus,
    pub open_select: Option<String>,
}

impl SmartEditor {
    pub fn active_buf_mut(&mut self) -> &mut String {
        match self.focus.clone() {
            Focus::Limit => &mut self.limit,
            Focus::Value(path) if cond_at(&mut self.rules.root, &path).is_some() => &mut cond_at(&mut self.rules.root, &path).expect("checked above").value,
            _ => &mut self.name,
        }
    }
}

impl OrbisApp {
    pub(crate) fn smart_editor_mut(&mut self) -> Option<&mut SmartEditor> {
        match &mut self.modal {
            Some(ModalKind::SmartPlaylist(ed)) => Some(ed),
            _ => None,
        }
    }

    pub fn open_smart_editor(&mut self, key: Option<String>) {
        self.close_popover_menus();
        let existing = key.as_ref().and_then(|k| self.session.playlists.iter().find(|p| &p.key == k));
        let (name, rules) = match existing {
            Some(pl) => (pl.name.clone(), pl.smart.clone().unwrap_or_default()),
            None => {
                (String::new(), SmartRules { root: RuleGroup { any: false, rules: vec![cond(RuleField::Rating, RuleOp::AtLeast, "4")] }, ..Default::default() })
            }
        };
        let limit = rules.limit.map(|n| n.to_string()).unwrap_or_default();
        let key = existing.map(|pl| pl.key.clone());
        self.modal = Some(ModalKind::SmartPlaylist(Box::new(SmartEditor { key, name, rules, limit, focus: Focus::Name, open_select: None })));
    }
}

pub fn swatch(color: u8) -> u32 {
    SWATCHES[usize::from(color) % SWATCHES.len()]
}
pub fn icon(idx: u8) -> &'static str {
    ICONS[usize::from(idx) % ICONS.len()]
}

/// Rounded tile with the playlist's icon on a tint of its color (sidebar, editor).
pub fn smart_tile(rules: &SmartRules, size: f32, p: Palette) -> Div {
    let c = swatch(rules.color);
    div()
        .size(p.px(size))
        .flex_shrink_0()
        .rounded(p.r(size * 0.25))
        .bg(rgba((c << 8) | 0x2e))
        .border(p.bw())
        .border_color(rgba((c << 8) | 0x55))
        .flex()
        .items_center()
        .justify_center()
        .child(icon_svg(icon(rules.icon), size * 0.55 * p.m.zoom, rgb(c)))
}
