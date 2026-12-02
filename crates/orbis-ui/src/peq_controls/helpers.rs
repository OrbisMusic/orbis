use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};

pub(super) fn nudge_group(
    prefix: &'static str,
    val: &str,
    p: Palette,
    loc: orbis_types::LocaleId,
    on_dec: impl Fn(&mut OrbisApp) + 'static,
    on_inc: impl Fn(&mut OrbisApp) + 'static,
    cx: &mut Context<'_, OrbisApp>,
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
    cx: &mut Context<'_, OrbisApp>,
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
            this.invalidate(Dirty::Fidelity, cx);
        }))
        .into_any_element()
}

pub(super) fn edit_band(app: &mut OrbisApp, idx: usize, f: impl FnOnce(&mut orbis_types::PeqBand)) {
    let mut cfg = app.session.dsp.clone();
    if let Some(band) = cfg.bands.get_mut(idx) {
        f(band);
        *band = band.clamped();
        cfg.preset_name = "Custom Matrix".into();
        app.apply_dsp_silent(cfg);
    }
}
