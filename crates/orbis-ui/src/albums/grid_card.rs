use crate::album_card::{AlbumCardData, album_card};
use crate::library_view::album_tracks_query;
use crate::rating::album_key;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context};
use orbis_types::Track;

/// One grid card from its album's lead track; Play plays the album from its first track.
pub(super) fn render_grid_card(
    pos: (usize, usize),
    card_h: f32,
    lead: &Track,
    live_key: Option<&str>,
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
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
    album_card(pos, card_h, &card, (playing, rating), on_play, p, cx)
}
