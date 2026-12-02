use super::render_track_row;
use crate::skeleton::{skeleton_bar_pct, skeleton_bar_px, skeleton_box, skeleton_fade_list};
use crate::{i18n::t, state::OrbisApp, theme::Palette};
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Styled, div, prelude::*};
use orbis_types::Track;

const UPNEXT_SKELETONS: [(f32, f32, f32); 3] = [(46.0, 28.0, 65.0), (62.0, 36.0, 52.0), (38.0, 24.0, 72.0)];

pub fn render_up_next(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let first = app.queue.slot as usize + 1;
    let next_slots: Vec<(usize, Track)> =
        app.queue.upcoming.iter().take(3).enumerate().filter_map(|(i, id)| app.track_by_id(id).cloned().map(|t| (first + i, t))).collect();
    let show_album = app.layout.show_track_row_album();
    let mut rows = Vec::with_capacity(next_slots.len());
    for (slot, t) in &next_slots {
        rows.push(render_track_row(app, t, &format!("up-{slot}"), Some(*slot), show_album, p, cx));
    }

    let loc = app.session.locale;
    div()
        .w_full()
        .min_w(p.px(0.0))
        .mt(p.px(28.0))
        .pb(p.px(32.0))
        .flex()
        .flex_col()
        .child(
            div()
                .mb(p.px(12.0))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(12.0))
                        .child(div().text_size(p.text(23.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "upnext.title")))
                        .child(
                            div().text_size(p.text(12.5)).text_color(p.muted).child(crate::i18n::localize_queue_source(loc, &app.session.source).to_string()),
                        ),
                )
                .child(
                    div()
                        .id("btn-open-queue")
                        .px(p.px(10.0))
                        .py(p.px(5.0))
                        .rounded(p.r(6.0))
                        .cursor_pointer()
                        .text_size(p.text(12.5))
                        .text_color(p.subtle)
                        .hover(|s| s.bg(p.active_bg).text_color(p.ink))
                        .child(t(loc, "upnext.open_queue"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_queue();
                            this.invalidate(crate::region_views::Dirty::Nav, cx);
                        })),
                ),
        )
        .child(
            div()
                .border_t(p.bw())
                .border_color(p.edge)
                .when(next_slots.is_empty(), |el| {
                    el.child(
                        div()
                            .py(p.px(14.0))
                            .text_size(p.text(13.5))
                            .text_color(p.subtle)
                            .child(t(loc, if app.pages.shelf.is_empty() { "home.upnext_empty" } else { "upnext.empty" })),
                    )
                    .child(render_upnext_skeleton(show_album, app.layout.content_w >= 720.0, p))
                })
                .children(rows),
        )
        .into_any_element()
}

fn render_upnext_skeleton(show_album: bool, show_rating: bool, p: Palette) -> AnyElement {
    let rows = UPNEXT_SKELETONS.iter().map(|&(title_w, artist_w, album_w)| {
        div()
            .min_h(p.px(56.0))
            .py(p.px(7.0))
            .px(p.px(6.0))
            .border_b(p.bw())
            .border_color(p.row_border)
            .flex()
            .items_center()
            .gap(p.px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w(p.px(0.0))
                    .flex()
                    .items_center()
                    .gap(p.px(12.0))
                    .child(skeleton_box(p).size(p.px(39.0)).rounded(p.r(7.0)).flex_shrink_0())
                    .child(
                        div()
                            .flex_1()
                            .min_w(p.px(0.0))
                            .flex()
                            .flex_col()
                            .gap(p.px(5.0))
                            .child(skeleton_bar_pct(title_w, 11.0, p))
                            .child(skeleton_bar_pct(artist_w, 9.0, p)),
                    ),
            )
            .when(show_album, |el| el.child(div().w(p.px(164.0)).min_w(p.px(0.0)).child(skeleton_bar_pct(album_w, 10.0, p))))
            .when(show_rating, |el| el.child(div().w(p.px(66.0)).flex_shrink_0().child(skeleton_bar_px(52.0, 9.0, p))))
            .child(div().w(p.px(44.0)).child(skeleton_bar_px(30.0, 9.0, p)))
            .into_any_element()
    });
    skeleton_fade_list(rows, p)
}
