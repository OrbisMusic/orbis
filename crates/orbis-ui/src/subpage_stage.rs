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
use crate::tracks::{render_tracks_page, render_tracks_toolbar};
use crate::user_tags::render_tags_page;
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*};

pub(crate) fn render_subpage_stage(app: &OrbisApp, nav: &ActiveNav, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    // One scroll offset per page (and per list vs detail view), so switching pages starts at the top.
    let detail = app.selected_album.is_some() || app.artists_view.selected_artist.is_some() || app.tracks_view.selected_track.is_some();
    let scroll = app.nav_history.current_scroll();
    let filter_bar = app.active_table_scope().and_then(|scope| render_tracks_toolbar(scope, app, p, cx));
    let alpha_bar = crate::alpha_bar::view::render_alpha_bar(app, &scroll, p, cx);
    let base = div()
        .id(SharedString::from(format!("main-scroll-{nav:?}-{detail}")))
        .size_full()
        .bg(p.canvas)
        .px(p.px(app.layout.main_pad_x))
        .when(*nav == app.nav && !matches!(nav, ActiveNav::Settings), |el| el.track_scroll(&scroll))
        .when(!detail && matches!(nav, ActiveNav::Albums | ActiveNav::Artists | ActiveNav::Tracks), |el| {
            el.on_scroll_wheel(cx.listener(|this, _, _, cx| this.bump_alpha_bar(cx)))
        })
        .when(filter_bar.is_some(), |el| el.pb(p.px(56.0)));
    let page = match nav {
        ActiveNav::Tracks => base.overflow_y_scroll().child(render_tracks_page(app, p, cx)).into_any_element(),
        ActiveNav::Search => base.overflow_y_scroll().child(render_search_page(app, p, cx)).into_any_element(),
        ActiveNav::History => base.overflow_y_scroll().child(render_history_page(app, p, cx)).into_any_element(),
        ActiveNav::Albums => base.overflow_y_scroll().child(render_albums_page(app, p, cx)).into_any_element(),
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
        ActiveNav::MadeForYou => base.overflow_y_scroll().child(crate::made_for_you::render_made_for_you_page(app, p, cx)).into_any_element(),
        ActiveNav::Mix(key) => base.overflow_y_scroll().child(crate::made_for_you::render_mix_page(app, key, p, cx)).into_any_element(),
        ActiveNav::Playlist(key) => base.overflow_y_scroll().child(render_playlist_page(app, key, p, cx)).into_any_element(),
        ActiveNav::Home => base.into_any_element(),
    };
    div()
        .relative()
        .flex_1()
        .min_w(p.px(0.0))
        .h_full()
        .child(page)
        .children(alpha_bar)
        .when_some(filter_bar, |el, bar| el.child(div().absolute().bottom(p.px(16.0)).left_0().right_0().px(p.px(20.0)).flex().justify_center().child(bar)))
        .into_any_element()
}
