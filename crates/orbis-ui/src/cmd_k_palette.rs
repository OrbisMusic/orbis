use crate::assets::icon_svg;
use crate::i18n;
use crate::library_logic::track_matches_query;
use crate::state::{ModalKind, OrbisApp, SettingsTab};
use crate::theme::Palette;
use crate::track_list::render_track_row;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::*, px,
};
use orbis_control::{GearProfileStore, parse_slash_command};
use orbis_mcp::{AssistantConfig, SonicAssistant, VoicePttController};
use orbis_types::{DspConfig, OrbisCommand, OrbisResponse, SearchHitKind};

/// 3-Tier `Cmd+K` Sonic Assistant + live `Tantivy` fuzzy search + isolated Voice PTT palette.
pub fn render_cmd_k_body(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let q = app.input_text.trim().to_lowercase();
    let loc = app.session.locale;
    let is_slash = q.starts_with('/');

    let mut rows: Vec<AnyElement> = Vec::new();
    if !is_slash && !app.engine_ui.search_hits.is_empty() {
        for (i, hit) in app.engine_ui.search_hits.iter().take(8).enumerate() {
            let badge = match hit.kind {
                SearchHitKind::Track => "TRACK",
                SearchHitKind::Album => "ALBUM",
                SearchHitKind::Artist => "ARTIST",
                SearchHitKind::Work => "WORK",
                SearchHitKind::Credit => "CREDIT",
            };
            let hit_id = hit.id.clone();
            rows.push(
                div()
                    .id(SharedString::from(format!("tantivy-hit-{i}")))
                    .w_full().px(px(10.0)).py(px(8.0)).rounded(px(8.0))
                    .flex().items_center().justify_between().gap(px(10.0))
                    .cursor_pointer().hover(|s| s.bg(p.active_bg))
                    .child(
                        div().flex_1().min_w(px(0.0)).flex().flex_col()
                            .child(div().text_size(px(13.2)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(hit.title.clone()))
                            .child(div().text_size(px(11.4)).text_color(p.muted).truncate().child(hit.subtitle.clone())),
                    )
                    .child(div().px(px(7.0)).py(px(2.0)).rounded(px(999.0)).bg(p.badge_bg).text_size(px(10.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(badge))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.close_modal();
                        this.start_track_from_shelf(&hit_id);
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
    } else {
        let matches: Vec<_> = app.tracks.iter().filter(|t| q.is_empty() || track_matches_query(t, &q)).collect();
        for t in matches.into_iter().take(8) {
            rows.push(render_track_row(t, &format!("srch-{}", t.id), None, false, false, p, cx));
        }
    }

    let ask_ai_btn = div()
        .id("cmdk-ask-ai")
        .h(px(30.0)).px(px(12.0)).rounded(px(999.0)).bg(p.primary_btn).text_color(p.primary_ink)
        .flex().items_center().gap(px(6.0)).cursor_pointer()
        .text_size(px(11.8)).font_weight(FontWeight::SEMIBOLD)
        .child(icon_svg("sparkles", 12.5, p.primary_ink))
        .child(if app.engine_ui.ai_busy { "Thinking..." } else { "Ask AI" })
        .on_click(cx.listener(|this, _, _, cx| {
            let prompt = this.input_text.clone();
            this.dispatch_ai_prompt(prompt, cx);
            cx.notify();
        }));

    let voice_btn = div()
        .id("cmdk-voice-ptt")
        .h(px(30.0)).px(px(12.0)).rounded(px(999.0)).border_1().border_color(if app.engine_ui.voice_listening { p.accent } else { p.edge })
        .bg(if app.engine_ui.voice_listening { p.active_bg } else { p.canvas })
        .flex().items_center().gap(px(6.0)).cursor_pointer()
        .text_size(px(11.8)).text_color(p.ink)
        .child(icon_svg("audio-lines", 12.5, p.accent))
        .child(if app.engine_ui.voice_listening { "PTT Guard..." } else { "Voice PTT" })
        .on_click(cx.listener(|this, _, _, cx| {
            this.trigger_voice_ptt_check();
            cx.notify();
        }));

    let body = div()
        .flex().flex_col().gap(px(10.0))
        .child(div().text_size(px(12.0)).text_color(p.subtle).child("Type to fuzzy-search (Tantivy), run /slash (/peq, /lens, /orbit, /gear, /deck), or ask AI"))
        .child(
            div().w_full().px(px(12.0)).py(px(10.0)).rounded(px(8.0)).bg(p.canvas).border_1().border_color(p.accent)
                .flex().items_center().justify_between().gap(px(8.0))
                .child(div().flex_1().text_size(px(14.0)).text_color(if app.input_text.is_empty() { p.muted } else { p.ink }).child(if app.input_text.is_empty() { i18n::t(loc, "modal.search_input").into() } else { app.input_text.clone() }))
                .child(div().flex().items_center().gap(px(6.0)).child(voice_btn).child(ask_ai_btn)),
        )
        .when_some(app.engine_ui.ai_reply.clone(), |el, reply| {
            el.child(div().px(px(12.0)).py(px(8.0)).rounded(px(8.0)).bg(p.active_bg).border_1().border_color(p.badge_border).text_size(px(12.2)).text_color(p.ink).child(reply))
        })
        .children(rows)
        .into_any_element();
    ("Command Palette & Sonic Assistant".into(), body)
}

impl OrbisApp {
    pub fn trigger_voice_ptt_check(&mut self) {
        let ctrl = VoicePttController::default();
        let target = self.audio.current_target();
        let report = ctrl.check_isolation(&target);
        self.engine_ui.voice_listening = false;
        if report.safe {
            self.engine_ui.ai_reply = Some(format!(
                "Voice PTT ready on {} (isolated from DAC '{}'; Whisper endpoint: http://127.0.0.1:8080/inference)",
                report.selected_input, target.name
            ));
            self.toast_success("Voice PTT hardware clock isolation verified");
        } else {
            self.engine_ui.ai_reply = Some(report.reason.clone());
            self.toast_error(report.reason);
        }
    }

    /// Dispatches Tier-1 (Ollama/MLX) / Tier-2 (Keychain Cloud BYOK) prompts strictly on the
    /// isolated background `TokioRuntimeHost` and delivers results back via `async-channel` (zero `tokio::spawn` in GPUI).
    pub fn dispatch_ai_prompt(&mut self, raw: String, cx: &mut Context<Self>) {
        let prompt = raw.trim().to_string();
        if prompt.is_empty() || self.engine_ui.ai_busy {
            return;
        }
        if prompt.starts_with('/') {
            self.run_slash_or_action(&prompt, cx);
            return;
        }
        self.engine_ui.ai_busy = true;
        self.engine_ui.ai_reply = Some("Routing through 3-Tier Sonic Assistant...".into());
        let core = self.remote_bridge.core_handle();
        let cfg = AssistantConfig {
            cloud_endpoint: self.session.ai.effective_endpoint().to_string(),
            cloud_model: self.session.ai.effective_model().to_string(),
            cloud_provider: self.session.ai.api_provider.keychain_account().to_string(),
            ..AssistantConfig::default()
        };
        let (tx, rx) = async_channel::bounded(1);
        if let Some(rt) = self.remote_bridge.tokio_host() {
            rt.spawn(async move {
                let assistant = SonicAssistant { config: cfg };
                let reply = assistant.handle_prompt(&core, &prompt).await;
                let _ = tx.send(reply).await;
            });
        } else {
            std::thread::spawn(move || {
                if let Ok(rt) = orbis_control::TokioRuntimeHost::start() {
                    let reply = rt.block_on(async move {
                        SonicAssistant { config: cfg }.handle_prompt(&core, &prompt).await
                    });
                    let _ = tx.send_blocking(reply);
                }
            });
        }
        cx.spawn(async move |this, cx| {
            if let Ok(reply) = rx.recv().await {
                let _ = this.update(cx, |app, cx| {
                    app.engine_ui.ai_busy = false;
                    app.engine_ui.ai_reply = Some(format!("[{:?}] {}", reply.tier, reply.summary));
                    if let Some(OrbisResponse::Search(hits)) = reply.response {
                        app.engine_ui.search_hits = hits;
                    }
                    app.notify_toast(reply.summary);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn run_slash_or_action(&mut self, raw: &str, cx: &mut Context<Self>) {
        let cmd = raw.trim().to_lowercase();
        if cmd.is_empty() { return; }
        match cmd.as_str() {
            "/peq warm" => { self.apply_dsp(DspConfig::warm_late_night()); self.close_modal(); return; }
            "/peq bypass" => { self.apply_dsp(DspConfig::default()); self.close_modal(); return; }
            "/theme" => { self.session.theme = self.session.theme.next(); self.persist(); self.notify_toast(self.session.theme.name()); self.close_modal(); return; }
            "/mode" => { self.toggle_color_mode(); self.close_modal(); return; }
            "/lang" => { self.session.locale = self.session.locale.next(); self.persist(); self.notify_toast(i18n::locale_name(self.session.locale)); self.close_modal(); return; }
            "/vu" => { self.session.slots.show_vu_strip = !self.session.slots.show_vu_strip; self.persist(); self.close_modal(); return; }
            "/mini" => { self.close_modal(); self.toggle_mini_player(); return; }
            "/import" => { self.import_default_music_folder(cx); self.close_modal(); return; }
            "/genres" => { self.open_genres(); return; }
            "/albums" => { self.open_albums(); return; }
            "/tracks" => { self.open_tracks(); return; }
            "/favorites" | "/favs" => { self.open_favorites(); return; }
            "/history" => { self.open_history(); return; }
            "/queue" => { self.open_queue(); return; }
            "/settings" => { self.open_settings(); return; }
            "/ai" => { self.open_settings(); self.settings_tab = SettingsTab::AiEngine; self.scan_ai_engines(false, cx); return; }
            "/remote" => { self.open_remote_pair(); return; }
            "/lens" => { self.refresh_lens(); self.modal = Some(ModalKind::FacetLens); return; }
            _ => {}
        }

        if let Some(parsed) = parse_slash_command(raw) {
            match parsed {
                OrbisCommand::Play => { if !self.is_playing() { self.toggle_play(); } }
                OrbisCommand::Pause => { if self.is_playing() { self.toggle_play(); } }
                OrbisCommand::TogglePlay => self.toggle_play(),
                OrbisCommand::Next => self.move_track(1, false),
                OrbisCommand::Prev => self.move_track(-1, false),
                OrbisCommand::Seek { seconds } => self.seek_to(seconds),
                OrbisCommand::SetVolume { volume } => self.set_volume(volume),
                OrbisCommand::SetMute { muted } => { self.session.muted = muted; self.sync_audio_dsp(); self.persist(); }
                OrbisCommand::ApplyDsp { config } => self.apply_dsp(config),
                OrbisCommand::ApplyGearProfile { profile_id } => {
                    if let Some(gp) = GearProfileStore::new().get(&profile_id) {
                        self.apply_dsp(gp.dsp.clone());
                        self.toast_success(format!("Gear: {}", gp.name));
                    } else {
                        self.toast_error(format!("Unknown gear profile: {profile_id}"));
                    }
                }
                OrbisCommand::QueryLens { criteria } => {
                    self.engine_ui.lens_criteria = criteria;
                    self.refresh_lens();
                    self.modal = Some(ModalKind::FacetLens);
                    return;
                }
                OrbisCommand::StartOrbitRadio { seed_track_id, .. } => {
                    let seed = if seed_track_id.is_empty() { self.current_track().map(|t| t.id.clone()).unwrap_or_default() } else { seed_track_id };
                    self.start_orbit_radio_from(&seed);
                }
                OrbisCommand::SwitchEdition { cluster_key, edition_label } => {
                    let _ = self.audio.send(OrbisCommand::SwitchEdition { cluster_key, edition_label: edition_label.clone() });
                    self.toast_success(format!("Edition: {edition_label}"));
                }
                OrbisCommand::SwitchDeck { deck_id } => self.switch_deck(&deck_id),
                OrbisCommand::ResetDeckSafe => self.reset_deck_safe(),
                _ => {}
            }
            self.close_modal();
            return;
        }

        if cmd.starts_with('/') {
            self.toast_error(format!("Unknown command: {cmd}"));
        } else if let Some(hit) = self.engine_ui.search_hits.first().cloned() {
            self.close_modal();
            self.start_track_from_shelf(&hit.id);
        } else if let Some(first) = self.tracks.iter().find(|t| track_matches_query(t, &cmd)).map(|t| t.id.clone()) {
            self.close_modal();
            self.start_track_from_shelf(&first);
        } else {
            self.dispatch_ai_prompt(raw.to_string(), cx);
        }
    }
}
