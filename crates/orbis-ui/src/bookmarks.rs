//! Roon-style bookmarks: save any page (list or detail) and jump back to it from the sidebar.

#[cfg(test)]
mod oracle_tests;

use crate::assets::icon_svg;
use crate::cover::render_cover_fill;
use crate::i18n::{t, tf};
use crate::library_view::after_render;
use crate::listen_later::state::{format_added_ago, now_unix_secs};
use crate::nav_history::NavLocation;
use crate::playlist::state::playlist_all;
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
    rgb,
};
use orbis_types::library_query::{LibraryQuery, QuerySort};
use orbis_types::user_reads::UserRead;
use orbis_types::{Bookmark, QueryRequest, Track};
use std::path::PathBuf;

/// Bookmarks whose size is read; the list is the user's own, so this is far above a real one.
const MAX_COUNTED: usize = 200;

/// What a location currently points at; `None` when the target left the library.
#[derive(Clone)]
pub struct PageInfo {
    pub title: String,
    pub subtitle: String,
    pub icon: &'static str,
    pub cover: Option<(Option<PathBuf>, String)>,
    pub tint: Option<u32>,
}

pub(crate) fn list_page(nav: &ActiveNav) -> (&'static str, &'static str) {
    match nav {
        ActiveNav::Home => ("house", "nav.home"),
        ActiveNav::Search => ("search", "nav.search"),
        ActiveNav::Genres => ("guitar", "nav.genres"),
        ActiveNav::ListenLater => ("clock-check", "nav.listen_later"),
        ActiveNav::Tags => ("tag", "nav.tags"),
        ActiveNav::Queue => ("list-music", "nav.queue"),
        ActiveNav::History => ("history", "nav.history"),
        ActiveNav::Albums => ("disc-3", "nav.albums"),
        ActiveNav::Artists => ("users", "nav.artists"),
        ActiveNav::Tracks => ("music-2", "nav.tracks"),
        ActiveNav::Favorites => ("heart", "nav.favorites"),
        ActiveNav::Composers => ("composer", "nav.composers"),
        ActiveNav::Compositions => ("composition", "nav.compositions"),
        ActiveNav::LiveRadio => ("radio", "nav.live_radio"),
        ActiveNav::Settings => ("settings", "nav.settings"),
        ActiveNav::Bookmarks => ("bookmark", "nav.bookmarks"),
        ActiveNav::Playlist(_) => ("list-music", "nav.playlists"),
        ActiveNav::MadeForYou | ActiveNav::Mix(_) => ("audio-lines", "nav.made_for_you"),
    }
}

fn page_info(title: String, kind: &str, extra: Option<&str>, icon: &'static str, cover: Option<(Option<PathBuf>, String)>, tint: Option<u32>) -> PageInfo {
    let subtitle = extra.map_or_else(|| kind.to_string(), |e| format!("{kind} · {e}"));
    PageInfo { title, subtitle, icon, cover, tint }
}

fn cover_of(tracks: &[&Track]) -> Option<(Option<PathBuf>, String)> {
    cover_lead(tracks.iter().find(|t| t.cover_path.is_some()).or(tracks.first()).copied())
}

fn cover_lead(lead: Option<&Track>) -> Option<(Option<PathBuf>, String)> {
    let lead = lead?;
    Some((lead.cover_path.clone(), crate::cover::track_cover_seed(lead).into_owned()))
}

/// The tracks a library page's bookmark points at, as a catalog query (its summary reads the count and the cover).
fn library_page_query(loc: &NavLocation) -> Option<LibraryQuery> {
    let d = loc.detail.as_deref()?;
    let all = LibraryQuery { sort: QuerySort::Index, ..LibraryQuery::default() };
    match &loc.nav {
        ActiveNav::Albums => Some(LibraryQuery { album_key: Some(d.to_string()), ..all }),
        ActiveNav::Artists => Some(LibraryQuery { artist_key: Some(d.to_string()), ..all }),
        // Same match rule as the genre page, so a bookmark opens what it shows.
        ActiveNav::Genres => Some(LibraryQuery { focus_genre: Some(d.to_string()), ..all }),
        _ => None,
    }
}

impl OrbisApp {
    pub fn describe_location(&self, loc: &NavLocation) -> Option<PageInfo> {
        let l = self.session.locale;
        let info = page_info;
        if let ActiveNav::Playlist(key) = &loc.nav {
            let pl = self.session.playlists.iter().find(|pl| pl.key == *key)?;
            let summary = self.pages.summary(&playlist_all(key));
            let n = summary.map_or(pl.songs.len() as u64, |s| s.count).to_string();
            return Some(info(
                pl.name.clone(),
                t(l, "bookmarks.kind_playlist"),
                Some(&tf(l, "modal.tracks_count", &[("n", &n)])),
                "list-music",
                cover_lead(summary.and_then(|s| s.lead.as_ref())),
                None,
            ));
        }
        if let ActiveNav::Mix(key) = &loc.nav {
            let m = self.mixes.iter().find(|m| m.key == *key)?;
            let n = m.ids.len().to_string();
            return Some(info(
                crate::made_for_you::cards::mix_title(m),
                t(l, "nav.made_for_you"),
                Some(&tf(l, "modal.tracks_count", &[("n", &n)])),
                "audio-lines",
                None,
                None,
            ));
        }
        let Some(d) = loc.detail.as_deref() else {
            let (icon, key) = list_page(&loc.nav);
            return Some(info(t(l, key).into(), t(l, "bookmarks.kind_page"), None, icon, None, None));
        };
        match &loc.nav {
            // The catalog counts these (`want_summary`); until it answers they read as not there yet (`location_exists`).
            ActiveNav::Albums | ActiveNav::Artists | ActiveNav::Genres => {
                let s = self.pages.summary(&library_page_query(loc)?)?;
                let lead = s.lead.as_ref();
                match &loc.nav {
                    ActiveNav::Albums => {
                        let lead = lead?;
                        Some(info(lead.album.clone(), t(l, "later.kind_album"), Some(&lead.artist), "disc-3", cover_lead(Some(lead)), None))
                    }
                    ActiveNav::Artists => {
                        let lead = lead?;
                        let n = s.count.to_string();
                        Some(info(
                            lead.artist.clone(),
                            t(l, "later.kind_artist"),
                            Some(&tf(l, "modal.tracks_count", &[("n", &n)])),
                            "users",
                            cover_lead(Some(lead)),
                            None,
                        ))
                    }
                    _ => Some(info(d.to_string(), t(l, "bookmarks.kind_genre"), None, "guitar", cover_lead(lead), None)),
                }
            }
            ActiveNav::Tracks => {
                let tr = self.track_by_id(d)?;
                Some(info(tr.title.clone(), t(l, "later.kind_track"), Some(&tr.artist), "music-2", cover_of(&[tr]), None))
            }
            ActiveNav::Composers => Some(info(d.to_string(), t(l, "bookmarks.kind_composer"), None, "composer", None, None)),
            ActiveNav::Tags => {
                let tag = self.user_tags_view.tags.iter().find(|tg| tg.id == d)?;
                let n = tag.track_ids.len().to_string();
                Some(info(tag.name.clone(), t(l, "bookmarks.kind_tag"), Some(&tf(l, "modal.tracks_count", &[("n", &n)])), "tag", None, Some(tag.color_hex)))
            }
            _ => None,
        }
    }

    /// Whether the page a location points at is (or may still be: a library page's summary not answered yet) there.
    pub fn location_exists(&self, loc: &NavLocation) -> bool {
        self.describe_location(loc).is_some() || library_page_query(loc).is_some_and(|q| self.pages.summary(&q).is_none())
    }

    pub fn is_bookmarked(&self, route: &str) -> bool {
        self.session.bookmarks.iter().any(|b| b.route == route)
    }

    /// Title-bar / ⌘D action: bookmark the current page, or remove it when already saved.
    pub fn toggle_bookmark_current(&mut self) {
        let here = self.current_location();
        if here.nav == ActiveNav::Bookmarks {
            return;
        }
        let route = here.route();
        let loc = self.session.locale;
        if let Some(i) = self.session.bookmarks.iter().position(|b| b.route == route) {
            let b = self.session.bookmarks.remove(i);
            self.persist();
            self.notify_toast(tf(loc, "toast.bookmark_removed", &[("name", &b.title)]));
            return;
        }
        let Some(info) = self.describe_location(&here) else {
            // A library page's summary is read first; the bookmark is added once it answers.
            if let Some(q) = library_page_query(&here).filter(|q| self.pages.summary(q).is_none()) {
                let queries = self.pages.queries();
                let read = async move { queries.ask(|r| QueryRequest::User(UserRead::Summary(q.clone(), r))).await.map(|s| (q, s)) };
                self.audio.when(read, |app, got, _| {
                    if let Some((q, summary)) = got {
                        app.pages.keep_summary(q, summary);
                        app.toggle_bookmark_current();
                    }
                });
            }
            return;
        };
        self.session.bookmarks.insert(0, Bookmark { route, title: info.title.clone(), subtitle: info.subtitle, added_at_unix: now_unix_secs() });
        self.persist();
        self.toast_success(tf(loc, "toast.bookmark_added", &[("name", &info.title)]));
    }

    pub fn open_bookmark(&mut self, route: &str, cx: &mut Context<'_, Self>) {
        match NavLocation::parse(route).filter(|l| self.location_exists(l)) {
            Some(l) => self.apply_location(&l, cx),
            None => self.toast_error(t(self.session.locale, "toast.bookmark_missing")),
        }
    }

    pub fn remove_bookmark(&mut self, route: &str) {
        let before = self.session.bookmarks.len();
        self.session.bookmarks.retain(|b| b.route != route);
        if self.session.bookmarks.len() != before {
            self.persist();
        }
    }

    pub fn open_bookmarks(&mut self) {
        self.reset_overlays();
        self.nav = ActiveNav::Bookmarks;
    }
}

fn thumb(info: Option<&PageInfo>, size: f32, p: Palette) -> AnyElement {
    let base = div().size(p.px(size)).rounded(p.r(9.0)).overflow_hidden().flex_shrink_0().flex().items_center().justify_center();
    match info {
        Some(PageInfo { cover: Some((path, seed)), .. }) => base.bg(p.card).child(render_cover_fill(path.as_deref(), seed, p.r(9.0))).into_any_element(),
        Some(PageInfo { tint: Some(hex), icon, .. }) => base.bg(rgb(*hex)).child(icon_svg(icon, size * 0.42 * p.m.zoom, rgb(0xffffff))).into_any_element(),
        Some(PageInfo { icon, .. }) => {
            base.bg(p.badge_bg).border(p.bw()).border_color(p.badge_border).child(icon_svg(icon, size * 0.42 * p.m.zoom, p.accent)).into_any_element()
        }
        None => base.bg(p.card).border(p.bw()).border_color(p.edge).child(icon_svg("bookmark", size * 0.42 * p.m.zoom, p.muted)).into_any_element(),
    }
}

pub fn render_bookmarks_page(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    // Library pages and playlists are counted by the catalog, once per change.
    let queries: Vec<LibraryQuery> = app
        .session
        .bookmarks
        .iter()
        .filter_map(|b| NavLocation::parse(&b.route))
        .filter_map(|l| match &l.nav {
            ActiveNav::Playlist(key) => Some(playlist_all(key)),
            _ => library_page_query(&l),
        })
        .take(MAX_COUNTED)
        .collect();
    after_render(cx, move |pages, cx| queries.into_iter().for_each(|q| pages.want_summary(q, cx)));
    let n = app.session.bookmarks.len();
    let now = now_unix_secs();
    let n_s = n.to_string();

    let header = div()
        .mt(p.px(42.0))
        .pt(p.px(8.0))
        .mb(p.px(18.0))
        .flex()
        .items_end()
        .justify_between()
        .gap(p.px(16.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(p.px(16.0))
                .child(
                    div()
                        .size(p.px(56.0))
                        .rounded(p.r(14.0))
                        .bg(p.badge_bg)
                        .border(p.bw())
                        .border_color(p.badge_border)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon_svg("bookmark-fill", 24.0 * p.m.zoom, p.accent)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(p.px(3.0))
                        .child(div().text_size(p.text(28.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "nav.bookmarks")))
                        .child(div().text_size(p.text(12.8)).text_color(p.subtle).child(tf(loc, "bookmarks.count", &[("n", &n_s)]))),
                ),
        )
        .child(
            div().flex().items_center().gap(p.px(6.0)).text_size(p.text(11.8)).text_color(p.muted).child(kbd("⌘D", p)).child(t(loc, "bookmarks.shortcut_hint")),
        );

    let rows: Vec<AnyElement> = app.session.bookmarks.iter().enumerate().map(|(i, b)| render_row(app, i, b, now, p, cx)).collect();

    div()
        .id("bookmarks-page")
        .w_full()
        .pb(p.px(40.0))
        .flex()
        .flex_col()
        .child(header)
        .when(rows.is_empty(), |el| el.child(render_empty(app, p)))
        .when(!rows.is_empty(), |el| el.child(div().w_full().border_t(p.bw()).border_color(p.edge).flex().flex_col().children(rows)))
        .into_any_element()
}

fn kbd(label: &'static str, p: Palette) -> impl IntoElement {
    div()
        .px(p.px(6.0))
        .py(p.px(1.5))
        .rounded(p.r(5.0))
        .border(p.bw())
        .border_color(p.edge)
        .bg(p.card)
        .text_size(p.text(11.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.subtle)
        .child(label)
}

fn render_row(app: &OrbisApp, idx: usize, b: &Bookmark, now: u64, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let target = NavLocation::parse(&b.route);
    let info = target.as_ref().and_then(|l| app.describe_location(l));
    // A library page's answer is on its way: its saved title stands in, not "unavailable".
    let available = info.is_some() || target.as_ref().is_some_and(|l| app.location_exists(l));
    let is_here = target.as_ref() == Some(&app.current_location());
    let (title, subtitle) = match &info {
        Some(i) => (i.title.clone(), i.subtitle.clone()),
        None if available => (b.title.clone(), b.subtitle.clone()),
        None => (b.title.clone(), t(loc, "bookmarks.unavailable").to_string()),
    };
    let group = SharedString::from(format!("bm-row-{idx}"));
    let (r_open, r_rm) = (b.route.clone(), b.route.clone());

    div()
        .id(SharedString::from(format!("bm-row-{idx}")))
        .group(group.clone())
        .w_full()
        .min_h(p.px(66.0))
        .px(p.px(10.0))
        .py(p.px(10.0))
        .border_b(p.bw())
        .border_color(p.row_border)
        .flex()
        .items_center()
        .gap(p.px(14.0))
        .when(available, |el| el.cursor_pointer().hover(|s| s.bg(Rgba { a: 0.08, ..p.accent })))
        .when(!available, |el| el.opacity(0.6))
        .child(thumb(info.as_ref(), 46.0, p))
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .flex_col()
                .gap(p.px(3.0))
                .child(div().text_size(p.text(14.0)).font_weight(FontWeight::MEDIUM).text_color(if is_here { p.accent } else { p.ink }).truncate().child(title))
                .child(div().text_size(p.text(12.0)).text_color(if available { p.muted } else { rgb(0xf87171).into() }).truncate().child(subtitle)),
        )
        .when(app.layout.show_track_row_album(), |el| {
            el.child(div().w(p.px(96.0)).flex_shrink_0().text_size(p.text(11.4)).text_color(p.muted).truncate().child(format_added_ago(
                b.added_at_unix,
                now,
                loc,
            )))
        })
        .child(
            div()
                .id(SharedString::from(format!("bm-rm-{idx}")))
                .icon_tip(t(loc, "widgets.remove"), p)
                .size(p.px(30.0))
                .rounded(p.r(999.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .opacity(if available { 0.0 } else { 1.0 })
                .group_hover(group.clone(), |s| s.opacity(1.0))
                .hover(|s| s.bg(p.active_glass))
                .child(icon_svg("x", 14.0 * p.m.zoom, p.subtle))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.remove_bookmark(&r_rm);
                    cx.notify();
                })),
        )
        .child(
            div()
                .w(p.px(18.0))
                .flex_shrink_0()
                .flex()
                .justify_center()
                .opacity(0.0)
                .when(available, |el| el.group_hover(group, |s| s.opacity(1.0)))
                .child(icon_svg("chevron-right", 14.0 * p.m.zoom, p.subtle)),
        )
        .when(available, |el| {
            el.on_click(cx.listener(move |this, _, _, cx| {
                this.open_bookmark(&r_open, cx);
                cx.notify();
            }))
        })
        .into_any_element()
}

fn render_empty(app: &OrbisApp, p: Palette) -> AnyElement {
    let loc = app.session.locale;
    div()
        .w_full()
        .py(p.px(80.0))
        .px(p.px(20.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(p.px(12.0))
        .child(
            div()
                .size(p.px(64.0))
                .rounded(p.r(999.0))
                .bg(p.badge_bg)
                .border(p.bw())
                .border_color(p.badge_border)
                .flex()
                .items_center()
                .justify_center()
                .child(icon_svg("bookmark", 26.0 * p.m.zoom, p.accent)),
        )
        .child(div().text_size(p.text(19.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "bookmarks.empty_title")))
        .child(div().max_w(p.px(420.0)).text_center().text_size(p.text(13.2)).text_color(p.subtle).child(t(loc, "bookmarks.empty_desc")))
        .child(
            div()
                .mt(p.px(4.0))
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .text_size(p.text(12.0))
                .text_color(p.muted)
                .child(kbd("⌘D", p))
                .child(t(loc, "bookmarks.shortcut_hint")),
        )
        .into_any_element()
}
