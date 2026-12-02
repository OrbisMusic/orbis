//! The Home "top artists" row: the most played artists of the history, then the largest, as `HomeFacts` ranks them.

use super::section;
use crate::artists::card::render_artist_avatar;
use crate::artists::state::artist_monogram;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div, px};
use orbis_types::home_view::HomeFacts;

pub(super) fn render_top_artists(app: &OrbisApp, facts: &HomeFacts, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Option<AnyElement> {
    let loc = app.session.locale;
    if facts.top_artists.is_empty() {
        return None;
    }
    let items = facts.top_artists.iter().map(|(g, n)| {
        let name = g.name.clone();
        // shortcut: the lead's cover comes from the in-memory catalog until C15 moves `track_by_id` to the track cache.
        let cover = app.track_by_id(&g.lead_id).and_then(|t| t.cover_path.as_deref());
        let meta =
            if *n > 0 { tf(loc, "home.artist_plays", &[("n", &n.to_string())]) } else { tf(loc, "modal.tracks_count", &[("n", &g.track_count.to_string())]) };
        div()
            .id(SharedString::from(format!("home-artist-{}", g.key)))
            .w(px(104.0))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(7.0))
            .cursor_pointer()
            .hover(|s| s.opacity(0.85))
            .child(
                div()
                    .rounded(px(999.0))
                    .p(px(3.0))
                    .border_2()
                    .border_color(Rgba { a: 0.0, ..p.accent })
                    .hover(|s| s.border_color(p.accent))
                    .child(render_artist_avatar(&artist_monogram(&g.name), &g.lead_id, cover, 84.0, p)),
            )
            .child(div().max_w(px(104.0)).text_size(px(12.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(g.name.clone()))
            .child(div().text_size(px(11.0)).text_color(p.muted).child(meta))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_artist_detail(&name);
                cx.notify();
            }))
            .into_any_element()
    });
    Some(section(t(loc, "home.artists_title"), None, p, div().id("home-artists-row").w_full().flex().gap(px(14.0)).overflow_x_scroll().children(items)))
}
