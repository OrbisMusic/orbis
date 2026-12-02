use crate::assets::icon_svg;
use crate::i18n::t;
use crate::popover_menu::{anchored_menu, menu_btn, menu_card, menu_item};
use crate::region_views::Dirty;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};

pub(crate) fn render_empty_state(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    div()
        .py(p.px(48.0))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(p.px(12.0))
        .child(icon_svg("list-music", 32.0 * p.m.zoom, p.muted))
        .child(div().text_size(p.text(16.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "queue.empty_title")))
        .child(div().text_size(p.text(13.0)).text_color(p.muted).child(t(loc, "queue.empty_desc")))
        .child(
            div()
                .mt(p.px(6.0))
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .child(
                    div()
                        .id("q-empty-play-all")
                        .h(p.px(36.0))
                        .px(p.px(16.0))
                        .rounded(p.r(999.0))
                        .bg(p.primary_btn)
                        .text_color(p.primary_ink)
                        .flex()
                        .items_center()
                        .gap(p.px(7.0))
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.92))
                        .child(icon_svg("play-fill", 13.5 * p.m.zoom, p.primary_ink))
                        .child(div().text_size(p.text(12.8)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "queue.play_library")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let library = orbis_types::library_query::LibraryQuery { sort: orbis_types::library_query::QuerySort::Index, ..Default::default() };
                            this.start_query_queue(library, None, false, "Your Shelf");
                            this.invalidate(Dirty::Queue, cx);
                        })),
                )
                .child(
                    div()
                        .id("q-empty-radio")
                        .h(p.px(36.0))
                        .px(p.px(16.0))
                        .rounded(p.r(999.0))
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .gap(p.px(7.0))
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent).bg(p.active_glass))
                        .child(icon_svg("radio", 14.0 * p.m.zoom, p.accent))
                        .child(div().text_size(p.text(12.8)).text_color(p.ink).child(t(loc, "queue.start_radio")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.queue_orbit_radio_batch(8);
                            this.invalidate_each([Dirty::Queue, Dirty::Toast], cx);
                        })),
                ),
        )
        .into_any_element()
}

pub(crate) fn render_orbit_radio_footer(
    app: &OrbisApp,
    radio_ready: usize,
    radio_hint: Option<String>,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let on = app.session.orbit_radio;
    let menu_open = app.queue_ui.radio_menu_open;
    let footer = div()
        .relative()
        .w_full()
        .pt(p.px(20.0))
        .pb(p.px(28.0))
        .border_t(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .justify_between()
        .gap(p.px(16.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(6.0))
                .child(div().text_size(p.text(21.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "queue.radio_title")))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(12.0))
                        .child(div().text_size(p.text(12.8)).text_color(p.subtle).child(t(loc, "queue.radio_desc")))
                        .child(
                            div()
                                .id("q-radio-toggle")
                                .flex()
                                .items_center()
                                .gap(p.px(7.0))
                                .cursor_pointer()
                                .child(
                                    div()
                                        .w(p.px(36.0))
                                        .h(p.px(20.0))
                                        .p(p.px(2.5))
                                        .rounded(p.r(999.0))
                                        .bg(if on { p.accent } else { p.edge })
                                        .flex()
                                        .items_center()
                                        .when(on, |el| el.justify_end())
                                        .child(div().size(p.px(15.0)).rounded(p.r(999.0)).bg(if on { p.primary_ink } else { p.subtle })),
                                )
                                .child(
                                    div()
                                        .text_size(p.text(12.6))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(if on { p.ink } else { p.muted })
                                        .child(t(loc, if on { "queue.yes" } else { "queue.no" })),
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.toggle_orbit_radio();
                                    this.invalidate(Dirty::queue_page(), cx);
                                })),
                        )
                        .when_some(radio_hint, |el, hint| el.child(div().text_size(p.text(11.8)).text_color(p.muted).child(format!("· {hint}")))),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .when(radio_ready > 0, |el| {
                    el.child(
                        div()
                            .id("q-radio-add-5")
                            .h(p.px(30.0))
                            .px(p.px(12.0))
                            .rounded(p.r(999.0))
                            .bg(p.badge_bg)
                            .border(p.bw())
                            .border_color(p.badge_border)
                            .flex()
                            .items_center()
                            .gap(p.px(6.0))
                            .cursor_pointer()
                            .hover(|s| s.border_color(p.accent))
                            .child(icon_svg("radio", 13.0 * p.m.zoom, p.accent))
                            .child(div().text_size(p.text(12.0)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(t(loc, "queue.radio_queue_5")))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.queue_orbit_radio_batch(5);
                                this.invalidate_each([Dirty::Queue, Dirty::Toast], cx);
                            })),
                    )
                })
                .child(
                    div()
                        .relative()
                        .child(
                            menu_btn("q-radio-more", 32.0, false, menu_open, p, cx, |this| {
                                this.queue_ui.close_menus();
                                this.queue_ui.radio_menu_open = true;
                            })
                            .icon_tip(t(loc, "tip.more"), p),
                        )
                        .when(menu_open, |el| {
                            let seed_id = app.current_track().map(|t| t.id.clone()).unwrap_or_default();
                            let pop = menu_card("q-radio-popover", p, cx)
                                .child(menu_item("qr-add-5", "radio", t(loc, "queue.radio_queue_5"), false, p, |this, _| this.queue_orbit_radio_batch(5), cx))
                                .child(menu_item(
                                    "qr-seed",
                                    "orbit",
                                    t(loc, "queue.radio_seed_cur"),
                                    false,
                                    p,
                                    move |this, _| {
                                        this.queue_ui.close_menus();
                                        this.start_orbit_radio_from(&seed_id);
                                    },
                                    cx,
                                ))
                                .child(menu_item(
                                    "qr-lens",
                                    "compass",
                                    t(loc, "queue.open_lens"),
                                    false,
                                    p,
                                    |this, _| {
                                        this.queue_ui.close_menus();
                                        this.modal = Some(ModalKind::FacetLens);
                                    },
                                    cx,
                                ));
                            el.child(anchored_menu(32.0, pop, p))
                        }),
                ),
        );
    footer.into_any_element()
}
