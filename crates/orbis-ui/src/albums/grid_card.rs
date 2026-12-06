use crate::album_card::{AlbumCardData, album_card};
use crate::library_view::album_tracks_query;
use crate::rating::album_key;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::view_controls::{FocusKind, render_focus_panel};
use gpui::{AnyElement, Context};
use orbis_types::Track;

pub(super) fn render_albums_focus(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Option<AnyElement> {
    render_focus_panel(
        app,
        "albums",
        app.album_focus_open,
        FocusKind::Full {
            format: app.album_focus_format.clone(),
            genre: app.album_focus_genre.clone(),
            min_rating: app.album_min_rating,
            set_format: |a, v| a.album_focus_format = v,
            set_genre: |a, v| a.album_focus_genre = v,
            set_rating: |a, v| a.album_min_rating = v,
            clear: |a| {
                a.album_focus_format = None;
                a.album_focus_genre = None;
                a.album_min_rating = 0;
            },
        },
        p,
        cx,
    )
}

/// One grid card from its album's lead track; Play plays the album from its first track.
pub(super) fn render_grid_card(
    pos_idx: ((usize, usize), usize),
    card_h: f32,
    lead: &Track,
    live_key: Option<&str>,
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let (pos, item_idx) = pos_idx;
    let key = lead.cluster_key();
    let card = AlbumCardData {
        key: key.clone(),
        lead_id: lead.id.clone(),
        album: lead.album.clone(),
        artist: lead.artist.clone(),
        cover_path: lead.cover_path.clone(),
        track_ids: Vec::new().into(),
    };
    let (playing, rating) = (live_key == Some(key.as_str()), app.rating(&album_key(&key)));
    let (lead_id, name) = (lead.id.clone(), lead.album.clone());
    let on_play = move |this: &mut OrbisApp| {
        if this.current_track().is_some_and(|c| c.cluster_key() == key) {
            this.toggle_play();
        } else {
            // shortcut: with shuffle on the lead anchors it (the old first track, the lead unless it lacks a cover).
            let start = this.session.shuffle.then(|| lead_id.clone());
            this.start_query_queue(album_tracks_query(&key), start, false, name.clone());
        }
    };
    album_card(pos, card_h, &card, (playing, rating), app.alpha_flash_for_album(item_idx), on_play, p, cx)
}
