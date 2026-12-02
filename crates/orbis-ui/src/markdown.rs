use crate::theme::Palette;
use gpui::{AnyElement, FontStyle, FontWeight, HighlightStyle, IntoElement, ParentElement, Styled, StyledText, div};
use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InlineStyle {
    Bold,
    Italic,
    Code,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedInline {
    pub text: String,
    pub spans: Vec<(Range<usize>, InlineStyle)>,
}

/// Parses inline Markdown (`**bold**`, `*italic*`, `` `code` ``) into plain UTF-8 text
/// plus sorted, non-overlapping byte-offset ranges safe for `gpui::StyledText::with_highlights`.
pub fn parse_inline_markdown(input: &str) -> ParsedInline {
    let (mut out, mut spans) = (String::with_capacity(input.len()), Vec::new());
    let mut rest = input;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("```") {
            out.push_str("```");
            rest = after;
        } else if let Some(after) = rest.strip_prefix('`')
            && let Some(end) = after.find('`')
            && end > 0
        {
            let start = out.len();
            out.push_str(&after[..end]);
            spans.push((start..out.len(), InlineStyle::Code));
            rest = &after[end + 1..];
        } else if let Some(after) = rest.strip_prefix("**")
            && let Some(end) = after.find("**")
            && end > 0
        {
            let start = out.len();
            out.push_str(&after[..end]);
            spans.push((start..out.len(), InlineStyle::Bold));
            rest = &after[end + 2..];
        } else if let Some(after) = rest.strip_prefix('*')
            && !after.starts_with('*')
            && !after.starts_with(' ')
            && let Some(end) = after.find('*')
            && end > 0
            && !after[..end].ends_with(' ')
        {
            let start = out.len();
            out.push_str(&after[..end]);
            spans.push((start..out.len(), InlineStyle::Italic));
            rest = &after[end + 1..];
        } else if let Some(ch) = rest.chars().next() {
            out.push(ch);
            rest = &rest[ch.len_utf8()..];
        }
    }
    ParsedInline { text: out, spans }
}

fn render_inline(raw: &str, p: Palette) -> StyledText {
    let parsed = parse_inline_markdown(raw);
    let highlights: Vec<(Range<usize>, HighlightStyle)> = parsed
        .spans
        .into_iter()
        .map(|(range, style)| {
            let hs = match style {
                InlineStyle::Bold => HighlightStyle { font_weight: Some(FontWeight::SEMIBOLD), color: Some(p.ink.into()), ..Default::default() },
                InlineStyle::Italic => HighlightStyle { font_style: Some(FontStyle::Italic), color: Some(p.subtle.into()), ..Default::default() },
                InlineStyle::Code => HighlightStyle { color: Some(p.accent.into()), background_color: Some(p.badge_bg.into()), ..Default::default() },
            };
            (range, hs)
        })
        .collect();
    StyledText::new(parsed.text).with_highlights(highlights)
}

fn split_ordered_item(line: &str) -> Option<(&str, &str)> {
    let dot = line.find(". ")?;
    if dot == 0 || dot > 3 || !line[..dot].bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((&line[..=dot], line[dot + 2..].trim_start()))
}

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
        if let Some(h) = trimmed.strip_prefix("### ").or_else(|| trimmed.strip_prefix("## ")).or_else(|| trimmed.strip_prefix("# ")) {
            let size = if trimmed.starts_with("# ") { 14.0 } else { 12.8 };
            blocks.push(
                div()
                    .mt(p.px(4.0))
                    .text_size(p.text(size))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.ink)
                    .child(render_inline(h.trim(), p))
                    .into_any_element(),
            );
        } else if let Some(item) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            blocks.push(
                div()
                    .pl(p.px(4.0))
                    .flex()
                    .items_start()
                    .gap(p.px(7.0))
                    .child(div().text_size(p.text(12.2)).text_color(p.accent).flex_shrink_0().child("•"))
                    .child(
                        div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.2)).line_height(p.px(18.0)).text_color(p.ink).child(render_inline(item.trim(), p)),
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
                    .child(div().text_size(p.text(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).flex_shrink_0().child(num.to_string()))
                    .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.2)).line_height(p.px(18.0)).text_color(p.ink).child(render_inline(item, p)))
                    .into_any_element(),
            );
        } else {
            blocks.push(div().w_full().text_size(p.text(12.2)).line_height(p.px(18.0)).text_color(p.ink).child(render_inline(trimmed, p)).into_any_element());
        }
    }
    if !code_lines.is_empty() {
        blocks.push(render_code_block(&code_lines.join("\n"), p));
    }

    div().w_full().flex().flex_col().gap(p.px(5.0)).children(blocks).into_any_element()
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
        .line_height(p.px(16.5))
        .text_color(p.subtle)
        .child(code.to_string())
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bold_italic_and_inline_code_with_vietnamese_utf8() {
        let p = parse_inline_markdown("Luồng **Nhạc Hùng Tráng** dùng `exclusive=false` và *Lossless*");
        assert_eq!(p.text, "Luồng Nhạc Hùng Tráng dùng exclusive=false và Lossless");
        assert_eq!(p.spans.len(), 3);
        assert_eq!(&p.text[p.spans[0].0.clone()], "Nhạc Hùng Tráng");
        assert_eq!(p.spans[0].1, InlineStyle::Bold);
        assert_eq!(&p.text[p.spans[1].0.clone()], "exclusive=false");
        assert_eq!(p.spans[1].1, InlineStyle::Code);
        assert_eq!(&p.text[p.spans[2].0.clone()], "Lossless");
        assert_eq!(p.spans[2].1, InlineStyle::Italic);
    }
}
