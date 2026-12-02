//! Fidelity: integrity tier, source format, DSP headroom and Hog (exclusive) mode.

use super::WidgetCtx;
use crate::assets::icon_svg;
use crate::desktop_widgets::model::{WidgetSize, WidgetSkin};
use crate::i18n::t;
use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, Rgba, Styled, div, px};

pub fn render(ctx: &WidgetCtx<'_>) -> AnyElement {
    let k = ctx.ink;
    let app = ctx.app;
    let loc = app.session.locale;
    let Some(tr) = app.current_track() else {
        return div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(12.0))
            .text_color(k.subtle)
            .child(t(loc, "widgets.nothing_playing"))
            .into_any_element();
    };
    let ledger = app.audio.build_ledger(tr, &app.session.dsp, app.session.volume_mode, app.session.volume);
    let tier = ledger.derive_tier();
    let mono = |el: gpui::Div| if ctx.skin == WidgetSkin::Neon { el.font_family("Menlo") } else { el };
    let hero = mono(div())
        .text_size(px(if ctx.size() == WidgetSize::S { 26.0 } else { 30.0 }))
        .font_weight(FontWeight::BOLD)
        .text_color(k.accent)
        .child(format!("{:.1}×", ledger.compute_headroom_x));
    let size = ctx.size();
    // M: stats left, chain right; L: chain under the stats.
    let w = if size == WidgetSize::M { (ctx.w - 24.0 - 12.0) / 2.0 } else { ctx.w - 24.0 };
    let pill = |label: String, on: bool| {
        div()
            .px(px(7.0))
            .py(px(2.0))
            .rounded(px(99.0))
            .text_size(px(9.5))
            .font_weight(FontWeight::SEMIBOLD)
            .bg(if on { Rgba { a: 0.2, ..k.accent } } else { k.track })
            .text_color(if on { k.accent } else { k.subtle })
            .child(label)
    };
    let stages = ledger.stages.iter().take(if size == WidgetSize::L { 6 } else { 3 }).map(|s| {
        div()
            .w(px(w))
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(gpui::svg().path(gpui::SharedString::from(format!("icons/{}.svg", s.icon))).size(px(12.0)).text_color(k.subtle))
            .child(
                div()
                    .w(px(w - 20.0))
                    .flex()
                    .flex_col()
                    .child(div().w(px(w - 20.0)).text_size(px(11.0)).text_color(k.ink).truncate().child(s.title.clone()))
                    .child(div().w(px(w - 20.0)).text_size(px(9.5)).text_color(k.subtle).truncate().child(s.detail.clone())),
            )
    });
    let stats = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(icon_svg("audio-lines", 13.0, k.accent))
                .child(div().text_size(px(10.5)).font_weight(FontWeight::SEMIBOLD).text_color(k.subtle).child(tier.badge())),
        )
        .child(hero)
        .child(div().text_size(px(9.5)).text_color(k.subtle).child(t(loc, "widgets.headroom")))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(4.0))
                .child(pill(if tr.is_dsd { "DSD".into() } else { format!("{}-bit {:.1}k", tr.bit_depth, f64::from(tr.sample_rate) / 1000.0) }, true))
                .child(pill(format!("{} {}", t(loc, "widgets.hog"), if app.exclusive_mode { "ON" } else { "OFF" }), app.exclusive_mode)),
        );
    let chain = div().w(px(w)).flex().flex_col().gap(px(7.0)).children(stages);
    match size {
        WidgetSize::S => div().size_full().p(px(12.0)).child(stats).into_any_element(),
        WidgetSize::M => div().size_full().p(px(12.0)).flex().gap(px(12.0)).items_center().child(div().w(px(w)).child(stats)).child(chain).into_any_element(),
        WidgetSize::L => div().size_full().p(px(12.0)).flex().flex_col().gap(px(14.0)).child(stats).child(chain).into_any_element(),
    }
}
