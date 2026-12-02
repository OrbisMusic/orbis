use crate::assets::icon_svg;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div,
    linear_color_stop, linear_gradient, prelude::FluentBuilder, rgba,
};

/// (pastel base, deeper pastel accent) pairs shared by empty-state art; pair with `PASTEL_INK` text.
pub const PASTEL_TONES: &[(u32, u32)] =
    &[(0xdbeafe, 0x93c5fd), (0xffedd5, 0xfdba74), (0xd1fae5, 0x6ee7b7), (0xede9fe, 0xc4b5fd), (0xfef3c7, 0xfcd34d), (0xfce7f3, 0xf9a8d4)];
pub const PASTEL_INK: u32 = 0x1e293b;

/// Shared empty-state hero: animated art on the left, badge, headline, copy and actions on the right.
pub fn render_empty_hero_panel(
    visual: AnyElement,
    badge: &'static str,
    title: &'static str,
    sub: &'static str,
    actions: Vec<AnyElement>,
    p: Palette,
) -> AnyElement {
    div()
        .w_full()
        .p(p.px(32.0))
        .rounded(p.r(12.0))
        .border(p.bw())
        .border_color(p.edge)
        .bg(linear_gradient(120.0, linear_color_stop(Rgba { a: 0.14, ..p.accent }, 0.0), linear_color_stop(Rgba { a: 0.02, ..p.accent }, 1.0)))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(p.px(36.0))
        .child(visual)
        .child(
            div()
                .flex_1()
                .min_w(p.px(260.0))
                .flex()
                .flex_col()
                .gap(p.px(12.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .child(div().size(p.px(7.0)).rounded(p.r(999.0)).bg(p.accent))
                        .child(div().text_size(p.text(11.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child(badge)),
                )
                .child(div().text_size(p.text(30.0)).line_height(p.px(36.0)).font_weight(FontWeight::BOLD).text_color(p.ink).child(title))
                .child(div().max_w(p.px(460.0)).text_size(p.text(14.0)).line_height(p.px(21.0)).text_color(p.subtle).child(sub))
                .child(div().mt(p.px(8.0)).flex().flex_wrap().items_center().gap(p.px(10.0)).children(actions)),
        )
        .into_any_element()
}

/// Pill button for `render_empty_hero_panel`: filled when `primary`, outlined otherwise.
#[allow(clippy::too_many_arguments)]
pub fn render_hero_btn(
    id: &'static str,
    icon: &'static str,
    label: &'static str,
    primary: bool,
    p: Palette,
    on_click: fn(&mut OrbisApp, &mut Context<'_, OrbisApp>),
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let (ink, icon_ink) = if primary { (p.primary_ink, p.primary_ink) } else { (p.ink, p.accent) };
    div()
        .id(id)
        .h(p.px(40.0))
        .px(p.px(19.0))
        .rounded(p.r(999.0))
        .when(primary, |el| el.bg(p.primary_btn).shadow_md().hover(|s| s.opacity(0.92)))
        .when(!primary, |el| el.bg(p.card).border(p.bw()).border_color(p.edge).hover(|s| s.border_color(p.accent)))
        .flex()
        .items_center()
        .gap(p.px(8.0))
        .cursor_pointer()
        .text_size(p.text(13.2))
        .font_weight(if primary { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
        .text_color(ink)
        .child(icon_svg(icon, 14.0 * p.m.zoom, icon_ink))
        .child(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            on_click(this, cx);
            this.invalidate_each([crate::region_views::Dirty::Pages, crate::region_views::Dirty::Queue, crate::region_views::Dirty::Nav], cx);
        }))
        .into_any_element()
}

/// Two-tab pill (Tracks | About) centred on a hero's bottom border, half over the hero.
/// Wrap the hero as `div().relative().pb(18px).child(hero).child(this)`: the pill sits at the
/// wrapper's bottom, so its middle lands on the hero's edge (the hero clips, the wrapper doesn't).
/// `on_pick(app, second)` gets `true` when the second tab is clicked.
pub fn render_hero_tab_pill(
    id_prefix: &'static str,
    labels: [&'static str; 2],
    second_on: bool,
    p: Palette,
    on_pick: impl Fn(&mut OrbisApp, bool) + 'static,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let on_pick = std::rc::Rc::new(on_pick);
    let tab = |i: usize, cx: &mut Context<'_, OrbisApp>| {
        let (second, pick) = (i == 1, on_pick.clone());
        let on = second == second_on;
        div()
            .id(SharedString::from(format!("{id_prefix}-tab-{i}")))
            .h(p.px(30.0))
            .px(p.px(18.0))
            .rounded(p.r(999.0))
            .flex()
            .items_center()
            .gap(p.px(7.0))
            .cursor_pointer()
            .text_size(p.text(12.6))
            .font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
            .when(on, |el| el.bg(Rgba { a: 0.16, ..p.accent }).text_color(p.accent))
            .when(!on, |el| el.text_color(p.subtle).hover(move |s| s.bg(p.active_glass).text_color(p.ink)))
            // Lit dot marks the open tab; stays in layout so switching doesn't shift the labels.
            .child(div().size(p.px(5.0)).rounded(p.r(999.0)).bg(if on { p.accent } else { rgba(0x00000000) }))
            .child(labels[i])
            .on_click(cx.listener(move |this, _, _, cx| {
                pick(this, second);
                this.invalidate(Dirty::Pages, cx);
            }))
    };
    div()
        .absolute()
        .bottom_0()
        .left_0()
        .right_0()
        .flex()
        .justify_center()
        .child(
            div()
                .h(p.px(36.0))
                .flex()
                .items_center()
                .gap(p.px(2.0))
                .px(p.px(3.0))
                .bg(p.canvas)
                .rounded(p.r(999.0))
                .border(p.bw())
                .border_color(p.edge)
                .shadow(vec![gpui::BoxShadow {
                    color: rgba(0x00000066).into(),
                    offset: gpui::point(p.px(0.0), p.px(6.0)),
                    blur_radius: p.px(18.0),
                    spread_radius: p.px(0.0),
                }])
                .child(tab(0, cx))
                .child(tab(1, cx)),
        )
        .into_any_element()
}
