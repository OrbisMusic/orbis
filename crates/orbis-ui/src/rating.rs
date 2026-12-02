//! 0–5 star ratings for tracks, albums and artists, persisted in `PersistedSession::ratings`.
use crate::assets::icon_svg;
use crate::region_views::Dirty;
use crate::render_counters::{LayerKind, ViewKey};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, Svg, div, prelude::*};
use orbis_deck::NativeSlot;
use std::cmp::Ordering;
use std::collections::BTreeMap;

pub type Ratings = BTreeMap<String, u8>;

/// Where star rows show: pages, track lists in modals (⌘K, album), the lens drawer and the Up Next widget.
const STARS_SHOWN: [Dirty; 4] = [
    Dirty::Pages,
    Dirty::Layer(LayerKind::Modal),
    Dirty::Local(ViewKey::Slot(NativeSlot::LensDrawer)),
    Dirty::Local(ViewKey::Slot(NativeSlot::UpNext)),
];

pub fn track_key(id: &str) -> String {
    format!("t:{id}")
}
pub fn album_key(key: &str) -> String {
    format!("al:{key}")
}
pub fn artist_key(key: &str) -> String {
    format!("ar:{key}")
}

pub fn rating_in(ratings: &Ratings, key: &str) -> u8 {
    ratings.get(key).copied().unwrap_or(0)
}

/// Highest first with unrated (0) always last; `reverse` flips only the rated part.
pub fn cmp_rating(a: u8, b: u8, reverse: bool) -> Ordering {
    match (a, b) {
        (0, 0) => Ordering::Equal,
        (0, _) => Ordering::Greater,
        (_, 0) => Ordering::Less,
        _ if reverse => a.cmp(&b),
        _ => b.cmp(&a),
    }
}

/// Stable sort by `cmp_rating` (ties keep their current order); each rating is looked up once.
pub fn sort_by_rating<T>(items: &mut Vec<T>, rating_of: impl Fn(&T) -> u8) {
    let mut keyed: Vec<(u8, T)> = items.drain(..).map(|it| (rating_of(&it), it)).collect();
    keyed.sort_by(|a, b| cmp_rating(a.0, b.0, false));
    items.extend(keyed.into_iter().map(|(_, it)| it));
}

/// Clicking the current value clears it; anything else sets it.
fn next_rating(current: u8, clicked: u8) -> u8 {
    if current == clicked { 0 } else { clicked.min(5) }
}

impl OrbisApp {
    pub fn rating(&self, key: &str) -> u8 {
        rating_in(&self.session.ratings, key)
    }

    pub fn rate(&mut self, key: &str, clicked: u8) {
        match next_rating(self.rating(key), clicked) {
            0 => {
                self.session.ratings.remove(key);
            }
            v => {
                self.session.ratings.insert(key.to_string(), v);
            }
        }
        self.stats_rev = self.stats_rev.wrapping_add(1);
        self.mark_persist_dirty();
    }
}

/// Five stars; hovering previews the value that a click would set.
pub fn render_rating(app: &OrbisApp, key: String, size: f32, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let value = app.rating(&key);
    let preview = app.rating_hover.as_ref().filter(|(k, _)| *k == key).map(|(_, v)| *v);
    let shown = preview.unwrap_or(value);
    let stars = (1..=5u8).map(|i| {
        let (k_hover, k_click) = (key.clone(), key.clone());
        let on = i <= shown;
        div()
            .id(SharedString::from(format!("rate-{key}-{i}")))
            .p(p.px(2.0))
            .cursor_pointer()
            .child(star(on, size, p))
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if *hovered {
                    this.rating_hover = Some((k_hover.clone(), i));
                } else if this.rating_hover.as_ref().is_some_and(|(k, v)| *k == k_hover && *v == i) {
                    this.rating_hover = None;
                }
                this.invalidate_each(STARS_SHOWN, cx);
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.rate(&k_click, i);
                // Rating sorts and smart playlists read it too.
                this.invalidate_each([Dirty::Library, Dirty::Local(ViewKey::Slot(NativeSlot::LensDrawer))], cx);
            }))
    });
    div().flex().items_center().opacity(if preview.is_some() || value > 0 { 1.0 } else { 0.7 }).children(stars).into_any_element()
}

fn star(on: bool, size: f32, p: Palette) -> Svg {
    icon_svg(if on { "star-fill" } else { "star" }, size, if on { p.accent } else { p.muted })
}

/// Read-only compact stars for list cards; renders nothing when unrated.
pub fn render_stars(value: u8, size: f32, p: Palette) -> AnyElement {
    div().flex().items_center().gap(p.px(1.0)).when(value > 0, |el| el.children((1..=5u8).map(|i| star(i <= value, size, p)))).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{cmp_rating, next_rating, sort_by_rating};

    #[test]
    fn click_sets_and_same_click_clears() {
        assert_eq!(next_rating(0, 4), 4);
        assert_eq!(next_rating(4, 2), 2);
        assert_eq!(next_rating(3, 3), 0);
        assert_eq!(next_rating(0, 9), 5);
    }

    #[test]
    fn rating_order_is_desc_with_unrated_last_and_stable() {
        let mut v = vec![("a", 0), ("b", 3), ("c", 5), ("d", 3), ("e", 0), ("f", 1)];
        sort_by_rating(&mut v, |x| x.1);
        assert_eq!(v.iter().map(|x| x.0).collect::<String>(), "cbdfae");
        assert_eq!(cmp_rating(2, 4, true), std::cmp::Ordering::Less);
        assert_eq!(cmp_rating(0, 4, true), std::cmp::Ordering::Greater);
    }
}
