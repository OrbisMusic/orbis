use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use orbis_types::UserTag;

impl OrbisApp {
    pub fn next_user_tag_id(&self) -> String {
        let max_n = self
            .session
            .user_tags
            .iter()
            .filter_map(|t| t.id.strip_prefix("tag-").and_then(|s| s.parse::<usize>().ok()))
            .max()
            .unwrap_or(0);
        format!("tag-{}", max_n + 1)
    }

    pub fn create_user_tag_from_draft(&mut self) {
        let loc = self.session.locale;
        let name = self.user_tags_view.draft_name.trim().to_string();
        if name.is_empty() {
            return;
        }
        if self.session.user_tags.iter().any(|tg| tg.name.eq_ignore_ascii_case(&name)) {
            self.notify_toast(t(loc, "mytags.toast_exists"));
            return;
        }
        let id = self.next_user_tag_id();
        let color_hex = self.user_tags_view.active_color();
        self.session.user_tags.push(UserTag { id: id.clone(), name: name.clone(), color_hex, track_ids: Vec::new() });
        self.user_tags_view.close_creator();
        self.user_tags_view.draft_color_idx = (self.user_tags_view.draft_color_idx + 1) % super::state::TAG_SWATCHES.len();
        self.persist();
        self.toast_success(tf(loc, "mytags.toast_created", &[("name", &name)]));
    }

    pub fn delete_user_tag(&mut self, tag_id: &str) {
        let before = self.session.user_tags.len();
        self.session.user_tags.retain(|tg| tg.id != tag_id);
        if self.session.user_tags.len() != before {
            if self.user_tags_view.selected_tag_id.as_deref() == Some(tag_id) {
                self.user_tags_view.selected_tag_id = None;
                self.user_tags_view.adding_tracks = false;
            }
            self.persist();
            self.notify_toast(t(self.session.locale, "mytags.toast_deleted"));
        }
    }

    pub fn toggle_track_in_user_tag(&mut self, tag_id: &str, track_id: &str) {
        let loc = self.session.locale;
        let Some(tag) = self.session.user_tags.iter_mut().find(|tg| tg.id == tag_id) else {
            return;
        };
        let tag_name = tag.name.clone();
        if let Some(pos) = tag.track_ids.iter().position(|id| id == track_id) {
            tag.track_ids.remove(pos);
            self.persist();
            self.notify_toast(tf(loc, "mytags.toast_untagged", &[("name", &tag_name)]));
        } else {
            tag.track_ids.push(track_id.to_string());
            self.persist();
            self.toast_success(tf(loc, "mytags.toast_tagged", &[("name", &tag_name)]));
        }
    }

    pub fn play_user_tag(&mut self, tag_id: &str, shuffle: bool) {
        let Some(tag) = self.session.user_tags.iter().find(|tg| tg.id == tag_id).cloned() else {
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
