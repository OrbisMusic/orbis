use crate::album_card::render_filter_control;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::Div;
use gpui::{
    Context, FontWeight, InteractiveElement, ParentElement, Rgba, StatefulInteractiveElement,
    Styled, div, rgba,
};

pub(super) fn render_play_pill(
    visible_ids: Vec<String>,
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Div {
    let (loc, z) = (app.session.locale, p.m.zoom);
    let visible_ids_shuf = visible_ids.clone();
    div()
        .mt(p.px(14.0))
        .h(p.px(38.0))
        .rounded(p.r(999.0))
        .bg(p.primary_btn)
        .overflow_hidden()
        .flex()
        .items_center()
        .opacity(if visible_ids.is_empty() { 0.45 } else { 1.0 })
        .child(
            div()
                .id("albums-play-all")
                .h_full()
                .pl(p.px(18.0))
                .pr(p.px(14.0))
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .cursor_pointer()
                .hover(|s| s.opacity(0.88))
                .child(icon_svg("play-fill", 13.5 * z, p.primary_ink))
                .child(
                    div()
                        .text_size(p.text(13.2))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.primary_ink)
                        .child(t(loc, "hero.play")),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !visible_ids.is_empty() {
                        this.start_queue(
                            visible_ids.clone(),
                            0,
                            t(this.session.locale, "albums.title"),
                            None,
                        );
                        cx.notify();
                    }
                })),
        )
        .child(div().w(p.px(1.0)).h(p.px(18.0)).bg(Rgba {
            a: 0.25,
            ..p.primary_ink
        }))
        .child(
            div()
                .id("albums-shuffle-all")
                .h_full()
                .pl(p.px(11.0))
                .pr(p.px(14.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.opacity(0.85))
                .child(icon_svg("shuffle", 13.5 * z, p.primary_ink))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !visible_ids_shuf.is_empty() {
                        this.start_shuffled_queue(
                            visible_ids_shuf.clone(),
                            t(this.session.locale, "albums.title"),
                            None,
                        );
                        cx.notify();
                    }
                })),
        )
}

pub(super) fn render_toolbar(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> Div {
    let (loc, z) = (app.session.locale, p.m.zoom);
    div()
        .w_full()
        .mb(p.px(16.0))
        .pb(p.px(12.0))
        .border_b(p.bw())
        .border_color(p.row_border)
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .child(
                    div()
                        .id("albums-focus-btn")
                        .h(p.px(30.0))
                        .px(p.px(10.0))
                        .rounded(p.r(8.0))
                        .flex()
                        .items_center()
                        .gap(p.px(5.0))
                        .cursor_pointer()
                        .text_size(p.text(13.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.subtle)
                        .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                        .child(icon_svg("chevron-right", 13.5 * z, p.muted))
                        .child(t(loc, "albums.focus"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.album_filter_active = false;
                            this.refresh_lens();
                            this.modal = Some(ModalKind::FacetLens);
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("albums-fav-toggle")
                        .size(p.px(30.0))
                        .rounded(p.r(999.0))
                        .border(p.bw())
                        .bg(if app.album_fav_only {
                            p.active_glass
                        } else {
                            rgba(0x00000000)
                        })
                        .border_color(if app.album_fav_only { p.accent } else { p.edge })
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
                        .child(icon_svg(
                            if app.album_fav_only {
                                "heart-fill"
                            } else {
                                "heart"
                            },
                            13.5 * z,
                            if app.album_fav_only {
                                p.accent
                            } else {
                                p.subtle
                            },
                        ))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.album_fav_only = !this.album_fav_only;
                            cx.notify();
                        })),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .child(
                    div()
                        .id("albums-sort-btn")
                        .h(p.px(30.0))
                        .px(p.px(10.0))
                        .rounded(p.r(8.0))
                        .flex()
                        .items_center()
                        .gap(p.px(5.0))
                        .cursor_pointer()
                        .text_size(p.text(13.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.subtle)
                        .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                        .child(t(loc, app.album_sort.label_key()))
                        .child(icon_svg("chevron-down", 13.5 * z, p.muted))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.album_sort = this.album_sort.next();
                            cx.notify();
                        })),
                )
                .child(render_filter_control(app, p, cx)),
        )
}
