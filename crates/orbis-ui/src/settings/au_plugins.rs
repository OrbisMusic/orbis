//! Audio Unit plugin chain card: master switch, ordered slots (editor / bypass / move / remove)
//! and an add-plugin picker grouped by maker.

mod picker;
mod slot;

use super::{section_card, toggle_switch};
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};
use orbis_types::{AuChainConfig, MAX_AU_SLOTS};
use std::time::Duration;

impl OrbisApp {
    /// Sends the edited chain to the engine, persists it, and polls until every slot settles.
    fn apply_au_chain(&mut self, chain: AuChainConfig) {
        let chain = chain.sanitized();
        // Applied at once, so a second quick edit builds on this one (order, fresh slot ids); undone if refused.
        let before = std::mem::replace(&mut self.session.au_chain, chain.clone());
        self.audio.set_au_chain(chain.clone(), move |app, res, cx| match res {
            Ok(status) => {
                app.engine_ui.au_status = status;
                app.persist();
                app.invalidate_each(Dirty::settings(), cx);
                Self::poll_au_status(cx);
            }
            Err(msg) => {
                // A later edit already replaced it: that one's answer decides.
                if app.session.au_chain == chain {
                    app.session.au_chain = before;
                }
                app.toast_error(msg);
            }
        });
    }

    /// Plugins load on an engine thread; refresh their status until each is loaded or failed.
    pub(crate) fn poll_au_status(cx: &mut Context<'_, OrbisApp>) {
        Self::poll_au_status_left(40, cx);
    }

    /// One poll every 250 ms; the next is scheduled from the answer, at most `left` more times.
    fn poll_au_status_left(left: u32, cx: &mut Context<'_, OrbisApp>) {
        if left == 0 {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(250)).await;
            let _ = this.update(cx, |app, _| {
                app.audio.capture_au_chain(true, move |app, cap, cx| {
                    let Some((_, status)) = cap else { return };
                    let settled =
                        app.session.au_chain.slots.iter().all(|s| status.iter().any(|st| st.slot_id == s.slot_id && (st.loaded || st.error.is_some())));
                    if app.engine_ui.au_status != status {
                        app.engine_ui.au_status = status;
                        app.invalidate_each(Dirty::settings(), cx);
                    }
                    if !settled {
                        Self::poll_au_status_left(left - 1, cx);
                    }
                });
            });
        })
        .detach();
    }

    pub(self) fn edit_au_chain(&mut self, f: impl FnOnce(&mut AuChainConfig)) {
        let mut chain = self.session.au_chain.clone();
        f(&mut chain);
        self.apply_au_chain(chain);
    }
}

pub(super) fn render_au_card(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let chain = &app.session.au_chain;
    let remote = app.remote_bridge.is_remote_client();
    let toggle = toggle_switch("au-enable", chain.enabled, p, |a, _| a.edit_au_chain(|c| c.enabled = !c.enabled), cx);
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
            body = body.child(slot::render_slot(app, i, slot, count, p, cx));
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
                                    this.audio.au_plugins(|app, list, cx| {
                                        app.engine_ui.au_plugins = Some(list);
                                        app.invalidate_each(Dirty::settings(), cx);
                                    });
                                }
                                this.invalidate_each(Dirty::settings(), cx);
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
            body = body.child(picker::render_picker(app, p, cx));
        }
    }
    section_card(t(loc, "au.section"), vec![body.into_any_element()], p)
}

#[cfg(test)]
mod tests {
    use orbis_types::{AuChainConfig, AuSlotConfig};

    /// Two quick "add plugin" clicks: each edit starts from the chain the previous one left in the session (applied
    /// before the engine answers), so the second never reuses the first's slot id.
    #[test]
    fn double_au_edit_builds_on_the_first() {
        let mut session = AuChainConfig::default();
        for _ in 0..2 {
            let mut chain = session.clone();
            let slot_id = chain.fresh_slot_id();
            chain.slots.push(AuSlotConfig { slot_id, ..Default::default() });
            session = chain.sanitized();
        }
        assert_eq!(session.slots.len(), 2);
        assert_ne!(session.slots[0].slot_id, session.slots[1].slot_id);
    }
}
