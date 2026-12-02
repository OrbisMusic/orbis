use crate::core_facade::CoreAudioFacade;
use crate::i18n::{t, tf};
use crate::state::{ModalKind, OrbisApp};
use orbis_types::{AlbumEdition, AlbumGraphDetails, FacetBucket, LensBookmark, LensCriteria, OrbisCommand, OrbisResponse};

pub const QUICK_USER_TAGS: &[&str] = &["Late Night", "Reference", "Audiophile", "Chill", "Workout"];

/// Per-view IPC read cache preventing blocking SQLite RPCs from firing on every 30-120Hz GPUI render frame.
#[derive(Default)]
pub struct UiIpcCache {
    pub bookmarks: Option<Vec<LensBookmark>>,
    pub user_tags: Option<Vec<FacetBucket>>,
    pub track_tags: Option<(String, Vec<String>)>,
    pub album_graph: Option<(String, AlbumGraphDetails)>,
    pub album_editions: Option<(String, Vec<AlbumEdition>)>,
}

impl UiIpcCache {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    // Each read asks the core once and holds an empty answer until the real one lands (and redraws); a keyed answer
    // is kept only while the view still shows that key.

    pub fn bookmarks(&mut self, audio: &CoreAudioFacade) -> Vec<LensBookmark> {
        if self.bookmarks.is_none() {
            self.bookmarks = Some(Vec::new());
            audio.request(OrbisCommand::ListLensBookmarks, |app, r, _| {
                if let OrbisResponse::Bookmarks(l) = r {
                    app.engine_ui.ipc_cache.borrow_mut().bookmarks = Some(l);
                }
            });
        }
        self.bookmarks.clone().unwrap_or_default()
    }

    pub fn user_tags(&mut self, audio: &CoreAudioFacade) -> Vec<FacetBucket> {
        if self.user_tags.is_none() {
            self.user_tags = Some(Vec::new());
            audio.request(OrbisCommand::ListUserTags, |app, r, _| {
                if let OrbisResponse::Tags(l) = r {
                    app.engine_ui.ipc_cache.borrow_mut().user_tags = Some(l);
                }
            });
        }
        self.user_tags.clone().unwrap_or_default()
    }

    pub fn track_tags(&mut self, audio: &CoreAudioFacade, track_id: &str) -> Vec<String> {
        if self.track_tags.as_ref().is_none_or(|(k, _)| k != track_id) {
            self.track_tags = Some((track_id.to_string(), Vec::new()));
            let key = track_id.to_string();
            audio.request(OrbisCommand::ListTrackTags { track_id: key.clone() }, move |app, r, _| {
                let mut cache = app.engine_ui.ipc_cache.borrow_mut();
                if let OrbisResponse::TrackTags(t) = r
                    && cache.track_tags.as_ref().is_some_and(|(k, _)| *k == key)
                {
                    cache.track_tags = Some((key, t));
                }
            });
        }
        self.track_tags.as_ref().map(|(_, v)| v.clone()).unwrap_or_default()
    }

    pub fn album_graph(&mut self, audio: &CoreAudioFacade, key: &str, track_ids: &[String]) -> AlbumGraphDetails {
        if self.album_graph.as_ref().is_none_or(|(k, _)| k != key) {
            self.album_graph = Some((key.to_string(), AlbumGraphDetails::default()));
            let key = key.to_string();
            audio.request(OrbisCommand::GetAlbumGraph { track_ids: track_ids.to_vec() }, move |app, r, _| {
                let mut cache = app.engine_ui.ipc_cache.borrow_mut();
                if let OrbisResponse::AlbumGraph(d) = r
                    && cache.album_graph.as_ref().is_some_and(|(k, _)| *k == key)
                {
                    cache.album_graph = Some((key, d));
                }
            });
        }
        self.album_graph.as_ref().map(|(_, g)| g.clone()).unwrap_or_default()
    }

    pub fn album_editions(&mut self, audio: &CoreAudioFacade, cluster_key: &str) -> Vec<AlbumEdition> {
        if self.album_editions.as_ref().is_none_or(|(k, _)| k != cluster_key) {
            self.album_editions = Some((cluster_key.to_string(), Vec::new()));
            let key = cluster_key.to_string();
            audio.request(OrbisCommand::ListEditions { cluster_key: Some(key.clone()) }, move |app, r, _| {
                let mut cache = app.engine_ui.ipc_cache.borrow_mut();
                if let OrbisResponse::Editions(l) = r
                    && cache.album_editions.as_ref().is_some_and(|(k, _)| *k == key)
                {
                    cache.album_editions = Some((key, l));
                }
            });
        }
        self.album_editions.as_ref().map(|(_, e)| e.clone()).unwrap_or_default()
    }
}

impl OrbisApp {
    pub fn open_credit_lens(&mut self, person: &str) {
        self.engine_ui.lens_criteria =
            LensCriteria { credit_person: Some(person.to_string()), exclude_hidden: true, online_only: true, limit: 50, ..Default::default() };
        self.refresh_lens();
        self.modal = Some(ModalKind::FacetLens);
    }

    pub fn save_current_lens_bookmark(&mut self) {
        let name = suggest_bookmark_name(&self.engine_ui.lens_criteria, self.session.locale);
        let criteria = self.engine_ui.lens_criteria.clone();
        self.audio.request(OrbisCommand::SaveLensBookmark { name: name.clone(), criteria }, move |app, r, _| {
            if let OrbisResponse::Bookmarks(list) = r {
                app.engine_ui.ipc_cache.borrow_mut().bookmarks = Some(list);
                app.toast_success(tf(app.session.locale, "lens.toast_bookmark_saved", &[("name", &name)]));
            }
        });
    }

    pub fn toggle_track_user_tag(&mut self, track_id: &str, tag: &str, currently_attached: bool) {
        let id = track_id.to_string();
        self.audio.request(OrbisCommand::SetTrackTag { track_id: id.clone(), tag: tag.to_string(), attached: !currently_attached }, |app, r, _| {
            if let OrbisResponse::TrackTags(list) = r {
                let mut cache = app.engine_ui.ipc_cache.borrow_mut();
                cache.track_tags = Some((id, list));
                cache.user_tags = None;
            }
            app.refresh_user_tags();
        });
        let key = if currently_attached { "lens.toast_tag_removed" } else { "lens.toast_tag_added" };
        self.notify_toast(tf(self.session.locale, key, &[("tag", tag)]));
    }
}

pub fn suggest_bookmark_name(c: &LensCriteria, loc: orbis_types::LocaleId) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(ref person) = c.credit_person {
        parts.push(person.clone());
    }
    for g in c.include_genres.iter().take(2) {
        parts.push(g.clone());
    }
    for tag in c.include_tags.iter().take(2) {
        parts.push(format!("#{tag}"));
    }
    if c.min_sample_rate.is_some_and(|r| r >= 88_200) {
        parts.push(t(loc, "tracks.focus_hires").into());
    }
    if c.min_dr.or(c.min_lra).is_some_and(|d| d >= 12.0) {
        parts.push("DR12+".into());
    }
    if !c.exclude_formats.is_empty() {
        parts.push(t(loc, "tracks.focus_lossless").into());
    }
    if parts.is_empty() { t(loc, "lens.all_online").into() } else { parts.join(" · ") }
}
