use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, rgba,
};
use orbis_types::LocaleId;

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
        let placeholder = t(loc, "tracks.filter_placeholder").to_string();
        let display = if query.is_empty() { placeholder } else { query.to_string() };
        div()
            .id(SharedString::from(format!("{id_prefix}-filter-box")))
            .w(p.px(width)).h(p.px(30.0)).px(p.px(10.0)).rounded(p.r(999.0))
            .bg(p.card).border(p.bw()).border_color(if active { p.accent } else { p.edge })
            .flex().items_center().gap(p.px(7.0)).cursor_pointer()
            .child(icon_svg("search", 13.0 * p.m.zoom, if active { p.accent } else { p.muted }))
            .child(
                div().flex_1().min_w(p.px(0.0)).flex().items_center().overflow_hidden()
                    .child(div().text_size(p.text(12.2)).text_color(if query.is_empty() { p.muted } else { p.ink }).truncate().child(display))
                    .when(active, |el| el.child(div().ml(p.px(1.0)).w(p.px(1.5)).h(p.px(13.0)).bg(p.accent).flex_shrink_0())),
            )
            .child(
                div()
                    .id(SharedString::from(format!("{id_prefix}-filter-clear")))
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
            .h(p.px(30.0)).px(p.px(10.0)).rounded(p.r(8.0))
            .flex().items_center().gap(p.px(6.0)).cursor_pointer()
            .text_size(p.text(12.6)).font_weight(FontWeight::MEDIUM).text_color(p.subtle)
            .hover(|s| s.bg(p.active_glass).text_color(p.ink))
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

/// Shared Focus + Heart + Lossless/Hi-Res chip toolbar reused by Composers and Compositions.
#[allow(clippy::too_many_arguments)]
pub fn render_focus_fav_controls(
    id_prefix: &'static str,
    focus_open: bool,
    fav_only: bool,
    p: Palette,
    loc: LocaleId,
    on_focus: fn(&mut OrbisApp),
    on_fav: fn(&mut OrbisApp),
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    div()
        .flex().flex_wrap().items_center().gap(p.px(8.0))
        .child(
            div()
                .id(SharedString::from(format!("{id_prefix}-focus-btn")))
                .h(p.px(30.0)).px(p.px(10.0)).rounded(p.r(8.0))
                .flex().items_center().gap(p.px(5.0)).cursor_pointer()
                .bg(if focus_open { p.active_glass } else { rgba(0x00000000) })
                .text_size(p.text(12.6)).font_weight(FontWeight::MEDIUM).text_color(if focus_open { p.ink } else { p.subtle })
                .hover(|s| s.bg(p.active_glass).text_color(p.ink))
                .child(icon_svg(if focus_open { "chevron-down" } else { "chevron-right" }, 13.0 * p.m.zoom, p.muted))
                .child(t(loc, "albums.focus"))
                .on_click(cx.listener(move |this, _, _, cx| { on_focus(this); cx.notify(); })),
        )
        .child(
            div()
                .id(SharedString::from(format!("{id_prefix}-fav-btn")))
                .size(p.px(30.0)).rounded(p.r(999.0)).border(p.bw())
                .bg(if fav_only { p.active_glass } else { rgba(0x00000000) })
                .border_color(if fav_only { p.accent } else { p.edge })
                .flex().items_center().justify_center().cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(icon_svg(if fav_only { "heart-fill" } else { "heart" }, 13.5 * p.m.zoom, if fav_only { p.accent } else { p.subtle }))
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
