use crate::i18n;
use crate::region_views::Dirty;
use crate::state::{ModalKind, OrbisApp, SettingsTab};
use gpui::Context;
use orbis_control::{GearProfileStore, parse_slash_command};
use orbis_types::library_query::Listing;
use orbis_types::{OrbisCommand, QueryRequest, SearchHit, SearchHitKind};

impl OrbisApp {
    /// Track and credit hits carry a track id; work hits a work id. Album/artist docs are not indexed today.
    pub(super) fn open_search_hit(&mut self, hit: &SearchHit) {
        match hit.kind {
            SearchHitKind::Track | SearchHitKind::Credit => self.start_track_from_shelf(&hit.id),
            SearchHitKind::Work => self.open_composition(&hit.id, &hit.title),
            SearchHitKind::Album | SearchHitKind::Artist => {}
        }
    }

    /// Runs a parsed slash command for Cmd+K and Deck widgets (callers filter which commands they accept).
    /// `capped`: volume goes through the core's AI step cap, for commands the user did not type.
    pub fn run_slash_command(&mut self, parsed: OrbisCommand, capped: bool) {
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
            OrbisCommand::SetVolume { volume } if capped => self.set_volume_capped(volume),
            OrbisCommand::SetVolume { volume } => self.set_volume(volume),
            OrbisCommand::SetMute { muted } => self.set_muted(muted),
            OrbisCommand::ApplyDsp { config } => self.apply_dsp(config),
            OrbisCommand::ApplyGearProfile { profile_id } => {
                let loc = self.session.locale;
                if let Some(gp) = GearProfileStore::new().get(&profile_id) {
                    self.apply_dsp(gp.dsp.clone());
                    self.toast_success(i18n::tf(loc, "toast.gear_applied", &[("name", &gp.name)]));
                } else {
                    self.toast_error(i18n::tf(loc, "toast.unknown_gear", &[("id", &profile_id)]));
                }
            }
            OrbisCommand::QueryLens { criteria } => {
                self.engine_ui.lens_criteria = criteria;
                self.refresh_lens();
                self.modal = Some(ModalKind::FacetLens);
            }
            OrbisCommand::StartOrbitRadio { seed_track_id, .. } => {
                let seed = if seed_track_id.is_empty() { self.current_track().map(|t| t.id.clone()).unwrap_or_default() } else { seed_track_id };
                self.start_orbit_radio_from(&seed);
            }
            OrbisCommand::SwitchEdition { cluster_key, edition_label } => {
                self.audio.dispatch(OrbisCommand::SwitchEdition { cluster_key, edition_label: edition_label.clone() });
                self.toast_success(i18n::tf(self.session.locale, "toast.edition_switched", &[("name", &edition_label)]));
            }
            OrbisCommand::SwitchDeck { deck_id } => self.switch_deck(&deck_id),
            OrbisCommand::ResetDeckSafe => self.reset_deck_safe(),
            _ => {}
        }
    }

    pub fn run_slash_or_action(&mut self, raw: &str, cx: &mut Context<'_, Self>) {
        let cmd = raw.trim().to_lowercase();
        if cmd.is_empty() {
            return;
        }
        if let Some(kind) = cmd.strip_prefix("/widgets add ").and_then(|k| crate::desktop_widgets::model::WidgetKind::from_slug(k.trim())) {
            self.close_modal();
            self.add_widget_quick(kind);
            self.flush_widget_sync(cx);
            return;
        }
        match cmd.as_str() {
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
                let next = crate::i18n::next_locale(self.session.locale);
                self.set_locale(next, cx);
                self.close_modal();
                return;
            }
            "/mini" => {
                self.close_modal();
                self.toggle_mini_player(cx);
                return;
            }
            "/widgets" => {
                self.close_modal();
                self.enter_widget_edit();
                self.apply_widget_edit(cx);
                return;
            }
            "/import" => {
                self.import_library_folders(cx);
                self.close_modal();
                return;
            }
            "/genres" => {
                self.open_genres();
                return;
            }
            "/search" => {
                self.open_search(None, cx);
                return;
            }
            "/albums" => {
                self.open_albums();
                return;
            }
            "/artists" => {
                self.open_artists();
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
            self.close_modal();
            self.run_slash_command(parsed, false);
            return;
        }
        if cmd.starts_with('/') {
            self.toast_error(i18n::tf(self.session.locale, "toast.unknown_cmd", &[("cmd", &cmd)]));
        } else if let Some(hit) = self.engine_ui.search_hits.first().cloned() {
            self.close_modal();
            self.open_search_hit(&hit);
        } else {
            self.play_first_match_or_ask(cmd, raw.to_string(), cx);
        }
    }

    /// Plays the first library track `q` matches (the catalog answers), else hands `raw` to the assistant.
    fn play_first_match_or_ask(&mut self, q: String, raw: String, cx: &mut Context<'_, Self>) {
        let listing = Listing::Tracks(crate::search::local_query(&q));
        let queries = self.queries.clone();
        cx.spawn(async move |this, cx| {
            let first = match queries.ask(|r| QueryRequest::Open(listing, r)).await {
                Some(info) if info.total > 0 => queries.ask(|r| QueryRequest::TrackPage(info.id, 0, r)).await.and_then(|ids| ids.into_iter().next()),
                _ => None,
            };
            let _ = this.update(cx, |app, cx| {
                if let Some(id) = first {
                    app.close_modal();
                    app.start_track_from_shelf(&id);
                } else if app.is_ai_configured() {
                    app.dispatch_ai_prompt(raw, cx);
                }
                app.invalidate_each(Dirty::modal(), cx);
            });
        })
        .detach();
    }
}
