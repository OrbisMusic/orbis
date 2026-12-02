mod hero_panel;
mod sort_select;

pub use hero_panel::{PASTEL_INK, PASTEL_TONES, render_empty_hero_panel, render_hero_btn, render_hero_tab_pill};
pub use sort_select::render_sort_select;

use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder, rgba,
};
use orbis_types::LocaleId;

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
                        this.invalidate(crate::region_views::Dirty::Queue, cx);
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
                        this.invalidate(crate::region_views::Dirty::Queue, cx);
                    }
                })),
        )
        .into_any_element()
}
