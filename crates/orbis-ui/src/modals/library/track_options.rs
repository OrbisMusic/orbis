use super::choice_btn;
use crate::i18n::t;
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div};
use orbis_types::ListenLaterKind;

pub fn render_track_options_body(
    app: &OrbisApp,
    id: &str,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> (String, AnyElement) {
    let loc = app.session.locale;
    let Some(tr) = app.track_by_id(id).cloned() else {
        return (
            t(loc, "modal.track_options").into(),
            div().into_any_element(),
        );
    };
    let liked = app.session.liked.contains(&tr.id);
    let in_later = app.is_in_listen_later(ListenLaterKind::Track, &tr.id);
    let artist_later = app.is_in_listen_later(ListenLaterKind::Artist, &tr.artist);
    let (id1, id2, id3, id4, id5, id6, id7, artist_name) = (
        tr.id.clone(),
        tr.id.clone(),
        tr.id.clone(),
        tr.id.clone(),
        tr.id.clone(),
        tr.id.clone(),
        tr.id.clone(),
        tr.artist.clone(),
    );
    let body = div()
        .flex()
        .flex_col()
        .gap(p.px(4.0))
        .child(
            div()
                .mb(p.px(8.0))
                .text_size(p.text(13.0))
                .text_color(p.subtle)
                .child(format!("{} · {}", tr.artist, tr.album)),
        )
        .child(choice_btn(
            "opt-ai-meta",
            "sparkles",
            "AI Metadata & Lyrics",
            p,
            move |this, cx| {
                if this.engine_ui.meta.track_meta.contains_key(&id7) {
                    this.open_track_metadata(&id7, cx);
                } else {
                    this.generate_track_metadata_ai(id7.clone(), true, cx);
                }
                cx.notify();
            },
            cx,
        ))
        .child(choice_btn(
            "opt-q",
            "list-music",
            t(loc, "modal.add_to_queue"),
            p,
            move |this, cx| {
                this.enqueue(&id1);
                this.close_modal();
                cx.notify();
            },
            cx,
        ))
        .child(choice_btn(
            "opt-later",
            "clock-check",
            t(
                loc,
                if in_later {
                    "later.remove_track"
                } else {
                    "later.add_track"
                },
            ),
            p,
            move |this, cx| {
                this.toggle_listen_later_track(&id5);
                this.close_modal();
                cx.notify();
            },
            cx,
        ))
        .child(choice_btn(
            "opt-later-art",
            "clock-check",
            t(
                loc,
                if artist_later {
                    "later.remove_artist"
                } else {
                    "later.add_artist"
                },
            ),
            p,
            move |this, cx| {
                this.toggle_listen_later_artist(&artist_name);
                this.close_modal();
                cx.notify();
            },
            cx,
        ))
        .child(choice_btn(
            "opt-like",
            if liked { "heart-fill" } else { "heart" },
            t(
                loc,
                if liked {
                    "modal.remove_favorite"
                } else {
                    "modal.add_favorite"
                },
            ),
            p,
            move |this, cx| {
                this.toggle_like(&id2);
                cx.notify();
            },
            cx,
        ))
        .child(choice_btn(
            "opt-pl",
            "plus",
            t(loc, "modal.add_to_playlist"),
            p,
            move |this, cx| {
                this.modal = Some(ModalKind::AddToPlaylist(id3.clone()));
                cx.notify();
            },
            cx,
        ))
        .child(choice_btn(
            "opt-tags",
            "tag",
            t(loc, "tags.edit_action"),
            p,
            move |this, cx| {
                this.open_tag_editor(&id6);
                cx.notify();
            },
            cx,
        ))
        .child(choice_btn(
            "opt-alb",
            "disc-3",
            t(loc, "modal.view_album"),
            p,
            move |this, cx| {
                this.modal = Some(ModalKind::AlbumDetail(id4.clone()));
                cx.notify();
            },
            cx,
        ))
        .into_any_element();
    (tr.title, body)
}
