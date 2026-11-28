use crate::assets::icon_svg;
use crate::i18n::t;
use crate::play_morph::play_pause_icon;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, rgb, rgba,
};
use orbis_types::LocaleId;

/// Play/pause and save buttons for the featured mix at `idx`.
pub(super) fn render_hero_actions(
    idx: usize,
    is_mix_live: bool,
    is_saved: bool,
    compact: bool,
    loc: LocaleId,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> impl IntoElement {
    let z = p.m.zoom;
    div()
        .mt(p.px(if compact { 14.0 } else { 20.0 }))
        .flex()
        .items_center()
        .gap(p.px(10.0))
        .child(
            div()
                .id("hero-play-btn")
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
                .child(play_pause_icon(
                    SharedString::from(format!("hero-play-morph-{idx}")),
                    is_mix_live,
                    16.5 * z,
                    p.primary_ink,
                ))
                .child(
                    div()
                        .text_size(p.text(13.6))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(t(
                            loc,
                            if is_mix_live {
                                "hero.pause"
                            } else {
                                "hero.play"
                            },
                        )),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.session.mix_index == Some(idx) {
                        this.toggle_play();
                    } else if let Some(m) = this.mixes.get(idx).cloned() {
                        let label = format!("{} {}", m.first, m.last);
                        this.start_queue(m.ids, 0, label, Some(idx));
                    }
                    cx.notify();
                })),
        )
        .child(
            div()
                .id("hero-save-btn")
                .size(p.px(41.0))
                .rounded(p.r(999.0))
                .bg(if is_saved {
                    rgb(0x574767)
                } else {
                    rgba(0x28233199)
                })
                .border(p.bw())
                .border_color(rgba(0xffffff55))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(rgb(0x574767)))
                .child(icon_svg(
                    if is_saved {
                        "bookmark-check"
                    } else {
                        "bookmark"
                    },
                    16.5 * z,
                    rgb(0xf3eaff),
                ))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_save_mix(idx);
                    cx.notify();
                })),
        )
}
