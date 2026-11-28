use crate::i18n;
use crate::library_logic::track_matches_query;
use crate::state::{ModalKind, OrbisApp, SettingsTab};
use gpui::Context;
use orbis_control::{GearProfileStore, parse_slash_command};
use orbis_types::{DspConfig, OrbisCommand};

impl OrbisApp {
    pub fn run_slash_or_action(&mut self, raw: &str, cx: &mut Context<Self>) {
        let cmd = raw.trim().to_lowercase();
        if cmd.is_empty() {
            return;
        }
        match cmd.as_str() {
            "/peq warm" => {
                self.apply_dsp(DspConfig::warm_late_night());
                self.close_modal();
                return;
            }
            "/peq bypass" => {
                self.apply_dsp(DspConfig::default());
                self.close_modal();
                return;
            }
            "/theme" | "/themes" | "/mods" => {
                self.open_settings_tab(SettingsTab::ThemesMods);
                return;
            }
            "/mode" => {
                self.toggle_color_mode();
                self.close_modal();
                return;
            }
            "/lang" => {
                self.session.locale = self.session.locale.next();
                self.persist();
                self.notify_toast(i18n::locale_name(self.session.locale));
                self.close_modal();
                return;
            }
            "/vu" => {
                self.session.slots.show_vu_strip = !self.session.slots.show_vu_strip;
                self.persist();
                self.close_modal();
                return;
            }
            "/mini" => {
                self.close_modal();
                self.toggle_mini_player();
                return;
            }
            "/import" => {
                self.import_default_music_folder(cx);
                self.close_modal();
                return;
            }
            "/genres" => {
                self.open_genres();
                return;
            }
            "/albums" => {
                self.open_albums();
                return;
            }
            "/tracks" => {
                self.open_tracks();
                return;
            }
            "/favorites" | "/favs" => {
                self.open_favorites();
                return;
            }
            "/history" => {
                self.open_history();
                return;
            }
            "/queue" => {
                self.open_queue();
                return;
            }
            "/settings" => {
                self.open_settings();
                return;
            }
            "/ai" => {
                self.open_settings();
                self.settings_tab = SettingsTab::AiEngine;
                self.scan_ai_engines(false, cx);
                return;
            }
            "/remote" => {
                self.open_remote_pair();
                return;
            }
            "/lens" => {
                self.refresh_lens();
                self.modal = Some(ModalKind::FacetLens);
                return;
            }
            _ => {}
        }
        if let Some(id) = cmd.strip_prefix("/theme ") {
            self.close_modal();
            self.run_ws_command("theme.switch", serde_json::json!({ "id": id.trim() }), cx);
            return;
        }

        if let Some(parsed) = parse_slash_command(raw) {
            match parsed {
                OrbisCommand::Play => {
                    if !self.is_playing() {
                        self.toggle_play();
                    }
                }
                OrbisCommand::Pause => {
                    if self.is_playing() {
                        self.toggle_play();
                    }
                }
                OrbisCommand::TogglePlay => self.toggle_play(),
                OrbisCommand::Next => self.move_track(1, false),
                OrbisCommand::Prev => self.move_track(-1, false),
                OrbisCommand::Seek { seconds } => self.seek_to(seconds),
                OrbisCommand::SetVolume { volume } => self.set_volume(volume),
                OrbisCommand::SetMute { muted } => {
                    self.session.muted = muted;
                    self.sync_audio_dsp();
                    self.persist();
                }
                OrbisCommand::ApplyDsp { config } => self.apply_dsp(config),
                OrbisCommand::ApplyGearProfile { profile_id } => {
                    let loc = self.session.locale;
                    if let Some(gp) = GearProfileStore::new().get(&profile_id) {
                        self.apply_dsp(gp.dsp.clone());
                        self.toast_success(i18n::tf(
                            loc,
                            "toast.gear_applied",
                            &[("name", &gp.name)],
                        ));
                    } else {
                        self.toast_error(i18n::tf(
                            loc,
                            "toast.unknown_gear",
                            &[("id", &profile_id)],
                        ));
                    }
                }
                OrbisCommand::QueryLens { criteria } => {
                    self.engine_ui.lens_criteria = criteria;
                    self.refresh_lens();
                    self.modal = Some(ModalKind::FacetLens);
                    return;
                }
                OrbisCommand::StartOrbitRadio { seed_track_id, .. } => {
                    let seed = if seed_track_id.is_empty() {
                        self.current_track()
                            .map(|t| t.id.clone())
                            .unwrap_or_default()
                    } else {
                        seed_track_id
                    };
                    self.start_orbit_radio_from(&seed);
                }
                OrbisCommand::SwitchEdition {
                    cluster_key,
                    edition_label,
                } => {
                    let _ = self.audio.send(OrbisCommand::SwitchEdition {
                        cluster_key,
                        edition_label: edition_label.clone(),
                    });
                    self.toast_success(i18n::tf(
                        self.session.locale,
                        "toast.edition_switched",
                        &[("name", &edition_label)],
                    ));
                }
                OrbisCommand::SwitchDeck { deck_id } => self.switch_deck(&deck_id),
                OrbisCommand::ResetDeckSafe => self.reset_deck_safe(),
                _ => {}
            }
            self.close_modal();
            return;
        }
        if cmd.starts_with('/') {
            self.toast_error(i18n::tf(
                self.session.locale,
                "toast.unknown_cmd",
                &[("cmd", &cmd)],
            ));
        } else if let Some(hit) = self.engine_ui.search_hits.first().cloned() {
            self.close_modal();
            self.start_track_from_shelf(&hit.id);
        } else if let Some(first) = self
            .tracks
            .iter()
            .find(|t| track_matches_query(t, &cmd))
            .map(|t| t.id.clone())
        {
            self.close_modal();
            self.start_track_from_shelf(&first);
        } else {
            self.dispatch_ai_prompt(raw.to_string(), cx);
        }
    }
}
