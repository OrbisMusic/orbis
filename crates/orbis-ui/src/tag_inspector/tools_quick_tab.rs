use super::InspectorFocus;
use super::tools_tab::{pill_btn, text_box, toggle_row};
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};
use orbis_types::CaseMode;

pub(super) fn render_quick_actions(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let st = &app.engine_ui.tag_inspector;
    let loc = app.session.locale;
    let ts = &st.tools;
    div()
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(div().text_size(p.text(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.subtle).child(t(loc, "tags.tool_groups")))
        .children(ts.groups.iter().enumerate().map(|(i, g)| {
            let (gid, gid_del) = (g.id.clone(), g.id.clone());
            let on = ts.selected_group_ids.contains(&gid);
            div()
                .id(("tool-grp", i))
                .px(p.px(10.0))
                .py(p.px(7.0))
                .rounded(p.r(7.0))
                .bg(if on { p.active_glass } else { p.canvas })
                .border(p.bw())
                .border_color(if on { p.accent } else { p.edge })
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .cursor_pointer()
                .child(icon_svg(if on { "check-square" } else { "square" }, 13.0 * p.m.zoom, if on { p.accent } else { p.muted }))
                .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.0)).text_color(p.ink).truncate().child(g.name.clone()))
                .when(!g.builtin, |el| {
                    el.child(div().id(("tool-grp-del", i)).p(p.px(3.0)).cursor_pointer().child(icon_svg("trash-2", 12.0 * p.m.zoom, p.muted)).on_click(
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.delete_action_group(gid_del.clone(), cx);
                        }),
                    ))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    let sel = &mut this.engine_ui.tag_inspector.tools.selected_group_ids;
                    if !sel.remove(&gid) {
                        sel.insert(gid.clone());
                    }
                    this.engine_ui.tag_inspector.preview = None;
                    this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
                }))
        }))
        .child(toggle_row("tool-cp1258", t(loc, "tags.tool_fix_cp1258"), ts.fix_cp1258, p).on_click(cx.listener(|this, _, _, cx| {
            this.engine_ui.tag_inspector.tools.fix_cp1258 = !this.engine_ui.tag_inspector.tools.fix_cp1258;
            this.engine_ui.tag_inspector.preview = None;
            this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
        })))
        .child(toggle_row("tool-trim", t(loc, "tags.tool_trim"), ts.trim_spaces, p).on_click(cx.listener(|this, _, _, cx| {
            this.engine_ui.tag_inspector.tools.trim_spaces = !this.engine_ui.tag_inspector.tools.trim_spaces;
            this.engine_ui.tag_inspector.preview = None;
            this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
        })))
        .child(toggle_row("tool-strip", t(loc, "tags.tool_strip_prefix"), ts.strip_prefix, p).on_click(cx.listener(|this, _, _, cx| {
            this.engine_ui.tag_inspector.tools.strip_prefix = !this.engine_ui.tag_inspector.tools.strip_prefix;
            this.engine_ui.tag_inspector.preview = None;
            this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
        })))
        .child(
            div().flex().flex_wrap().gap(p.px(5.0)).children(
                [
                    (None, "Case: Off"),
                    (Some(CaseMode::TitleCase), "Title Case"),
                    (Some(CaseMode::SentenceCase), "Sentence"),
                    (Some(CaseMode::Upper), "UPPER"),
                    (Some(CaseMode::Lower), "lower"),
                ]
                .into_iter()
                .enumerate()
                .map(|(i, (cm, lbl))| {
                    pill_btn(("tool-cm", i), lbl, ts.case_mode == cm, p).on_click(cx.listener(move |this, _, _, cx| {
                        this.engine_ui.tag_inspector.tools.case_mode = cm;
                        this.engine_ui.tag_inspector.preview = None;
                        this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
                    }))
                }),
            ),
        )
        .child(
            div()
                .flex()
                .gap(p.px(6.0))
                .child(div().flex_1().child(text_box(
                    "tool-rep-from",
                    &ts.replace_from,
                    t(loc, "tags.tool_replace_from"),
                    st.focus == Some(InspectorFocus::ToolReplaceFrom),
                    InspectorFocus::ToolReplaceFrom,
                    p,
                    cx,
                )))
                .child(div().flex_1().child(text_box(
                    "tool-rep-to",
                    &ts.replace_to,
                    t(loc, "tags.tool_replace_to"),
                    st.focus == Some(InspectorFocus::ToolReplaceTo),
                    InspectorFocus::ToolReplaceTo,
                    p,
                    cx,
                ))),
        )
        .child(
            div()
                .id("tool-save-grp")
                .h(p.px(28.0))
                .px(p.px(10.0))
                .rounded(p.r(7.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .items_center()
                .justify_center()
                .gap(p.px(6.0))
                .cursor_pointer()
                .hover(|s| s.bg(p.active_glass))
                .child(icon_svg("save", 12.0 * p.m.zoom, p.accent))
                .child(div().text_size(p.text(11.4)).text_color(p.ink).child(t(loc, "tags.tool_save_preset")))
                .on_click(cx.listener(|this, _, _, cx| this.save_quick_action_group(cx))),
        )
        .into_any_element()
}
