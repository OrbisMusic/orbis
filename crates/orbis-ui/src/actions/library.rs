use super::next_playlist_key;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use orbis_types::{OrbisCommand, Playlist};

impl OrbisApp {
    pub fn toggle_like(&mut self, id: &str) {
        let loc = self.session.locale;
        if let Some(pos) = self.session.liked.iter().position(|x| x == id) {
            self.session.liked.remove(pos);
            let _ = self.audio.send(OrbisCommand::SetCuration {
                track_id: id.into(),
                state: orbis_types::CurationState::Standard,
            });
            self.notify_toast(t(loc, "toast.fav_removed"));
        } else {
            self.session.liked.push(id.to_string());
            let _ = self.audio.send(OrbisCommand::SetCuration {
                track_id: id.into(),
                state: orbis_types::CurationState::Favorite,
            });
            self.toast_success(t(loc, "toast.fav_added"));
        }
        self.persist();
    }

    pub fn toggle_save_mix(&mut self, idx: usize) {
        let loc = self.session.locale;
        if let Some(pos) = self.session.saved_mixes.iter().position(|&x| x == idx) {
            self.session.saved_mixes.remove(pos);
            self.notify_toast(t(loc, "toast.mix_removed"));
        } else {
            self.session.saved_mixes.push(idx);
            self.toast_success(t(loc, "toast.mix_saved"));
        }
        self.persist();
    }

    pub fn enqueue(&mut self, id: &str) {
        let loc = self.session.locale;
        if let Some(title) = self.track_by_id(id).map(|t| t.title.clone()) {
            self.session.queue.push(id.to_string());
            self.session.base_queue.push(id.to_string());
            let _ = self.audio.send(OrbisCommand::EnqueueTrack {
                track_id: id.into(),
            });
            self.persist();
            self.toast_success(tf(loc, "toast.queued", &[("title", &title)]));
        }
    }

    pub fn create_playlist(&mut self, name: &str, initial_track: Option<String>) {
        let clean = name.trim();
        if clean.is_empty() {
            return;
        }
        let key = next_playlist_key(&self.session.playlists);
        let songs = initial_track.into_iter().collect();
        self.session.playlists.push(Playlist {
            key: key.clone(),
            name: clean.into(),
            songs,
        });
        self.persist();
        self.open_playlist(key);
        self.toast_success(t(self.session.locale, "toast.playlist_created"));
    }
}
