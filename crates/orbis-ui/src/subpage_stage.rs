use crate::albums::render_albums_page;
use crate::artists::render_artists_page;
use crate::composers::render_composers_page;
use crate::compositions::render_compositions_page;
use crate::favorites::render_favorites_page;
use crate::genres::render_genres_page;
use crate::history::render_history_page;
use crate::listen_later::render_listen_later_page;
use crate::playlist::render_playlist_page;
use crate::queue::render_queue_page;
use crate::radio::render_live_radio_page;
use crate::search::render_search_page;
use crate::settings::render_settings_page;
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use crate::tracks::render_tracks_page;
use crate::user_tags::render_tags_page;
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};

pub(crate) fn render_subpage_stage(app: &OrbisApp, nav: &ActiveNav, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let base = div().id("main-scroll").flex_1().min_w(p.px(0.0)).h_full().bg(p.canvas).px(p.px(app.layout.main_pad_x));
    match nav {
        ActiveNav::Tracks if app.tracks_view.selected_track.is_some() => base.overflow_y_scroll().child(render_tracks_page(app, p, cx)).into_any_element(),
        ActiveNav::Tracks => base.overflow_hidden().flex().flex_col().child(render_tracks_page(app, p, cx)).into_any_element(),
        ActiveNav::Search => base.overflow_hidden().flex().flex_col().child(render_search_page(app, p, cx)).into_any_element(),
        ActiveNav::History => base.overflow_hidden().flex().flex_col().child(render_history_page(app, p, cx)).into_any_element(),
        ActiveNav::Albums if app.selected_album.is_none() => base.overflow_hidden().flex().flex_col().child(render_albums_page(app, p, cx)).into_any_element(),
        ActiveNav::Albums => base.overflow_y_scroll().child(render_albums_page(app, p, cx)).into_any_element(),
        ActiveNav::Artists if app.artists_view.selected_artist.is_none() => base.overflow_hidden().flex().flex_col().child(render_artists_page(app, p, cx)).into_any_element(),
        ActiveNav::Artists => base.overflow_y_scroll().child(render_artists_page(app, p, cx)).into_any_element(),
        ActiveNav::Settings => base.overflow_hidden().flex().flex_col().child(render_settings_page(app, p, cx)).into_any_element(),
        ActiveNav::Genres => base.overflow_y_scroll().child(render_genres_page(app, p, cx)).into_any_element(),
        ActiveNav::Queue => base.overflow_y_scroll().child(render_queue_page(app, p, cx)).into_any_element(),
        ActiveNav::Favorites => base.overflow_y_scroll().child(render_favorites_page(app, p, cx)).into_any_element(),
        ActiveNav::ListenLater => base.overflow_y_scroll().child(render_listen_later_page(app, p, cx)).into_any_element(),
        ActiveNav::Bookmarks => base.overflow_y_scroll().child(crate::bookmarks::render_bookmarks_page(app, p, cx)).into_any_element(),
        ActiveNav::Tags => base.overflow_y_scroll().child(render_tags_page(app, p, cx)).into_any_element(),
        ActiveNav::Composers => base.overflow_y_scroll().child(render_composers_page(app, p, cx)).into_any_element(),
        ActiveNav::Compositions => base.overflow_y_scroll().child(render_compositions_page(app, p, cx)).into_any_element(),
        ActiveNav::LiveRadio => base.overflow_y_scroll().child(render_live_radio_page(app, p, cx)).into_any_element(),
        ActiveNav::Playlist(key) => base.overflow_y_scroll().child(render_playlist_page(app, key, p, cx)).into_any_element(),
        ActiveNav::Home => base.into_any_element(),
    }
}
