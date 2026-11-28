use crate::assets::icon_svg;
use crate::cover::{corner_mask, render_cover_fill};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::*, relative, rgba,
};
use orbis_types::{ParsedLyrics, Track, format_clock};

/// Full-stage live Karaoke overlay above the Player Bar using pre-parsed lyrics (zero per-frame LRC parsing).
pub fn render_karaoke_overlay(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let Some(cur) = app.current_track().cloned() else {
        return div().into_any_element();
    };
    let wide = app.layout.win_w >= 860.0;
    let meta = app.engine_ui.meta.track_meta.get(&cur.id);
    let busy = app.engine_ui.meta.busy_tracks.contains(&cur.id);
    let elapsed = app.audio.elapsed();

    let (source_badge, stage_body) = match app.track_parsed_lyrics(&cur.id) {
        Some((src, parsed)) => {
            let badge = if parsed.synced { format!("{src} · Synced") } else { format!("{src} · Plain") };
            let body = if parsed.synced {
                render_synced_karaoke(parsed, elapsed, cur.duration, p, cx)
            } else {
                render_plain_lyrics(parsed, &cur.id, busy, p, cx)
            };
            (badge, body)
        }
        None => ("No Lyrics".into(), render_no_lyrics(&cur.id, busy, p, cx)),
    };

    let tid_info = cur.id.clone();
    let top_bar = div()
        .w_full().h(p.px(52.0)).px(p.px(24.0)).border_b(p.bw()).border_color(p.edge)
        .flex().items_center().justify_between().gap(p.px(12.0))
        .child(
            div().flex().items_center().gap(p.px(10.0))
                .child(div().px(p.px(9.0)).py(p.px(3.5)).rounded(p.r(999.0)).bg(p.badge_bg).border(p.bw()).border_color(p.badge_border).flex().items_center().gap(p.px(5.0)).child(icon_svg("mic-vocal", 12.0 * p.m.zoom, p.accent)).child(div().text_size(p.text(10.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child("KARAOKE")))
                .child(div().text_size(p.text(11.8)).text_color(p.muted).child(source_badge)),
        )
        .child(
            div().flex().items_center().gap(p.px(8.0))
                .child(
                    div().id("kar-meta-btn").h(p.px(30.0)).px(p.px(12.0)).rounded(p.r(999.0)).bg(p.card).border(p.bw()).border_color(p.edge)
                        .flex().items_center().gap(p.px(6.0)).cursor_pointer().hover(|s| s.border_color(p.accent))
                        .child(icon_svg("sparkles", 12.0 * p.m.zoom, p.accent))
                        .child(div().text_size(p.text(11.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child("Track Metadata"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_track_metadata(&tid_info, cx);
                            cx.notify();
                        })),
                )
                .child(
                    div().id("kar-close-btn").size(p.px(30.0)).rounded(p.r(999.0)).bg(p.card).border(p.bw()).border_color(p.edge)
                        .flex().items_center().justify_center().cursor_pointer().hover(|s| s.border_color(p.accent).bg(p.active_glass))
                        .child(icon_svg("x", 15.0 * p.m.zoom, p.ink))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.karaoke_open = false;
                            cx.notify();
                        })),
                ),
        );

    let left_col = render_artwork_column(&cur, meta, wide, p);

    div()
        .id("karaoke-overlay")
        .absolute().top(p.px(36.0)).left_0().right_0().bottom(p.px(app.layout.player_h))
        .bg(p.canvas).border_t(p.bw()).border_color(p.edge)
        .flex().flex_col().overflow_hidden()
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .child(top_bar)
        .child(
            div()
                .flex_1().min_h(p.px(0.0)).w_full().px(p.px(if wide { 44.0 } else { 20.0 })).py(p.px(24.0))
                .flex()
                .when(wide, |el| el.flex_row().items_center().gap(p.px(44.0)))
                .when(!wide, |el| el.flex_col().items_center().gap(p.px(18.0)))
                .child(left_col)
                .child(div().flex_1().min_w(p.px(0.0)).min_h(p.px(0.0)).w_full().h_full().flex().flex_col().justify_center().child(stage_body)),
        )
        .into_any_element()
}

fn render_artwork_column(cur: &Track, meta: Option<&orbis_types::TrackMetadata>, wide: bool, p: Palette) -> AnyElement {
    let art_sz = if wide { 240.0 } else { 112.0 };
    let mut badges: Vec<String> = vec![format!("{} · {}-bit / {:.1} kHz", cur.format, cur.bit_depth, f64::from(cur.sample_rate) / 1000.0)];
    if let Some(m) = meta {
        if let Some(bpm) = m.bpm { badges.push(format!("{bpm:.0} BPM")); }
        if let Some(ref k) = m.musical_key && !k.is_empty() { badges.push(k.clone()); }
        for mood in m.moods.iter().take(2) { badges.push(mood.clone()); }
    }
    div()
        .when(wide, |el| el.w(p.px(268.0)).flex_shrink_0().flex().flex_col().items_start().gap(p.px(14.0)))
        .when(!wide, |el| el.w_full().flex_shrink_0().flex().flex_row().items_center().gap(p.px(14.0)))
        .child(
            div().relative().size(p.px(art_sz)).rounded(p.r(14.0)).overflow_hidden().bg(p.card).shadow_lg().flex_shrink_0()
                .child(render_cover_fill(cur.cover_path.as_deref(), &cur.id, art_sz * 0.42, 14.0))
                .child(corner_mask(14.0, p.canvas))
                .child(div().absolute().inset_0().rounded(p.r(14.0)).border(p.bw()).border_color(rgba(0xffffff22))),
        )
        .child(
            div().flex_1().min_w(p.px(0.0)).flex().flex_col().gap(p.px(5.0))
                .child(div().text_size(p.text(if wide { 22.0 } else { 17.0 })).font_weight(FontWeight::BOLD).text_color(p.ink).truncate().child(cur.title.clone()))
                .child(div().text_size(p.text(13.8)).text_color(p.subtle).truncate().child(format!("{} · {}", cur.artist, cur.album)))
                .child(
                    div().mt(p.px(4.0)).flex().flex_wrap().gap(p.px(5.0)).children(badges.into_iter().map(|b| {
                        div().px(p.px(8.0)).py(p.px(2.5)).rounded(p.r(999.0)).bg(p.card).border(p.bw()).border_color(p.edge).text_size(p.text(10.5)).text_color(p.muted).child(b)
                    })),
                ),
        )
        .into_any_element()
}

fn render_synced_karaoke(
    parsed: &ParsedLyrics,
    elapsed: f64,
    duration: f64,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let active = parsed.active_index(elapsed);
    let focus = active.unwrap_or(0);
    let start = focus.saturating_sub(2);
    let end = (focus + 6).min(parsed.lines.len());
    let mut rows: Vec<AnyElement> = Vec::with_capacity(end - start + 1);

    if active.is_none()
        && let Some(first) = parsed.lines.first()
    {
        let wait = ((first.start_sec - parsed.offset_sec) - elapsed).max(0.0);
        rows.push(
            div().mb(p.px(10.0)).px(p.px(14.0)).py(p.px(8.0)).rounded(p.r(10.0)).bg(p.badge_bg).border(p.bw()).border_color(p.badge_border)
                .flex().items_center().gap(p.px(8.0))
                .child(icon_svg("music-2", 14.0 * p.m.zoom, p.accent))
                .child(div().text_size(p.text(13.2)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(format!("Instrumental intro · vocals in {:.0}s", wait.ceil())))
                .into_any_element(),
        );
    }

    for i in start..end {
        let line = &parsed.lines[i];
        let seek_ts = (line.start_sec - parsed.offset_sec).max(0.0);
        if active == Some(i) {
            let words = parsed.karaoke_words(i, elapsed, duration);
            let prog = parsed.line_progress(i, elapsed, duration);
            let word_els: Vec<AnyElement> = words.into_iter().enumerate().map(|(wi, (w, fill))| {
                let (color, bg) = if fill >= 0.99 {
                    (p.accent, rgba(0x00000000))
                } else if fill > 0.01 {
                    (p.accent, p.active_glass)
                } else {
                    (Rgba { a: 0.45, ..p.ink }, rgba(0x00000000))
                };
                div()
                    .id(SharedString::from(format!("kar-w-{i}-{wi}")))
                    .px(p.px(3.5)).py(p.px(1.5)).rounded(p.r(6.0)).bg(bg)
                    .text_size(p.text(if fill > 0.01 && fill < 0.99 { 27.5 } else { 26.0 }))
                    .font_weight(FontWeight::BOLD)
                    .text_color(color)
                    .child(w)
                    .into_any_element()
            }).collect();

            rows.push(
                div()
                    .id(("kar-line", i))
                    .w_full().p(p.px(14.0)).rounded(p.r(14.0)).bg(p.card).border(p.bw()).border_color(p.badge_border)
                    .flex().gap(p.px(12.0)).cursor_pointer()
                    .child(div().w(p.px(3.5)).rounded(p.r(999.0)).bg(p.accent).flex_shrink_0())
                    .child(
                        div().flex_1().min_w(p.px(0.0)).flex().flex_col().gap(p.px(10.0))
                            .child(div().flex().flex_wrap().items_baseline().gap_x(p.px(4.0)).gap_y(p.px(2.0)).children(word_els))
                            .child(div().w_full().h(p.px(3.0)).rounded(p.r(999.0)).bg(p.edge).overflow_hidden().child(div().h_full().w(relative(prog.clamp(0.02, 1.0))).bg(p.accent))),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| { this.seek_to(seek_ts); cx.notify(); }))
                    .into_any_element(),
            );
        } else {
            let dist = i.abs_diff(focus);
            let opacity = if active.is_some_and(|a| i < a) {
                0.38
            } else {
                match dist { 1 => 0.78, 2 => 0.56, 3 => 0.40, _ => 0.28 }
            };
            rows.push(
                div()
                    .id(("kar-line", i))
                    .w_full().px(p.px(16.0)).py(p.px(8.0)).rounded(p.r(10.0)).opacity(opacity)
                    .flex().items_baseline().justify_between().gap(p.px(12.0)).cursor_pointer()
                    .hover(|s| s.opacity(0.95).bg(p.active_bg))
                    .child(div().flex_1().text_size(p.text(19.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(line.text.clone()))
                    .child(div().text_size(p.text(10.8)).text_color(p.muted).child(format_clock(seek_ts)))
                    .on_click(cx.listener(move |this, _, _, cx| { this.seek_to(seek_ts); cx.notify(); }))
                    .into_any_element(),
            );
        }
    }

    div().w_full().flex().flex_col().gap(p.px(4.0)).children(rows).into_any_element()
}

fn render_plain_lyrics(parsed: &ParsedLyrics, track_id: &str, busy: bool, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let tid = track_id.to_string();
    let lines: Vec<AnyElement> = parsed.lines.iter().map(|l| {
        div().text_size(p.text(17.5)).line_height(p.px(28.0)).text_color(p.ink).child(l.text.clone()).into_any_element()
    }).collect();
    div()
        .id("kar-plain-scroll").w_full().h_full().overflow_y_scroll().pr(p.px(12.0))
        .flex().flex_col().gap(p.px(8.0))
        .child(
            div().mb(p.px(8.0)).flex().items_center().justify_between()
                .child(div().text_size(p.text(12.0)).text_color(p.muted).child("Plain unsynced lyrics"))
                .child(
                    div().id("kar-sync-ai").h(p.px(28.0)).px(p.px(12.0)).rounded(p.r(999.0)).bg(p.badge_bg).border(p.bw()).border_color(p.badge_border)
                        .flex().items_center().gap(p.px(5.0)).cursor_pointer().hover(|s| s.border_color(p.accent))
                        .child(icon_svg("sparkles", 11.5 * p.m.zoom, p.accent))
                        .child(div().text_size(p.text(11.4)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(if busy { "Syncing..." } else { "Refresh Sync" }))
                        .on_click(cx.listener(move |this, _, _, cx| { this.generate_track_metadata_ai(tid.clone(), false, cx); cx.notify(); })),
                ),
        )
        .children(lines)
        .into_any_element()
}

fn render_no_lyrics(track_id: &str, busy: bool, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let tid = track_id.to_string();
    div()
        .w_full().py(p.px(48.0)).px(p.px(24.0)).rounded(p.r(14.0)).bg(p.card).border(p.bw()).border_color(p.edge)
        .flex().flex_col().items_center().justify_center().gap(p.px(12.0))
        .child(icon_svg("mic-vocal", 30.0 * p.m.zoom, p.accent))
        .child(div().text_size(p.text(16.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child("No lyrics loaded for this track"))
        .child(div().text_size(p.text(12.8)).text_color(p.subtle).child("Fetch synced karaoke lyrics & detailed metadata via LRCLIB + AI."))
        .child(
            div().id("kar-fetch-btn").mt(p.px(4.0)).h(p.px(36.0)).px(p.px(18.0)).rounded(p.r(999.0)).bg(p.primary_btn).text_color(p.primary_ink)
                .flex().items_center().gap(p.px(7.0)).cursor_pointer().hover(|s| s.opacity(0.9))
                .child(icon_svg("sparkles", 13.5 * p.m.zoom, p.primary_ink))
                .child(div().text_size(p.text(12.8)).font_weight(FontWeight::SEMIBOLD).child(if busy { "Fetching Lyrics..." } else { "Fetch Lyrics & Metadata" }))
                .on_click(cx.listener(move |this, _, _, cx| { this.generate_track_metadata_ai(tid.clone(), false, cx); cx.notify(); })),
        )
        .into_any_element()
}
