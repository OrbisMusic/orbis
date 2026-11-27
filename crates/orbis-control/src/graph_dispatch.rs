use crate::core_bus::OrbisCore;
use orbis_types::{Credit, LensCriteria, OrbisResponse};

impl OrbisCore {
    pub(crate) fn handle_save_lens_bookmark(&self, name: String, criteria: LensCriteria) -> OrbisResponse {
        match self.db.save_lens_bookmark(&name, criteria) {
            Ok(_) => match self.db.list_lens_bookmarks() {
                Ok(list) => OrbisResponse::Bookmarks(list),
                Err(e) => OrbisResponse::Error { code: "db_error".into(), message: e.to_string() },
            },
            Err(e) => OrbisResponse::Error { code: "db_error".into(), message: e.to_string() },
        }
    }

    pub(crate) fn handle_delete_lens_bookmark(&self, id: String) -> OrbisResponse {
        if let Err(e) = self.db.delete_lens_bookmark(&id) {
            return OrbisResponse::Error { code: "db_error".into(), message: e.to_string() };
        }
        match self.db.list_lens_bookmarks() {
            Ok(list) => OrbisResponse::Bookmarks(list),
            Err(e) => OrbisResponse::Error { code: "db_error".into(), message: e.to_string() },
        }
    }

    pub(crate) fn handle_list_lens_bookmarks(&self) -> OrbisResponse {
        match self.db.list_lens_bookmarks() {
            Ok(list) => OrbisResponse::Bookmarks(list),
            Err(e) => OrbisResponse::Error { code: "db_error".into(), message: e.to_string() },
        }
    }

    pub(crate) fn handle_set_track_tag(&self, track_id: String, tag: String, attached: bool) -> OrbisResponse {
        if let Err(e) = self.db.set_track_tag(&track_id, &tag, attached) {
            return OrbisResponse::Error { code: "db_error".into(), message: e.to_string() };
        }
        match self.db.list_track_tags(&track_id) {
            Ok(tags) => OrbisResponse::TrackTags(tags),
            Err(e) => OrbisResponse::Error { code: "db_error".into(), message: e.to_string() },
        }
    }

    pub(crate) fn handle_list_track_tags(&self, track_id: String) -> OrbisResponse {
        match self.db.list_track_tags(&track_id) {
            Ok(tags) => OrbisResponse::TrackTags(tags),
            Err(e) => OrbisResponse::Error { code: "db_error".into(), message: e.to_string() },
        }
    }

    pub(crate) fn handle_list_user_tags(&self) -> OrbisResponse {
        match self.db.list_user_tags() {
            Ok(tags) => OrbisResponse::Tags(tags),
            Err(e) => OrbisResponse::Error { code: "db_error".into(), message: e.to_string() },
        }
    }

    pub(crate) fn handle_save_track_credits(&mut self, credits: Vec<Credit>) -> OrbisResponse {
        let count = credits.len();
        if let Err(e) = self.db.save_credits_batch(credits) {
            return OrbisResponse::Error { code: "db_error".into(), message: e.to_string() };
        }
        let _ = self.search.sync_from_db(&self.db);
        OrbisResponse::Ok { message: format!("saved {count} credits") }
    }
}
