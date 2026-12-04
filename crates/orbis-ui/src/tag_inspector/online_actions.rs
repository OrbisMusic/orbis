use super::InspectorTab;
use super::artwork_tab::decode_render_preview;
use super::state::OnlineSourceFilter;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;
use crate::state::OrbisApp;
use gpui::Context;
use orbis_mcp::metadata_online::{
    OnlineRelease, ReleaseCandidate, discogs_candidates, discogs_release_by_id, download_image_bytes, itunes_release_by_id, mb_release_by_id, release_candidates,
};
use orbis_types::{CoverEdit, TagFieldId};

impl OrbisApp {
    pub fn search_online_releases(&mut self, cx: &mut Context<'_, Self>) {
        let onl = &mut self.engine_ui.tag_inspector.online;
        onl.search_gen = onl.search_gen.wrapping_add(1);
        let req_gen = onl.search_gen;
        onl.searching = true;
        onl.error = None;
        let (src, artist, album, barcode) = (onl.source, onl.artist.clone(), onl.album.clone(), onl.barcode.clone());
        let (tx, rx) = async_channel::bounded(1);
        self.remote_bridge.spawn_bg(async move {
            let tok = orbis_mcp::keychain::discogs_token();
            let list = match src {
                OnlineSourceFilter::MusicBrainz => release_candidates(&artist, &album, 8).await.into_iter().filter(|c| c.source == "MusicBrainz").collect(),
                OnlineSourceFilter::ITunes => release_candidates(&artist, &album, 8).await.into_iter().filter(|c| c.source == "iTunes").collect(),
                OnlineSourceFilter::Discogs => discogs_candidates(&artist, &album, None, Some(&barcode), 10, tok.as_deref()).await,
                OnlineSourceFilter::All => {
                    let (mut a, b) =
                        (release_candidates(&artist, &album, 6).await, discogs_candidates(&artist, &album, None, Some(&barcode), 6, tok.as_deref()).await);
                    a.extend(b);
                    a
                }
            };
            let _ = tx.send_blocking(list);
        });
        cx.spawn(async move |this, cx| {
            if let Ok(list) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    if app.engine_ui.tag_inspector.online.search_gen != req_gen {
                        return;
                    }
                    app.engine_ui.tag_inspector.online.searching = false;
                    app.engine_ui.tag_inspector.online.candidates = list;
                    app.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
                });
            }
        })
        .detach();
    }

    pub(super) fn fetch_online_candidate(&mut self, cand: ReleaseCandidate, cx: &mut Context<'_, Self>) {
        self.engine_ui.tag_inspector.online.search_gen = self.engine_ui.tag_inspector.online.search_gen.wrapping_add(1);
        let req_gen = self.engine_ui.tag_inspector.online.search_gen;
        self.engine_ui.tag_inspector.online.fetching_release = true;
        let (tx, rx) = async_channel::bounded(1);
        self.remote_bridge.spawn_bg(async move {
            let tok = orbis_mcp::keychain::discogs_token();
            let rel: Option<OnlineRelease> = match cand.source {
                "MusicBrainz" => mb_release_by_id(&cand.id).await,
                "iTunes" => match cand.id.parse::<u64>() {
                    Ok(id) => itunes_release_by_id(id).await,
                    Err(_) => None,
                },
                "Discogs" => discogs_release_by_id(&cand.id, tok.as_deref()).await,
                _ => None,
            };
            let _ = tx.send_blocking(rel);
        });
        cx.spawn(async move |this, cx| {
            if let Ok(rel) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    if app.engine_ui.tag_inspector.online.search_gen != req_gen {
                        return;
                    }
                    app.engine_ui.tag_inspector.online.fetching_release = false;
                    app.engine_ui.tag_inspector.online.selected = rel;
                    app.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
                });
            }
        })
        .detach();
    }

    pub(super) fn stage_selected_online_release(&mut self, cx: &mut Context<'_, Self>) {
        let Some(rel) = self.engine_ui.tag_inspector.online.selected.clone() else { return };
        let st = &mut self.engine_ui.tag_inspector;
        if !rel.album_title.is_empty() {
            st.set_field_text(TagFieldId::Album, rel.album_title);
        }
        if !rel.artist.is_empty() {
            st.set_field_text(TagFieldId::AlbumArtist, rel.artist);
        }
        if let Some(year) = rel.release_date.as_deref().and_then(|d| d.get(..4)) {
            st.set_field_text(TagFieldId::Year, year);
        }
        if let Some(g) = rel.genre {
            st.set_field_text(TagFieldId::Genre, g);
        }
        if let Some(l) = rel.label {
            st.set_field_text(TagFieldId::Label, l);
        }
        if let Some(cat) = rel.catalog_number {
            st.set_field_text(TagFieldId::CatalogNumber, cat);
        }
        if let Some(bc) = rel.barcode {
            st.set_field_text(TagFieldId::Barcode, bc);
        }
        if let Some(tot) = rel.total_tracks {
            st.set_field_text(TagFieldId::TrackTotal, tot.to_string());
        }
        if let Some(td) = rel.total_discs {
            st.set_field_text(TagFieldId::DiscTotal, td.to_string());
        }
        if st.summary.as_ref().is_some_and(|s| s.track_count == 1)
            && let Some(first) = rel.tracks.first()
        {
            st.set_field_text(TagFieldId::Title, &first.title);
            if let Some(n) = first.track_number {
                st.set_field_text(TagFieldId::TrackNumber, n.to_string());
            }
        }
        st.tab = InspectorTab::Tags;
        self.invalidate(Dirty::Layer(LayerKind::Drawers), cx);
    }

    pub(super) fn stage_selected_online_cover(&mut self, cx: &mut Context<'_, Self>) {
        let Some(url) = self.engine_ui.tag_inspector.online.selected.as_ref().and_then(|r| r.cover_url.clone()) else {
            return;
        };
        let (tx, rx) = async_channel::bounded(1);
        self.remote_bridge.spawn_bg(async move {
            let _ = tx.send_blocking(download_image_bytes(&url).await);
        });
        cx.spawn(async move |this, cx| {
            let Ok(Some((bytes, mime))) = rx.recv().await else { return };
            let dec = cx.background_executor().spawn(async move { decode_render_preview(&bytes).map(|(r, ..)| (bytes, mime, r)) }).await;
            let _ = this.update(cx, |app, cx| {
                if let Some((bytes, mime, rimg)) = dec {
                    app.engine_ui.tag_inspector.art.staged = Some(CoverEdit::Replace { bytes, mime });
                    app.engine_ui.tag_inspector.art.staged_img = Some(rimg);
                    app.engine_ui.tag_inspector.tab = InspectorTab::Artwork;
                    app.toast_success(t(app.session.locale, "tags.onl_cover_staged"));
                    app.invalidate_each([Dirty::Layer(LayerKind::Drawers), Dirty::Toast], cx);
                }
            });
        })
        .detach();
    }
}
