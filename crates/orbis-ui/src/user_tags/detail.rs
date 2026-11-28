use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::i18n::{t, tf};
use crate::library_logic::track_matches_query;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::track_list::render_track_row;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, rgb, rgba,
};
use orbis_types::UserTag;
use std::collections::HashSet;

pub fn render_tag_detail(app: &OrbisApp, tag: &UserTag, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let tagged: Vec<_> = tag.track_ids.iter().filter_map(|id| app.track_by_id(id)).collect();
    let tagged_set: HashSet<&str> = tag.track_ids.iter().map(String::as_str).collect();
    let can_play = !tagged.is_empty();
    let tr_n = tagged.len().to_string();
    let (id_play, id_shuf, id_del) = (tag.id.clone(), tag.id.clone(), tag.id.clone());

    let picker = app.user_tags_view.adding_tracks.then(|| {
        let q = app.user_tags_view.picker_query.trim().to_lowercase();
        let candidates: Vec<_> = app.tracks.iter()
            .filter(|tr| q.is_empty() || track_matches_query(tr, &q))
            .take(12)
            .collect();
        let mut pick_rows = Vec::with_capacity(candidates.len());
        for (i, tr) in candidates.iter().enumerate() {
            let in_tag = tagged_set.contains(tr.id.as_str());
            let (tid, tgid) = (tr.id.clone(), tag.id.clone());
            pick_rows.push(
                div()
                    .id(SharedString::from(format!("tag-pick-{i}-{}", tr.id)))
                    .min_h(p.px(46.0)).px(p.px(10.0)).py(p.px(6.0)).rounded(p.r(8.0))
                    .flex().items_center().gap(p.px(10.0)).cursor_pointer().hover(|s| s.bg(p.active_glass))
                    .child(div().size(p.px(32.0)).rounded(p.r(6.0)).overflow_hidden().bg(p.canvas).flex_shrink_0().child(render_cover_fill(tr.cover_path.as_deref(), &tr.id, 15.0, p.r(6.0))))
                    .child(
                        div().flex_1().min_w(p.px(0.0)).flex().flex_col()
                            .child(div().text_size(p.text(13.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(tr.title.clone()))
                            .child(div().text_size(p.text(11.4)).text_color(p.muted).truncate().child(format!("{} · {}", tr.artist, tr.album))),
                    )
                    .child(
                        div().px(p.px(10.0)).py(p.px(3.5)).rounded(p.r(999.0)).border(p.bw())
                            .bg(if in_tag { p.badge_bg } else { rgba(0x00000000) })
                            .border_color(if in_tag { p.accent } else { p.edge })
                            .text_size(p.text(11.4)).font_weight(FontWeight::MEDIUM).text_color(if in_tag { p.accent } else { p.ink })
                            .child(t(loc, if in_tag { "playlist.added_btn" } else { "playlist.add_btn" })),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| { this.toggle_track_in_user_tag(&tgid, &tid); cx.notify(); }))
                    .into_any_element(),
            );
        }

        div()
            .w_full().p(p.px(16.0)).rounded(p.r(12.0)).bg(p.card).border(p.bw()).border_color(p.edge)
            .flex().flex_col().gap(p.px(10.0))
            .child(
                div().flex().items_center().justify_between().gap(p.px(10.0))
                    .child(
                        div().flex_1().h(p.px(34.0)).px(p.px(11.0)).rounded(p.r(8.0)).bg(p.canvas).border(p.bw()).border_color(p.accent)
                            .flex().items_center().gap(p.px(7.0)).overflow_hidden()
                            .child(icon_svg("search", 13.0 * p.m.zoom, p.accent))
                            .child(div().text_size(p.text(12.4)).text_color(if app.user_tags_view.picker_query.is_empty() { p.muted } else { p.ink }).truncate().child(if app.user_tags_view.picker_query.is_empty() { t(loc, "playlist.add_placeholder").to_string() } else { app.user_tags_view.picker_query.clone() }))
                            .child(div().ml(p.px(1.5)).w(p.px(1.5)).h(p.px(14.0)).bg(p.accent).flex_shrink_0()),
                    )
                    .child(
                        div().id("tag-pick-done").h(p.px(32.0)).px(p.px(14.0)).rounded(p.r(999.0))
                            .bg(p.active_glass).border(p.bw()).border_color(p.badge_border)
                            .flex().items_center().cursor_pointer().text_size(p.text(12.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink)
                            .child(t(loc, "playlist.done_adding"))
                            .on_click(cx.listener(|this, _, _, cx| { this.user_tags_view.adding_tracks = false; this.user_tags_view.picker_query.clear(); cx.notify(); })),
                    ),
            )
            .child(div().flex().flex_col().gap(p.px(2.0)).children(pick_rows))
    });

    let mut rows = Vec::with_capacity(tagged.len());
    for (idx, tr) in tagged.iter().enumerate() {
        let (tgid, tid) = (tag.id.clone(), tr.id.clone());
        rows.push(
            div().w_full().flex().items_center().gap(p.px(6.0))
                .child(div().flex_1().min_w(p.px(0.0)).child(render_track_row(app, tr, &format!("utag-{idx}-{}", tr.id), None, true, p, cx)))
                .child(
                    div().id(SharedString::from(format!("utag-rm-{idx}")))
                        .size(p.px(28.0)).rounded(p.r(999.0)).flex().items_center().justify_center().cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg("x", 13.0 * p.m.zoom, p.muted))
                        .on_click(cx.listener(move |this, _, _, cx| { this.toggle_track_in_user_tag(&tgid, &tid); cx.notify(); })),
                )
                .into_any_element(),
        );
    }

    div().w_full().pb(p.px(40.0)).flex().flex_col().gap(p.px(18.0))
        .child(
            div().mt(p.px(42.0)).pt(p.px(8.0)).flex().flex_col().gap(p.px(14.0))
                .child(
                    div().id("tag-back-btn").w(p.px(124.0)).h(p.px(32.0)).px(p.px(12.0)).rounded(p.r(999.0))
                        .border(p.bw()).border_color(p.edge).flex().items_center().gap(p.px(6.0)).cursor_pointer()
                        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                        .child(icon_svg("chevron-left", 14.0 * p.m.zoom, p.subtle))
                        .child(div().text_size(p.text(12.4)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "nav.tags")))
                        .on_click(cx.listener(|this, _, _, cx| { this.user_tags_view.selected_tag_id = None; this.user_tags_view.adding_tracks = false; cx.notify(); })),
                )
                .child(
                    div().w_full().p(p.px(20.0)).rounded(p.r(14.0)).bg(p.card).border(p.bw()).border_color(p.edge).flex().items_center().gap(p.px(20.0))
                        .child(
                            div().size(p.px(96.0)).rounded(p.r(14.0)).bg(rgb(tag.color_hex)).flex_shrink_0()
                                .flex().items_center().justify_center()
                                .child(icon_svg("tag-fill", 38.0 * p.m.zoom, rgba(0xffffffea))),
                        )
                        .child(
                            div().flex_1().min_w(p.px(0.0)).flex().flex_col().gap(p.px(8.0))
                                .child(div().text_size(p.text(10.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "mytags.badge")))
                                .child(div().text_size(p.text(28.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(tag.name.clone()))
                                .child(div().text_size(p.text(12.8)).text_color(p.muted).child(tf(loc, "modal.tracks_count", &[("n", &tr_n)])))
                                .child(
                                    div().mt(p.px(4.0)).flex().flex_wrap().items_center().gap(p.px(8.0))
                                        .child(div().id("tag-d-play").h(p.px(36.0)).px(p.px(16.0)).rounded(p.r(999.0)).bg(p.primary_btn).text_color(p.primary_ink).opacity(if can_play { 1.0 } else { 0.45 }).flex().items_center().gap(p.px(7.0)).cursor_pointer().child(icon_svg("play-fill", 13.0 * p.m.zoom, p.primary_ink)).child(div().text_size(p.text(12.8)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "hero.play"))).on_click(cx.listener(move |this, _, _, cx| { this.play_user_tag(&id_play, false); cx.notify(); })))
                                        .child(div().id("tag-d-shuf").h(p.px(36.0)).px(p.px(14.0)).rounded(p.r(999.0)).border(p.bw()).border_color(p.edge).opacity(if can_play { 1.0 } else { 0.45 }).flex().items_center().gap(p.px(6.0)).cursor_pointer().hover(|s| s.border_color(p.accent)).child(icon_svg("shuffle", 13.0 * p.m.zoom, p.ink)).child(div().text_size(p.text(12.4)).text_color(p.ink).child(t(loc, "genres.shuffle"))).on_click(cx.listener(move |this, _, _, cx| { this.play_user_tag(&id_shuf, true); cx.notify(); })))
                                        .child(div().id("tag-d-add").h(p.px(36.0)).px(p.px(14.0)).rounded(p.r(999.0)).bg(p.active_glass).border(p.bw()).border_color(p.badge_border).flex().items_center().gap(p.px(6.0)).cursor_pointer().hover(|s| s.border_color(p.accent)).child(icon_svg("plus", 13.5 * p.m.zoom, p.accent)).child(div().text_size(p.text(12.4)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "playlist.add_tracks"))).on_click(cx.listener(|this, _, _, cx| { this.user_tags_view.adding_tracks = !this.user_tags_view.adding_tracks; cx.notify(); })))
                                        .child(div().id("tag-d-del").size(p.px(36.0)).rounded(p.r(999.0)).border(p.bw()).border_color(p.edge).flex().items_center().justify_center().cursor_pointer().hover(|s| s.border_color(p.accent)).child(icon_svg("trash-2", 14.0 * p.m.zoom, p.muted)).on_click(cx.listener(move |this, _, _, cx| { this.delete_user_tag(&id_del); cx.notify(); }))),
                                ),
                        ),
                ),
        )
        .when_some(picker, |el, pk| el.child(pk))
        .when(rows.is_empty(), |el| {
            el.child(div().w_full().py(p.px(48.0)).flex().justify_center().child(div().text_size(p.text(13.4)).text_color(p.muted).child(t(loc, "mytags.empty_tag_tracks"))))
        })
        .when(!rows.is_empty(), |el| el.child(div().w_full().border_t(p.bw()).border_color(p.edge).flex().flex_col().children(rows)))
        .into_any_element()
}
