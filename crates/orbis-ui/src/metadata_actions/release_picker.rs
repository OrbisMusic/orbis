use super::saved_album;
use crate::library_view::{album_tracks_query, read_query_tracks};
use crate::region_views::Dirty;
use crate::state::{ModalKind, OrbisApp};
use gpui::Context;
use orbis_mcp::metadata_online::{ReleaseCandidate, release_candidates};
use orbis_types::{AlbumMetadata, Track};

impl OrbisApp {
    /// Opens "Wrong match?" for an album and fetches up to 8 catalog candidates in the background.
    pub fn open_release_picker(&mut self, cluster_key: String, cx: &mut Context<'_, Self>) {
        let queries = self.queries.clone();
        cx.spawn(async move |this, cx| {
            let lead = read_query_tracks(&queries, album_tracks_query(&cluster_key), 1).await.and_then(|v| v.into_iter().next());
            if let Some(lead) = lead {
                let _ = this.update(cx, |app, cx| app.show_release_picker(cluster_key, lead, cx));
            }
        })
        .detach();
    }

    fn show_release_picker(&mut self, cluster_key: String, lead: Track, cx: &mut Context<'_, Self>) {
        self.engine_ui.meta.release_picker = Some((cluster_key.clone(), None));
        self.modal = Some(ModalKind::ReleasePicker(cluster_key.clone()));
        self.invalidate_each(Dirty::modal(), cx);
        let (tx, rx) = async_channel::bounded::<Vec<ReleaseCandidate>>(1);
        self.remote_bridge.spawn_bg(async move {
            let _ = tx.send(release_candidates(&lead.artist, &lead.album, 8).await).await;
        });
        cx.spawn(async move |this, cx| {
            let found = rx.recv().await.unwrap_or_default();
            let _ = this.update(cx, |app, cx| {
                // Ignore a late answer for a picker the user already closed or reopened elsewhere.
                if app.engine_ui.meta.release_picker.as_ref().is_some_and(|(ck, _)| *ck == cluster_key) {
                    app.engine_ui.meta.release_picker = Some((cluster_key, Some(found)));
                    app.invalidate_each(Dirty::meta(), cx);
                }
            });
        })
        .detach();
    }

    /// Pins (or with `None`, unpins) the album's release, then re-fetches its metadata with that choice.
    pub fn set_release_pin(&mut self, cluster_key: String, pin: Option<orbis_types::PinnedRelease>, cx: &mut Context<'_, Self>) {
        self.engine_ui.meta.release_picker = None;
        self.close_modal();
        let queries = self.queries.clone();
        cx.spawn(async move |this, cx| {
            let saved = saved_album(&queries, &cluster_key).await;
            let _ = this.update(cx, |app, cx| {
                let mut meta = (app.engine_ui.meta.albums.get(&cluster_key).cloned().or(saved))
                    .unwrap_or_else(|| AlbumMetadata { cluster_key: cluster_key.clone(), ..Default::default() });
                meta.pinned_release = pin;
                app.store_write(orbis_types::StoreWrite::AlbumMetadata(meta.clone()), |_, _| {});
                // The run below reads the pin from here: the write may still be on its way.
                app.engine_ui.meta.albums.insert(cluster_key.clone(), meta);
                app.generate_album_metadata_ai(cluster_key, cx);
            });
        })
        .detach();
    }
}
