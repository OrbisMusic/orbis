mod inline;

pub use inline::{InlineStyle, ParsedInline, parse_inline_markdown};

use crate::theme::Palette;
use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, Styled, div};
use inline::{render_inline, split_ordered_item};

pub fn render_markdown(md: &str, p: Palette) -> AnyElement {
    let mut blocks: Vec<AnyElement> = Vec::new();
    let mut in_code = false;
    let mut code_lines: Vec<&str> = Vec::new();

    for raw_line in md.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("```") {
            if in_code {
                blocks.push(render_code_block(&code_lines.join("\n"), p));
                code_lines.clear();
            }
            in_code = !in_code;
            continue;
        }
        if in_code {
            code_lines.push(raw_line);
            continue;
        }
        if trimmed.is_empty() {
            continue;
        }
        if let Some(h) = trimmed
            .strip_prefix("### ")
            .or_else(|| trimmed.strip_prefix("## "))
            .or_else(|| trimmed.strip_prefix("# "))
        {
            let size = if trimmed.starts_with("# ") {
                14.0
            } else {
                12.8
            };
            blocks.push(
                div()
                    .mt(p.px(4.0))
                    .text_size(p.text(size))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.ink)
                    .child(render_inline(h.trim(), p))
                    .into_any_element(),
            );
        } else if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            blocks.push(
                div()
                    .pl(p.px(4.0))
                    .flex()
                    .items_start()
                    .gap(p.px(7.0))
                    .child(
                        div()
                            .text_size(p.text(12.2))
                            .text_color(p.accent)
                            .flex_shrink_0()
                            .child("•"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(p.px(0.0))
                            .text_size(p.text(12.2))
                            .line_height(p.text(18.0))
                            .text_color(p.ink)
                            .child(render_inline(item.trim(), p)),
                    )
                    .into_any_element(),
            );
        } else if let Some((num, item)) = split_ordered_item(trimmed) {
            blocks.push(
                div()
                    .pl(p.px(2.0))
                    .flex()
                    .items_start()
                    .gap(p.px(6.0))
                    .child(
                        div()
                            .text_size(p.text(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.accent)
                            .flex_shrink_0()
                            .child(num.to_string()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(p.px(0.0))
                            .text_size(p.text(12.2))
                            .line_height(p.text(18.0))
                            .text_color(p.ink)
                            .child(render_inline(item, p)),
                    )
                    .into_any_element(),
            );
        } else {
            blocks.push(
                div()
                    .w_full()
                    .text_size(p.text(12.2))
                    .line_height(p.text(18.0))
                    .text_color(p.ink)
                    .child(render_inline(trimmed, p))
                    .into_any_element(),
            );
        }
    }
    if !code_lines.is_empty() {
        blocks.push(render_code_block(&code_lines.join("\n"), p));
    }

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(p.px(5.0))
        .children(blocks)
        .into_any_element()
}

fn render_code_block(code: &str, p: Palette) -> AnyElement {
    div()
        .w_full()
        .px(p.px(10.0))
        .py(p.px(8.0))
        .rounded(p.r(7.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(p.edge)
        .text_size(p.text(11.4))
        .line_height(p.text(16.5))
        .text_color(p.subtle)
        .child(code.to_string())
        .into_any_element()
}
