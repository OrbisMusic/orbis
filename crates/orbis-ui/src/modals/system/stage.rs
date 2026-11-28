use crate::assets::icon_svg;
use crate::i18n::{localize_dsp_preset, t, tf, tier_badge};
use crate::theme::Palette;
use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, Rgba, Styled, div, prelude::*, px};
use orbis_types::{ChainStage, LocaleId};

fn localize_stage(loc: LocaleId, st: &ChainStage) -> (String, String) {
    let title = if let Some(fmt) = st.title.strip_suffix(" Source") {
        tf(loc, "modal.signal_source_format", &[("fmt", fmt)])
    } else if st.title == "DsdToPcm64 Interlock" {
        t(loc, "signal.dsd_interlock").into()
    } else if let Some(preset) = st
        .title
        .strip_prefix("64-Bit Matrix DSP (")
        .and_then(|s| s.strip_suffix(')'))
    {
        tf(
            loc,
            "signal.dsp_stage",
            &[("preset", localize_dsp_preset(loc, preset))],
        )
    } else if st.title == "64-Bit Polyphase Sinc Resampler" {
        t(loc, "signal.resampler").into()
    } else {
        st.title.clone()
    };
    let detail = if st.detail == "Hardware-Safe DSD -> 64-Bit f64 PCM Decimation" {
        t(loc, "signal.dsd_interlock_desc").into()
    } else {
        st.detail
            .replace(
                "CoreAudio Exclusive DoP v1.1",
                t(loc, "signal.out_excl_dop"),
            )
            .replace("CoreAudio Exclusive Integer", t(loc, "signal.out_excl_int"))
            .replace("CoreAudio Exclusive", t(loc, "signal.out_excl"))
            .replace("CoreAudio Shared Bus", t(loc, "settings.toast_shared_bus"))
            .replace("Preamp ", &format!("{} ", t(loc, "signal.preamp_short")))
            .replace("Resync ", &format!("{} ", t(loc, "signal.resync")))
            .replace("· Stereo", &format!("· {}", t(loc, "signal.stereo")))
    };
    (title, detail)
}

pub(super) fn render_stage_row(
    loc: LocaleId,
    p: Palette,
    step_bg: Rgba,
    is_last: bool,
    st: ChainStage,
) -> AnyElement {
    let ico: &'static str = match st.icon.as_str() {
        "disc-3" => "disc-3",
        "speaker" => "speaker",
        _ => "audio-lines",
    };
    let (st_title, st_detail) = localize_stage(loc, &st);
    let st_badge = tier_badge(loc, st.tier);
    let z = p.m.zoom;
    div()
        .ml(p.px(8.0))
        .flex()
        .gap(p.px(12.0))
        .child(
            div()
                .w(p.px(28.0))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .items_center()
                .child(
                    div()
                        .size(p.px(28.0))
                        .rounded(p.r(999.0))
                        .bg(step_bg)
                        .flex()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .child(icon_svg(ico, 14.0 * z, p.accent)),
                )
                .when(!is_last, |el| {
                    el.child(
                        div()
                            .w(p.px(1.0))
                            .flex_1()
                            .min_h(p.px(16.0))
                            .bg(p.badge_border),
                    )
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .pb(p.px(if is_last { 4.0 } else { 16.0 }))
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(p.text(14.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.ink)
                        .child(st_title),
                )
                .child(
                    div()
                        .mt(p.px(4.0))
                        .text_size(p.text(12.0))
                        .text_color(p.muted)
                        .child(format!("{st_detail} · {st_badge}")),
                ),
        )
        .into_any_element()
}
