use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::i18n::{t, tf, tier_badge, tier_subtitle};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    StatefulInteractiveElement, Styled, div, px,
};

use super::stage::render_stage_row;

pub fn render_fidelity_body(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> (String, AnyElement) {
    let loc = app.session.locale;
    let Some(cur) = app.current_track() else {
        return (
            t(loc, "modal.fidelity_title").into(),
            div().into_any_element(),
        );
    };
    let ledger = app.audio.build_ledger(
        cur,
        &app.session.dsp,
        app.session.volume_mode,
        app.session.volume,
    );
    let tier = ledger.derive_tier();
    let explain_prompt = format!(
        "Explain the current Orbis Signal Path for '{}' ({}, {}-bit/{:.1}kHz, tier={}, headroom={:.1}x, clips={}) and recommend if any DSP or bit-perfect setting should change.",
        cur.title,
        cur.format,
        cur.bit_depth,
        f64::from(cur.sample_rate) / 1000.0,
        tier.badge(),
        ledger.compute_headroom_x,
        ledger.clipped_samples
    );
    let step_bg = Rgba {
        a: 0.12,
        ..p.accent
    };
    let last_idx = ledger.stages.len().saturating_sub(1);
    let stages_ui = ledger
        .stages
        .into_iter()
        .enumerate()
        .map(|(idx, st)| render_stage_row(loc, p, step_bg, idx == last_idx, st));
    let z = p.m.zoom;
    let mono = app.engine_ui.theme_metrics.mono_font.clone();
    let headroom = format!("{:.1}", ledger.compute_headroom_x);
    let clips = ledger.clipped_samples.to_string();
    let telemetry_bar = div()
        .mb(p.px(14.0))
        .px(p.px(12.0))
        .py(p.px(8.0))
        .rounded(p.r(10.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(10.0))
        .child(
            div()
                .text_size(p.text(11.6))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.accent)
                .child(format!(
                    "{} · {}",
                    tier_badge(loc, tier),
                    tier_subtitle(loc, tier)
                )),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(p.px(10.0))
                .child(
                    div()
                        .font_family(mono)
                        .text_size(p.text(11.4))
                        .text_color(p.subtle)
                        .child(tf(
                            loc,
                            "signal.telemetry",
                            &[("headroom", &headroom), ("clips", &clips)],
                        )),
                )
                .child(
                    div()
                        .id("fidelity-ai-explain")
                        .h(p.px(26.0))
                        .px(p.px(10.0))
                        .rounded(p.r(999.0))
                        .bg(p.badge_bg)
                        .border(p.bw())
                        .border_color(p.badge_border)
                        .flex()
                        .items_center()
                        .gap(p.px(5.0))
                        .flex_shrink_0()
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .text_size(p.text(11.2))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.accent)
                        .child(icon_svg("sparkles", 11.0 * z, p.accent))
                        .child(t(loc, "signal.ai_explain"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.ask_ai_with_prompt(explain_prompt.clone(), true, cx);
                            cx.notify();
                        })),
                ),
        );
    let header = div()
        .mb(p.px(14.0))
        .flex()
        .items_center()
        .gap(p.px(16.0))
        .child(
            div()
                .size(p.px(82.0))
                .rounded(p.r(10.0))
                .overflow_hidden()
                .bg(p.card)
                .flex_shrink_0()
                .child(render_cover_fill(
                    cur.cover_path.as_deref(),
                    &cur.id,
                    40.0 * z,
                    f32::from(p.r(10.0)),
                )),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(p.text(10.8))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.accent)
                        .child(tier_badge(loc, tier)),
                )
                .child(
                    div()
                        .mt(p.px(4.0))
                        .text_size(p.text(19.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink)
                        .truncate()
                        .child(cur.title.clone()),
                )
                .child(
                    div()
                        .mt(p.px(3.0))
                        .text_size(p.text(13.2))
                        .text_color(p.subtle)
                        .truncate()
                        .child(cur.artist.clone()),
                ),
        );
    (
        t(loc, "modal.fidelity_title").into(),
        div()
            .flex()
            .flex_col()
            .child(header)
            .child(telemetry_bar)
            .children(stages_ui)
            .into_any_element(),
    )
}
