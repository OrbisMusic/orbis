use super::hero_ink;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::play_morph::play_pause_icon;
use crate::state::OrbisApp;
use crate::theme::{Palette, is_light};
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div, rgba,
};
use orbis_types::LocaleId;

pub(super) fn render_hero_dots(mix_count: usize, idx: usize, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Vec<AnyElement> {
    let mut dots = Vec::with_capacity(mix_count);
    for i in 0..mix_count {
        let on = i == idx;
        dots.push(
            div()
                .id(SharedString::from(format!("hero-dot-{i}")))
                .h(p.px(22.0))
                .px(p.px(4.0))
                .flex()
                .items_center()
                .cursor_pointer()
                .child(div().h(p.px(5.5)).w(p.px(if on { 20.0 } else { 5.5 })).rounded(p.r(99.0)).bg(if on {
                    p.accent
                } else if is_light(p.canvas) {
                    hero_ink(p, 0.25)
                } else {
                    rgba(0xdcd6e677)
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_hero_slide(i);
                    this.invalidate_each(
                        [
                            crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Hero)),
                            crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Home)),
                        ],
                        cx,
                    );
                }))
                .into_any_element(),
        );
    }
    dots
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_hero_actions(
    idx: usize,
    mix_idx: usize,
    play_key: String,
    is_mix_live: bool,
    is_saved: bool,
    compact: bool,
    accent_dim: Rgba,
    loc: LocaleId,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> Div {
    let (chip_bg, chip_edge) = if is_light(p.canvas) { (Rgba { a: 0.7, ..p.card }, p.edge) } else { (rgba(0x28233199), rgba(0xffffff55)) };
    div()
        .debug_selector(|| format!("hero-actions-{idx}"))
        .mt(p.px(if compact { 14.0 } else { 20.0 }))
        .flex()
        .items_center()
        .gap(p.px(10.0))
        .child(
            div()
                .id(("hero-play-btn", idx))
                .h(p.px(41.0))
                .px(p.px(20.0))
                .rounded(p.r(999.0))
                .bg(p.primary_btn)
                .text_color(p.primary_ink)
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .cursor_pointer()
                .hover(|s| s.opacity(0.92))
                .child(play_pause_icon(SharedString::from(format!("hero-play-morph-{idx}")), is_mix_live, 16.5, p.primary_ink))
                .child(div().text_size(p.text(13.6)).font_weight(FontWeight::SEMIBOLD).child(t(loc, if is_mix_live { "hero.pause" } else { "hero.play" })))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.play_mix(&play_key);
                    this.invalidate(crate::region_views::Dirty::Queue, cx);
                })),
        )
        .child(
            div()
                .id(("hero-save-btn", idx))
                .icon_tip(t(loc, if is_saved { "modal.remove_favorite" } else { "modal.add_favorite" }), p)
                .size(p.px(41.0))
                .rounded(p.r(999.0))
                .bg(if is_saved { accent_dim } else { chip_bg })
                .border(p.bw())
                .border_color(chip_edge)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |s| s.bg(accent_dim))
                .child(icon_svg(if is_saved { "bookmark-check" } else { "bookmark" }, 16.5 * p.m.zoom, hero_ink(p, 0.95)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(key) = this.mixes.get(mix_idx).map(|m| m.key.clone()) {
                        this.toggle_save_mix(&key);
                    }
                    this.invalidate_each(
                        [
                            crate::region_views::Dirty::Local(crate::render_counters::ViewKey::Slot(orbis_deck::NativeSlot::Hero)),
                            crate::region_views::Dirty::Library,
                        ],
                        cx,
                    );
                })),
        )
        .child(
            div()
                .id(("hero-see-all", idx))
                .h(p.px(41.0))
                .px(p.px(16.0))
                .rounded(p.r(999.0))
                .bg(chip_bg)
                .border(p.bw())
                .border_color(chip_edge)
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .cursor_pointer()
                .hover(move |s| s.bg(accent_dim))
                .text_size(p.text(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(hero_ink(p, 0.95))
                .child(t(loc, "hero.see_all"))
                .child(icon_svg("chevron-right", 14.0 * p.m.zoom, hero_ink(p, 0.95)))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open_made_for_you();
                    this.invalidate(crate::region_views::Dirty::Nav, cx);
                })),
        )
}
