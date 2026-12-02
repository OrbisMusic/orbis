use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::i18n::t;
use crate::library_view::after_render;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, rgba};
use orbis_types::UserTag;
use orbis_types::library_query::{LibraryQuery, Listing, QuerySort};
use std::collections::HashSet;

/// Tracks the picker lists.
const SHOWN: usize = 12;

pub(super) fn render_tag_picker(app: &OrbisApp, tag: &UserTag, tagged_set: &HashSet<&str>, p: Palette, cx: &mut Context<'_, OrbisApp>) -> gpui::Div {
    let loc = app.session.locale;
    let q = app.user_tags_view.picker_query.trim().to_lowercase();
    // The first matches in library order, from the catalog; rows not read yet are simply not listed.
    let src = &app.pages.user.picker;
    let listing = Listing::Tracks(LibraryQuery { any_q: q, sort: QuerySort::Index, ..LibraryQuery::default() });
    after_render(cx, move |pages, cx| {
        pages.user.picker.set_listing(listing);
        pages.user.picker.want(0..SHOWN as u64, cx);
    });
    let candidates: Vec<_> = (0..SHOWN as u64).map_while(|n| src.row(n)).collect();
    let mut pick_rows = Vec::with_capacity(candidates.len());
    for (i, tr) in candidates.iter().enumerate() {
        let in_tag = tagged_set.contains(tr.id.as_str());
        let (tid, tgid) = (tr.id.clone(), tag.id.clone());
        pick_rows.push(
            div()
                .id(SharedString::from(format!("tag-pick-{i}-{}", tr.id)))
                .min_h(p.px(46.0))
                .px(p.px(10.0))
                .py(p.px(6.0))
                .rounded(p.r(8.0))
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .child(div().size(p.px(32.0)).rounded(p.r(6.0)).overflow_hidden().bg(p.canvas).flex_shrink_0().child(render_track_cover(tr, p.r(6.0))))
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .flex()
                        .flex_col()
                        .child(div().text_size(p.text(13.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(tr.title.clone()))
                        .child(div().text_size(p.text(11.4)).text_color(p.muted).truncate().child(format!("{} · {}", tr.artist, tr.album))),
                )
                .child(
                    div()
                        .px(p.px(10.0))
                        .py(p.px(3.5))
                        .rounded(p.r(999.0))
                        .border(p.bw())
                        .bg(if in_tag { p.badge_bg } else { rgba(0x00000000) })
                        .border_color(if in_tag { p.accent } else { p.edge })
                        .text_size(p.text(11.4))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if in_tag { p.accent } else { p.ink })
                        .child(t(loc, if in_tag { "playlist.added_btn" } else { "playlist.add_btn" })),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_track_in_user_tag(&tgid, &tid);
                    this.invalidate(crate::region_views::Dirty::Library, cx);
                }))
                .into_any_element(),
        );
    }

    div()
        .w_full()
        .p(p.px(16.0))
        .rounded(p.r(12.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(p.px(10.0))
                .child(
                    div()
                        .flex_1()
                        .h(p.px(34.0))
                        .px(p.px(11.0))
                        .rounded(p.r(8.0))
                        .bg(p.canvas)
                        .border(p.bw())
                        .border_color(p.accent)
                        .flex()
                        .items_center()
                        .gap(p.px(7.0))
                        .overflow_hidden()
                        .child(icon_svg("search", 13.0 * p.m.zoom, p.accent))
                        .child(
                            crate::text_field::field_text(&app.user_tags_view.picker_query, t(loc, "playlist.add_placeholder"), true, 14.0, p)
                                .text_size(p.text(12.4)),
                        ),
                )
                .child(
                    div()
                        .id("tag-pick-done")
                        .h(p.px(32.0))
                        .px(p.px(14.0))
                        .rounded(p.r(999.0))
                        .bg(p.active_glass)
                        .border(p.bw())
                        .border_color(p.badge_border)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .text_size(p.text(12.2))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.ink)
                        .child(t(loc, "playlist.done_adding"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.user_tags_view.adding_tracks = false;
                            this.user_tags_view.picker_query.clear();
                            this.invalidate(crate::region_views::Dirty::stage_page(), cx);
                        })),
                ),
        )
        .child(div().flex().flex_col().gap(p.px(2.0)).children(pick_rows))
}
