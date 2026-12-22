//! The skin's library, drawn in the app's main window (`Skin::slot`). Every list is paged from the catalog.

use super::art::Rect;
use super::lib_win::{Geometry, Hit, Pane, ROW_H, draw, draw_page, page_well};
use super::{Skin, Win, cobalt, float, float_paint, paint};
use crate::i18n::t;
use crate::library_view::after_render;
use crate::playlist::state::playlist_all;
use crate::region_views::Dirty;
use crate::render_counters::ViewKey;
use crate::state::{ActiveNav, ModalKind, OrbisApp};
use crate::text_field::field_text;
use crate::theme::Palette;
use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Bounds, Context, DispatchPhase, Div, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement,
    Pixels, Point, ScrollWheelEvent, Styled, canvas, div, px, rgb,
};
use orbis_types::artist_view::ArtistQuery;
use orbis_types::library_query::{AlbumQuery, AlbumSort, LibraryQuery, Listing, QuerySort};
use orbis_types::{QueueEdit, format_clock};
use std::cell::Cell;
use std::rc::Rc;

/// The table's columns: label and order.
const COLUMNS: [(&str, QuerySort); 5] = [
    ("smart.f.artist", QuerySort::Artist),
    ("smart.f.title", QuerySort::Title),
    ("smart.f.album", QuerySort::Album),
    ("smart.f.genre", QuerySort::Genre),
    ("tracks.col_length", QuerySort::Duration),
];
/// Rows of the tree above the playlists: Local Media, Favorites and the Playlists heading.
const TREE_HEAD: u64 = 3;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
enum Source {
    #[default]
    All,
    Favorites,
    Playlist(String),
}

#[derive(Default)]
pub struct Library {
    source: Source,
    artist: Option<String>,
    album: Option<String>,
    pub(crate) search: String,
    /// The search box has the keyboard.
    pub(super) typing: bool,
    /// The column clicked last and its direction; `None` keeps the list's own order.
    sort: Option<(QuerySort, bool)>,
    /// The selected row of the table.
    row: Option<u64>,
    top: [u64; 4],
    wheel: f32,
    down: Option<Hit>,
    /// Where the slot was drawn last, for the drag listeners.
    origin: Rc<Cell<Point<Pixels>>>,
}

impl Library {
    /// What the track table lists.
    pub(crate) fn query(&self) -> LibraryQuery {
        let mut q = match &self.source {
            Source::All => LibraryQuery::default(),
            Source::Favorites => LibraryQuery { liked_only: true, liked_order: true, sort: QuerySort::Index, ..LibraryQuery::default() },
            Source::Playlist(key) => playlist_all(key),
        };
        q.artist_key.clone_from(&self.artist);
        q.album_key.clone_from(&self.album);
        if self.album.is_some() {
            q.sort = QuerySort::Index;
        }
        q.any_q = self.search.trim().to_lowercase();
        if let Some((sort, asc)) = self.sort {
            (q.sort, q.asc) = (sort, asc);
        }
        q
    }

    /// The table lists something else now.
    pub(crate) fn relist(&mut self) {
        self.row = None;
        self.top[Pane::Tracks as usize] = 0;
    }

    pub(crate) fn stop_typing(&mut self) {
        self.typing = false;
    }

    fn open(&mut self, source: Source) {
        self.source = source;
        (self.artist, self.album, self.sort) = (None, None, None);
        self.relist();
    }

    fn albums(&self) -> AlbumQuery {
        AlbumQuery { sort: AlbumSort::ByTitle, ..AlbumQuery::default() }
    }
}

impl OrbisApp {
    /// The library's search box takes the keys (Settings opens over it with fields of its own).
    pub(crate) fn amp_typing(&self) -> bool {
        self.amp.library.typing && self.nav != ActiveNav::Settings
    }

    /// `dirty` for the library slot alone.
    fn amp_slot(&self) -> Dirty {
        Dirty::Local(ViewKey::Slot(self.amp.skin.slot()))
    }

    fn amp_geometry(&self) -> Geometry {
        let (z, (w, h)) = (self.shell.zoom.max(0.1), self.shell.viewport);
        let artist_albums = self.amp.library.artist.as_ref().map(|k| self.pages.artist_detail(k).flatten().map_or(0, |d| d.albums.len() as u64));
        let one_more = |n: Option<u64>| n.unwrap_or(0) + 1; // the All row
        let mut g = Geometry { w: (w / z) as i32, h: (h / z) as i32, top: self.amp.library.top, len: [0; 4] };
        // The artist and album panes browse the whole library; favorites and playlists list only tracks.
        let browse = self.amp.library.source == Source::All;
        g.len = [
            TREE_HEAD + self.session.playlists.len() as u64,
            if browse { one_more(self.pages.artists.total()) } else { 0 },
            if browse { one_more(artist_albums.or(self.pages.albums.total())) } else { 0 },
            self.pages.tracks.total().unwrap_or(0),
        ];
        for p in Pane::ALL {
            g.top[p as usize] = g.top[p as usize].min(g.max_top(p));
        }
        g
    }

    fn amp_at(&self, p: Point<Pixels>) -> (i32, i32) {
        let (o, z) = (self.amp.library.origin.get(), self.shell.zoom.max(0.1));
        ((f32::from(p.x - o.x) / z).floor() as i32, (f32::from(p.y - o.y) / z).floor() as i32)
    }

    fn amp_mouse_down(&mut self, ev: &MouseDownEvent, cx: &mut Context<'_, Self>) {
        let (x, y) = self.amp_at(ev.position);
        let g = self.amp_geometry();
        let hit = g.hit(x, y);
        self.amp.library.typing = hit == Some(Hit::Search);
        self.amp.library.down = hit;
        match hit {
            Some(Hit::Title | Hit::Grip) => self.amp_drag_start(Win::Library),
            Some(Hit::Scroll(p)) => self.amp.library.top[p as usize] = g.top_at(p, y),
            Some(Hit::Row(p, n)) => self.amp_pick_row(p, n, ev, cx),
            Some(Hit::Head(i)) => {
                let lib = &mut self.amp.library;
                let sort = COLUMNS[i].1;
                lib.sort = Some((sort, lib.sort != Some((sort, true))));
                lib.relist();
            }
            _ => {}
        }
        self.invalidate(self.amp_slot(), cx);
    }

    fn amp_pick_row(&mut self, p: Pane, n: u64, ev: &MouseDownEvent, cx: &mut Context<'_, Self>) {
        match p {
            Pane::Tree => {
                let playlist = n.checked_sub(TREE_HEAD).and_then(|i| self.session.playlists.get(i as usize)).map(|pl| pl.key.clone());
                match (n, playlist) {
                    (0, _) => self.amp.library.open(Source::All),
                    (1, _) => self.amp.library.open(Source::Favorites),
                    (_, Some(key)) => {
                        self.amp.library.open(Source::Playlist(key.clone()));
                        self.refresh_smart_playlist(&key, |_| {});
                    }
                    _ => return,
                }
            }
            Pane::Artists => {
                let key = n.checked_sub(1).and_then(|i| self.pages.artists.row(i)).map(|a| a.key.clone());
                if n > 0 && key.is_none() {
                    return; // still loading
                }
                let lib = &mut self.amp.library;
                (lib.artist, lib.album) = (key, None);
                lib.top[Pane::Albums as usize] = 0;
                lib.relist();
            }
            Pane::Albums => {
                let key = n.checked_sub(1).and_then(|i| self.amp_album(i)).map(|a| a.0);
                if n > 0 && key.is_none() {
                    return;
                }
                self.amp.library.album = key;
                self.amp.library.relist();
            }
            Pane::Tracks => {
                self.amp.library.row = Some(n);
                if ev.button == MouseButton::Right {
                    if let Some(id) = self.pages.tracks.row(n).map(|t| t.id.clone()) {
                        self.modal = Some(ModalKind::TrackOptions(id));
                        self.invalidate_each(Dirty::modal(), cx);
                    }
                } else if ev.click_count == 2 {
                    self.amp_play(true, cx);
                }
                return;
            }
        }
        if ev.click_count == 2 && ev.button == MouseButton::Left {
            self.amp_play(false, cx);
        }
    }

    /// Key and name of row `i` of the album pane (without its All row).
    fn amp_album(&self, i: u64) -> Option<(String, String)> {
        match &self.amp.library.artist {
            Some(k) => self.pages.artist_detail(k)??.albums.get(i as usize).map(|a| (a.key.clone(), a.lead.album.clone())),
            None => self.pages.albums.row(i).map(|a| (a.cluster_key(), a.album.clone())),
        }
    }

    /// Plays the listed tracks, from the selected one or from the top.
    fn amp_play(&mut self, from_row: bool, cx: &mut Context<'_, Self>) {
        let start = self.amp.library.row.filter(|_| from_row).and_then(|n| self.pages.tracks.row(n)).map(|t| t.id.clone());
        if from_row && start.is_none() {
            return;
        }
        self.start_query_queue(self.amp.library.query(), start, false, t(self.session.locale, "widgets.cat_library"));
        self.invalidate_each([Dirty::Transport, Dirty::Track, Dirty::Queue], cx);
    }

    fn amp_mouse_move(&mut self, ev: &MouseMoveEvent, cx: &mut Context<'_, Self>) {
        match self.amp.library.down {
            Some(Hit::Title) => self.amp_drag_move(cx),
            Some(Hit::Grip) => self.amp_stretch(cx),
            Some(Hit::Scroll(p)) => {
                self.amp.library.top[p as usize] = self.amp_geometry().top_at(p, self.amp_at(ev.position).1);
                self.invalidate(self.amp_slot(), cx);
            }
            _ => {}
        }
    }

    fn amp_mouse_up(&mut self, ev: &MouseUpEvent, cx: &mut Context<'_, Self>) {
        let Some(down) = self.amp.library.down.take() else { return };
        self.amp_drag_end();
        self.invalidate(self.amp_slot(), cx);
        let (x, y) = self.amp_at(ev.position);
        if self.amp_geometry().hit(x, y) != Some(down) {
            return;
        }
        match down {
            // The page over the library closes first.
            Hit::Close if self.amp_room().0 > 0.0 => {
                self.go_home();
                self.invalidate(Dirty::All, cx);
            }
            Hit::Close => self.amp_show(Win::Library, false, cx),
            Hit::Play => self.amp_play(true, cx),
            Hit::PlayAll => self.amp_play(false, cx),
            Hit::Enqueue => {
                if let Some(id) = self.amp.library.row.and_then(|n| self.pages.tracks.row(n)).map(|t| t.id.clone()) {
                    self.enqueue(&id);
                }
                self.invalidate_each([Dirty::Queue, Dirty::Toast], cx);
            }
            Hit::EnqueueAll => {
                self.queue_edit(QueueEdit::AppendQuery { query: self.amp.library.query() });
                self.invalidate_each([Dirty::Queue, Dirty::Toast], cx);
            }
            _ => {}
        }
    }

    fn amp_scroll(&mut self, ev: &ScrollWheelEvent, cx: &mut Context<'_, Self>) {
        let (g, (x, y)) = (self.amp_geometry(), self.amp_at(ev.position));
        let Some(p) = g.pane_at(x, y) else { return };
        let row = ROW_H as f32 * self.shell.zoom.max(0.1);
        let lib = &mut self.amp.library;
        lib.wheel -= f32::from(ev.delta.pixel_delta(px(row * 3.0)).y) / row;
        let rows = lib.wheel.trunc();
        lib.wheel -= rows;
        let to = g.top[p as usize].saturating_add_signed(rows as i64).min(g.max_top(p));
        if to != lib.top[p as usize] {
            lib.top[p as usize] = to;
            self.invalidate(self.amp_slot(), cx);
        }
    }
}

/// One line of text in a skin box.
fn line([x, y, w, h]: Rect, s: impl Into<gpui::SharedString>, color: u32, p: Palette) -> Div {
    let at = |v: i32| p.px(v as f32);
    let el = div().absolute().left(at(x)).top(at(y)).w(at(w)).h(at(h)).line_height(at(h));
    el.text_color(rgb(color)).truncate().child(s.into())
}

/// Settings in the frame of the library window. Its title bar, close mark and corner are the library's, which get the mouse there.
pub fn render_page(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let (g, down) = (app.amp_geometry(), app.amp.library.down);
    let at = |v: i32| p.px(v as f32);
    let [x, y, w, h] = page_well(g.w, g.h);
    div()
        .id("amp-page")
        .absolute()
        .inset_0()
        .child(match app.amp.skin {
            Skin::Classic => paint(draw_page(g.w, g.h, down), p.m.zoom).into_any_element(),
            Skin::Float => float_paint::paint(float::page(g.w, g.h, down), p.m.zoom, app.amp.pictures()).into_any_element(),
            Skin::Cobalt => float_paint::paint(cobalt::page(g.w, g.h, down), p.m.zoom, app.amp.pictures()).into_any_element(),
        })
        // The library's keys are under the bottom edge.
        .child(div().occlude().absolute().left_0().right(at(20)).bottom_0().h(at(20)))
        .child(
            div()
                .occlude()
                .absolute()
                .left(at(x))
                .top(at(y))
                .w(at(w))
                .h(at(h))
                .px(p.px(16.0))
                .overflow_hidden()
                .child(crate::settings::render_settings_page(app, p, cx)),
        )
        .into_any_element()
}

pub fn render_library(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let (g, lib, loc, skin) = (app.amp_geometry(), &app.amp.library, app.session.locale, app.amp.skin);
    let shown = |pane: Pane| g.top[pane as usize]..(g.top[pane as usize] + g.rows(pane) + 1).min(g.len[pane as usize]);
    let query = lib.query();
    let (artist, listing, summary, albums) = (lib.artist.clone(), Listing::Tracks(query.clone()), query.clone(), Listing::Albums(lib.albums()));
    let browse = lib.source == Source::All;
    // Panes start with an All row, the listings do not.
    let below_all = |pane: Pane| shown(pane).start.saturating_sub(1)..shown(pane).end.saturating_sub(1);
    let (want_artists, want_albums, want_tracks) = (below_all(Pane::Artists), below_all(Pane::Albums), shown(Pane::Tracks));
    after_render(cx, move |pages, cx| {
        pages.tracks.set_listing(listing);
        pages.tracks.want(want_tracks, cx);
        pages.want_summary(summary, cx);
        if browse {
            pages.artists.set_listing(Listing::Artists(ArtistQuery::default()));
            pages.artists.want(want_artists, cx);
            if let Some(key) = &artist {
                pages.want_artist_detail(key, cx);
            } else {
                pages.albums.set_listing(albums);
                pages.albums.want(want_albums, cx);
            }
        }
    });

    let mut rows: Vec<AnyElement> = Vec::new();
    let mut put = |pane: Pane, n: u64, on: bool, cells: Vec<(i32, i32, String, u32)>| {
        let [x, y, w, _] = g.body(pane);
        let y = y + (n - g.top[pane as usize]) as i32 * ROW_H;
        let at = |v: i32| p.px(v as f32);
        rows.push(
            div()
                .absolute()
                .left(at(x))
                .top(at(y))
                .w(at(w))
                .h(at(ROW_H))
                .overflow_hidden()
                .when(on, |el| el.bg(rgb(skin.select())))
                .children(cells.into_iter().map(|(cx, cw, s, color)| line([cx + 4, 0, cw - 6, ROW_H], s, color, p)))
                .into_any_element(),
        );
    };
    let whole = |pane: Pane| shown(pane).take(g.rows(pane) as usize);
    for n in whole(Pane::Tree) {
        let w = g.body(Pane::Tree)[2];
        let playlist = n.checked_sub(TREE_HEAD).and_then(|i| app.session.playlists.get(i as usize));
        let (name, on) = match (n, playlist) {
            (0, _) => (t(loc, "amp.local_media").to_string(), lib.source == Source::All),
            (1, _) => (t(loc, "nav.favorites").to_string(), lib.source == Source::Favorites),
            (_, Some(pl)) => (pl.name.clone(), lib.source == Source::Playlist(pl.key.clone())),
            _ => (t(loc, "settings.stat_playlists").to_string(), false),
        };
        let indent = if n >= TREE_HEAD { 12 } else { 0 };
        put(Pane::Tree, n, on, vec![(indent, w - indent, name, skin.ink())]);
    }
    for n in whole(Pane::Artists) {
        let w = g.body(Pane::Artists)[2];
        let row = n.checked_sub(1).map(|i| app.pages.artists.row(i));
        let (name, on) = match row {
            None => (t(loc, "genres.scope_all").to_string(), lib.artist.is_none()),
            Some(Some(a)) => (a.name.clone(), lib.artist.as_ref() == Some(&a.key)),
            Some(None) => ("…".to_string(), false),
        };
        put(Pane::Artists, n, on, vec![(0, w, name, skin.ink())]);
    }
    for n in whole(Pane::Albums) {
        let w = g.body(Pane::Albums)[2];
        let row = n.checked_sub(1).map(|i| app.amp_album(i));
        let (name, on) = match row {
            None => (t(loc, "genres.scope_all").to_string(), lib.album.is_none()),
            Some(Some((key, name))) => (name, lib.album == Some(key)),
            Some(None) => ("…".to_string(), false),
        };
        put(Pane::Albums, n, on, vec![(0, w, name, skin.ink())]);
    }
    let playing = app.current_track().map(|t| t.id.as_str());
    let columns = g.columns();
    for n in whole(Pane::Tracks) {
        let cells = app.pages.tracks.row(n).map_or_else(
            || vec![(columns[0].0, columns[0].1, "…".to_string(), skin.ink())],
            |t| {
                let color = if playing == Some(t.id.as_str()) { skin.playing() } else { skin.ink() };
                let texts = [t.artist.clone(), t.title.clone(), t.album.clone(), t.primary_genre().to_string(), format_clock(t.duration)];
                columns.iter().zip(texts).map(|(c, s)| (c.0, c.1, s, color)).collect()
            },
        );
        put(Pane::Tracks, n, lib.row == Some(n), cells);
    }

    let head = |pane: Pane, key: &'static str| {
        let [x, y, w, _] = g.pane(pane);
        line([x + 5, y, w - 6, 16], t(loc, key), skin.head(), p)
    };
    let mut labels = vec![line([g.search()[0] - 46, g.search()[1], 44, 17], t(loc, "nav.search"), skin.label(), p).text_size(p.text(11.0))];
    if g.rows(Pane::Artists) > 0 {
        labels.extend([(Pane::Artists, "smart.f.artist"), (Pane::Albums, "smart.f.album")].map(|(pane, key)| head(pane, key)));
    }
    labels.extend(COLUMNS.iter().zip(columns).map(|((key, sort), (x, w))| {
        let mark = match lib.sort {
            Some((s, asc)) if s == *sort => {
                if asc {
                    " ▲"
                } else {
                    " ▼"
                }
            }
            _ => "",
        };
        let [px0, y, ..] = g.pane(Pane::Tracks);
        line([px0 + x + 5, y, w - 6, 16], format!("{}{mark}", t(loc, key)), skin.head(), p)
    }));
    if let Some(s) = app.pages.summary(&query) {
        let text = crate::i18n::tf(loc, "amp.items", &[("n", &s.count.to_string()), ("time", &format_clock(s.secs))]);
        labels.push(line(g.status(), text, skin.label(), p));
    }
    let [x, y, w, h] = g.search();
    let search = div().absolute().left(p.px(x as f32 + 4.0)).top(p.px(y as f32)).w(p.px(w as f32 - 8.0)).h(p.px(h as f32));
    let search = search.flex().items_center().child(field_text(&lib.search, "", lib.typing, 9.0, p));

    let (app_entity, origin) = (cx.entity(), lib.origin.clone());
    div()
        .id("amp-library")
        .relative()
        .size_full()
        .overflow_hidden()
        .text_size(p.text(if skin == Skin::Classic { 11.0 } else { 12.0 }))
        .on_mouse_down(MouseButton::Left, cx.listener(|this, ev, _, cx| this.amp_mouse_down(ev, cx)))
        .on_mouse_down(MouseButton::Right, cx.listener(|this, ev, _, cx| this.amp_mouse_down(ev, cx)))
        .on_scroll_wheel(cx.listener(|this, ev, _, cx| this.amp_scroll(ev, cx)))
        .child(match skin {
            Skin::Classic => paint(draw(&g, true, lib.down), p.m.zoom).into_any_element(),
            Skin::Float => float_paint::paint(float::library(&g, lib.down), p.m.zoom, app.amp.pictures()).into_any_element(),
            Skin::Cobalt => float_paint::paint(cobalt::library(&g, lib.down), p.m.zoom, app.amp.pictures()).into_any_element(),
        })
        .children(rows)
        .children(labels)
        .child(search)
        // Window-level, so a drag goes on outside the slot.
        .child(
            canvas(
                move |bounds: Bounds<Pixels>, _, _| origin.set(bounds.origin),
                move |_, (), window, _| {
                    let up = app_entity.clone();
                    window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                        if phase == DispatchPhase::Bubble {
                            app_entity.update(cx, |app, cx| app.amp_mouse_move(ev, cx));
                        }
                    });
                    window.on_mouse_event(move |ev: &MouseUpEvent, phase, _, cx| {
                        if phase == DispatchPhase::Bubble {
                            up.update(cx, |app, cx| app.amp_mouse_up(ev, cx));
                        }
                    });
                },
            )
            .absolute()
            .size_full(),
        )
        .into_any_element()
}
