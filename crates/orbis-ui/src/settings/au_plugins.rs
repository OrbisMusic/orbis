//! Audio Unit plugin chain card: master switch, ordered slots (editor / bypass / move / remove)
//! and an add-plugin picker grouped by maker.

use super::{section_card, toggle_switch};
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_types::{AuChainConfig, AuPluginInfo, AuSlotConfig, MAX_AU_SLOTS};
use std::time::Duration;

impl OrbisApp {
    /// Sends the edited chain to the engine, persists it, and polls until every slot settles.
    fn apply_au_chain(&mut self, chain: AuChainConfig, cx: &mut Context<OrbisApp>) {
        let chain = chain.sanitized();
        match self.audio.set_au_chain(chain.clone()) {
            Ok(status) => {
                self.session.au_chain = chain;
                self.engine_ui.au_status = status;
                self.persist();
                Self::poll_au_status(cx);
            }
            Err(msg) => self.toast_error(msg),
        }
    }

    /// Plugins load on an engine thread; refresh their status until each is loaded or failed.
    pub(crate) fn poll_au_status(cx: &mut Context<OrbisApp>) {
        cx.spawn(async move |this, cx| {
            for _ in 0..40 {
                cx.background_executor().timer(Duration::from_millis(250)).await;
                let settled = this.update(cx, |app, cx| {
                    let Some((_, status)) = app.audio.capture_au_chain(true) else { return true };
                    let settled =
                        app.session.au_chain.slots.iter().all(|s| status.iter().any(|st| st.slot_id == s.slot_id && (st.loaded || st.error.is_some())));
                    app.engine_ui.au_status = status;
                    cx.notify();
                    settled
                });
                if settled.unwrap_or(true) {
                    break;
                }
            }
        })
        .detach();
    }

    fn edit_au_chain(&mut self, cx: &mut Context<OrbisApp>, f: impl FnOnce(&mut AuChainConfig)) {
        let mut chain = self.session.au_chain.clone();
        f(&mut chain);
        self.apply_au_chain(chain, cx);
    }
}

#[allow(clippy::too_many_arguments)]
fn icon_btn(
    id: SharedString,
    ico: &'static str,
    tip: &'static str,
    enabled: bool,
    active: bool,
    p: Palette,
    cx: &mut Context<OrbisApp>,
    on: impl Fn(&mut OrbisApp, &mut Context<OrbisApp>) + 'static,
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
                cx.notify();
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

fn render_slot(app: &OrbisApp, idx: usize, slot: &AuSlotConfig, count: usize, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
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
                .child(icon_btn(key("byp"), "power", t(loc, "au.toggle_bypass"), true, !slot.bypass, p, cx, move |a, cx| {
                    a.edit_au_chain(cx, |c| {
                        if let Some(s) = c.slots.iter_mut().find(|s| s.slot_id == id) {
                            s.bypass = !s.bypass;
                        }
                    })
                }))
                .child(icon_btn(key("up"), "arrow-up", t(loc, "au.move_up"), idx > 0, false, p, cx, move |a, cx| {
                    a.edit_au_chain(cx, |c| c.slots.swap(idx, idx - 1))
                }))
                .child(icon_btn(key("down"), "arrow-down", t(loc, "au.move_down"), idx + 1 < count, false, p, cx, move |a, cx| {
                    a.edit_au_chain(cx, |c| c.slots.swap(idx, idx + 1))
                }))
                .child(icon_btn(key("rm"), "trash-2", t(loc, "au.remove"), true, false, p, cx, move |a, cx| {
                    a.edit_au_chain(cx, |c| c.slots.retain(|s| s.slot_id != id))
                })),
        )
        .into_any_element()
}

fn render_picker(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let plugins = app.engine_ui.au_plugins.clone().unwrap_or_default();
    if plugins.is_empty() {
        return div().text_size(p.text(12.0)).text_color(p.muted).child(t(loc, "au.none_installed")).into_any_element();
    }
    let mut groups: Vec<(String, Vec<AuPluginInfo>)> = Vec::new();
    for pl in plugins {
        match groups.last_mut() {
            Some((maker, list)) if *maker == pl.manufacturer => list.push(pl),
            _ => groups.push((pl.manufacturer.clone(), vec![pl])),
        }
    }
    let mut body = div()
        .id("au-picker")
        .w_full()
        .max_h(p.px(300.0))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .p(p.px(12.0))
        .rounded(p.r(10.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(p.edge);
    for (gi, (maker, list)) in groups.into_iter().enumerate() {
        let chips: Vec<AnyElement> = list
            .into_iter()
            .enumerate()
            .map(|(i, pl)| {
                div()
                    .id(SharedString::from(format!("au-add-{gi}-{i}")))
                    .h(p.px(28.0))
                    .px(p.px(10.0))
                    .rounded(p.r(8.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .items_center()
                    .gap(p.px(5.0))
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent).bg(p.active_glass))
                    .text_size(p.text(11.8))
                    .text_color(p.ink)
                    .child(icon_svg("plus", 11.0 * p.m.zoom, p.accent))
                    .child(pl.name.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let pl = pl.clone();
                        this.engine_ui.au_picker_open = false;
                        this.edit_au_chain(cx, |c| {
                            let slot_id = c.fresh_slot_id();
                            // Adding the first plugin is an explicit request to hear it.
                            if c.slots.is_empty() {
                                c.enabled = true;
                            }
                            c.slots.push(AuSlotConfig { slot_id, plugin: pl.id, name: pl.name, manufacturer: pl.manufacturer, ..Default::default() });
                        });
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(6.0))
                .child(div().text_size(p.text(10.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(maker.to_uppercase()))
                .child(div().flex().flex_wrap().gap(p.px(6.0)).children(chips)),
        );
    }
    body.into_any_element()
}

pub(super) fn render_au_card(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let chain = &app.session.au_chain;
    let remote = app.remote_bridge.is_remote_client();
    let toggle = toggle_switch("au-enable", chain.enabled, p, |a, cx| a.edit_au_chain(cx, |c| c.enabled = !c.enabled), cx);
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
                .child(div().text_size(p.text(15.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "au.title")))
                .child(div().mt(p.px(3.0)).text_size(p.text(12.0)).text_color(p.muted).child(t(loc, if remote { "au.remote" } else { "au.desc" }))),
        )
        .when(!remote, |el| el.child(div().flex_shrink_0().child(toggle)));

    let mut body = div().w_full().px(p.px(16.0)).py(p.px(14.0)).flex().flex_col().gap(p.px(10.0)).child(header);
    if !remote {
        let count = chain.slots.len();
        if count == 0 {
            body = body.child(div().text_size(p.text(12.0)).text_color(p.muted).child(t(loc, "au.empty")));
        }
        for (i, slot) in chain.slots.iter().enumerate() {
            body = body.child(render_slot(app, i, slot, count, p, cx));
        }
        let full = count >= MAX_AU_SLOTS;
        let open = app.engine_ui.au_picker_open;
        body = body.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(p.px(8.0))
                .child(
                    div()
                        .id("au-add")
                        .h(p.px(30.0))
                        .px(p.px(12.0))
                        .rounded(p.r(8.0))
                        .bg(if open { p.active_bg } else { p.canvas })
                        .border(p.bw())
                        .border_color(if open { p.accent } else { p.edge })
                        .flex()
                        .items_center()
                        .gap(p.px(6.0))
                        .text_size(p.text(12.2))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if open { p.accent } else { p.ink })
                        .child(icon_svg(if open { "x" } else { "plus" }, 12.0 * p.m.zoom, if open { p.accent } else { p.ink }))
                        .child(t(loc, if open { "au.close_picker" } else { "au.add" }))
                        .when(full, |el| el.opacity(0.4))
                        .when(!full, |el| {
                            el.cursor_pointer().hover(|s| s.border_color(p.accent)).on_click(cx.listener(|this, _, _, cx| {
                                this.engine_ui.au_picker_open = !this.engine_ui.au_picker_open;
                                // Rescan on every open so plugins installed while Orbis runs show up.
                                if this.engine_ui.au_picker_open {
                                    this.engine_ui.au_plugins = Some(this.audio.au_plugins());
                                }
                                cx.notify();
                            }))
                        }),
                )
                .child(div().text_size(p.text(11.0)).text_color(p.muted).child(tf(
                    loc,
                    "au.slots_used",
                    &[("n", &count.to_string()), ("max", &MAX_AU_SLOTS.to_string())],
                ))),
        );
        if open && !full {
            body = body.child(render_picker(app, p, cx));
        }
    }
    section_card(t(loc, "au.section"), vec![body.into_any_element()], p)
}
