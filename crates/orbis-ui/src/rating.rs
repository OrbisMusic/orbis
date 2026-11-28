//! 0–5 star ratings for tracks, albums and artists, persisted in `PersistedSession::ratings`.
use crate::assets::icon_svg;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, px};

pub fn track_key(id: &str) -> String { format!("t:{id}") }
pub fn album_key(key: &str) -> String { format!("al:{key}") }
pub fn artist_key(key: &str) -> String { format!("ar:{key}") }

/// Clicking the current value clears it; anything else sets it.
fn next_rating(current: u8, clicked: u8) -> u8 { if current == clicked { 0 } else { clicked.min(5) } }

impl OrbisApp {
    pub fn rating(&self, key: &str) -> u8 { self.session.ratings.get(key).copied().unwrap_or(0) }

    pub fn rate(&mut self, key: &str, clicked: u8) {
        match next_rating(self.rating(key), clicked) {
            0 => { self.session.ratings.remove(key); }
            v => { self.session.ratings.insert(key.to_string(), v); }
        }
        self.persist();
    }
}

/// Five stars; hovering previews the value that a click would set.
pub fn render_rating(app: &OrbisApp, key: String, size: f32, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let value = app.rating(&key);
    let preview = app.rating_hover.as_ref().filter(|(k, _)| *k == key).map(|(_, v)| *v);
    let shown = preview.unwrap_or(value);
    let stars = (1..=5u8).map(|i| {
        let (k_hover, k_click) = (key.clone(), key.clone());
        let on = i <= shown;
        div()
            .id(SharedString::from(format!("rate-{key}-{i}")))
            .p(px(2.0)).cursor_pointer()
            .child(icon_svg(if on { "star-fill" } else { "star" }, size, if on { p.accent } else { p.muted }))
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if *hovered {
                    this.rating_hover = Some((k_hover.clone(), i));
                } else if this.rating_hover.as_ref().is_some_and(|(k, v)| *k == k_hover && *v == i) {
                    this.rating_hover = None;
                }
                cx.notify();
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.rate(&k_click, i);
                cx.notify();
            }))
    });
    div().flex().items_center().opacity(if preview.is_some() || value > 0 { 1.0 } else { 0.7 }).children(stars).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::next_rating;

    #[test]
    fn click_sets_and_same_click_clears() {
        assert_eq!(next_rating(0, 4), 4);
        assert_eq!(next_rating(4, 2), 2);
        assert_eq!(next_rating(3, 3), 0);
        assert_eq!(next_rating(0, 9), 5);
    }
}
