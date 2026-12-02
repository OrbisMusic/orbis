//! Album wall: recent or favorite albums as a cover grid; click a cover to play the album.

use super::WidgetCtx;
use crate::library_view::{WallKey, album_tracks_query};
use crate::state::OrbisApp;
use crate::cover::render_cover_fill;
use crate::desktop_widgets::model::{WidgetSize, WidgetSpec};
use crate::i18n::t;
use gpui::{AnyElement, App, Entity, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, px};
use std::collections::HashSet;

/// First `n` distinct album keys in the order their tracks appear.
pub fn distinct_keys<'a>(keys: impl IntoIterator<Item = &'a str>, n: usize) -> Vec<String> {
    let mut seen = HashSet::new();
    keys.into_iter().filter(|k| seen.insert(*k)).take(n).map(str::to_string).collect()
}

/// Library ids looked through for recent or favourite albums (a handful of covers needs far fewer).
const WALL_IDS: usize = 1_000;

fn grid(size: WidgetSize) -> (usize, usize) {
    match size {
        WidgetSize::S => (2, 2),
        WidgetSize::M => (4, 2),
        WidgetSize::L => (3, 3),
    }
}

fn is_favorites(spec: &WidgetSpec) -> bool {
    spec.opts.get("source").map(String::as_str) == Some("favorites")
}

/// Called by the widget host before each render of an Album wall: reads the tiles unless this state was already read.
pub fn want(app: Entity<OrbisApp>, spec: &WidgetSpec, cx: &mut App) {
    let (favorites, (cols, rows)) = (is_favorites(spec), grid(spec.size));
    // After the frame, so the app entity is free to update.
    cx.defer(move |cx| {
        app.update(cx, |app, cx| {
            let s = &app.session;
            let key = WallKey { favorites, n: cols * rows, history: s.play_history.len(), liked: s.liked.len() };
            if !app.pages.wall.needs(&key) {
                return;
            }
            let ids: Vec<String> = if favorites {
                s.liked.iter().take(WALL_IDS).cloned().collect()
            } else {
                let mut hist: Vec<_> = s.play_history.iter().collect();
                hist.sort_by_key(|e| std::cmp::Reverse(e.played_at_unix));
                hist.into_iter().take(WALL_IDS).map(|e| e.track_id.clone()).collect()
            };
            app.pages.wall.want(key, ids, !favorites, cx);
        });
    });
}

pub fn render(ctx: &WidgetCtx<'_>) -> AnyElement {
    let app = ctx.app;
    let (cols, rows) = grid(ctx.size());
    let tiles = app.pages.wall.tiles(is_favorites(ctx.spec), cols * rows);
    if tiles.is_empty() {
        return div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(12.0))
            .text_color(ctx.ink.subtle)
            .child(t(app.session.locale, "widgets.no_albums"))
            .into_any_element();
    }
    let gap = 8.0;
    let cell = ((ctx.w - 24.0 - gap * (cols as f32 - 1.0)) / cols as f32).min((ctx.h - 24.0 - gap * (rows as f32 - 1.0)) / rows as f32);
    let cur_key = app.current_track().map(|t| t.cluster_key());
    let els = tiles.iter().map(|tile| {
        let live = cur_key.as_deref() == Some(tile.key.as_str());
        let (key, name) = (tile.key.clone(), tile.album.clone());
        div()
            .id(SharedString::from(format!("aw-{}", tile.key)))
            .size(px(cell))
            .rounded(px(8.0))
            .overflow_hidden()
            .cursor_pointer()
            .when(live, |el| el.border_2().border_color(ctx.ink.accent))
            .hover(|s| s.opacity(0.85))
            .on_click(ctx.act(move |a| a.start_query_queue(album_tracks_query(&key), None, false, name.clone())))
            .child(render_cover_fill(tile.cover.as_deref(), &tile.key, px(8.0)))
    });
    div().size_full().p(px(12.0)).flex().flex_wrap().gap(px(gap)).content_start().children(els).into_any_element()
}

use gpui::prelude::FluentBuilder;
