use super::InspectorFocus;
use super::tools_quick_tab::render_quick_actions;
use super::tools_state::ToolsMode;
use crate::assets::icon_svg;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, prelude::*};

const FN_PRESETS: &[&str] = &["%track% - %title%", "%track%. %title%", "%artist% - %title%", "%albumartist%/%album%/%track% %title%"];

pub fn render_tools_tab(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let st = &app.engine_ui.tag_inspector;
    let loc = app.session.locale;
    let mode_btn = |id: &'static str, lbl: &'static str, m: ToolsMode| {
        let on = st.tools.mode == m;
        div()
            .id(id)
            .flex_1()
            .h(p.px(28.0))
            .rounded(p.r(7.0))
            .bg(if on { p.active_glass } else { p.canvas })
            .border(p.bw())
            .border_color(if on { p.accent } else { p.edge })
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_size(p.text(11.3))
            .font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
            .text_color(if on { p.accent } else { p.subtle })
            .child(lbl)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.engine_ui.tag_inspector.tools.mode = m;
                this.engine_ui.tag_inspector.focus = None;
                this.engine_ui.tag_inspector.preview = None;
                this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
            }))
    };

    let body = match st.tools.mode {
        ToolsMode::FilenameToTag => render_filename_to_tag(app, p, cx),
        ToolsMode::AutoNumber => render_auto_number(app, p, cx),
        ToolsMode::QuickActions => render_quick_actions(app, p, cx),
    };

    div()
        .flex()
        .flex_col()
        .gap(p.px(12.0))
        .child(
            div()
                .flex()
                .gap(p.px(6.0))
                .child(mode_btn("tool-m-fn", t(loc, "tags.tool_fn_tag"), ToolsMode::FilenameToTag))
                .child(mode_btn("tool-m-num", t(loc, "tags.tool_autonum"), ToolsMode::AutoNumber))
                .child(mode_btn("tool-m-act", t(loc, "tags.tool_actions"), ToolsMode::QuickActions)),
        )
        .child(body)
        .into_any_element()
}

fn render_filename_to_tag(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let st = &app.engine_ui.tag_inspector;
    let loc = app.session.locale;
    let active = st.focus == Some(InspectorFocus::ToolPattern);
    let samples = st.summary.as_ref().map(|s| st.tools.preview_filename_samples(&s.sample_files)).unwrap_or_default();

    div()
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(div().text_size(p.text(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.subtle).child(t(loc, "tags.tool_pattern_lbl")))
        .child(text_box("tool-pat", &st.tools.pattern, "%track% - %title%", active, InspectorFocus::ToolPattern, p, cx))
        .child(
            div().flex().flex_wrap().gap(p.px(5.0)).children(FN_PRESETS.iter().enumerate().map(|(i, pat)| {
                let pat_s = (*pat).to_string();
                div()
                    .id(("fn-pre", i))
                    .px(p.px(8.0))
                    .py(p.px(4.0))
                    .rounded(p.r(999.0))
                    .bg(p.canvas)
                    .border(p.bw())
                    .border_color(if st.tools.pattern == *pat { p.accent } else { p.edge })
                    .cursor_pointer()
                    .text_size(p.text(10.8))
                    .text_color(p.subtle)
                    .child(*pat)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.engine_ui.tag_inspector.tools.pattern = pat_s.clone();
                        this.engine_ui.tag_inspector.preview = None;
                        this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
                    }))
            })),
        )
        .when(!samples.is_empty(), |el| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(p.px(5.0))
                    .child(div().text_size(p.text(10.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "tags.tool_sample_preview")))
                    .children(samples.into_iter().enumerate().map(|(i, (fname, out))| {
                        div()
                            .id(("fn-smp", i))
                            .p(p.px(8.0))
                            .rounded(p.r(6.0))
                            .bg(p.canvas)
                            .border(p.bw())
                            .border_color(p.edge)
                            .flex()
                            .flex_col()
                            .gap(p.px(2.0))
                            .child(div().text_size(p.text(11.0)).text_color(p.muted).truncate().child(fname))
                            .child(div().text_size(p.text(11.6)).text_color(p.ink).truncate().child(out))
                    })),
            )
        })
        .into_any_element()
}

fn render_auto_number(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let st = &app.engine_ui.tag_inspector;
    let loc = app.session.locale;
    let active = st.focus == Some(InspectorFocus::ToolSeqStart);
    div()
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(div().text_size(p.text(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.subtle).child(t(loc, "tags.tool_start_at")))
        .child(text_box("tool-seq-start", &st.tools.start_str, "1", active, InspectorFocus::ToolSeqStart, p, cx))
        .child(div().text_size(p.text(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.subtle).child(t(loc, "tags.tool_padding")))
        .child(div().flex().gap(p.px(6.0)).children([(1_u8, "1, 2…"), (2, "01, 02…"), (3, "001, 002…")].into_iter().map(|(w, lbl)| {
            let on = st.tools.pad_width == w;
            pill_btn(("tool-pad", w as usize), lbl, on, p).on_click(cx.listener(move |this, _, _, cx| {
                this.engine_ui.tag_inspector.tools.pad_width = w;
                this.engine_ui.tag_inspector.preview = None;
                this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
            }))
        })))
        .child(toggle_row("tool-reset-disc", t(loc, "tags.tool_reset_disc"), st.tools.reset_per_disc, p).on_click(cx.listener(|this, _, _, cx| {
            this.engine_ui.tag_inspector.tools.reset_per_disc = !this.engine_ui.tag_inspector.tools.reset_per_disc;
            this.engine_ui.tag_inspector.preview = None;
            this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
        })))
        .child(toggle_row("tool-write-tot", t(loc, "tags.tool_write_total"), st.tools.write_total, p).on_click(cx.listener(|this, _, _, cx| {
            this.engine_ui.tag_inspector.tools.write_total = !this.engine_ui.tag_inspector.tools.write_total;
            this.engine_ui.tag_inspector.preview = None;
            this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
        })))
        .into_any_element()
}

pub(super) fn text_box(id: &'static str, val: &str, hint: &'static str, active: bool, focus: InspectorFocus, p: Palette, cx: &mut Context<'_, OrbisApp>) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .min_h(p.px(30.0))
        .px(p.px(9.0))
        .py(p.px(5.0))
        .rounded(p.r(7.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(if active { p.accent } else { p.edge })
        .flex()
        .items_center()
        .text_size(p.text(12.0))
        .cursor_pointer()
        .child(crate::text_field::field_text(val, hint, active, 13.0, p))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.engine_ui.tag_inspector.focus = Some(focus.clone());
            this.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
        }))
}

pub(super) fn pill_btn(id: (&'static str, usize), label: &'static str, active: bool, p: Palette) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .px(p.px(9.0))
        .py(p.px(4.0))
        .rounded(p.r(999.0))
        .bg(if active { p.active_glass } else { p.canvas })
        .border(p.bw())
        .border_color(if active { p.accent } else { p.edge })
        .cursor_pointer()
        .text_size(p.text(11.0))
        .text_color(if active { p.accent } else { p.subtle })
        .child(label)
}

pub(super) fn toggle_row(id: &'static str, label: &'static str, on: bool, p: Palette) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(p.px(8.0))
        .cursor_pointer()
        .py(p.px(2.0))
        .child(icon_svg(if on { "check-square" } else { "square" }, 13.0 * p.m.zoom, if on { p.accent } else { p.muted }))
        .child(div().text_size(p.text(12.0)).text_color(p.ink).child(label))
}
