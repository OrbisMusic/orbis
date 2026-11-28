use super::super::state::ListenLaterFilterKind;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, rgba,
};

pub fn render_listen_later_toolbar(
    app: &OrbisApp,
    total: usize,
    shown: usize,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.listen_later_view;
    let count_text = if total == 0 {
        t(loc, "later.no_items").to_string()
    } else if shown != total {
        let (s, tot) = (shown.to_string(), total.to_string());
        tf(
            loc,
            "later.filtered_items",
            &[("shown", &s), ("total", &tot)],
        )
    } else if total == 1 {
        t(loc, "later.one_item").to_string()
    } else {
        let n = total.to_string();
        tf(loc, "later.many_items", &[("n", &n)])
    };

    let kind_pill = |id: &'static str,
                     label: &'static str,
                     kind: ListenLaterFilterKind,
                     cx: &mut Context<OrbisApp>| {
        let active = st.kind_filter == kind;
        div()
            .id(id)
            .h(p.px(25.0))
            .px(p.px(10.0))
            .rounded(p.r(999.0))
            .flex()
            .items_center()
            .cursor_pointer()
            .text_size(p.text(11.8))
            .font_weight(if active {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .text_color(if active { p.ink } else { p.muted })
            .bg(if active {
                p.active_glass
            } else {
                rgba(0x00000000)
            })
            .border(p.bw())
            .border_color(if active {
                p.badge_border
            } else {
                rgba(0x00000000)
            })
            .hover(|s| s.text_color(p.ink))
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.listen_later_view.kind_filter = kind;
                cx.notify();
            }))
    };

    let filter_el = super::filter::render_filter_el(app, p, cx);
    let menu_btn = super::menu::render_menu_btn(app, p, cx);

    div()
        .w_full()
        .mb(p.px(14.0))
        .pb(p.px(10.0))
        .border_b(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(12.0))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(p.px(10.0))
                .child(
                    div()
                        .text_size(p.text(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink)
                        .child(count_text),
                )
                .when(total > 0, |el| {
                    el.child(
                        div()
                            .p(p.px(2.0))
                            .rounded(p.r(999.0))
                            .bg(p.card)
                            .border(p.bw())
                            .border_color(p.edge)
                            .flex()
                            .items_center()
                            .gap(p.px(2.0))
                            .child(kind_pill(
                                "later-k-all",
                                t(loc, "genres.scope_all"),
                                ListenLaterFilterKind::All,
                                cx,
                            ))
                            .child(kind_pill(
                                "later-k-tr",
                                t(loc, "nav.tracks"),
                                ListenLaterFilterKind::Track,
                                cx,
                            ))
                            .child(kind_pill(
                                "later-k-alb",
                                t(loc, "nav.albums"),
                                ListenLaterFilterKind::Album,
                                cx,
                            ))
                            .child(kind_pill(
                                "later-k-art",
                                t(loc, "later.kind_artists"),
                                ListenLaterFilterKind::Artist,
                                cx,
                            )),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .child(filter_el)
                .child(menu_btn),
        )
        .into_any_element()
}
