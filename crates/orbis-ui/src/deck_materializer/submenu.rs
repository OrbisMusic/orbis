use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*,
};

impl OrbisApp {
    pub fn clone_active_deck_personal(&mut self) {
        let Some(ref store) = self.engine_ui.deck_store else {
            return;
        };
        let base_slug = format!(
            "{}-custom",
            self.active_deck_id.trim_start_matches("personal/")
        );
        let layout = self.engine_ui.deck_bundle.layout.clone_personal(&base_slug);
        let theme = self.engine_ui.deck_bundle.theme.clone();
        let js = self.engine_ui.deck_bundle.widget_js.as_deref();
        match store.save_personal(&base_slug, layout, theme, js) {
            Ok(id) => self.switch_deck(&id),
            Err(e) => {
                let err = e.to_string();
                self.toast_error(tf(
                    self.session.locale,
                    "toast.deck_clone_failed",
                    &[("err", &err)],
                ));
            }
        }
    }
}

pub fn render_deck_submenu(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Vec<AnyElement> {
    let loc = app.session.locale;
    let ids = app
        .engine_ui
        .deck_store
        .as_ref()
        .map(|s| s.list_ids())
        .unwrap_or_else(|| {
            vec![
                "studio-reference".into(),
                "analog-vu-rack".into(),
                "compact-bar".into(),
                "retro-rack".into(),
            ]
        });
    let mut rows: Vec<AnyElement> = ids
        .into_iter()
        .enumerate()
        .map(|(i, id)| {
            let active = app.active_deck_id == id;
            let id_click = id.clone();
            div()
                .id(("sub-deck", i))
                .w_full()
                .px(p.px(10.0))
                .py(p.px(8.0))
                .rounded(p.r(8.0))
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .cursor_pointer()
                .when(active, |el| el.bg(p.active_glass))
                .hover(|s| s.bg(p.active_glass))
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .text_size(p.text(12.8))
                        .text_color(if active { p.accent } else { p.ink })
                        .truncate()
                        .child(id),
                )
                .when(active, |el| {
                    el.child(icon_svg("check", 13.5 * p.m.zoom, p.accent))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.switch_deck(&id_click);
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect();
    rows.push(
        div()
            .h(p.px(1.0))
            .my(p.px(4.0))
            .bg(p.edge)
            .into_any_element(),
    );
    rows.push(
        div()
            .id("sub-deck-clone")
            .w_full()
            .px(p.px(10.0))
            .py(p.px(8.0))
            .rounded(p.r(8.0))
            .flex()
            .items_center()
            .gap(p.px(10.0))
            .cursor_pointer()
            .hover(|s| s.bg(p.active_glass))
            .child(icon_svg("plus", 14.0 * p.m.zoom, p.accent))
            .child(
                div()
                    .text_size(p.text(12.6))
                    .text_color(p.ink)
                    .child(t(loc, "deck.clone_personal")),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                this.clone_active_deck_personal();
                cx.notify();
            }))
            .into_any_element(),
    );
    rows
}
