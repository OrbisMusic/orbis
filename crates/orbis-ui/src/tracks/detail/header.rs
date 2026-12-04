use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::i18n::t;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*, rgba};
use orbis_types::{ListenLaterKind, Track};

pub(super) fn render_track_detail_header(
    app: &OrbisApp,
    tr: &Track,
    spec_line: String,
    cur_id: &str,
    is_live: bool,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let is_tr_playing = is_live && tr.id == cur_id;
    let liked = app.is_liked(&tr.id);
    let in_later = app.is_in_listen_later(ListenLaterKind::Track, &tr.id);
    let stacked = app.layout.album_detail_stacked();
    let cover_sz = if stacked { 132.0 } else { 176.0 };
    let has_album = tr.has_album();
    let (tid_play, tid_like, tid_later, tid_tags, tid_opt, tid_menu_tags) =
        (tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone());
    let alb_key = tr.cluster_key();

    let action_pill = |id: &'static str, ico: &'static str, lbl: &'static str, act: fn(&mut OrbisApp, &str), cx: &mut Context<'_, OrbisApp>| {
        let tid = tr.id.clone();
        div()
            .id(id)
            .h(p.px(36.0))
            .px(p.px(14.0))
            .rounded(p.r(999.0))
            .border(p.bw())
            .border_color(p.edge)
            .flex()
            .items_center()
            .gap(p.px(7.0))
            .cursor_pointer()
            .hover(|s| s.bg(p.active_glass).border_color(p.accent))
            .child(icon_svg(ico, 13.5 * p.m.zoom, p.accent))
            .child(div().text_size(p.text(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(lbl))
            .on_click(cx.listener(move |this, _, _, cx| {
                act(this, &tid);
                this.invalidate_each([crate::region_views::Dirty::Queue, crate::region_views::Dirty::Nav, crate::region_views::Dirty::Toast], cx);
            }))
    };

    div()
        .relative()
        .w_full()
        .p(p.px(if stacked { 16.0 } else { 22.0 }))
        .rounded(p.r(14.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .when(stacked, |el| el.flex_col().items_start().gap(p.px(16.0)))
        .when(!stacked, |el| el.items_center().gap(p.px(24.0)))
        .child(
            div()
                .relative()
                .size(p.px(cover_sz))
                .rounded(p.r(10.0))
                .overflow_hidden()
                .bg(p.canvas)
                .flex_shrink_0()
                .child(render_track_cover(tr, p.r(10.0)))
                .child(div().absolute().inset_0().rounded(p.r(10.0)).border(p.bw()).border_color(rgba(0xffffff18))),
        )
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .w_full()
                .flex()
                .flex_col()
                .gap(p.px(9.0))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(p.px(8.0))
                        .child(div().text_size(p.text(10.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "cmdk.badge_track")))
                        .child(
                            div()
                                .px(p.px(8.0))
                                .py(p.px(2.5))
                                .rounded(p.r(999.0))
                                .bg(p.badge_bg)
                                .border(p.bw())
                                .border_color(p.badge_border)
                                .text_size(p.text(10.4))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(p.accent)
                                .child(spec_line),
                        ),
                )
                .child(
                    div()
                        .text_size(p.text(if stacked { 22.0 } else { 28.0 }))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink)
                        .truncate()
                        .child(tr.title.clone()),
                )
                .child(div().flex().flex_wrap().items_center().gap(p.px(6.0)).text_size(p.text(13.4)).text_color(p.subtle).child(tr.artist.clone()).when(
                    has_album,
                    |el| {
                        el.child(div().text_color(p.muted).child("·")).child(
                            div().id("trd-open-album").text_color(p.accent).cursor_pointer().hover(|s| s.opacity(0.75)).child(tr.album.clone()).on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.open_albums();
                                    this.selected_album = Some(alb_key.clone());
                                    this.invalidate(crate::region_views::Dirty::Nav, cx);
                                }),
                            ),
                        )
                    },
                ))
                .child(
                    div()
                        .mt(p.px(4.0))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(p.px(8.0))
                        .child(
                            div()
                                .id("trd-play")
                                .h(p.px(36.0))
                                .px(p.px(18.0))
                                .rounded(p.r(999.0))
                                .bg(p.primary_btn)
                                .text_color(p.primary_ink)
                                .flex()
                                .items_center()
                                .gap(p.px(8.0))
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.9))
                                .child(icon_svg(if is_tr_playing { "pause-fill" } else { "play-fill" }, 13.0 * p.m.zoom, p.primary_ink))
                                .child(div().text_size(p.text(12.8)).font_weight(FontWeight::SEMIBOLD).child(if is_tr_playing {
                                    t(loc, "hero.pause")
                                } else {
                                    t(loc, "hero.play")
                                }))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.play_track_in_album(&tid_play);
                                    this.invalidate(crate::region_views::Dirty::Queue, cx);
                                })),
                        )
                        .child(action_pill("trd-next", "list-music", t(loc, "track.add_next"), OrbisApp::play_track_next, cx))
                        .child(action_pill("trd-queue", "plus", t(loc, "nav.queue"), OrbisApp::enqueue, cx))
                        .child(action_pill("trd-radio", "radio", t(loc, "track.start_radio"), OrbisApp::start_orbit_radio_from, cx))
                        .child(
                            div()
                                .id("trd-like")
                                .icon_tip(t(loc, if liked { "modal.remove_favorite" } else { "modal.add_favorite" }), p)
                                .size(p.px(36.0))
                                .rounded(p.r(999.0))
                                .border(p.bw())
                                .bg(if liked { p.active_glass } else { rgba(0x00000000) })
                                .border_color(if liked { p.accent } else { p.edge })
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                .child(icon_svg(if liked { "heart-fill" } else { "heart" }, 15.0 * p.m.zoom, if liked { p.accent } else { p.subtle }))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.toggle_like(&tid_like);
                                    this.invalidate_each([crate::region_views::Dirty::Track, crate::region_views::Dirty::Library], cx);
                                })),
                        )
                        .child(
                            div()
                                .id("trd-later")
                                .icon_tip(t(loc, if in_later { "later.remove_track" } else { "later.add_track" }), p)
                                .size(p.px(36.0))
                                .rounded(p.r(999.0))
                                .border(p.bw())
                                .bg(if in_later { p.active_glass } else { rgba(0x00000000) })
                                .border_color(if in_later { p.accent } else { p.edge })
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                                .child(icon_svg("clock-check", 15.0 * p.m.zoom, if in_later { p.accent } else { p.subtle }))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.toggle_listen_later_track(&tid_later);
                                    this.invalidate(crate::region_views::Dirty::Library, cx);
                                })),
                        )
                        .child(round_btn("trd-tags", t(loc, "tags.edit_tags"), "tag", false, tid_tags, p, cx))
                        .child(crate::popover_menu::detail_menu(
                            app,
                            "trd-opt",
                            36.0,
                            true,
                            tr.audio_path.clone(),
                            t(loc, "library.remove_track").into(),
                            vec![tr.id.clone()].into(),
                            vec![
                                crate::popover_menu::menu_item("trd-opt-tags", "tag", t(loc, "tags.edit_tags"), false, p, move |a, cx| {
                                    a.detail_menu = None;
                                    a.open_tag_inspector_for_track(&tid_menu_tags, cx);
                                }, cx),
                                crate::popover_menu::menu_item("trd-opt-all", "ellipsis", t(loc, "tip.more"), false, p, move |a, _| {
                                    a.detail_menu = None;
                                    a.modal = Some(ModalKind::TrackOptions(tid_opt.clone()));
                                }, cx),
                            ],
                            p,
                            cx,
                        ))
                        .child(div().ml(p.px(4.0)).child(crate::rating::render_rating(app, crate::rating::track_key(&tr.id), 16.0, p, cx))),
                ),
        )
        .into_any_element()
}

fn round_btn(id: &'static str, tip: &'static str, ico: &'static str, on: bool, tid: String, p: Palette, cx: &mut Context<'_, OrbisApp>) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .icon_tip(tip, p)
        .size(p.px(36.0))
        .rounded(p.r(999.0))
        .border(p.bw())
        .border_color(if on { p.accent } else { p.edge })
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
        .child(icon_svg(ico, 15.0 * p.m.zoom, p.subtle))
        .on_click(cx.listener(move |this, _, _, cx| this.open_tag_inspector_for_track(&tid, cx)))
}
