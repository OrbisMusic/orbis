use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*,
};

pub fn render_tag_editor_body(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> (String, AnyElement) {
    let loc = app.session.locale;
    let Some(ref ed) = app.engine_ui.tag_editor else {
        return (t(loc, "tags.modal_title").into(), div().into_any_element());
    };
    let fields = [
        (0u8, t(loc, "tags.field_title"), ed.title.clone()),
        (1u8, t(loc, "tags.field_artist"), ed.artist.clone()),
        (2u8, t(loc, "tags.field_album"), ed.album.clone()),
        (3u8, t(loc, "tags.field_genre"), ed.genre.clone()),
    ];
    let inputs: Vec<AnyElement> = fields
        .into_iter()
        .map(|(idx, label, val)| {
            let active = ed.active_field == idx;
            div()
                .id(("tag-field", usize::from(idx)))
                .w_full()
                .flex()
                .flex_col()
                .gap(p.px(4.0))
                .cursor_pointer()
                .child(
                    div()
                        .text_size(p.text(11.2))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if active { p.accent } else { p.subtle })
                        .child(label),
                )
                .child(
                    div()
                        .w_full()
                        .px(p.px(12.0))
                        .py(p.px(9.0))
                        .rounded(p.r(8.0))
                        .bg(p.canvas)
                        .border(p.bw())
                        .border_color(if active { p.accent } else { p.edge })
                        .text_size(p.text(13.2))
                        .text_color(p.ink)
                        .child(if val.is_empty() { " ".into() } else { val }),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(ref mut st) = this.engine_ui.tag_editor {
                        st.active_field = idx;
                    }
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect();

    let diff_rows: Vec<AnyElement> = ed
        .preview_diffs
        .iter()
        .enumerate()
        .map(|(i, d)| {
            div()
                .id(("tag-diff", i))
                .w_full()
                .px(p.px(10.0))
                .py(p.px(6.0))
                .rounded(p.r(7.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.edge)
                .flex()
                .items_center()
                .justify_between()
                .gap(p.px(8.0))
                .child(
                    div()
                        .text_size(p.text(11.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.accent)
                        .child(d.field.to_uppercase()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .text_size(p.text(12.0))
                        .text_color(p.ink)
                        .truncate()
                        .child(format!("{} -> {}", d.before, d.after)),
                )
                .into_any_element()
        })
        .collect();

    let body = div()
        .flex()
        .flex_col()
        .gap(p.px(12.0))
        .children(inputs)
        .when_some(ed.error.clone(), |el, err| {
            el.child(
                div()
                    .px(p.px(10.0))
                    .py(p.px(7.0))
                    .rounded(p.r(7.0))
                    .bg(p.active_bg)
                    .text_size(p.text(12.0))
                    .text_color(p.accent)
                    .child(err),
            )
        })
        .when(!diff_rows.is_empty(), |el| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(p.px(6.0))
                    .child(
                        div()
                            .text_size(p.text(11.2))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.muted)
                            .child(t(loc, "tags.diff_heading")),
                    )
                    .children(diff_rows),
            )
        })
        .child(
            div()
                .mt(p.px(4.0))
                .flex()
                .items_center()
                .justify_end()
                .gap(p.px(10.0))
                .child(
                    div()
                        .id("tag-preview-btn")
                        .h(p.px(34.0))
                        .px(p.px(14.0))
                        .rounded(p.r(999.0))
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .text_size(p.text(12.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.ink)
                        .child(t(loc, "tags.preview_btn"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.preview_tag_edits();
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("tag-apply-btn")
                        .h(p.px(34.0))
                        .px(p.px(16.0))
                        .rounded(p.r(999.0))
                        .bg(p.primary_btn)
                        .text_color(p.primary_ink)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.9))
                        .text_size(p.text(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(t(loc, "tags.apply_btn"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.apply_tag_edits();
                            cx.notify();
                        })),
                ),
        )
        .into_any_element();
    (t(loc, "tags.modal_title").into(), body)
}
