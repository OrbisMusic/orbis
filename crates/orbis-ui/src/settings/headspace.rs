//! HeadSpace card: interactive speaker stage + precision sliders for the binaural crossfeed.

mod controls;
mod params;
mod stage;

pub(super) use controls::render_dither_control;
pub use params::HsParam;

use super::{segment_btn, segment_group, toggle_switch};
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use controls::{group_title, slider};
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};
use orbis_control::enforce_safe_headroom;
use orbis_control::dsp::HeadModel;
use orbis_types::{DspConfig, HeadSpaceConfig, OrbisCommand};

const PRESETS: [(&str, f64, f64, f64); 3] = [("hs.preset_near", 40.0, 0.6, 0.1), ("hs.preset_studio", 60.0, 0.7, 0.25), ("hs.preset_room", 90.0, 0.8, 0.5)];

/// Applies a HeadSpace edit live. `persist` is false mid-drag; the drag end persists once.
fn edit_headspace(app: &mut OrbisApp, persist: bool, f: impl FnOnce(&mut HeadSpaceConfig)) {
    let mut cfg: DspConfig = app.session.dsp.clone();
    f(&mut cfg.headspace);
    cfg.headspace = cfg.headspace.sanitized();
    if cfg.headspace == app.session.dsp.headspace {
        return;
    }
    if persist {
        app.apply_dsp_silent(cfg);
        return;
    }
    enforce_safe_headroom(&mut cfg);
    app.session.dsp = cfg.clone();
    if app.remote_bridge.is_remote_client() {
        app.remote_bridge.send_async(OrbisCommand::ApplyDsp { config: cfg });
    } else {
        app.audio.apply_dsp_only(cfg);
    }
}

pub(super) fn render_headspace_card(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let dsp = &app.session.dsp;
    let on = dsp.crossfeed_enabled;
    let cfg = dsp.headspace.sanitized();
    let model = HeadModel::from_config(&cfg);

    let toggle = toggle_switch(
        "hs-enable",
        on,
        p,
        |a, _| {
            let mut cfg = a.session.dsp.clone();
            cfg.crossfeed_enabled = !cfg.crossfeed_enabled;
            a.apply_dsp_silent(cfg);
        },
        cx,
    );

    let header = div()
        .w_full()
        .flex()
        .items_start()
        .justify_between()
        .gap(p.px(12.0))
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .flex_col()
                .child(div().text_size(p.text(15.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "hs.title")))
                .child(div().mt(p.px(3.0)).text_size(p.text(12.0)).text_color(p.muted).child(t(loc, "hs.desc"))),
        )
        .child(div().flex_shrink_0().child(toggle));

    let mut presets: Vec<AnyElement> = Vec::with_capacity(PRESETS.len() + 1);
    for (i, &(key, angle, amount, refl)) in PRESETS.iter().enumerate() {
        let active = (cfg.angle_deg - angle).abs() < 0.5 && (cfg.amount - amount).abs() < 0.005 && (cfg.reflector - refl).abs() < 0.005;
        presets.push(segment_btn(
            format!("hs-preset-{i}"),
            t(loc, key),
            active,
            p,
            move |a, _| {
                edit_headspace(a, true, |c| {
                    c.angle_deg = angle;
                    c.amount = amount;
                    c.reflector = refl;
                });
            },
            cx,
        ));
    }
    presets.push(segment_btn(
        "hs-reset",
        t(loc, "hs.reset"),
        false,
        p,
        |a, _| {
            edit_headspace(a, true, |c| *c = HeadSpaceConfig::default());
        },
        cx,
    ));

    let bands_open = app.engine_ui.hs_bands_open;
    let bands_toggle = div()
        .id("hs-bands-toggle")
        .pt(p.px(6.0))
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .cursor_pointer()
        .text_size(p.text(10.6))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.muted)
        .hover(|s| s.text_color(p.ink))
        .child(if bands_open { "▾" } else { "▸" })
        .child(t(loc, "hs.sec_bands").to_uppercase())
        .on_click(cx.listener(|this, _, _, cx| {
            this.engine_ui.hs_bands_open = !this.engine_ui.hs_bands_open;
            this.invalidate_each(Dirty::settings(), cx);
        }));

    let mut body = div()
        .w_full()
        .px(p.px(16.0))
        .py(p.px(14.0))
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(header)
        .child(stage::render_stage(cfg, on, model, loc, p, cx))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(p.px(8.0))
                .child(segment_group(presets, p))
                .child(div().text_size(p.text(10.8)).text_color(p.muted).child(t(loc, "hs.hint"))),
        )
        .child(group_title(t(loc, "hs.sec_space"), p))
        .child(slider(HsParam::Angle, &cfg, loc, on, p, cx))
        .child(slider(HsParam::Amount, &cfg, loc, on, p, cx))
        .child(slider(HsParam::Reflector, &cfg, loc, on, p, cx))
        .child(group_title(t(loc, "hs.sec_tone"), p))
        .child(slider(HsParam::Treble, &cfg, loc, on, p, cx))
        .child(slider(HsParam::TrebleHz, &cfg, loc, on, p, cx))
        .child(slider(HsParam::Bass, &cfg, loc, on, p, cx))
        .child(slider(HsParam::BassHz, &cfg, loc, on, p, cx))
        .child(bands_toggle);
    if bands_open {
        body = body
            .child(slider(HsParam::Low, &cfg, loc, on, p, cx))
            .child(slider(HsParam::Mid, &cfg, loc, on, p, cx))
            .child(slider(HsParam::High, &cfg, loc, on, p, cx))
            .child(div().text_size(p.text(10.8)).text_color(p.muted).child(t(loc, "hs.bands_hint")));
    }
    super::section_card(t(loc, "settings.sec.headspace"), vec![body.into_any_element()], p)
}
