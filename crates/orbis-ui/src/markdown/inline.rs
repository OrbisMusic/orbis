use crate::theme::Palette;
use gpui::{FontStyle, FontWeight, HighlightStyle, StyledText};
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

pub(super) fn render_inline(raw: &str, p: Palette) -> StyledText {
    let parsed = parse_inline_markdown(raw);
    let highlights: Vec<(Range<usize>, HighlightStyle)> = parsed
        .spans
        .into_iter()
        .map(|(range, style)| {
            let hs = match style {
                InlineStyle::Bold => HighlightStyle {
                    font_weight: Some(FontWeight::SEMIBOLD),
                    color: Some(p.ink.into()),
                    ..Default::default()
                },
                InlineStyle::Italic => HighlightStyle {
                    font_style: Some(FontStyle::Italic),
                    color: Some(p.subtle.into()),
                    ..Default::default()
                },
                InlineStyle::Code => HighlightStyle {
                    color: Some(p.accent.into()),
                    background_color: Some(p.badge_bg.into()),
                    ..Default::default()
                },
            };
            (range, hs)
        })
        .collect();
    StyledText::new(parsed.text).with_highlights(highlights)
}

pub(super) fn split_ordered_item(line: &str) -> Option<(&str, &str)> {
    let dot = line.find(". ")?;
    if dot == 0 || dot > 3 || !line[..dot].bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((&line[..=dot], line[dot + 2..].trim_start()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bold_italic_and_inline_code_with_vietnamese_utf8() {
        let p =
            parse_inline_markdown("Luồng **Nhạc Hùng Tráng** dùng `exclusive=false` và *Lossless*");
        assert_eq!(
            p.text,
            "Luồng Nhạc Hùng Tráng dùng exclusive=false và Lossless"
        );
        assert_eq!(p.spans.len(), 3);
        assert_eq!(&p.text[p.spans[0].0.clone()], "Nhạc Hùng Tráng");
        assert_eq!(p.spans[0].1, InlineStyle::Bold);
        assert_eq!(&p.text[p.spans[1].0.clone()], "exclusive=false");
        assert_eq!(p.spans[1].1, InlineStyle::Code);
        assert_eq!(&p.text[p.spans[2].0.clone()], "Lossless");
        assert_eq!(p.spans[2].1, InlineStyle::Italic);
    }
}
