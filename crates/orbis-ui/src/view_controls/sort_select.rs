use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder, rgba,
};
use std::time::Duration;

fn select_hover(this: &mut OrbisApp, hovered: bool, id: &'static str, cx: &mut Context<'_, OrbisApp>) {
    this.select_hot = hovered;
    if hovered {
        if this.open_select != Some(id) {
            this.open_select = Some(id);
            this.invalidate(Dirty::Pages, cx);
        }
        return;
    }
    // Grace period so the pointer can cross the gap between button and list.
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(Duration::from_millis(180)).await;
        this.update(cx, |a, cx| {
            if !a.select_hot && a.open_select == Some(id) {
                a.open_select = None;
                a.invalidate(Dirty::Pages, cx);
            }
        })
        .ok();
    })
    .detach();
}

/// Sort dropdown: hovering (or clicking) the bordered button opens the option list, picking one sets it.
/// Options are every value reachable from `S::default()` via `next`.
#[allow(clippy::too_many_arguments)]
pub fn render_sort_select<S: Copy + PartialEq + Default + 'static>(
    id: &'static str,
    cur: S,
    next: fn(S) -> S,
    label_key: fn(S) -> &'static str,
    set: fn(&mut OrbisApp, S),
    h: f32,
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let open = app.open_select == Some(id);
    let mut opts = vec![S::default()];
    while let Some(&last) = opts.last() {
        let n = next(last);
        if n == opts[0] || opts.len() > 16 {
            break;
        }
        opts.push(n);
    }
    let trigger = div()
        .id(id)
        .h(p.px(h))
        .px(p.px(12.0))
        .rounded(p.r(999.0))
        .border(p.bw())
        .border_color(if open { p.accent } else { p.edge })
        .bg(if open { p.active_glass } else { rgba(0x00000000) })
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .cursor_pointer()
        .text_size(p.text(12.6))
        .font_weight(FontWeight::MEDIUM)
        .text_color(if open { p.ink } else { p.subtle })
        .hover(|s| s.bg(p.active_glass).border_color(p.accent).text_color(p.ink))
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(icon_svg("arrow-up-down", 13.0 * p.m.zoom, if open { p.ink } else { p.muted }))
        .child(t(loc, label_key(cur)))
        .child(icon_svg("chevron-down", 13.0 * p.m.zoom, p.muted))
        .on_hover(cx.listener(move |this, h: &bool, _, cx| select_hover(this, *h, id, cx)))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.open_select = if this.open_select == Some(id) { None } else { Some(id) };
            this.invalidate(Dirty::Pages, cx);
        }));
    div()
        .relative()
        .flex_shrink_0()
        .child(trigger)
        .when(open, |el| {
            let items = opts
                .into_iter()
                .enumerate()
                .map(|(i, o)| {
                    let on = o == cur;
                    div()
                        .id(SharedString::from(format!("{id}-opt-{i}")))
                        .w_full()
                        .px(p.px(10.0))
                        .py(p.px(7.5))
                        .rounded(p.r(7.0))
                        .flex()
                        .items_center()
                        .gap(p.px(9.0))
                        .cursor_pointer()
                        .hover(|s| s.bg(p.active_glass))
                        .child(div().size(p.px(14.0)).flex_shrink_0().when(on, |el| el.child(icon_svg("check", 14.0 * p.m.zoom, p.accent))))
                        .child(
                            div()
                                .flex_1()
                                .min_w(p.px(0.0))
                                .text_size(p.text(12.6))
                                .text_color(if on { p.accent } else { p.ink })
                                .truncate()
                                .child(t(loc, label_key(o))),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            set(this, o);
                            this.open_select = None;
                            this.invalidate(Dirty::Pages, cx);
                        }))
                })
                .collect::<Vec<_>>();
            let card = crate::popover_menu::plain_menu_card(SharedString::from(format!("{id}-menu")), p, cx)
                .w(p.px(200.0))
                .on_hover(cx.listener(move |this, h: &bool, _, cx| select_hover(this, *h, id, cx)))
                .children(items);
            el.child(crate::popover_menu::anchored_menu(h, card, p))
        })
        .into_any_element()
}
