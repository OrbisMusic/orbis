//! Album wall: recent or favorite albums as a cover grid; click a cover to play the album.

use super::WidgetCtx;
use crate::cover::render_cover_fill;
use crate::desktop_widgets::model::WidgetSize;
use crate::i18n::t;
use crate::library_logic::group_albums;
use gpui::{AnyElement, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, px};
use std::collections::HashSet;

/// First `n` distinct album keys in the order their tracks appear.
pub fn distinct_keys<'a>(keys: impl IntoIterator<Item = &'a str>, n: usize) -> Vec<String> {
    let mut seen = HashSet::new();
    keys.into_iter().filter(|k| seen.insert(*k)).take(n).map(str::to_string).collect()
}

pub fn render(ctx: &WidgetCtx) -> AnyElement {
    let app = ctx.app;
    let (cols, rows) = match ctx.size() { WidgetSize::S => (2, 2), WidgetSize::M => (4, 2), WidgetSize::L => (3, 3) };
    let groups = group_albums(&app.tracks);
    let key_of = |id: &str| app.track_by_id(id).map(|t| t.cluster_key());
    let ordered: Vec<String> = if ctx.opt("source") == Some("favorites") {
        let liked: Vec<String> = app.session.liked.iter().filter_map(|id| key_of(id)).collect();
        distinct_keys(liked.iter().map(String::as_str), cols * rows)
    } else {
        let mut hist: Vec<_> = app.session.play_history.iter().collect();
        hist.sort_by_key(|e| std::cmp::Reverse(e.played_at_unix));
        let keys: Vec<String> = hist.iter().filter_map(|e| key_of(&e.track_id)).collect();
        let mut out = distinct_keys(keys.iter().map(String::as_str), cols * rows);
        // Top up with library albums so a fresh install still shows a full wall.
        for g in &groups {
            if out.len() >= cols * rows { break; }
            if !out.contains(&g.key) { out.push(g.key.clone()); }
        }
        out
    };
    if ordered.is_empty() {
        return div().size_full().flex().items_center().justify_center().text_size(px(12.0)).text_color(ctx.ink.subtle)
            .child(t(app.session.locale, "widgets.no_albums")).into_any_element();
    }
    let gap = 8.0;
    let cell = ((ctx.w - 24.0 - gap * (cols as f32 - 1.0)) / cols as f32).min((ctx.h - 24.0 - gap * (rows as f32 - 1.0)) / rows as f32);
    let cur_key = app.current_track().map(|t| t.cluster_key());
    let tiles = ordered.iter().filter_map(|key| groups.iter().find(|g| &g.key == key)).map(|g| {
        let ids: Vec<String> = g.tracks.iter().map(|t| t.id.clone()).collect();
        let name = g.lead.album.clone();
        let live = cur_key.as_deref() == Some(g.key.as_str());
        div()
            .id(SharedString::from(format!("aw-{}", g.key)))
            .size(px(cell)).rounded(px(8.0)).overflow_hidden().cursor_pointer()
            .when(live, |el| el.border_2().border_color(ctx.ink.accent))
            .hover(|s| s.opacity(0.85))
            .on_click(ctx.act(move |a| a.start_queue(ids.clone(), 0, name.clone(), None)))
            .child(render_cover_fill(g.lead.cover_path.as_deref(), &g.lead.id, cell * 0.3, px(8.0)))
    });
    div().size_full().p(px(12.0)).flex().flex_wrap().gap(px(gap)).content_start().children(tiles).into_any_element()
}

use gpui::prelude::FluentBuilder;
