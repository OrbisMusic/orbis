pub mod card;
pub mod detail;
mod grid;
#[cfg(test)]
pub(crate) mod old_grid;
#[cfg(test)]
mod oracle_tests;
mod profile;
pub mod state;
#[cfg(test)]
mod tests;

pub use state::ArtistsViewState;

use self::detail::render_artist_detail;
use self::grid::render_artists_grid_body;
use self::state::{next_sort, sort_label_key};
use crate::album_card::{FilterControlSpec, render_filter_control};
use crate::i18n::{t, tf};
use crate::library_view::after_render;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::view_controls::{FocusHandlers, FocusSpec, render_focus_fav_controls, render_focus_panel, render_play_shuffle_pill, render_sort_select};
use gpui::{AnyElement, Context, FontWeight, ParentElement, Styled, div, prelude::*};
use orbis_types::QueueFill;

impl OrbisApp {
    /// Plays the artists the grid lists, artist by artist in its order; Shuffle starts anywhere, Play on its first track.
    fn play_artists(&mut self, shuffle: bool) {
        if self.pages.artists.total().unwrap_or(0) == 0 {
            return;
        }
        let (query, source) = (self.artists_view.query(), t(self.session.locale, "artists.title").to_string());
        self.start_fill_queue(shuffle, source, move |shuffle_seed| QueueFill::Artists { query, from_start: !shuffle, shuffle_seed });
    }

    /// Plays `track_id` within the artist page table's current sort and column filters.
    pub fn play_from_artist_table(&mut self, track_id: &str) {
        if self.current_track().is_some_and(|cur| cur.id == track_id) {
            self.toggle_play();
            return;
        }
        let Some(key) = self.artists_view.selected_artist.clone() else { return };
        let query = orbis_types::library_query::LibraryQuery { artist_key: Some(key), ..self.artists_view.table.to_query() };
        let source = self.track_by_id(track_id).map(|t| t.artist.clone()).unwrap_or_default();
        self.start_query_queue(query, Some(track_id.to_string()), false, source);
    }
}

pub fn render_artists_page(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    if let Some(selected_key) = app.artists_view.selected_artist.as_deref() {
        return render_artist_detail(app, selected_key, p, cx);
    }

    let v = &app.artists_view;
    let shown = app.pages.artists.total().unwrap_or(0);
    let filtered = v.fav_only || !v.filter.trim().is_empty() || v.focus_format.is_some() || v.focus_genre.is_some() || v.min_rating > 0;
    // The library's artist count, once read, while the grid keeps fewer of them.
    let total_n = if filtered { app.pages.artist_total().unwrap_or(shown) } else { shown };
    if filtered || v.focus_open {
        let need_total = filtered;
        let need_facets = v.focus_open || filtered;
        after_render(cx, move |pages, cx| {
            if need_total {
                pages.want_artist_total(cx);
            }
            if need_facets {
                pages.want_facets(cx);
            }
        });
    }
    let can_play = shown > 0;
    let count_arg = if shown == total_n { total_n.to_string() } else { format!("{shown} / {total_n}") };
    let count_text = tf(loc, "artists.count", &[("n", &count_arg)]);

    let play_pill = render_play_shuffle_pill(
        "artists",
        None,
        t(loc, "hero.play"),
        t(loc, "genres.shuffle"),
        can_play,
        p,
        |this| this.play_artists(false),
        |this| this.play_artists(true),
        cx,
    );

    let fav_on = app.artists_view.fav_only;
    let header_actions = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_end()
        .gap(p.px(8.0))
        .child(render_filter_control(
            app,
            FilterControlSpec {
                id_prefix: "artists",
                placeholder_key: "artists.filter_placeholder",
                active: app.artists_view.filter_active,
                query: &app.artists_view.filter,
                on_activate: |this| this.artists_view.filter_active = true,
                on_clear: |this| this.artists_view.clear_filter(),
            },
            p,
            cx,
        ))
        .child(render_sort_select("artists-sort", app.artists_view.sort, next_sort, sort_label_key, |a, v| a.artists_view.sort = v, 36.0, app, p, cx))
        .child({
            let focus_on = v.focus_open || v.focus_format.is_some() || v.focus_genre.is_some() || v.min_rating > 0;
            render_focus_fav_controls(
                "artists",
                focus_on,
                fav_on,
                p,
                loc,
                |a, cx| {
                    a.artists_view.filter_active = false;
                    a.toggle_focus("artists", a.artists_view.focus_open, |app, v| app.artists_view.focus_open = v, cx);
                },
                |a| a.artists_view.fav_only = !a.artists_view.fav_only,
                cx,
            )
        })
        .child(play_pill);

    let grid_body = render_artists_grid_body(app, fav_on, p, cx);

    div()
        .id("artists-page")
        .w_full()
        .flex()
        .flex_col()
        .child(
            div()
                .mt(p.px(42.0))
                .pt(p.px(8.0))
                .mb(p.px(16.0))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(p.px(12.0))
                .child(
                    div()
                        .flex()
                        .items_end()
                        .child(
                            div()
                                .text_size(p.text(32.0))
                                .line_height(p.px(36.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(p.ink)
                                .child(t(loc, "artists.title")),
                        )
                        .child(div().text_size(p.text(32.0)).line_height(p.px(36.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child("."))
                        .child(div().ml(p.px(12.0)).pb(p.px(4.5)).text_size(p.text(13.5)).line_height(p.px(16.0)).text_color(p.muted).child(count_text)),
                )
                .child(header_actions),
        )
        .children(render_focus_panel(
            app,
            FocusSpec {
                id_prefix: "artists",
                open: v.focus_open,
                format: v.focus_format.clone(),
                genre: v.focus_genre.clone(),
                min_rating: v.min_rating,
                classical: None,
            },
            FocusHandlers {
                set_format: |a, val| a.artists_view.focus_format = val,
                set_genre: |a, val| a.artists_view.focus_genre = val,
                set_rating: |a, val| a.artists_view.min_rating = val,
                toggle_lossless: None,
                toggle_hires: None,
                clear_all: |a| {
                    a.artists_view.focus_format = None;
                    a.artists_view.focus_genre = None;
                    a.artists_view.min_rating = 0;
                },
            },
            p,
            cx,
        ))
        .child(grid_body)
        .into_any_element()
}
