use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, rgba,
};
use orbis_types::LocaleId;
use std::time::Duration;

fn select_hover(this: &mut OrbisApp, hovered: bool, id: &'static str, cx: &mut Context<OrbisApp>) {
    this.select_hot = hovered;
    if hovered {
        if this.open_select != Some(id) {
            this.open_select = Some(id);
            cx.notify();
        }
        return;
    }
    // Grace period so the pointer can cross the gap between button and list.
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(Duration::from_millis(180)).await;
        this.update(cx, |a, cx| if !a.select_hot && a.open_select == Some(id) { a.open_select = None; cx.notify(); }).ok();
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
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let open = app.open_select == Some(id);
    let mut opts = vec![S::default()];
    while let Some(&last) = opts.last() {
        let n = next(last);
        if n == opts[0] || opts.len() > 16 { break; }
        opts.push(n);
    }
    let trigger = div()
        .id(id)
        .h(p.px(h)).px(p.px(12.0)).rounded(p.r(999.0)).border(p.bw()).border_color(if open { p.accent } else { p.edge })
        .bg(if open { p.active_glass } else { rgba(0x00000000) })
        .flex().items_center().gap(p.px(6.0)).cursor_pointer()
        .text_size(p.text(12.6)).font_weight(FontWeight::MEDIUM).text_color(if open { p.ink } else { p.subtle })
        .hover(|s| s.bg(p.active_glass).border_color(p.accent).text_color(p.ink))
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(t(loc, label_key(cur)))
        .child(icon_svg("chevron-down", 13.0 * p.m.zoom, p.muted))
        .on_hover(cx.listener(move |this, h: &bool, _, cx| select_hover(this, *h, id, cx)))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.open_select = if this.open_select == Some(id) { None } else { Some(id) };
            cx.notify();
        }));
    div().relative().flex_shrink_0().child(trigger).when(open, |el| {
        let items = opts.into_iter().enumerate().map(|(i, o)| {
            let on = o == cur;
            div()
                .id(SharedString::from(format!("{id}-opt-{i}")))
                .w_full().px(p.px(10.0)).py(p.px(7.5)).rounded(p.r(7.0))
                .flex().items_center().gap(p.px(9.0)).cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .child(div().size(p.px(14.0)).flex_shrink_0().when(on, |el| el.child(icon_svg("check", 14.0 * p.m.zoom, p.accent))))
                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.6)).text_color(if on { p.accent } else { p.ink }).truncate().child(t(loc, label_key(o))))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    set(this, o);
                    this.open_select = None;
                    cx.notify();
                }))
        }).collect::<Vec<_>>();
        let card = crate::popover_menu::menu_card(SharedString::from(format!("{id}-menu")), p)
            .w(p.px(200.0))
            .on_hover(cx.listener(move |this, h: &bool, _, cx| select_hover(this, *h, id, cx)))
            .children(items);
        el.child(crate::popover_menu::anchored_menu(h, card, p))
    }).into_any_element()
}

/// Shared expandable inline filter control reused across Radio, Composers, Compositions, and Tags.
#[allow(clippy::too_many_arguments)]
pub fn render_inline_filter_box(
    id_prefix: &'static str,
    query: &str,
    active: bool,
    width: f32,
    p: Palette,
    loc: LocaleId,
    on_activate: fn(&mut OrbisApp),
    on_clear: fn(&mut OrbisApp),
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    if active || !query.is_empty() {
        div()
            .id(SharedString::from(format!("{id_prefix}-filter-box")))
            .w(p.px(width)).h(p.px(30.0)).px(p.px(10.0)).rounded(p.r(999.0))
            .bg(p.card).border(p.bw()).border_color(if active { p.accent } else { p.edge })
            .flex().items_center().gap(p.px(7.0)).cursor_pointer()
            .child(icon_svg("search", 13.0 * p.m.zoom, if active { p.accent } else { p.muted }))
            .child(crate::text_field::field_text(query, t(loc, "tracks.filter_placeholder"), active, 13.0, p).text_size(p.text(12.2)))
            .child(
                div()
                    .id(SharedString::from(format!("{id_prefix}-filter-clear")))
                    .icon_tip(t(loc, "tip.clear"), p)
                    .size(p.px(18.0)).rounded(p.r(999.0)).flex().items_center().justify_center().cursor_pointer()
                    .child(icon_svg("x", 11.5 * p.m.zoom, p.muted))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        on_clear(this);
                        cx.notify();
                    })),
            )
            .on_click(cx.listener(move |this, _, _, cx| { on_activate(this); cx.notify(); }))
            .into_any_element()
    } else {
        div()
            .id(SharedString::from(format!("{id_prefix}-filter-btn")))
            .h(p.px(30.0)).px(p.px(12.0)).rounded(p.r(999.0)).border(p.bw()).border_color(p.edge)
            .flex().items_center().gap(p.px(6.0)).cursor_pointer()
            .text_size(p.text(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.subtle)
            .hover(|s| s.bg(p.active_glass).border_color(p.accent).text_color(p.ink))
            .child(icon_svg("search", 13.5 * p.m.zoom, p.muted))
            .child(t(loc, "albums.filter"))
            .on_click(cx.listener(move |this, _, _, cx| { on_activate(this); cx.notify(); }))
            .into_any_element()
    }
}

/// Shared Focus pill button (Lossless / Hi-Res).
pub fn render_focus_chip(
    id: SharedString,
    label: &'static str,
    active: bool,
    p: Palette,
    on_toggle: fn(&mut OrbisApp),
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    div()
        .id(id).h(p.px(26.0)).px(p.px(10.0)).rounded(p.r(999.0)).border(p.bw())
        .bg(if active { p.badge_bg } else { p.card })
        .border_color(if active { p.accent } else { p.edge })
        .flex().items_center().cursor_pointer()
        .text_size(p.text(11.6)).font_weight(FontWeight::MEDIUM).text_color(if active { p.accent } else { p.subtle })
        .child(label)
        .on_click(cx.listener(move |this, _, _, cx| { on_toggle(this); cx.notify(); }))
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
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let seg = |id: String, icon: &'static str, label: &'static str, on: bool| {
        div()
            .id(SharedString::from(id))
            .h_full().px(p.px(12.0)).flex().items_center().gap(p.px(6.0)).cursor_pointer()
            .bg(if on { p.active_glass } else { rgba(0x00000000) })
            .text_size(p.text(12.6)).font_weight(FontWeight::MEDIUM).text_color(if on { p.accent } else { p.subtle })
            .hover(|s| s.bg(p.active_glass).text_color(p.ink))
            .child(icon_svg(icon, 13.0 * p.m.zoom, if on { p.accent } else { p.muted }))
            .child(label)
    };
    div()
        .h(p.px(36.0)).flex_shrink_0().rounded(p.r(999.0)).border(p.bw())
        .border_color(if focus_on || fav_only { p.badge_border } else { p.edge })
        .flex().items_center()
        // overflow_hidden doesn't clip child backgrounds, so each half rounds its own outer side.
        .child(
            seg(format!("{id_prefix}-focus-btn"), "sliders", t(loc, "albums.focus"), focus_on)
                .rounded_l(p.r(999.0))
                .on_click(cx.listener(move |this, _, _, cx| { on_focus(this); cx.notify(); })),
        )
        .child(div().w(p.px(1.0)).h(p.px(14.0)).bg(p.edge))
        .child(
            seg(format!("{id_prefix}-fav-btn"), if fav_only { "heart-fill" } else { "heart" }, t(loc, "nav.favorites"), fav_only)
                .rounded_r(p.r(999.0))
                .on_click(cx.listener(move |this, _, _, cx| { on_fav(this); cx.notify(); })),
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
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    div()
        .flex().items_center().gap(p.px(8.0))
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
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let icon = play_icon.unwrap_or_else(|| icon_svg("play-fill", 13.5 * p.m.zoom, p.primary_ink).into_any_element());
    div()
        .h(p.px(38.0)).flex_shrink_0().rounded(p.r(999.0)).bg(p.primary_btn).overflow_hidden()
        .flex().items_center().opacity(if enabled { 1.0 } else { 0.45 })
        .child(
            div()
                .id(SharedString::from(format!("{id_prefix}-play")))
                .h_full().pl(p.px(18.0)).pr(p.px(14.0)).flex().items_center().gap(p.px(8.0))
                .when(enabled, |el| el.cursor_pointer().hover(|s| s.opacity(0.88)))
                .child(icon)
                .child(div().text_size(p.text(13.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.primary_ink).child(label))
                .on_click(cx.listener(move |this, _, _, cx| { if enabled { on_play(this); cx.notify(); } })),
        )
        .child(div().w(p.px(1.0)).h(p.px(18.0)).bg(Rgba { a: 0.25, ..p.primary_ink }))
        .child(
            div()
                .id(SharedString::from(format!("{id_prefix}-shuffle")))
                .icon_tip(shuffle_tip, p)
                .h_full().pl(p.px(11.0)).pr(p.px(14.0)).flex().items_center().justify_center()
                .when(enabled, |el| el.cursor_pointer().hover(|s| s.opacity(0.85)))
                .child(icon_svg("shuffle", 13.5 * p.m.zoom, p.primary_ink))
                .on_click(cx.listener(move |this, _, _, cx| { if enabled { on_shuffle(this); cx.notify(); } })),
        )
        .into_any_element()
}
