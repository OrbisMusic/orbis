use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use orbis_types::{OrbisCommand, OrbisResponse, StoreWrite};

impl OrbisApp {
    pub fn refresh_user_tags(&mut self) {
        self.user_tags_view.tags = self.store.load_user_tags();
        if let Some(sel) = self.user_tags_view.selected_tag_id.as_deref()
            && !self.user_tags_view.tags.iter().any(|tg| tg.id == sel)
        {
            self.user_tags_view.selected_tag_id = None;
            self.user_tags_view.adding_tracks = false;
        }
    }

    pub fn open_new_tag_modal(&mut self) {
        self.user_tags_view.filter_active = false;
        self.user_tags_view.draft_name.clear();
        self.modal = Some(crate::state::ModalKind::NewTag);
    }

    pub fn create_user_tag_from_draft(&mut self) {
        let loc = self.session.locale;
        let name = self.user_tags_view.draft_name.trim().to_string();
        if name.is_empty() {
            self.notify_toast(t(loc, "mytags.toast_name_required"));
            return;
        }
        let color_hex = self.user_tags_view.active_color();
        match self.writes.write(StoreWrite::CreateUserTag { name: name.clone(), color_hex }) {
            Ok(true) => {
                self.user_tags_view.draft_name.clear();
                self.close_modal();
                self.user_tags_view.draft_color_idx = (self.user_tags_view.draft_color_idx + 1) % super::state::TAG_SWATCHES.len();
                self.refresh_user_tags();
                self.toast_success(tf(loc, "mytags.toast_created", &[("name", &name)]));
            }
            Ok(false) => self.notify_toast(t(loc, "mytags.toast_exists")),
            Err(err) => self.toast_error(err.to_string()),
        }
    }

    pub fn delete_user_tag(&mut self, tag_id: &str) {
        let Some(target_name) = self.user_tags_view.tags.iter().find(|tg| tg.id == tag_id).map(|tg| tg.name.clone()) else {
            return;
        };
        if self.writes.write(StoreWrite::DeleteUserTag(target_name)).unwrap_or(false) {
            if self.user_tags_view.selected_tag_id.as_deref() == Some(tag_id) {
                self.user_tags_view.selected_tag_id = None;
                self.user_tags_view.adding_tracks = false;
            }
            self.refresh_user_tags();
            self.notify_toast(t(self.session.locale, "mytags.toast_deleted"));
        }
    }

    pub fn toggle_track_in_user_tag(&mut self, tag_id: &str, track_id: &str) {
        let loc = self.session.locale;
        let Some((tag_name, currently_in)) =
            self.user_tags_view.tags.iter().find(|tg| tg.id == tag_id).map(|tg| (tg.name.clone(), tg.track_ids.iter().any(|id| id == track_id)))
        else {
            return;
        };
        let attached = !currently_in;
        let cmd = OrbisCommand::SetTrackTag { track_id: track_id.to_string(), tag: tag_name.clone(), attached };
        let write = StoreWrite::TrackTag { track: track_id.to_string(), tag: tag_name.clone(), on: attached };
        let done = move |app: &mut OrbisApp| {
            app.refresh_user_tags();
            if attached {
                app.toast_success(tf(loc, "mytags.toast_tagged", &[("name", &tag_name)]));
            } else {
                app.notify_toast(tf(loc, "mytags.toast_untagged", &[("name", &tag_name)]));
            }
        };
        if self.remote_bridge.is_remote_client() {
            if let Err(err) = self.writes.write(write) {
                self.toast_error(err.to_string());
                return;
            }
            self.remote_bridge.send_async(cmd);
            done(self);
        } else {
            self.audio.request(cmd, move |app, r, _| match r {
                OrbisResponse::Error { message, .. } => app.toast_error(message),
                _ => done(app),
            });
        }
    }

    pub fn play_user_tag(&mut self, tag_id: &str, shuffle: bool) {
        let Some(tag) = self.user_tags_view.tags.iter().find(|tg| tg.id == tag_id).cloned() else {
            return;
        };
        let valid: Vec<String> = tag.track_ids.into_iter().filter(|id| self.track_by_id(id).is_some()).collect();
        if valid.is_empty() {
            return;
        }
        if shuffle {
            self.start_shuffled_queue(valid, tag.name, None);
        } else {
            self.start_queue(valid, 0, tag.name, None);
        }
    }
}
