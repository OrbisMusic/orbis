use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div};
use orbis_types::{AuPluginInfo, AuSlotConfig};

pub(super) fn render_picker(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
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
                        this.edit_au_chain(|c| {
                            let slot_id = c.fresh_slot_id();
                            // Adding the first plugin is an explicit request to hear it.
                            if c.slots.is_empty() {
                                c.enabled = true;
                            }
                            c.slots.push(AuSlotConfig { slot_id, plugin: pl.id, name: pl.name, manufacturer: pl.manufacturer, ..Default::default() });
                        });
                        this.invalidate_each(Dirty::settings(), cx);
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
