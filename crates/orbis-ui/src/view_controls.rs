use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div,
    linear_color_stop, linear_gradient, prelude::FluentBuilder, rgba,
};
use orbis_types::LocaleId;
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

/// Shared Focus pill button (Lossless / Hi-Res).
pub fn render_focus_chip(
    id: SharedString,
    label: &'static str,
    active: bool,
    p: Palette,
    on_toggle: fn(&mut OrbisApp),
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    div()
        .id(id)
        .h(p.px(26.0))
        .px(p.px(10.0))
        .rounded(p.r(999.0))
        .border(p.bw())
        .bg(if active { p.badge_bg } else { p.card })
        .border_color(if active { p.accent } else { p.edge })
        .flex()
        .items_center()
        .cursor_pointer()
        .text_size(p.text(11.6))
        .font_weight(FontWeight::MEDIUM)
        .text_color(if active { p.accent } else { p.subtle })
        .child(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            on_toggle(this);
            this.invalidate(Dirty::Pages, cx);
        }))
        .into_any_element()
}

/// Shared "Focus | Favorites" capsule used by every library route header (Tracks, Albums, Artists, Composers, Compositions).
#[allow(clippy::too_many_arguments)]
pub fn render_focus_fav_controls(
    id_prefix: &'static str,
    focus_on: bool,
    fav_only: bool,
    p: Palette,
    loc: LocaleId,
    on_focus: fn(&mut OrbisApp),
    on_fav: fn(&mut OrbisApp),
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let seg = |id: String, icon: &'static str, label: &'static str, on: bool| {
        div()
            .id(SharedString::from(id))
            .h_full()
            .px(p.px(12.0))
            .flex()
            .items_center()
            .gap(p.px(6.0))
            .cursor_pointer()
            .bg(if on { p.active_glass } else { rgba(0x00000000) })
            .text_size(p.text(12.6))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if on { p.accent } else { p.subtle })
            .hover(|s| s.bg(p.active_glass).text_color(p.ink))
            .child(icon_svg(icon, 13.0 * p.m.zoom, if on { p.accent } else { p.muted }))
            .child(label)
    };
    div()
        .h(p.px(36.0))
        .flex_shrink_0()
        .rounded(p.r(999.0))
        .border(p.bw())
        .border_color(if focus_on || fav_only { p.badge_border } else { p.edge })
        .flex()
        .items_center()
        // overflow_hidden doesn't clip child backgrounds, so each half rounds its own outer side.
        .child(seg(format!("{id_prefix}-focus-btn"), "sliders", t(loc, "albums.focus"), focus_on).rounded_l(p.r(999.0)).on_click(cx.listener(
            move |this, _, _, cx| {
                on_focus(this);
                this.invalidate(Dirty::Pages, cx);
            },
        )))
        .child(div().w(p.px(1.0)).h(p.px(14.0)).bg(p.edge))
        .child(
            seg(format!("{id_prefix}-fav-btn"), if fav_only { "heart-fill" } else { "heart" }, t(loc, "nav.favorites"), fav_only)
                .rounded_r(p.r(999.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    on_fav(this);
                    this.invalidate(Dirty::Pages, cx);
                })),
        )
        .into_any_element()
}

/// Lossless / Hi-Res chips shown under the header while the Focus toggle is open.
#[allow(clippy::too_many_arguments)]
pub fn render_focus_chips(
    id_prefix: &'static str,
    focus_lossless: bool,
    focus_hires: bool,
    p: Palette,
    loc: LocaleId,
    on_lossless: fn(&mut OrbisApp),
    on_hires: fn(&mut OrbisApp),
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(p.px(8.0))
        .child(render_focus_chip(SharedString::from(format!("{id_prefix}-f-ll")), t(loc, "tracks.focus_lossless"), focus_lossless, p, on_lossless, cx))
        .child(render_focus_chip(SharedString::from(format!("{id_prefix}-f-hr")), t(loc, "tracks.focus_hires"), focus_hires, p, on_hires, cx))
        .into_any_element()
}

/// "▶ Play Now | ⤨" split pill shared by every header that offers play + shuffle.
/// `play_icon` overrides the default play glyph (e.g. a play/pause morph); `label` is usually `hero.play`.
#[allow(clippy::too_many_arguments)]
pub fn render_play_shuffle_pill(
    id_prefix: &'static str,
    play_icon: Option<AnyElement>,
    label: &'static str,
    shuffle_tip: &'static str,
    enabled: bool,
    p: Palette,
    on_play: impl Fn(&mut OrbisApp) + 'static,
    on_shuffle: impl Fn(&mut OrbisApp) + 'static,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let icon = play_icon.unwrap_or_else(|| icon_svg("play-fill", 13.5 * p.m.zoom, p.primary_ink).into_any_element());
    div()
        .h(p.px(38.0))
        .flex_shrink_0()
        .rounded(p.r(999.0))
        .bg(p.primary_btn)
        .overflow_hidden()
        .flex()
        .items_center()
        .opacity(if enabled { 1.0 } else { 0.45 })
        .child(
            div()
                .id(SharedString::from(format!("{id_prefix}-play")))
                .h_full()
                .pl(p.px(18.0))
                .pr(p.px(14.0))
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .when(enabled, |el| el.cursor_pointer().hover(|s| s.opacity(0.88)))
                .child(icon)
                .child(div().text_size(p.text(13.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.primary_ink).child(label))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if enabled {
                        on_play(this);
                        cx.notify();
                    }
                })),
        )
        .child(div().w(p.px(1.0)).h(p.px(18.0)).bg(Rgba { a: 0.25, ..p.primary_ink }))
        .child(
            div()
                .id(SharedString::from(format!("{id_prefix}-shuffle")))
                .icon_tip(shuffle_tip, p)
                .h_full()
                .pl(p.px(11.0))
                .pr(p.px(14.0))
                .flex()
                .items_center()
                .justify_center()
                .when(enabled, |el| el.cursor_pointer().hover(|s| s.opacity(0.85)))
                .child(icon_svg("shuffle", 13.5 * p.m.zoom, p.primary_ink))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if enabled {
                        on_shuffle(this);
                        cx.notify();
                    }
                })),
        )
        .into_any_element()
}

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
            cx.notify();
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
