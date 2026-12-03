use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};
use orbis_types::VolumeMode;

pub(super) fn render_audio_step(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let current_uid = app.audio.current_target().uid.clone();
    let devices = &app.output_picker.devices;

    let dev_list = if devices.is_empty() {
        vec![
            div()
                .id("wiz-dev-current")
                .w_full()
                .px(p.px(14.0))
                .py(p.px(11.0))
                .rounded(p.r(12.0))
                .bg(p.active_bg)
                .border(p.bw())
                .border_color(p.accent)
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .child(icon_svg("volume-2", 16.0 * p.m.zoom, p.accent))
                .child(div().flex_1().text_size(p.text(13.5)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(app.audio.current_target().name.clone()))
                .child(icon_svg("check", 14.0 * p.m.zoom, p.accent))
                .into_any_element(),
        ]
    } else {
        devices
            .iter()
            .take(5)
            .enumerate()
            .map(|(idx, d)| {
                let active = d.uid == current_uid;
                let uid = d.uid.clone();
                let name = d.name.clone();
                div()
                    .id(("wiz-dev", idx))
                    .w_full()
                    .px(p.px(14.0))
                    .py(p.px(10.0))
                    .rounded(p.r(12.0))
                    .bg(if active { p.active_bg } else { p.canvas })
                    .border(p.bw())
                    .border_color(if active { p.accent } else { p.edge })
                    .flex()
                    .items_center()
                    .gap(p.px(10.0))
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .child(icon_svg("volume-2", 16.0 * p.m.zoom, if active { p.accent } else { p.muted }))
                    .child(
                        div()
                            .flex_1()
                            .min_w(p.px(0.0))
                            .text_size(p.text(13.2))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.ink)
                            .truncate()
                            .child(d.name.clone()),
                    )
                    .when(active, |el| el.child(icon_svg("check", 14.0 * p.m.zoom, p.accent)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.wizard.touch();
                        this.select_output_device(&uid, &name);
                        this.invalidate(Dirty::All, cx);
                    }))
                    .into_any_element()
            })
            .collect()
    };

    let vol_modes =
        [(VolumeMode::Dsp64Bit, "wizard.audio.dsp_title", "wizard.audio.dsp_desc"), (VolumeMode::Fixed, "wizard.audio.bp_title", "wizard.audio.bp_desc")]
            .into_iter()
            .map(|(mode, title_k, desc_k)| {
                let active = app.session.volume_mode == mode;
                div()
                    .id(("wiz-vol-mode", mode as usize))
                    .flex_1()
                    .min_w(p.px(0.0))
                    .p(p.px(14.0))
                    .rounded(p.r(12.0))
                    .bg(if active { p.active_bg } else { p.canvas })
                    .border(p.bw())
                    .border_color(if active { p.accent } else { p.edge })
                    .flex()
                    .flex_col()
                    .gap(p.px(4.0))
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .child(
                        div()
                            .text_size(p.text(13.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if active { p.accent } else { p.ink })
                            .child(t(loc, title_k)),
                    )
                    .child(div().text_size(p.text(12.0)).line_height(p.px(17.0)).text_color(p.muted).child(t(loc, desc_k)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.wizard.touch();
                        this.audio.set_volume_mode(mode);
                        this.session.volume_mode = mode;
                        this.persist();
                        this.invalidate(Dirty::All, cx);
                    }))
            });

    let vol_presets = [30u8, 50, 72, 90].into_iter().map(|v| {
        let active = app.session.volume == v;
        div()
            .id(("wiz-vol-pct", v as usize))
            .px(p.px(12.0))
            .py(p.px(6.0))
            .rounded(p.r(8.0))
            .bg(if active { p.accent } else { p.canvas })
            .border(p.bw())
            .border_color(if active { p.accent } else { p.edge })
            .text_size(p.text(12.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if active { p.accent_ink } else { p.ink })
            .cursor_pointer()
            .child(format!("{v}%"))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.wizard.touch();
                this.set_volume(v);
                this.invalidate(Dirty::All, cx);
            }))
    });

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(p.px(18.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(6.0))
                .child(div().text_size(p.text(26.0)).font_weight(FontWeight::BOLD).text_color(p.ink).child(t(loc, "wizard.audio.title")))
                .child(div().text_size(p.text(14.0)).line_height(p.px(21.0)).text_color(p.muted).child(t(loc, "wizard.audio.subtitle"))),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(div().text_size(p.text(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "wizard.audio.device")))
                        .child(
                            div()
                                .id("wiz-dev-refresh")
                                .text_size(p.text(12.0))
                                .text_color(p.accent)
                                .cursor_pointer()
                                .child(t(loc, "wizard.audio.refresh"))
                                .on_click(cx.listener(|this, _, _, _cx| {
                                    this.wizard.touch();
                                    this.audio.list_targets(|app, list, cx| {
                                        app.output_picker.devices = list;
                                        app.invalidate(Dirty::All, cx);
                                    });
                                })),
                        ),
                )
                .child(div().flex().flex_col().gap(p.px(6.0)).children(dev_list)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(8.0))
                .child(div().text_size(p.text(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "wizard.audio.precision")))
                .child(div().w_full().flex().gap(p.px(10.0)).children(vol_modes)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().text_size(p.text(12.5)).text_color(p.muted).child(tf(loc, "wizard.audio.volume_at", &[("v", &app.session.volume.to_string())])))
                .child(div().flex().items_center().gap(p.px(6.0)).children(vol_presets)),
        )
        .into_any_element()
}
