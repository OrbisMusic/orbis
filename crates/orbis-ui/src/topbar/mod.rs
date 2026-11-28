use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, Styled, div, rgb};
use orbis_types::LocaleId;

mod titlebar;

pub use titlebar::render_titlebar;

pub fn render_topbar(p: Palette, loc: LocaleId) -> AnyElement {
    div()
        .mt(p.px(42.0))
        .min_h(p.px(58.0))
        .pt(p.px(8.0))
        .flex()
        .items_center()
        .child(
            div()
                .flex()
                .items_baseline()
                .child(
                    div()
                        .text_size(p.text(32.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink)
                        .child(t(loc, "topbar.title")),
                )
                .child(
                    div()
                        .text_size(p.text(32.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.accent)
                        .child("."),
                ),
        )
        .into_any_element()
}

pub fn render_vu_strip(app: &OrbisApp, p: Palette) -> AnyElement {
    let [pl, pr] = if app.is_playing() {
        app.audio.peaks()
    } else {
        [0.02, 0.02]
    };
    let mono = app.engine_ui.theme_metrics.mono_font.clone();
    let meter_row = |ch: &'static str, peak: f32| {
        let lit = ((peak.sqrt() * 28.0).round() as usize).clamp(1, 28);
        div()
            .flex()
            .items_center()
            .gap(p.px(6.0))
            .child(
                div()
                    .w(p.px(16.0))
                    .font_family(mono.clone())
                    .text_size(p.text(10.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(p.muted)
                    .child(ch),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(p.px(3.0))
                    .children((0..28).map(|i| {
                        let col = if i >= lit {
                            p.edge
                        } else if i > 23 {
                            rgb(0xf87171)
                        } else {
                            p.accent
                        };
                        div().w(p.px(7.0)).h(p.px(9.0)).rounded(p.r(2.0)).bg(col)
                    })),
            )
    };

    div()
        .flex()
        .items_center()
        .gap(p.px(20.0))
        .child(meter_row("L", pl))
        .child(meter_row("R", pr))
        .into_any_element()
}
