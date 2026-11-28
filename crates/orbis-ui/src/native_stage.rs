//! Native `stage` slot: the active nav router (Home deck + library pages).

use crate::albums::render_albums_page;
use crate::deck_materializer::render_deck_stage_widgets;
use crate::favorites::render_favorites_page;
use crate::genres::render_genres_page;
use crate::hero::render_hero;
use crate::history::render_history_page;
use crate::listen_later::render_listen_later_page;
use crate::playlist::render_playlist_page;
use crate::queue::render_queue_page;
use crate::settings::render_settings_page;
use crate::shelf::render_shelf;
use crate::state::{ActiveNav, OrbisApp};
use crate::theme::Palette;
use crate::topbar::render_topbar;
use crate::track_list::render_up_next;
use crate::tracks::render_tracks_page;
use crate::vu_spectrum_canvas::render_spectrum_canvas;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_deck::SlotKind;
use orbis_types::MeterTapSnapshot;

/// Renders the stage for the current `app.nav`.
pub fn render_stage(
    app: &OrbisApp,
    p: Palette,
    live_meter: &MeterTapSnapshot,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let nav = app.nav.clone();
    render_page(app, &nav, p, live_meter, cx)
}

/// Renders one nav page; used by `stage` and by the per-page native slots.
pub fn render_page(
    app: &OrbisApp,
    nav: &ActiveNav,
    p: Palette,
    live_meter: &MeterTapSnapshot,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let base = div()
        .id("main-scroll")
        .flex_1()
        .min_w(p.px(0.0))
        .h_full()
        .bg(p.canvas)
        .px(p.px(app.layout.main_pad_x));
    let fill = |el: AnyElement| {
        div()
            .id("main-scroll")
            .flex_1()
            .min_w(p.px(0.0))
            .h_full()
            .bg(p.canvas)
            .px(p.px(app.layout.main_pad_x))
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(el)
            .into_any_element()
    };
    let body = match nav {
        ActiveNav::Home => return render_home(app, p, live_meter, cx),
        ActiveNav::Tracks => return fill(render_tracks_page(app, p, cx)),
        ActiveNav::History => return fill(render_history_page(app, p, cx)),
        ActiveNav::Albums if app.selected_album.is_none() => {
            return fill(render_albums_page(app, p, cx));
        }
        ActiveNav::Albums => render_albums_page(app, p, cx),
        ActiveNav::Settings => render_settings_page(app, p, cx),
        ActiveNav::Genres => render_genres_page(app, p, cx),
        ActiveNav::Queue => render_queue_page(app, p, cx),
        ActiveNav::Favorites => render_favorites_page(app, p, cx),
        ActiveNav::ListenLater => render_listen_later_page(app, p, cx),
        ActiveNav::Playlist(key) => render_playlist_page(app, key, p, cx),
    };
    base.overflow_y_scroll().child(body).into_any_element()
}

fn render_home(
    app: &OrbisApp,
    p: Palette,
    live_meter: &MeterTapSnapshot,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    let slots = app.session.slots;
    let mut legacy = Vec::new();
    app.engine_ui
        .deck_bundle
        .layout
        .root
        .collect_visible_slots(&mut legacy);
    let extra_spec =
        (slots.show_vu_strip && !legacy.contains(&SlotKind::Spectrum)).then(|| live_meter.clone());
    let mut stack = Vec::new();
    if slots.show_hero {
        stack.push(render_hero(app, p, cx));
    }
    if slots.show_shelf {
        stack.push(render_shelf(app, p, cx));
    }
    if slots.show_up_next {
        stack.push(render_up_next(app, p, cx));
    }
    div()
        .id("main-scroll")
        .flex_1()
        .min_w(p.px(0.0))
        .h_full()
        .bg(p.canvas)
        .px(p.px(app.layout.main_pad_x))
        .overflow_y_scroll()
        .child(render_topbar(p, app.session.locale))
        .when_some(extra_spec, |el, snap| {
            el.child(
                div()
                    .mb(p.px(14.0))
                    .child(render_spectrum_canvas(snap, 48, p)),
            )
        })
        .children(render_deck_stage_widgets(app, live_meter, p, cx))
        .child(
            div()
                .w_full()
                .min_w(p.px(0.0))
                .flex()
                .flex_col()
                .gap(p.px(14.0))
                .children(stack),
        )
        .into_any_element()
}
