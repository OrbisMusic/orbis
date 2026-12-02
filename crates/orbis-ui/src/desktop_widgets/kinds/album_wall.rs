//! Album wall: recent or favorite albums as a cover grid; click a cover to play the album.

use super::WidgetCtx;
use crate::cover::render_cover_fill;
use crate::desktop_widgets::model::WidgetSize;
use crate::i18n::t;
use gpui::{AnyElement, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, px};
use std::collections::HashSet;

/// First `n` distinct album keys in the order their tracks appear.
pub fn distinct_keys<'a>(keys: impl IntoIterator<Item = &'a str>, n: usize) -> Vec<String> {
    let mut seen = HashSet::new();
    keys.into_iter().filter(|k| seen.insert(*k)).take(n).map(str::to_string).collect()
}

/// One wall tile, detached from `app.tracks` so it can be cached across frames.
#[derive(Clone)]
struct Tile {
    key: String,
    cover: Option<std::path::PathBuf>,
    album: String,
    ids: Vec<String>,
}

/// Inputs that change which albums the wall shows; the grouping is only redone when they change.
type Fingerprint = (usize, usize, usize, bool, usize);

thread_local! {
    static CACHE: std::cell::RefCell<Vec<(Fingerprint, Vec<Tile>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn build_tiles(app: &crate::state::OrbisApp, favorites: bool, n: usize) -> Vec<Tile> {
    let groups = app.album_cache.groups(&app.tracks, app.tracks_rev);
    let key_of = |id: &str| app.track_by_id(id).map(|t| t.cluster_key());
    let ordered: Vec<String> = if favorites {
        let liked: Vec<String> = app.session.liked.iter().filter_map(|id| key_of(id)).collect();
        distinct_keys(liked.iter().map(String::as_str), n)
    } else {
        let mut hist: Vec<_> = app.session.play_history.iter().collect();
        hist.sort_by_key(|e| std::cmp::Reverse(e.played_at_unix));
        let keys: Vec<String> = hist.iter().filter_map(|e| key_of(&e.track_id)).collect();
        let mut out = distinct_keys(keys.iter().map(String::as_str), n);
        // Top up with library albums so a fresh install still shows a full wall.
        for (key, _) in groups.iter() {
            if out.len() >= n {
                break;
            }
            if !out.contains(key) {
                out.push(key.clone());
            }
        }
        out
    };
    ordered
        .iter()
        .filter_map(|key| groups.iter().find(|(k, _)| k == key))
        .map(|(key, ix)| {
            let lead = &app.tracks[ix[0]];
            Tile { key: key.clone(), cover: lead.cover_path.clone(), album: lead.album.clone(), ids: ix.iter().map(|&i| app.tracks[i].id.clone()).collect() }
        })
        .collect()
}

pub fn render(ctx: &WidgetCtx<'_>) -> AnyElement {
    let app = ctx.app;
    let (cols, rows) = match ctx.size() {
        WidgetSize::S => (2, 2),
        WidgetSize::M => (4, 2),
        WidgetSize::L => (3, 3),
    };
    let favorites = ctx.opt("source") == Some("favorites");
    // shortcut: length-based fingerprint misses same-length edits (e.g. a tag rename); they show after the next play/like.
    let fp: Fingerprint = (app.tracks.len(), app.session.play_history.len(), app.session.liked.len(), favorites, cols * rows);
    let tiles = CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if let Some((_, t)) = c.iter().find(|(f, _)| *f == fp) {
            return t.clone();
        }
        let t = build_tiles(app, favorites, cols * rows);
        c.retain(|(f, _)| (f.3, f.4) != (fp.3, fp.4));
        c.push((fp, t.clone()));
        t
    });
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
    let els = tiles.into_iter().map(|tile| {
        let live = cur_key.as_deref() == Some(tile.key.as_str());
        let (ids, name) = (tile.ids, tile.album);
        div()
            .id(SharedString::from(format!("aw-{}", tile.key)))
            .size(px(cell))
            .rounded(px(8.0))
            .overflow_hidden()
            .cursor_pointer()
            .when(live, |el| el.border_2().border_color(ctx.ink.accent))
            .hover(|s| s.opacity(0.85))
            .on_click(ctx.act(move |a| a.start_queue(ids.clone(), 0, name.clone(), None)))
            .child(render_cover_fill(tile.cover.as_deref(), &tile.key, px(8.0)))
    });
    div().size_full().p(px(12.0)).flex().flex_wrap().gap(px(gap)).content_start().children(els).into_any_element()
}

use gpui::prelude::FluentBuilder;
