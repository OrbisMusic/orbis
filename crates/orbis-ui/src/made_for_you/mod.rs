//! "Made for you" hub and mix detail pages (placeholders until the full pages land).
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div};

pub fn render_made_for_you_page(app: &OrbisApp, p: Palette, _cx: &mut Context<OrbisApp>) -> AnyElement {
    div().text_color(p.ink).child(t(app.session.locale, "nav.made_for_you")).into_any_element()
}

pub fn render_mix_page(app: &OrbisApp, key: &str, p: Palette, _cx: &mut Context<OrbisApp>) -> AnyElement {
    let title = app.mixes.iter().find(|m| m.key == key).map(|m| format!("{} {}", m.first, m.last)).unwrap_or_default();
    div().text_color(p.ink).child(title).into_any_element()
}
