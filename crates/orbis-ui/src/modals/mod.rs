mod library;
mod system;

use crate::assets::icon_svg;
use crate::i18n::t;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::track_list::render_track_row;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};

pub(crate) fn choice_btn(
    id: impl Into<SharedString>,
    ico: &'static str,
    label: impl Into<SharedString>,
    p: Palette,
    on_press: impl Fn(&mut OrbisApp, &mut Context<OrbisApp>) + 'static,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    div()
        .id(id.into())
        .w_full()
        .px(px(12.0))
        .py(px(10.0))
        .rounded(px(8.0))
        .flex()
        .items_center()
        .gap(px(12.0))
        .cursor_pointer()
        .hover(|s| s.bg(p.active_bg))
        .child(icon_svg(ico, 17.0, p.accent))
        .child(div().text_size(px(13.8)).text_color(p.ink).child(label.into()))
        .on_click(cx.listener(move |this, _, _, cx| on_press(this, cx)))
        .into_any_element()
}

pub fn render_modal(app: &OrbisApp, kind: &ModalKind, p: Palette, cx: &mut Context<OrbisApp>) -> AnyElement {
    let (title, body): (String, AnyElement) = match kind {
        ModalKind::Search => library::render_search_body(app, p, cx),
        ModalKind::Mixes => library::render_mixes_body(app, p, cx),
        ModalKind::Albums => library::render_albums_body(app, p, cx),
        ModalKind::Tracks => {
            let mut rows = Vec::with_capacity(app.tracks.len());
            for t in &app.tracks {
                rows.push(render_track_row(t, &format!("m-tr-{}", t.id), None, false, false, p, cx));
            }
            (t(app.session.locale, "modal.tracks_title").into(), div().flex().flex_col().children(rows).into_any_element())
        }
        ModalKind::Queue => library::render_queue_body(app, p, cx),
        ModalKind::Favorites => library::render_favorites_body(app, p, cx),
        ModalKind::AlbumDetail(id) => library::render_album_detail_body(app, id, p, cx),
        ModalKind::TrackOptions(id) => library::render_track_options_body(app, id, p, cx),
        ModalKind::PlaylistDetail(key) => system::render_playlist_body(app, key, p, cx),
        ModalKind::NewPlaylist(track_id) => system::render_new_playlist_body(app, track_id.clone(), p, cx),
        ModalKind::AddToPlaylist(track_id) => system::render_add_to_playlist_body(app, track_id, p, cx),
        ModalKind::FidelityLedger => system::render_fidelity_body(app, p, cx),
        ModalKind::DeckStudio => system::render_deck_studio_body(app, p, cx),
        ModalKind::Profile => system::render_profile_body(app, p, cx),
        ModalKind::Shortcuts => system::render_shortcuts_body(app.session.locale, p),
    };

    div()
        .id("modal-backdrop")
        .absolute()
        .inset_0()
        .bg(p.backdrop)
        .flex()
        .items_center()
        .justify_center()
        .on_click(cx.listener(|this, _, _, cx| {
            this.modal = None;
            cx.notify();
        }))
        .child(
            div()
                .id("modal-card")
                .w(px(508.0))
                .max_h(px(640.0))
                .rounded(px(18.0))
                .bg(p.modal)
                .border_1()
                .border_color(p.edge)
                .flex()
                .flex_col()
                .overflow_hidden()
                .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
                .child(
                    div()
                        .px(px(20.0))
                        .py(px(15.0))
                        .border_b_1()
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(div().text_size(px(19.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(title))
                        .child(
                            div()
                                .id("modal-close")
                                .size(px(30.0))
                                .rounded(px(999.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .hover(|s| s.bg(p.active_bg))
                                .child(icon_svg("x", 16.0, p.subtle))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.modal = None;
                                    cx.notify();
                                })),
                        ),
                )
                .child(div().id("modal-scroll").p(px(20.0)).overflow_y_scroll().child(body)),
        )
        .into_any_element()
}
