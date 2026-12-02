use crate::i18n::{t, tf};
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use orbis_types::{OrbisCommand, OrbisResponse, QueryRequest, StoreWrite};

impl OrbisApp {
    pub fn refresh_user_tags(&mut self) {
        let queries = self.queries.clone();
        self.audio.when(async move { queries.ask(QueryRequest::UserTags).await }, |app, tags, cx| {
            let Some(tags) = tags else { return };
            app.user_tags_view.tags = tags;
            if let Some(sel) = app.user_tags_view.selected_tag_id.as_deref()
                && !app.user_tags_view.tags.iter().any(|tg| tg.id == sel)
            {
                app.user_tags_view.selected_tag_id = None;
                app.user_tags_view.adding_tracks = false;
            }
            app.invalidate_each(Dirty::lookups(), cx);
        });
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
        self.store_write(StoreWrite::CreateUserTag { name: name.clone(), color_hex }, move |app, res| match res {
            Ok(true) => {
                app.user_tags_view.draft_name.clear();
                app.close_modal();
                app.user_tags_view.draft_color_idx = (app.user_tags_view.draft_color_idx + 1) % super::state::TAG_SWATCHES.len();
                app.refresh_user_tags();
                app.toast_success(tf(loc, "mytags.toast_created", &[("name", &name)]));
            }
            Ok(false) => app.notify_toast(t(loc, "mytags.toast_exists")),
            Err(err) => app.toast_error(err.to_string()),
        });
    }

    pub fn delete_user_tag(&mut self, tag_id: &str) {
        let Some(target_name) = self.user_tags_view.tags.iter().find(|tg| tg.id == tag_id).map(|tg| tg.name.clone()) else {
            return;
        };
        let tag_id = tag_id.to_string();
        self.store_write(StoreWrite::DeleteUserTag(target_name), move |app, res| {
            if !res.unwrap_or(false) {
                return;
            }
            if app.user_tags_view.selected_tag_id.as_deref() == Some(tag_id.as_str()) {
                app.user_tags_view.selected_tag_id = None;
                app.user_tags_view.adding_tracks = false;
            }
            app.refresh_user_tags();
            app.notify_toast(t(app.session.locale, "mytags.toast_deleted"));
        });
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
            self.store_write(write, move |app, res| match res {
                Err(err) => app.toast_error(err.to_string()),
                Ok(_) => {
                    app.remote_bridge.send_async(cmd);
                    done(app);
                }
            });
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
        // The core drops the ids the catalog no longer has.
        let valid = tag.track_ids;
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
