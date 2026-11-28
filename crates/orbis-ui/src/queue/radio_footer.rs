use super::menu::queue_menu_item;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement,
    StatefulInteractiveElement, Styled, deferred, div, prelude::*,
};

pub(crate) fn render_orbit_radio_footer(
    app: &OrbisApp,
    radio_ready: usize,
    radio_hint: Option<String>,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let z = p.m.zoom;
    let loc = app.session.locale;
    let on = app.session.orbit_radio;
    let menu_open = app.queue_ui.radio_menu_open;
    let mut footer = div()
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
                .child(
                    div()
                        .text_size(p.text(21.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink)
                        .child(t(loc, "queue.radio_title")),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(12.0))
                        .child(
                            div()
                                .text_size(p.text(12.8))
                                .text_color(p.subtle)
                                .child(t(loc, "queue.radio_desc")),
                        )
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
                                        .child(
                                            div().size(p.px(15.0)).rounded(p.r(999.0)).bg(if on {
                                                p.primary_ink
                                            } else {
                                                p.subtle
                                            }),
                                        ),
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
                                    cx.notify();
                                })),
                        )
                        .when_some(radio_hint, |el, hint| {
                            el.child(
                                div()
                                    .text_size(p.text(11.8))
                                    .text_color(p.muted)
                                    .child(format!("· {hint}")),
                            )
                        }),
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
                            .child(icon_svg("radio", 13.0 * z, p.accent))
                            .child(
                                div()
                                    .text_size(p.text(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(p.accent)
                                    .child(t(loc, "queue.radio_queue_5")),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.queue_orbit_radio_batch(5);
                                cx.notify();
                            })),
                    )
                })
                .child(
                    div()
                        .id("q-radio-more")
                        .size(p.px(32.0))
                        .rounded(p.r(999.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .when(menu_open, |el| el.bg(p.active_glass))
                        .hover(|s| s.bg(p.active_glass))
                        .child(icon_svg(
                            "ellipsis",
                            16.0 * z,
                            if menu_open { p.accent } else { p.subtle },
                        ))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.queue_ui.header_menu_open = false;
                            this.queue_ui.row_menu_slot = None;
                            this.queue_ui.radio_menu_open = !this.queue_ui.radio_menu_open;
                            cx.notify();
                        })),
                ),
        );

    if menu_open {
        let seed_id = app
            .current_track()
            .map(|t| t.id.clone())
            .unwrap_or_default();
        let pop = div()
            .id("q-radio-popover")
            .absolute()
            .bottom(p.px(64.0))
            .right_0()
            .w(p.px(220.0))
            .p(p.px(6.0))
            .rounded(p.r(12.0))
            .bg(p.modal)
            .border(p.bw())
            .border_color(p.edge)
            .shadow_lg()
            .flex()
            .flex_col()
            .gap(p.px(2.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(queue_menu_item(
                "qr-add-5",
                "radio",
                t(loc, "queue.radio_queue_5"),
                false,
                p,
                |this, _| this.queue_orbit_radio_batch(5),
                cx,
            ))
            .child(queue_menu_item(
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
            .child(queue_menu_item(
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
        footer = footer.child(deferred(pop).with_priority(3));
    }
    footer.into_any_element()
}
