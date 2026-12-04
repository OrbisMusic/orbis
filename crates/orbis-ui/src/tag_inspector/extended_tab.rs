use super::{FieldBufState, InspectorFocus};
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};

pub(super) fn render_extended_tab(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let st = &app.engine_ui.tag_inspector;
    let loc = app.session.locale;
    let key_active = st.focus == Some(InspectorFocus::NewExtKey);
    let val_active = st.focus == Some(InspectorFocus::NewExtVal);
    let can_add = !st.ext.new_key.trim().is_empty();

    let add_bar = div()
        .p(p.px(10.0))
        .rounded(p.r(8.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_col()
        .gap(p.px(8.0))
        .child(div().text_size(p.text(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.subtle).child(t(loc, "tags.ext_add_heading")))
        .child(
            div()
                .flex()
                .gap(p.px(6.0))
                .child(
                    div()
                        .id("ext-new-k")
                        .w(p.px(120.0))
                        .min_h(p.px(30.0))
                        .px(p.px(8.0))
                        .rounded(p.r(6.0))
                        .bg(p.modal)
                        .border(p.bw())
                        .border_color(if key_active { p.accent } else { p.edge })
                        .flex()
                        .items_center()
                        .text_size(p.text(12.0))
                        .cursor_pointer()
                        .child(crate::text_field::field_text(&st.ext.new_key, t(loc, "tags.ext_key_hint"), key_active, 13.0, p))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.engine_ui.tag_inspector.focus = Some(InspectorFocus::NewExtKey);
                            this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
                        })),
                )
                .child(
                    div()
                        .id("ext-new-v")
                        .flex_1()
                        .min_w(p.px(0.0))
                        .min_h(p.px(30.0))
                        .px(p.px(8.0))
                        .rounded(p.r(6.0))
                        .bg(p.modal)
                        .border(p.bw())
                        .border_color(if val_active { p.accent } else { p.edge })
                        .flex()
                        .items_center()
                        .text_size(p.text(12.0))
                        .cursor_pointer()
                        .child(crate::text_field::field_text(&st.ext.new_val, t(loc, "tags.ext_val_hint"), val_active, 13.0, p))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.engine_ui.tag_inspector.focus = Some(InspectorFocus::NewExtVal);
                            this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
                        })),
                )
                .child(
                    div()
                        .id("ext-add-btn")
                        .h(p.px(30.0))
                        .px(p.px(10.0))
                        .rounded(p.r(6.0))
                        .bg(p.primary_btn)
                        .text_color(p.primary_ink)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .when(!can_add, |d| d.opacity(0.45))
                        .text_size(p.text(11.6))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(icon_svg("plus", 13.0 * p.m.zoom, p.primary_ink))
                        .on_click(cx.listener(|this, _, _, cx| this.commit_new_ext_field(cx))),
                ),
        );

    let rows: Vec<AnyElement> = st
        .ext
        .edits
        .iter()
        .enumerate()
        .map(|(idx, (key, buf))| {
            let active = matches!(&st.focus, Some(InspectorFocus::Ext(cur)) if cur == key);
            let cleared = matches!(buf, FieldBufState::Cleared);
            let mixed = matches!(buf, FieldBufState::Unmodified(orbis_types::AggregatedValue::Mixed { .. }));
            let placeholder = if cleared {
                t(loc, "tags.cleared_hint")
            } else if mixed {
                t(loc, "tags.keep_mixed")
            } else {
                ""
            };
            let (k_focus, k_clear) = (key.clone(), key.clone());
            div()
                .id(("tag-ext-row", idx))
                .flex()
                .flex_col()
                .gap(p.px(3.0))
                .child(div().text_size(p.text(10.6)).font_weight(FontWeight::SEMIBOLD).text_color(if active { p.accent } else { p.subtle }).child(key.clone()))
                .child(
                    div()
                        .id(("tag-ext-box", idx))
                        .min_h(p.px(30.0))
                        .px(p.px(10.0))
                        .py(p.px(5.0))
                        .rounded(p.r(7.0))
                        .bg(p.canvas)
                        .border(p.bw())
                        .border_color(if active { p.accent } else { p.edge })
                        .flex()
                        .items_center()
                        .gap(p.px(6.0))
                        .cursor_pointer()
                        .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.2)).child(crate::text_field::field_text(
                            buf.display_value(),
                            placeholder,
                            active,
                            13.5,
                            p,
                        )))
                        .when(!cleared, |el| {
                            el.child(
                                div()
                                    .id(("tag-ext-clr", idx))
                                    .size(p.px(18.0))
                                    .rounded(p.r(999.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .hover(|s| s.bg(p.active_glass))
                                    .child(icon_svg("x", 11.0 * p.m.zoom, p.muted))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.engine_ui.tag_inspector.ext.edits.insert(k_clear.clone(), FieldBufState::Cleared);
                                        this.engine_ui.tag_inspector.preview = None;
                                        this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
                                    })),
                            )
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.engine_ui.tag_inspector.focus = Some(InspectorFocus::Ext(k_focus.clone()));
                            this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
                        })),
                )
                .into_any_element()
        })
        .collect();

    div()
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(add_bar)
        .when(rows.is_empty(), |el| el.child(div().py(p.px(12.0)).text_size(p.text(12.0)).text_color(p.muted).child(t(loc, "tags.ext_empty"))))
        .children(rows)
        .when_some(st.error.clone(), |el, err| {
            el.child(div().px(p.px(10.0)).py(p.px(7.0)).rounded(p.r(7.0)).bg(p.active_bg).text_size(p.text(11.8)).text_color(p.accent).child(err))
        })
        .into_any_element()
}
