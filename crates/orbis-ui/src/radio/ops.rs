use super::state::{RadioTab, is_valid_stream_url};
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use orbis_types::RadioStation;

impl OrbisApp {
    pub fn has_saved_station(&self, id: &str, url: &str) -> bool {
        self.session
            .radio_stations
            .iter()
            .any(|s| s.id == id || s.stream_url.eq_ignore_ascii_case(url))
    }

    pub fn effective_radio_volume(&self) -> f32 {
        if self.session.muted { 0.0 } else { f32::from(self.session.volume) / 100.0 }
    }

    pub fn sync_radio_volume(&self) {
        self.radio_player.set_volume(self.effective_radio_volume());
    }

    pub fn stop_live_radio(&mut self, silent: bool) {
        if !self.radio_player.is_playing() { return; }
        self.radio_player.stop();
        if !silent {
            self.notify_toast(t(self.session.locale, "radio.toast_stopped"));
        }
    }

    pub fn play_or_toggle_radio(&mut self, station: &RadioStation) {
        let loc = self.session.locale;
        if self.radio_player.active_id() == Some(station.id.as_str()) {
            self.stop_live_radio(false);
            return;
        }
        if self.is_playing() {
            self.audio.set_playing(false);
        }
        let meta = format!("{} · {}", station.genre, station.codec);
        let vol = self.effective_radio_volume();
        if self.radio_player.play(station.id.clone(), station.name.clone(), meta, &station.stream_url, vol) {
            self.toast_success(tf(loc, "radio.toast_playing", &[("name", &station.name)]));
        } else {
            self.toast_error(t(loc, "radio.toast_invalid_url"));
        }
    }

    pub fn save_radio_station(&mut self, station: RadioStation) {
        let loc = self.session.locale;
        if self.has_saved_station(&station.id, &station.stream_url) {
            self.notify_toast(t(loc, "radio.toast_exists"));
            return;
        }
        let name = station.name.clone();
        self.session.radio_stations.push(station);
        self.persist();
        self.toast_success(tf(loc, "radio.toast_added", &[("name", &name)]));
    }

    pub fn remove_radio_station(&mut self, id: &str) {
        if self.radio_player.active_id() == Some(id) {
            self.radio_player.stop();
        }
        let before = self.session.radio_stations.len();
        self.session.radio_stations.retain(|s| s.id != id);
        if self.session.radio_stations.len() != before {
            self.persist();
            self.notify_toast(t(self.session.locale, "radio.toast_removed"));
        }
    }

    pub fn submit_custom_radio_station(&mut self) {
        let loc = self.session.locale;
        let name = self.radio_view.draft_name.trim().to_string();
        let url = self.radio_view.draft_url.trim().to_string();
        let genre = self.radio_view.draft_genre.trim().to_string();
        if name.is_empty() || !is_valid_stream_url(&url) {
            self.toast_error(t(loc, "radio.toast_invalid_url"));
            return;
        }
        let next_n = self.session.radio_stations.len() + 1;
        let st = RadioStation {
            id: format!("custom-{next_n}-{}", name.to_lowercase().replace(' ', "-")),
            name,
            stream_url: url,
            genre: if genre.is_empty() { "Live Radio".into() } else { genre },
            location: "Custom Stream".into(),
            codec: "Stream".into(),
        };
        self.radio_view.close_add_form();
        self.radio_view.tab = RadioTab::MyStations;
        self.save_radio_station(st);
    }
}
