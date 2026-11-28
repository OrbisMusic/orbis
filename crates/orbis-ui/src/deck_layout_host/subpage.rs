use crate::albums::render_albums_page;
use crate::favorites::render_favorites_page;
use crate::genres::render_genres_page;
use crate::history::render_history_page;
use crate::listen_later::render_listen_later_page;
use crate::playlist::render_playlist_page;
use crate::queue::render_queue_page;
use crate::settings::render_settings_page;
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use crate::tracks::render_tracks_page;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div,
};

pub(super) fn render_subpage_stage(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let base = div()
        .id("main-scroll")
        .flex_1()
        .min_w(p.px(0.0))
        .h_full()
        .bg(p.canvas)
        .px(p.px(app.layout.main_pad_x));
    match &app.nav {
        ActiveNav::Tracks => base
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(render_tracks_page(app, p, cx))
            .into_any_element(),
        ActiveNav::History => base
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(render_history_page(app, p, cx))
            .into_any_element(),
        ActiveNav::Albums if app.selected_album.is_none() => base
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(render_albums_page(app, p, cx))
            .into_any_element(),
        ActiveNav::Albums => base
            .overflow_y_scroll()
            .child(render_albums_page(app, p, cx))
            .into_any_element(),
        ActiveNav::Settings => base
            .overflow_y_scroll()
            .child(render_settings_page(app, p, cx))
            .into_any_element(),
        ActiveNav::Genres => base
            .overflow_y_scroll()
            .child(render_genres_page(app, p, cx))
            .into_any_element(),
        ActiveNav::Queue => base
            .overflow_y_scroll()
            .child(render_queue_page(app, p, cx))
            .into_any_element(),
        ActiveNav::Favorites => base
            .overflow_y_scroll()
            .child(render_favorites_page(app, p, cx))
            .into_any_element(),
        ActiveNav::ListenLater => base
            .overflow_y_scroll()
            .child(render_listen_later_page(app, p, cx))
            .into_any_element(),
        ActiveNav::Playlist(key) => base
            .overflow_y_scroll()
            .child(render_playlist_page(app, key, p, cx))
            .into_any_element(),
        ActiveNav::Home => base.into_any_element(),
    }
}
