use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, PathPromptOptions, StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_dsp::parse_autoeq_parametric;
use orbis_types::DspConfig;

/// Selected-band precision bar (Enable, Freq, Gain, Q) plus 10-Band Flat reset & AutoEQ .txt import.
pub fn render_peq_controls(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let bands = &app.session.dsp.bands;
    let idx = app.engine_ui.peq_selected_band.min(bands.len().saturating_sub(1));
    let Some(&band) = bands.get(idx) else {
        return div().into_any_element();
    };
    let freq_lbl = if band.freq_hz >= 1000.0 { format!("{:.2} kHz", band.freq_hz / 1000.0) } else { format!("{:.0} Hz", band.freq_hz) };

    div()
        .w_full()
        .px(p.px(12.0))
        .py(p.px(10.0))
        .rounded(p.r(9.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(10.0))
        // EQ is saved per output device and comes back when that DAC is plugged in again.
        .when(!app.audio.device_name.trim().is_empty(), |el| {
            el.child(div().w_full().text_size(p.text(10.8)).text_color(p.muted).child(tf(loc, "settings.peq_saved_for", &[("device", &app.audio.device_name)])))
        })
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(p.px(10.0))
                .child(
                    div()
                        .id("peq-sel-toggle")
                        .h(p.px(26.0))
                        .px(p.px(10.0))
                        .rounded(p.r(7.0))
                        .bg(if band.enabled { p.active_bg } else { p.card })
                        .border(p.bw())
                        .border_color(if band.enabled { p.accent } else { p.edge })
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .text_size(p.text(11.4))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if band.enabled { p.accent } else { p.muted })
                        .child(format!("B{} · {}", idx + 1, if band.enabled { "ON" } else { "OFF" }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            edit_band(this, idx, |b| b.enabled = !b.enabled);
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("peq-sel-kind")
                        .h(p.px(26.0))
                        .px(p.px(9.0))
                        .rounded(p.r(7.0))
                        .bg(p.card)
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .text_size(p.text(11.2))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.ink)
                        .child(band.kind.short_label())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            edit_band(this, idx, |b| b.kind = b.kind.next());
                            cx.notify();
                        })),
                )
                .child(nudge_group(
                    "peq-f",
                    &freq_lbl,
                    p,
                    loc,
                    move |a| edit_band(a, idx, |b| b.freq_hz = (b.freq_hz * 0.92).round().clamp(20.0, 20_000.0)),
                    move |a| edit_band(a, idx, |b| b.freq_hz = (b.freq_hz * 1.08).round().clamp(20.0, 20_000.0)),
                    cx,
                ))
                .child(nudge_group(
                    "peq-g",
                    &format!("{:+.1} dB", band.gain_db),
                    p,
                    loc,
                    move |a| {
                        edit_band(a, idx, |b| {
                            b.enabled = true;
                            b.gain_db = ((b.gain_db - 0.5) * 2.0).round() / 2.0;
                        })
                    },
                    move |a| {
                        edit_band(a, idx, |b| {
                            b.enabled = true;
                            b.gain_db = ((b.gain_db + 0.5) * 2.0).round() / 2.0;
                        })
                    },
                    cx,
                ))
                .child(nudge_group(
                    "peq-q",
                    &format!("Q {:.2}", band.q),
                    p,
                    loc,
                    move |a| edit_band(a, idx, |b| b.q = ((b.q - 0.15) * 100.0).round() / 100.0),
                    move |a| edit_band(a, idx, |b| b.q = ((b.q + 0.15) * 100.0).round() / 100.0),
                    cx,
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .child(
                    div()
                        .id("peq-reset-10")
                        .h(p.px(26.0))
                        .px(p.px(9.0))
                        .rounded(p.r(7.0))
                        .bg(p.card)
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .text_size(p.text(11.2))
                        .text_color(p.subtle)
                        .child(t(loc, "settings.peq_reset_10"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let mut cfg = this.session.dsp.clone();
                            cfg.bands = DspConfig::iso_ten_band_flat();
                            cfg.preamp_db = 0.0;
                            cfg.preset_name = if cfg.is_identity() { "Bypass (Bit-Exact)".into() } else { "Custom Matrix".into() };
                            this.engine_ui.peq_selected_band = 0;
                            this.apply_dsp(cfg);
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("peq-import-autoeq")
                        .h(p.px(26.0))
                        .px(p.px(9.0))
                        .rounded(p.r(7.0))
                        .bg(p.card)
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .gap(p.px(5.0))
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .text_size(p.text(11.2))
                        .text_color(p.ink)
                        .child(icon_svg("folder", 11.5 * p.m.zoom, p.accent))
                        .child(t(loc, "settings.peq_autoeq"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            const MAX_AUTOEQ_BYTES: u64 = 256 * 1024;
                            let rx = cx.prompt_for_paths(PathPromptOptions {
                                files: true,
                                directories: false,
                                multiple: false,
                                prompt: Some(t(this.session.locale, "settings.peq_autoeq_prompt").into()),
                            });
                            cx.spawn(async move |entity, cx| {
                                if let Ok(Ok(Some(paths))) = rx.await
                                    && let Some(path) = paths.into_iter().next()
                                {
                                    let parsed = std::fs::metadata(&path)
                                        .ok()
                                        .filter(|m| m.len() <= MAX_AUTOEQ_BYTES)
                                        .and_then(|_| std::fs::read_to_string(&path).ok())
                                        .map(|text| {
                                            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("AutoEQ").to_string();
                                            parse_autoeq_parametric(stem, &text)
                                        });
                                    let _ = entity.update(cx, |app, cx| {
                                        if let Some(cfg) = parsed
                                            && !cfg.bands.is_empty()
                                        {
                                            app.engine_ui.peq_selected_band = 0;
                                            app.apply_dsp(app.session.dsp.with_eq_preset(cfg));
                                        } else {
                                            app.toast_error(t(app.session.locale, "settings.peq_autoeq_empty"));
                                        }
                                        cx.notify();
                                    });
                                }
                            })
                            .detach();
                        })),
                ),
        )
        .into_any_element()
}

fn nudge_group(
    prefix: &'static str,
    val: &str,
    p: Palette,
    loc: orbis_types::LocaleId,
    on_dec: impl Fn(&mut OrbisApp) + 'static,
    on_inc: impl Fn(&mut OrbisApp) + 'static,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(p.px(4.0))
        .child(mini_btn(format!("{prefix}-dec"), "minus", t(loc, "tip.decrease"), p, on_dec, cx))
        .child(div().min_w(p.px(58.0)).flex().justify_center().text_size(p.text(11.6)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(val.to_string()))
        .child(mini_btn(format!("{prefix}-inc"), "plus", t(loc, "tip.increase"), p, on_inc, cx))
        .into_any_element()
}

fn mini_btn(
    id: String,
    ico: &'static str,
    tip: &'static str,
    p: Palette,
    on_press: impl Fn(&mut OrbisApp) + 'static,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    div()
        .id(gpui::SharedString::from(id))
        .icon_tip(tip, p)
        .size(p.px(24.0))
        .rounded(p.r(6.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(p.active_glass).border_color(p.accent))
        .child(icon_svg(ico, 11.5 * p.m.zoom, p.ink))
        .on_click(cx.listener(move |this, _, _, cx| {
            on_press(this);
            cx.notify();
        }))
        .into_any_element()
}

fn edit_band(app: &mut OrbisApp, idx: usize, f: impl FnOnce(&mut orbis_types::PeqBand)) {
    let mut cfg = app.session.dsp.clone();
    if let Some(band) = cfg.bands.get_mut(idx) {
        f(band);
        *band = band.clamped();
        cfg.preset_name = "Custom Matrix".into();
        app.apply_dsp_silent(cfg);
    }
}
