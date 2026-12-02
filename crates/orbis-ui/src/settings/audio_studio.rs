mod speaker;

use super::section_card;
use crate::i18n::{t, tf};
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div};
use orbis_control::dsp::{HeadphoneForm, builtin_headphone_catalog};

/// Renders Built-In Headphone Calibration Catalog and Speaker Setup & Room Alignment cards.
pub(super) fn render_studio_dsp_cards(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> (AnyElement, AnyElement) {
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
                    this.invalidate_each(Dirty::settings(), cx);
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
                    this.invalidate_each([Dirty::Fidelity, Dirty::Toast], cx);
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

    (hp_card, speaker::render_speaker_card(app, p, cx))
}
