use super::{section_card, setting_row};
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div};
use orbis_dsp::{HeadphoneForm, builtin_headphone_catalog};
use orbis_types::SpeakerSetupConfig;

/// Renders Built-In Headphone Calibration Catalog and Speaker Setup & Room Alignment cards.
pub(super) fn render_studio_dsp_cards(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> (AnyElement, AnyElement) {
    let loc = app.session.locale;
    let dsp = &app.session.dsp;

    let filter = app.engine_ui.hp_form_filter;
    let forms: [(Option<HeadphoneForm>, &str); 6] = [
        (None, t(loc, "settings.hp_all")),
        (Some(HeadphoneForm::OpenBack), t(loc, "settings.hp_open_back")),
        (Some(HeadphoneForm::Planar), t(loc, "settings.hp_planar")),
        (Some(HeadphoneForm::ClosedBack), t(loc, "settings.hp_closed")),
        (Some(HeadphoneForm::Iem), "IEM"),
        (Some(HeadphoneForm::Wireless), t(loc, "settings.hp_wireless")),
    ];
    let filter_chips: Vec<AnyElement> = forms
        .into_iter()
        .enumerate()
        .map(|(i, (kind, label))| {
            let active = filter == kind;
            div()
                .id(("hp-form", i))
                .h(p.px(26.0))
                .px(p.px(10.0))
                .rounded(p.r(999.0))
                .bg(if active { p.active_bg } else { p.canvas })
                .border(p.bw())
                .border_color(if active { p.accent } else { p.edge })
                .flex()
                .items_center()
                .cursor_pointer()
                .text_size(p.text(11.2))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if active { p.accent } else { p.subtle })
                .child(label.to_string())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.engine_ui.hp_form_filter = kind;
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect();

    let preset_pills: Vec<AnyElement> = builtin_headphone_catalog()
        .into_iter()
        .filter(|hp| filter.is_none_or(|f| hp.form == f))
        .map(|hp| {
            let name = hp.display_name();
            let active = dsp.preset_name == name;
            let pid = hp.id;
            let hp_clone = hp.clone();
            div()
                .id(SharedString::from(format!("hp-pre-{pid}")))
                .px(p.px(10.0))
                .py(p.px(6.0))
                .rounded(p.r(8.0))
                .bg(if active { p.active_bg } else { p.canvas })
                .border(p.bw())
                .border_color(if active { p.accent } else { p.edge })
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(div().text_size(p.text(11.8)).font_weight(FontWeight::MEDIUM).text_color(if active { p.accent } else { p.ink }).child(name))
                .child(div().text_size(p.text(10.0)).text_color(p.muted).child(hp.form.label()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let cur = &this.session.dsp;
                    let mut cfg = cur.with_eq_preset(hp_clone.to_dsp_config());
                    cfg.crossfeed_enabled = cur.crossfeed_enabled;
                    let label = cfg.preset_name.clone();
                    if this.apply_dsp_silent(cfg) {
                        this.toast_success(tf(this.session.locale, "settings.hp_toast_applied", &[("name", &label)]));
                    }
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect();

    let hp_body = div()
        .w_full()
        .px(p.px(16.0))
        .py(p.px(13.0))
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(div().text_size(p.text(12.0)).text_color(p.muted).child(t(loc, "settings.hp_catalog_desc")))
        .child(div().flex().flex_wrap().gap(p.px(6.0)).children(filter_chips))
        .child(div().flex().flex_wrap().gap(p.px(6.0)).children(preset_pills))
        .into_any_element();
    let hp_card = section_card(t(loc, "settings.sec.hp_catalog"), vec![hp_body], p);

    let spk = dsp.speaker;
    let trim_ctrl = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(p.px(10.0))
        .child(nudge_pair(
            "spk-tl",
            &format!("L {:+.1} dB", spk.trim_l_db),
            p,
            |s| s.trim_l_db = ((s.trim_l_db - 0.5) * 2.0).round() / 2.0,
            |s| s.trim_l_db = ((s.trim_l_db + 0.5) * 2.0).round() / 2.0,
            cx,
        ))
        .child(nudge_pair(
            "spk-tr",
            &format!("R {:+.1} dB", spk.trim_r_db),
            p,
            |s| s.trim_r_db = ((s.trim_r_db - 0.5) * 2.0).round() / 2.0,
            |s| s.trim_r_db = ((s.trim_r_db + 0.5) * 2.0).round() / 2.0,
            cx,
        ))
        .into_any_element();

    let delay_ctrl = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(p.px(10.0))
        .child(nudge_pair(
            "spk-dl",
            &format!("L {:.1}ms ({:.0}cm)", spk.delay_l_ms, spk.delay_l_ms * 34.3),
            p,
            |s| s.delay_l_ms = ((s.delay_l_ms - 0.5).max(0.0) * 2.0).round() / 2.0,
            |s| s.delay_l_ms = ((s.delay_l_ms + 0.5) * 2.0).round() / 2.0,
            cx,
        ))
        .child(nudge_pair(
            "spk-dr",
            &format!("R {:.1}ms ({:.0}cm)", spk.delay_r_ms, spk.delay_r_ms * 34.3),
            p,
            |s| s.delay_r_ms = ((s.delay_r_ms - 0.5).max(0.0) * 2.0).round() / 2.0,
            |s| s.delay_r_ms = ((s.delay_r_ms + 0.5) * 2.0).round() / 2.0,
            cx,
        ))
        .into_any_element();

    let phase_ctrl = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(p.px(6.0))
        .child(pill_toggle("spk-inv-l", "L Ø", spk.invert_l, p, |s| s.invert_l = !s.invert_l, cx))
        .child(pill_toggle("spk-inv-r", "R Ø", spk.invert_r, p, |s| s.invert_r = !s.invert_r, cx))
        .child(pill_toggle("spk-swap", t(loc, "settings.spk_swap"), spk.swap_lr, p, |s| s.swap_lr = !s.swap_lr, cx))
        .child(
            div()
                .id("spk-reset")
                .h(p.px(26.0))
                .px(p.px(9.0))
                .rounded(p.r(7.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .items_center()
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .text_size(p.text(11.2))
                .text_color(p.subtle)
                .child(t(loc, "settings.spk_reset"))
                .on_click(cx.listener(|this, _, _, cx| {
                    let mut cfg = this.session.dsp.clone();
                    cfg.speaker = SpeakerSetupConfig::default();
                    cfg.preamp_db = orbis_control::required_headroom_db(&cfg);
                    this.apply_dsp_silent(cfg);
                    cx.notify();
                })),
        )
        .into_any_element();

    let speaker_card = section_card(
        t(loc, "settings.sec.speaker"),
        vec![
            setting_row(t(loc, "settings.spk_trim"), t(loc, "settings.spk_trim_desc"), trim_ctrl, false, p),
            setting_row(t(loc, "settings.spk_delay"), t(loc, "settings.spk_delay_desc"), delay_ctrl, false, p),
            setting_row(t(loc, "settings.spk_phase"), t(loc, "settings.spk_phase_desc"), phase_ctrl, true, p),
        ],
        p,
    );

    (hp_card, speaker_card)
}

fn nudge_pair(
    prefix: &'static str,
    label: &str,
    p: Palette,
    on_dec: fn(&mut SpeakerSetupConfig),
    on_inc: fn(&mut SpeakerSetupConfig),
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let btn = |suffix: &'static str, ico: &'static str, f: fn(&mut SpeakerSetupConfig), cx: &mut Context<OrbisApp>| {
        div()
            .id(SharedString::from(format!("{prefix}-{suffix}")))
            .size(p.px(24.0))
            .rounded(p.r(6.0))
            .bg(p.canvas)
            .border(p.bw())
            .border_color(p.edge)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|s| s.border_color(p.accent))
            .child(icon_svg(ico, 11.0 * p.m.zoom, p.ink))
            .on_click(cx.listener(move |this, _, _, cx| {
                edit_speaker(this, f);
                cx.notify();
            }))
    };
    div()
        .flex()
        .items_center()
        .gap(p.px(4.0))
        .child(btn("dec", "minus", on_dec, cx))
        .child(
            div().min_w(p.px(74.0)).flex().justify_center().text_size(p.text(11.4)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(label.to_string()),
        )
        .child(btn("inc", "plus", on_inc, cx))
        .into_any_element()
}

fn pill_toggle(id: &'static str, label: &'static str, active: bool, p: Palette, f: fn(&mut SpeakerSetupConfig), cx: &mut Context<OrbisApp>) -> AnyElement {
    div()
        .id(id)
        .h(p.px(26.0))
        .px(p.px(10.0))
        .rounded(p.r(7.0))
        .bg(if active { p.active_bg } else { p.canvas })
        .border(p.bw())
        .border_color(if active { p.accent } else { p.edge })
        .flex()
        .items_center()
        .cursor_pointer()
        .text_size(p.text(11.2))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if active { p.accent } else { p.subtle })
        .child(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            edit_speaker(this, f);
            cx.notify();
        }))
        .into_any_element()
}

fn edit_speaker(app: &mut OrbisApp, f: impl FnOnce(&mut SpeakerSetupConfig)) {
    let mut cfg = app.session.dsp.clone();
    f(&mut cfg.speaker);
    cfg.speaker = cfg.speaker.sanitized();
    app.apply_dsp_silent(cfg);
}
