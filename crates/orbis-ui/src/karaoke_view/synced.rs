use crate::assets::icon_svg;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    SharedString, StatefulInteractiveElement, Styled, div, relative, rgba,
};
use orbis_types::{ParsedLyrics, format_clock};
pub(super) fn render_synced_karaoke(
    parsed: &ParsedLyrics,
    elapsed: f64,
    duration: f64,
    mono: SharedString,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let active = parsed.active_index(elapsed);
    let focus = active.unwrap_or(0);
    let (start, end, z) = (
        focus.saturating_sub(2),
        (focus + 6).min(parsed.lines.len()),
        p.m.zoom,
    );
    let mut rows: Vec<AnyElement> = Vec::with_capacity(end - start + 1);

    if active.is_none()
        && let Some(first) = parsed.lines.first()
    {
        let wait = ((first.start_sec - parsed.offset_sec) - elapsed).max(0.0);
        rows.push(
            div()
                .mb(p.px(10.0))
                .px(p.px(14.0))
                .py(p.px(8.0))
                .rounded(p.r(10.0))
                .bg(p.badge_bg)
                .border(p.bw())
                .border_color(p.badge_border)
                .flex()
                .items_center()
                .gap(p.px(8.0))
                .child(icon_svg("music-2", 14.0 * z, p.accent))
                .child(
                    div()
                        .text_size(p.text(13.2))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.accent)
                        .child(format!(
                            "Instrumental intro · vocals in {:.0}s",
                            wait.ceil()
                        )),
                )
                .into_any_element(),
        );
    }

    for i in start..end {
        let line = &parsed.lines[i];
        let seek_ts = (line.start_sec - parsed.offset_sec).max(0.0);
        if active == Some(i) {
            let words = parsed.karaoke_words(i, elapsed, duration);
            let prog = parsed.line_progress(i, elapsed, duration);
            let word_els: Vec<AnyElement> = words
                .into_iter()
                .enumerate()
                .map(|(wi, (w, fill))| {
                    let (color, bg) = if fill >= 0.99 {
                        (p.accent, rgba(0x00000000))
                    } else if fill > 0.01 {
                        (p.accent, p.active_glass)
                    } else {
                        (Rgba { a: 0.45, ..p.ink }, rgba(0x00000000))
                    };
                    div()
                        .id(SharedString::from(format!("kar-w-{i}-{wi}")))
                        .px(p.px(3.5))
                        .py(p.px(1.5))
                        .rounded(p.r(6.0))
                        .bg(bg)
                        .text_size(p.text(if fill > 0.01 && fill < 0.99 {
                            27.5
                        } else {
                            26.0
                        }))
                        .font_weight(FontWeight::BOLD)
                        .text_color(color)
                        .child(w)
                        .into_any_element()
                })
                .collect();

            rows.push(
                div()
                    .id(("kar-line", i))
                    .w_full()
                    .p(p.px(14.0))
                    .rounded(p.r(14.0))
                    .bg(p.card)
                    .border(p.bw())
                    .border_color(p.badge_border)
                    .flex()
                    .gap(p.px(12.0))
                    .cursor_pointer()
                    .child(
                        div()
                            .w(p.px(3.5))
                            .rounded(p.r(999.0))
                            .bg(p.accent)
                            .flex_shrink_0(),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(p.px(0.0))
                            .flex()
                            .flex_col()
                            .gap(p.px(10.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_baseline()
                                    .gap_x(p.px(4.0))
                                    .gap_y(p.px(2.0))
                                    .children(word_els),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .h(p.px(3.0))
                                    .rounded(p.r(999.0))
                                    .bg(p.edge)
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .h_full()
                                            .w(relative(prog.clamp(0.02, 1.0)))
                                            .bg(p.accent),
                                    ),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.seek_to(seek_ts);
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        } else {
            let opacity = if active.is_some_and(|a| i < a) {
                0.38
            } else {
                match i.abs_diff(focus) {
                    1 => 0.78,
                    2 => 0.56,
                    3 => 0.40,
                    _ => 0.28,
                }
            };
            rows.push(
                div()
                    .id(("kar-line", i))
                    .w_full()
                    .px(p.px(16.0))
                    .py(p.px(8.0))
                    .rounded(p.r(10.0))
                    .opacity(opacity)
                    .flex()
                    .items_baseline()
                    .justify_between()
                    .gap(p.px(12.0))
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.95).bg(p.active_bg))
                    .child(
                        div()
                            .flex_1()
                            .text_size(p.text(19.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.ink)
                            .child(line.text.clone()),
                    )
                    .child(
                        div()
                            .font_family(mono.clone())
                            .text_size(p.text(10.8))
                            .text_color(p.muted)
                            .child(format_clock(seek_ts)),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.seek_to(seek_ts);
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
    }
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(p.px(4.0))
        .children(rows)
        .into_any_element()
}
