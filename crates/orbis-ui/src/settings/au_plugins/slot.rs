use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_types::AuSlotConfig;

#[allow(clippy::too_many_arguments)]
fn icon_btn(
    id: SharedString,
    ico: &'static str,
    tip: &'static str,
    enabled: bool,
    active: bool,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
    on: impl Fn(&mut OrbisApp, &mut Context<'_, OrbisApp>) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .icon_tip(tip, p)
        .size(p.px(28.0))
        .rounded(p.r(8.0))
        .flex()
        .items_center()
        .justify_center()
        .bg(if active { p.active_bg } else { p.canvas })
        .border(p.bw())
        .border_color(if active { p.accent } else { p.edge })
        .when(enabled, |el| {
            el.cursor_pointer().hover(|s| s.border_color(p.accent)).on_click(cx.listener(move |this, _, _, cx| {
                on(this, cx);
                this.invalidate_each(Dirty::settings(), cx);
            }))
        })
        .when(!enabled, |el| el.opacity(0.35))
        .child(icon_svg(ico, 13.0 * p.m.zoom, if active { p.accent } else { p.ink }))
        .into_any_element()
}

fn slot_status_line(app: &OrbisApp, slot: &AuSlotConfig, p: Palette) -> (String, gpui::Rgba) {
    let loc = app.session.locale;
    if slot.bypass {
        return (t(loc, "au.bypassed").into(), p.muted);
    }
    match app.engine_ui.au_status.iter().find(|s| s.slot_id == slot.slot_id) {
        Some(s) if s.error.is_some() => (s.error.clone().unwrap_or_default(), p.danger),
        Some(s) if s.loaded && s.latency_ms > 0.05 => (tf(loc, "au.latency", &[("ms", &format!("{:.1}", s.latency_ms))]), p.muted),
        Some(s) if s.loaded => (t(loc, "au.no_latency").into(), p.muted),
        _ => (t(loc, "au.loading").into(), p.muted),
    }
}

pub(super) fn render_slot(app: &OrbisApp, idx: usize, slot: &AuSlotConfig, count: usize, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let id = slot.slot_id;
    let loaded = app.engine_ui.au_status.iter().any(|s| s.slot_id == id && s.loaded);
    let (status, status_col) = slot_status_line(app, slot, p);
    let live = app.session.au_chain.enabled && !slot.bypass;
    let key = |s: &str| SharedString::from(format!("au-{s}-{id}"));
    div()
        .w_full()
        .px(p.px(12.0))
        .py(p.px(10.0))
        .rounded(p.r(10.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(if live && loaded { p.badge_border } else { p.edge })
        .flex()
        .items_center()
        .gap(p.px(12.0))
        .child(
            div()
                .size(p.px(26.0))
                .flex_shrink_0()
                .rounded(p.r(999.0))
                .flex()
                .items_center()
                .justify_center()
                .bg(if live { p.active_bg } else { p.card })
                .text_size(p.text(11.4))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if live { p.accent } else { p.subtle })
                .child(format!("{}", idx + 1)),
        )
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .child(
                            div()
                                .text_size(p.text(13.4))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if slot.bypass { p.subtle } else { p.ink })
                                .truncate()
                                .child(slot.name.clone()),
                        )
                        .child(div().text_size(p.text(11.0)).text_color(p.muted).child(slot.manufacturer.clone())),
                )
                .child(div().mt(p.px(2.0)).text_size(p.text(11.4)).text_color(status_col).truncate().child(status)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .flex_shrink_0()
                .child(icon_btn(key("edit"), "sliders", t(loc, "au.open_editor"), loaded, false, p, cx, move |a, _| {
                    a.audio.open_au_editor(id);
                }))
                .child(icon_btn(key("byp"), "power", t(loc, "au.toggle_bypass"), true, !slot.bypass, p, cx, move |a, _| {
                    a.edit_au_chain(|c| {
                        if let Some(s) = c.slots.iter_mut().find(|s| s.slot_id == id) {
                            s.bypass = !s.bypass;
                        }
                    })
                }))
                .child(icon_btn(key("up"), "arrow-up", t(loc, "au.move_up"), idx > 0, false, p, cx, move |a, _| {
                    a.edit_au_chain(|c| c.slots.swap(idx, idx - 1))
                }))
                .child(icon_btn(key("down"), "arrow-down", t(loc, "au.move_down"), idx + 1 < count, false, p, cx, move |a, _| {
                    a.edit_au_chain(|c| c.slots.swap(idx, idx + 1))
                }))
                .child(icon_btn(key("rm"), "trash-2", t(loc, "au.remove"), true, false, p, cx, move |a, _| {
                    a.edit_au_chain(|c| c.slots.retain(|s| s.slot_id != id))
                })),
        )
        .into_any_element()
}
