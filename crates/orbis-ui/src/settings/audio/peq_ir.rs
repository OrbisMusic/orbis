use crate::i18n::t;
use crate::peq_canvas::render_peq_canvas;
use crate::peq_controls::render_peq_controls;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    PathPromptOptions, StatefulInteractiveElement, Styled, div,
};

pub(super) fn render_peq_row(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let dsp = &app.session.dsp;
    let mono = app.engine_ui.theme_metrics.mono_font.clone();
    let sel_band = app
        .engine_ui
        .peq_selected_band
        .min(dsp.bands.len().saturating_sub(1));
    let band_chips: Vec<_> = dsp
        .bands
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let freq = if b.freq_hz >= 1000.0 {
                format!("{:.1}k", b.freq_hz / 1000.0)
            } else {
                format!("{:.0}", b.freq_hz)
            };
            let active = b.enabled && b.gain_db.abs() > 1e-6;
            let selected = i == sel_band;
            div()
                .id(("set-peq-b", i))
                .flex_1()
                .min_w(p.px(58.0))
                .py(p.px(7.0))
                .px(p.px(6.0))
                .rounded(p.r(8.0))
                .bg(if selected || active {
                    p.active_bg
                } else {
                    p.canvas
                })
                .border(p.bw())
                .border_color(if selected {
                    p.accent
                } else if active {
                    p.badge_border
                } else {
                    p.edge
                })
                .flex()
                .flex_col()
                .items_center()
                .cursor_pointer()
                .opacity(if b.enabled { 1.0 } else { 0.45 })
                .hover(|s| s.border_color(p.accent))
                .child(
                    div()
                        .font_family(mono.clone())
                        .text_size(p.text(10.6))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if selected || active {
                            p.accent
                        } else {
                            p.subtle
                        })
                        .child(format!("{freq} Hz")),
                )
                .child(
                    div()
                        .mt(p.px(2.0))
                        .font_family(mono.clone())
                        .text_size(p.text(11.8))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.ink)
                        .child(format!("{:+.1} dB", b.gain_db)),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.engine_ui.peq_selected_band = i;
                    cx.notify();
                }))
        })
        .collect();

    let peq_row = div()
        .w_full()
        .px(p.px(16.0))
        .py(p.px(13.0))
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(p.text(13.8))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.ink)
                        .child(t(loc, "settings.peq_bands")),
                )
                .child(
                    div()
                        .text_size(p.text(11.6))
                        .text_color(p.muted)
                        .child(t(loc, "settings.peq_hint")),
                ),
        )
        .child(render_peq_canvas(
            &dsp.bands,
            sel_band,
            app.audio.device_rate,
            p,
            cx,
        ))
        .child(div().flex().flex_wrap().gap(p.px(6.0)).children(band_chips))
        .child(render_peq_controls(app, p, cx))
        .into_any_element();
    peq_row
}

pub(super) fn render_ir_ctrl(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let mono = app.engine_ui.theme_metrics.mono_font.clone();
    let ir_active = app.audio.active_ir.clone();
    let ir_ctrl = div()
        .flex()
        .items_center()
        .gap(p.px(8.0))
        .child(
            div()
                .max_w(p.px(220.0))
                .font_family(mono)
                .text_size(p.text(11.6))
                .text_color(p.subtle)
                .truncate()
                .child(
                    ir_active
                        .clone()
                        .unwrap_or_else(|| t(loc, "settings.ir_bypass").into()),
                ),
        )
        .child(
            div()
                .id("set-ir-clear")
                .h(p.px(28.0))
                .px(p.px(10.0))
                .rounded(p.r(8.0))
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .items_center()
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .text_size(p.text(11.5))
                .text_color(p.ink)
                .child(t(
                    loc,
                    if ir_active.is_some() {
                        "settings.ir_clear"
                    } else {
                        "settings.ir_load"
                    },
                ))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let loc = this.session.locale;
                    if this.audio.active_ir.is_some() {
                        this.audio.load_ir(None);
                        this.notify_toast(t(loc, "settings.toast_ir_cleared"));
                        cx.notify();
                    } else {
                        let rx = cx.prompt_for_paths(PathPromptOptions {
                            files: true,
                            directories: false,
                            multiple: false,
                            prompt: Some(t(loc, "settings.ir_pick_prompt").into()),
                        });
                        cx.spawn(async move |entity, cx| {
                            if let Ok(Ok(Some(paths))) = rx.await
                                && let Some(path) = paths.into_iter().next()
                            {
                                let _ = entity.update(cx, |app, cx| {
                                    let loc = app.session.locale;
                                    if app.audio.load_ir(Some(path)) {
                                        app.toast_success(t(loc, "settings.toast_ir_loaded"));
                                    } else {
                                        app.toast_error(t(loc, "settings.toast_ir_missing"));
                                    }
                                    cx.notify();
                                });
                            }
                        })
                        .detach();
                    }
                })),
        )
        .into_any_element();
    ir_ctrl
}
