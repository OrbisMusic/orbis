use super::eval::fill_from_preset;
use super::logic::{ICONS, PRESETS, SORTS, SWATCHES, mentions_last_played, preset_rules, sort_key};
use super::rules_ui::render_rules_section;
use super::widgets::{Pick, divider, edit, input, section_label, select};
use super::{Focus, SmartEditor, icon, smart_tile, swatch};
use crate::assets::icon_svg;
use crate::history::state::now_unix_secs;
use crate::i18n::{t, tf};
use crate::library_view::after_render;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString, StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder, rgb,
};
use std::rc::Rc;

pub fn render_smart_body(app: &OrbisApp, ed: &SmartEditor, p: Palette, cx: &mut Context<'_, OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    // The catalog counts the matches; the last answer stays shown while a new one is read.
    let (root, now) = (ed.rules.root.clone(), now_unix_secs());
    let last = if mentions_last_played(&root) { app.smart_last_played() } else { Vec::new() };
    after_render(cx, move |pages, cx| pages.want_smart_matches(&root, || last, now, cx));
    let n_match = app.pages.smart_matches().unwrap_or(0);
    let rules = &ed.rules;

    let swatches = (0..SWATCHES.len() as u8)
        .map(|i| {
            let on = rules.color == i;
            div()
                .id(SharedString::from(format!("smart-c-{i}")))
                .size(p.px(24.0))
                .rounded(p.r(999.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(on, |el| el.border_2().border_color(rgb(swatch(i))))
                .child(div().size(p.px(if on { 16.0 } else { 20.0 })).rounded(p.r(999.0)).bg(rgb(swatch(i))))
                .on_click(edit(move |ed| ed.rules.color = i, cx))
        })
        .collect::<Vec<_>>();
    let icons = (0..ICONS.len() as u8)
        .map(|i| {
            let on = rules.icon == i;
            div()
                .id(SharedString::from(format!("smart-i-{i}")))
                .size(p.px(28.0))
                .rounded(p.r(7.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(on, |el| el.bg(p.active_glass))
                .hover(|s| s.bg(p.active_glass))
                .child(icon_svg(icon(i), 14.0 * p.m.zoom, if on { p.ink } else { p.subtle }))
                .on_click(edit(move |ed| ed.rules.icon = i, cx))
        })
        .collect::<Vec<_>>();
    let presets = PRESETS
        .iter()
        .map(|&(id, key, ico, color)| {
            let ranked = matches!(id, "fav_styles" | "fav_artists");
            let label = t(loc, key);
            div()
                .id(SharedString::from(format!("smart-p-{id}")))
                .h(p.px(30.0))
                .px(p.px(10.0))
                .rounded(p.r(7.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(icon_svg(icon(ico), 12.5 * p.m.zoom, rgb(swatch(color))))
                .child(div().text_size(p.text(12.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(label))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    if ranked {
                        this.apply_ranked_preset(id, label.to_string());
                    } else if let Some(ed) = this.smart_editor_mut() {
                        fill_from_preset(ed, preset_rules(id, &[]), label);
                    }
                    this.invalidate(crate::region_views::Dirty::Layer(crate::render_counters::LayerKind::Modal), cx);
                }))
        })
        .collect::<Vec<_>>();

    let sort_opts = SORTS
        .iter()
        .map(|&s| {
            let pick: Pick = Rc::new(move |ed| ed.rules.sort = s);
            (t(loc, sort_key(s)), s == rules.sort, pick)
        })
        .collect();
    let pill = |id: &'static str| {
        div()
            .id(id)
            .h(p.px(34.0))
            .px(p.px(16.0))
            .rounded(p.r(8.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(p.text(12.8))
    };
    let editing = ed.key.is_some();

    let body = div()
        .id("smart-editor")
        .flex()
        .flex_col()
        .gap(p.px(16.0))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                if let Some(ed) = this.smart_editor_mut()
                    && ed.open_select.take().is_some()
                {
                    this.invalidate(crate::region_views::Dirty::Layer(crate::render_counters::LayerKind::Modal), cx);
                }
            }),
        )
        .child(
            div().flex().items_center().gap(p.px(10.0)).child(smart_tile(rules, 40.0, p)).child(
                input("smart-name".into(), &ed.name, t(loc, "smart.name_placeholder"), ed.focus == Focus::Name, Focus::Name, 40.0, p, cx)
                    .flex_1()
                    .text_size(p.text(14.0)),
            ),
        )
        .child(div().flex().flex_wrap().items_center().gap(p.px(4.0)).children(swatches))
        .child(div().flex().flex_wrap().items_center().gap(p.px(4.0)).children(icons))
        .child(divider(p))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(10.0))
                .child(section_label(t(loc, "smart.presets"), p))
                .child(div().flex().flex_wrap().gap(p.px(8.0)).children(presets)),
        )
        .child(divider(p))
        .child(render_rules_section(ed, loc, p, cx))
        .child(divider(p))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(10.0))
                        .text_size(p.text(12.8))
                        .text_color(p.subtle)
                        .child(t(loc, "smart.limit_to"))
                        .child(input("smart-limit".into(), &ed.limit, "—", ed.focus == Focus::Limit, Focus::Limit, 32.0, p, cx).w(p.px(80.0)))
                        .child(t(loc, "smart.sorted_by"))
                        .child(select("smart-sort".into(), t(loc, sort_key(rules.sort)), Some(170.0), sort_opts, ed, p, cx)),
                )
                .child(div().text_size(p.text(11.4)).text_color(p.muted).child(t(loc, "smart.limit_hint"))),
        )
        .child(divider(p))
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .child(div().flex_1().text_size(p.text(12.8)).text_color(p.subtle).child(tf(loc, "smart.n_match", &[("n", &n_match.to_string())])))
                .child(pill("smart-cancel").text_color(p.ink).hover(|s| s.bg(p.active_bg)).child(t(loc, "common.cancel")).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.close_modal();
                        this.invalidate_each(crate::region_views::Dirty::modal(), cx);
                    },
                )))
                .child(
                    pill("smart-save")
                        .bg(p.primary_btn)
                        .text_color(p.primary_ink)
                        .hover(|s| s.opacity(0.9))
                        .child(t(loc, if editing { "settings.ai_save" } else { "smart.create" }))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.save_smart_playlist();
                            this.invalidate_each([crate::region_views::Dirty::Library, crate::region_views::Dirty::Nav], cx);
                        })),
                ),
        )
        .into_any_element();
    (t(loc, "smart.title").into(), body)
}
