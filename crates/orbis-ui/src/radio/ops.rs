use super::player::{RadioPlayError, RadioStart};
use super::state::{RadioTab, is_valid_stream_url, next_custom_station_id, remove_station_matching};
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use orbis_types::local_work::LiveRadioJob;
use orbis_types::{OrbisCommand, QueryRequest, RadioStation};

impl OrbisApp {
    pub fn has_saved_station(&self, id: &str, url: &str) -> bool {
        self.session.radio_stations.iter().any(|s| s.id == id || s.stream_url.eq_ignore_ascii_case(url))
    }

    pub fn effective_radio_volume(&self) -> f32 {
        if self.session.muted { 0.0 } else { f32::from(self.session.volume) / 100.0 }
    }

    pub fn sync_radio_volume(&self) {
        self.radio_player.set_volume(self.effective_radio_volume());
    }

    pub fn stop_live_radio(&mut self, silent: bool) {
        if !self.radio_player.is_playing() {
            return;
        }
        self.radio_player.stop();
        if !silent {
            self.notify_toast(t(self.session.locale, "radio.toast_stopped"));
        }
    }

    pub fn poll_live_radio_health(&mut self) -> bool {
        if let Some(name) = self.radio_player.poll_failed() {
            self.toast_error(tf(self.session.locale, "radio.toast_stream_failed", &[("name", &name)]));
            return true;
        }
        false
    }

    pub fn play_or_toggle_radio(&mut self, station: &RadioStation) {
        let loc = self.session.locale;
        if self.radio_player.active_id() == Some(station.id.as_str()) {
            self.stop_live_radio(false);
            return;
        }
        if self.search_view.preview.active_id().is_some() {
            self.stop_online_preview();
        }
        if self.is_playing() {
            if self.remote_bridge.is_remote_client() {
                self.remote_bridge.send_async(OrbisCommand::Pause);
            } else {
                self.audio.set_playing(false);
            }
        }
        let meta = format!("{} · {}", station.genre, station.codec);
        let vol = self.effective_radio_volume();
        match self.radio_player.play(station.id.clone(), station.name.clone(), meta, &station.stream_url, vol) {
            Ok(RadioStart::Playing) => self.toast_success(tf(loc, "radio.toast_playing", &[("name", &station.name)])),
            Ok(RadioStart::Live(reader)) => {
                let (queries, id, name) = (self.queries.clone(), station.id.clone(), station.name.clone());
                let ask = async move { queries.ask(|reply| QueryRequest::LiveRadio(LiveRadioJob { reader, ext: "ogg".into(), volume: vol, reply })).await };
                self.audio.when(ask, move |app, live, _| match app.radio_player.finish_live(&id, live) {
                    Some(true) => app.toast_success(tf(loc, "radio.toast_playing", &[("name", &name)])),
                    Some(false) => app.toast_error(tf(loc, "radio.toast_stream_failed", &[("name", &name)])),
                    None => {}
                });
            }
            Err(RadioPlayError::InvalidUrl) => self.toast_error(t(loc, "radio.toast_invalid_url")),
            Err(RadioPlayError::Output) => {
                self.toast_error(tf(loc, "radio.toast_stream_failed", &[("name", &station.name)]));
            }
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

    pub fn remove_radio_station(&mut self, id: &str, url: Option<&str>) {
        if let Some(removed_id) = remove_station_matching(&mut self.session.radio_stations, id, url) {
            if self.radio_player.active_id() == Some(removed_id.as_str()) || self.radio_player.active_id() == Some(id) {
                self.radio_player.stop();
            }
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
        let st = RadioStation {
            id: next_custom_station_id(&self.session.radio_stations, &name),
            name,
            stream_url: url,
            genre: if genre.is_empty() { t(self.session.locale, "radio.default_genre").into() } else { genre },
            location: t(self.session.locale, "radio.custom_location").into(),
            codec: "Stream".into(),
        };
        self.radio_view.close_add_form();
        self.radio_view.tab = RadioTab::MyStations;
        self.save_radio_station(st);
    }
}
