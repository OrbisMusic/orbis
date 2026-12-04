mod picker;

use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::{ConfirmAction, ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::track_list::render_track_row_with;
use crate::tracks::page_rows::windowed_rows;
use crate::view_controls::render_play_shuffle_pill;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*, rgb,
    rgba,
};
use orbis_types::UserTag;
use picker::render_tag_picker;
use std::collections::HashSet;

pub fn render_tag_detail(app: &OrbisApp, tag: &UserTag, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let tagged_set: HashSet<&str> = tag.track_ids.iter().map(String::as_str).collect();
    let can_play = !tag.track_ids.is_empty();
    let tr_n = tag.track_ids.len().to_string();
    let (id_play, id_shuf, id_del) = (tag.id.clone(), tag.id.clone(), tag.id.clone());

    let picker = app.user_tags_view.adding_tracks.then(|| render_tag_picker(app, tag, &tagged_set, p, cx));

    let no_rows = tag.track_ids.is_empty();
    // `render_track_row_with` rows are 56px tall (min height; their content is shorter).
    // Resolve only the visible window from `TrackCache` so tags with >1,000 tracks do not thrash the LRU.
    let rows = windowed_rows(&app.user_tags_view.row_window, tag.track_ids.len(), p.px(56.0), |idx| {
        let Some(tr) = app.track_by_id(&tag.track_ids[idx]) else {
            return div().h(p.px(56.0)).into_any_element();
        };
        let (tgid, tid) = (tag.id.clone(), tr.id.clone());
        let remove = div()
            .id(SharedString::from(format!("utag-rm-{idx}")))
            .icon_tip(t(loc, "widgets.remove"), p)
            .size(p.px(28.0))
            .rounded(p.r(999.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .child(icon_svg("x", 13.0 * p.m.zoom, p.muted))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.toggle_track_in_user_tag(&tgid, &tid);
                this.invalidate(crate::region_views::Dirty::Library, cx);
            }))
            .into_any_element();
        render_track_row_with(app, tr, &format!("utag-{idx}-{}", tr.id), None, true, Some(remove), p, cx)
    });

    div()
        .w_full()
        .pb(p.px(40.0))
        .flex()
        .flex_col()
        .gap(p.px(18.0))
        .child(
            div().mt(p.px(42.0)).pt(p.px(8.0)).flex().flex_col().gap(p.px(14.0)).child(
                div()
                    .w_full()
                    .p(p.px(20.0))
                    .rounded(p.r(14.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .items_center()
                    .gap(p.px(20.0))
                    .child(
                        div()
                            .size(p.px(96.0))
                            .rounded(p.r(14.0))
                            .bg(rgb(tag.color_hex))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon_svg("tag-fill", 38.0 * p.m.zoom, rgba(0xffffffea))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(p.px(0.0))
                            .flex()
                            .flex_col()
                            .gap(p.px(8.0))
                            .child(
                                div()
                                    .flex()
                                    .items_baseline()
                                    .gap(p.px(10.0))
                                    .child(
                                        div()
                                            .min_w(p.px(0.0))
                                            .text_size(p.text(28.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(p.ink)
                                            .truncate()
                                            .child(tag.name.clone()),
                                    )
                                    .child(div().flex_shrink_0().text_size(p.text(12.8)).text_color(p.muted).child(tf(
                                        loc,
                                        "modal.tracks_count",
                                        &[("n", &tr_n)],
                                    ))),
                            )
                            .child(
                                div()
                                    .mt(p.px(4.0))
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(p.px(8.0))
                                    .child(render_play_shuffle_pill(
                                        "tag-d",
                                        None,
                                        t(loc, "hero.play"),
                                        t(loc, "genres.shuffle"),
                                        can_play,
                                        p,
                                        move |this| this.play_user_tag(&id_play, false),
                                        move |this| this.play_user_tag(&id_shuf, true),
                                        cx,
                                    ))
                                    .child(
                                        div()
                                            .id("tag-d-add")
                                            .h(p.px(36.0))
                                            .px(p.px(14.0))
                                            .rounded(p.r(999.0))
                                            .bg(p.active_glass)
                                            .border(p.bw())
                                            .border_color(p.badge_border)
                                            .flex()
                                            .items_center()
                                            .gap(p.px(6.0))
                                            .cursor_pointer()
                                            .hover(|s| s.border_color(p.accent))
                                            .child(icon_svg("plus", 13.5 * p.m.zoom, p.accent))
                                            .child(
                                                div()
                                                    .text_size(p.text(12.4))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(p.ink)
                                                    .child(t(loc, "playlist.add_tracks")),
                                            )
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.user_tags_view.adding_tracks = !this.user_tags_view.adding_tracks;
                                                this.invalidate(crate::region_views::Dirty::stage_page(), cx);
                                            })),
                                    )
                                    .child(
                                        div()
                                            .id("tag-d-del")
                                            .icon_tip(t(loc, "tip.delete_tag"), p)
                                            .size(p.px(36.0))
                                            .rounded(p.r(999.0))
                                            .border(p.bw())
                                            .border_color(p.edge)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .hover(|s| s.border_color(p.accent))
                                            .child(icon_svg("trash-2", 14.0 * p.m.zoom, p.muted))
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.modal = Some(ModalKind::Confirm(ConfirmAction::DeleteTag(id_del.clone())));
                                                this.invalidate_each(crate::region_views::Dirty::modal(), cx);
                                            })),
                                    ),
                            ),
                    ),
            ),
        )
        .when_some(picker, |el, pk| el.child(pk))
        .when(no_rows, |el| {
            el.child(
                div()
                    .w_full()
                    .py(p.px(48.0))
                    .flex()
                    .justify_center()
                    .child(div().text_size(p.text(13.4)).text_color(p.muted).child(t(loc, "mytags.empty_tag_tracks"))),
            )
        })
        .when(!no_rows, |el| el.child(rows.border_t(p.bw()).border_color(p.edge)))
        .into_any_element()
}
