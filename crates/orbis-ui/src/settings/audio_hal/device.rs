use crate::assets::icon_svg;
use crate::i18n::{t, tier_badge};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    StatefulInteractiveElement, Styled, div, px,
};

pub(super) fn render_device_row(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let dsp = &app.session.dsp;
    let target = app.audio.current_target();
    let dev_rate = format!("{:.1}", f64::from(app.audio.device_rate) / 1000.0);
    let badge = app
        .current_track()
        .map(|tr| {
            tier_badge(
                loc,
                app.audio
                    .build_ledger(tr, dsp, app.session.volume_mode, app.session.volume)
                    .derive_tier(),
            )
        })
        .unwrap_or_else(|| t(loc, "signal.tier.bit_perfect"));

    let z = p.m.zoom;
    let mono = app.engine_ui.theme_metrics.mono_font.clone();
    let signal_btn = div()
        .id("set-open-signal")
        .h(p.px(32.0))
        .px(p.px(13.0))
        .rounded(p.r(999.0))
        .bg(p.badge_bg)
        .border(p.bw())
        .border_color(p.badge_border)
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent))
        .child(icon_svg("audio-lines", 13.5 * z, p.accent))
        .child(
            div()
                .text_size(p.text(12.2))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.accent)
                .child(t(loc, "modal.fidelity_title")),
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.modal = Some(ModalKind::FidelityLedger);
            cx.notify();
        }));

    let device_row = div()
        .w_full()
        .px(p.px(16.0))
        .py(p.px(14.0))
        .border_b(p.bw())
        .border_color(p.row_border)
        .flex()
        .items_center()
        .justify_between()
        .gap(p.px(14.0))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .items_center()
                .gap(p.px(12.0))
                .child(
                    div()
                        .size(p.px(36.0))
                        .rounded(p.r(10.0))
                        .bg(Rgba {
                            a: 0.14,
                            ..p.accent
                        })
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(icon_svg("speaker", 18.0 * z, p.accent)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(p.text(14.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .truncate()
                                .child(app.audio.device_name.clone()),
                        )
                        .child(
                            div()
                                .mt(p.px(2.0))
                                .font_family(mono)
                                .text_size(p.text(12.0))
                                .text_color(p.muted)
                                .child(format!(
                                    "CoreAudio HAL · {dev_rate} kHz · {badge} · {} {}ms{}",
                                    t(loc, "signal.resync"),
                                    target.resync_delay_ms,
                                    if target.integer_mode {
                                        format!(" · {}", t(loc, "signal.integer"))
                                    } else {
                                        String::new()
                                    }
                                )),
                        ),
                ),
        )
        .child(signal_btn)
        .into_any_element();
    device_row
}
