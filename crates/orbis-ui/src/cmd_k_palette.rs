use crate::ai_actions::compact_ai_preview;
use crate::assets::{icon_svg, render_spinner};
use crate::i18n;
use crate::library_logic::track_matches_query;
use crate::markdown::render_markdown;
use crate::state::{ModalKind, OrbisApp, SettingsTab};
use crate::theme::Palette;
use crate::track_list::render_track_row;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::*, px,
};
use orbis_control::{GearProfileStore, parse_slash_command};
use orbis_types::{DspConfig, OrbisCommand, SearchHitKind};

/// 3-Tier `Cmd+K` Sonic Assistant + live `Tantivy` fuzzy search + isolated Voice PTT palette.
pub fn render_cmd_k_body(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let q = app.input_text.trim().to_lowercase();
    let loc = app.session.locale;
    let is_slash = q.starts_with('/');

    let mut rows: Vec<AnyElement> = Vec::new();
    if !is_slash && !app.engine_ui.search_hits.is_empty() {
        for (i, hit) in app.engine_ui.search_hits.iter().take(8).enumerate() {
            let badge = match hit.kind {
                SearchHitKind::Track => i18n::t(loc, "cmdk.badge_track"),
                SearchHitKind::Album => i18n::t(loc, "cmdk.badge_album"),
                SearchHitKind::Artist => i18n::t(loc, "cmdk.badge_artist"),
                SearchHitKind::Work => i18n::t(loc, "cmdk.badge_work"),
                SearchHitKind::Credit => i18n::t(loc, "cmdk.badge_credit"),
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
            rows.push(render_track_row(app, t, &format!("srch-{}", t.id), None, false, p, cx));
        }
    }

    let busy = app.engine_ui.ai_busy;
    let anim_secs = app.engine_ui.anim_epoch.elapsed().as_secs_f32();
    let ask_ai_btn = div()
        .id("cmdk-ask-ai").h(px(30.0)).px(px(12.0)).rounded(px(999.0))
        .bg(p.primary_btn).text_color(p.primary_ink).opacity(if busy { 0.86 } else { 1.0 })
        .flex().items_center().gap(px(6.0)).cursor_pointer().text_size(px(11.8)).font_weight(FontWeight::SEMIBOLD)
        .child(if busy { render_spinner(12.5, anim_secs, Rgba { a: 0.30, ..p.primary_ink }, p.primary_ink) } else { icon_svg("sparkles", 12.5, p.primary_ink).into_any_element() })
        .child(if busy { "Thinking..." } else { i18n::t(loc, "cmdk.ask_ai") })
        .on_click(cx.listener(|this, _, _, cx| { let prompt = this.input_text.clone(); this.dispatch_ai_prompt(prompt, cx); }));

    let listening = app.engine_ui.voice_listening;
    let voice_btn = div()
        .id("cmdk-voice-ptt").h(px(30.0)).when(!listening, |el| el.w(px(30.0))).when(listening, |el| el.px(px(10.0)))
        .rounded(px(999.0)).border_1().border_color(if listening { p.accent } else { p.edge })
        .bg(if listening { p.active_bg } else { p.canvas }).flex().items_center().justify_center().gap(px(5.0))
        .cursor_pointer().hover(|s| s.border_color(p.accent).bg(p.active_glass)).text_size(px(11.4)).text_color(p.ink)
        .child(icon_svg("audio-lines", 13.0, p.accent)).when(listening, |el| el.child(i18n::t(loc, "cmdk.voice_stop")))
        .on_click(cx.listener(|this, _, _, cx| { this.toggle_voice_ptt(cx); cx.notify(); }));

    let engine_badge = div()
        .id("cmdk-ai-engine-pill").flex_shrink_0().h(px(26.0)).px(px(9.0)).rounded(px(999.0))
        .bg(p.badge_bg).border_1().border_color(p.badge_border).flex().items_center().gap(px(5.0))
        .cursor_pointer().hover(|s| s.border_color(p.accent)).child(icon_svg("sparkles", 11.0, p.accent))
        .child(div().max_w(px(170.0)).text_size(px(10.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).truncate().child(app.active_ai_label()))
        .on_click(cx.listener(|this, _, _, cx| { this.open_settings(); this.settings_tab = SettingsTab::AiEngine; this.scan_ai_engines(false, cx); cx.notify(); }));

    let quick_chips: Vec<AnyElement> = [
        ("cmdk-q-curate", "cmdk.chip_curate", "Curate a relaxed late-night listening flow from my library without interrupting playback"),
        ("cmdk-q-eq", "cmdk.chip_eq", "Calibrate a warm, low-fatigue 5-band PEQ with safe negative preamp headroom for late-night listening"),
        ("cmdk-q-sig", "cmdk.chip_signal", "Explain my current audio signal path, sample rate, DSP settings, and suggest any audiophile improvement"),
        ("cmdk-q-radio", "cmdk.chip_radio", "Start Orbit Radio with 10 tracks matching the acoustic mood of the current track"),
    ].into_iter().map(|(id, label_key, prompt)| {
        div().id(id).h(px(26.0)).px(px(10.0)).rounded(px(999.0)).bg(p.canvas).border_1().border_color(p.edge)
            .flex().items_center().gap(px(5.0)).cursor_pointer().hover(|s| s.border_color(p.accent).bg(p.active_glass))
            .text_size(px(11.2)).text_color(p.subtle).child(icon_svg("sparkles", 10.5, p.accent)).child(i18n::t(loc, label_key))
            .on_click(cx.listener(move |this, _, _, cx| { this.input_text = prompt.to_string(); this.dispatch_ai_prompt(prompt.to_string(), cx); cx.notify(); }))
            .into_any_element()
    }).collect();

    let prev_turns: Vec<AnyElement> = app.engine_ui.ai_history.iter().rev().skip(1).take(2).enumerate().map(|(i, (q_txt, a_txt))| {
        let (q_click, a_click) = (q_txt.clone(), a_txt.clone());
        div().id(("cmdk-hist", i)).w_full().min_w(px(0.0)).px(px(10.0)).py(px(7.0)).rounded(px(8.0))
            .bg(p.canvas).border_1().border_color(p.edge).cursor_pointer().hover(|s| s.border_color(p.accent).bg(p.active_glass))
            .flex().flex_col().gap(px(3.0))
            .child(div().w_full().min_w(px(0.0)).text_size(px(11.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(format!("> {}", compact_ai_preview(q_txt, 82))))
            .child(div().w_full().min_w(px(0.0)).text_size(px(11.2)).text_color(p.muted).child(compact_ai_preview(a_txt, 118)))
            .on_click(cx.listener(move |this, _, _, cx| { this.input_text = q_click.clone(); this.engine_ui.ai_reply = Some(a_click.clone()); cx.notify(); }))
            .into_any_element()
    }).collect();

    let ai_card = (busy || app.engine_ui.ai_reply.is_some()).then(|| {
        let lbl = app.engine_ui.ai_stream_backend.clone().unwrap_or_else(|| app.active_ai_label());
        let elapsed_s = app.engine_ui.ai_started_at.map(|t| t.elapsed().as_secs()).unwrap_or(0);
        let status = if app.engine_ui.ai_actions_pending { format!("{lbl} · Applying actions...") }
            else if app.engine_ui.ai_reply.is_some() { format!("{lbl} · Streaming...") }
            else if elapsed_s > 0 { format!("{lbl} · Thinking... ({elapsed_s}s)") }
            else { format!("{lbl} · Thinking...") };
        div()
            .w_full().min_w(px(0.0)).px(px(14.0)).py(px(12.0)).rounded(px(12.0))
            .bg(p.active_bg).border_1().border_color(if busy { p.accent } else { p.badge_border })
            .flex().flex_col().gap(px(9.0))
            .when(busy, |box_el| {
                box_el.child(
                    div().flex().items_center().gap(px(7.0))
                        .child(render_spinner(13.5, anim_secs, Rgba { a: 0.25, ..p.accent }, p.accent))
                        .child(div().text_size(px(11.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(status)),
                )
            })
            .when_some(app.engine_ui.ai_reply.as_deref(), |box_el, reply| box_el.child(render_markdown(reply, p)))
            .when(busy && app.engine_ui.ai_reply.is_none(), |box_el| {
                let bar = |w: f32, ph: f32| {
                    let a = 0.20 + 0.24 * (0.5 + 0.5 * (anim_secs * 3.4 - ph).sin());
                    div().w_full().max_w(px(w)).h(px(9.0)).rounded(px(999.0)).bg(Rgba { a, ..p.subtle })
                };
                box_el.child(div().w_full().flex().flex_col().gap(px(7.0)).child(bar(340.0, 0.0)).child(bar(265.0, 0.7)).child(bar(185.0, 1.4)))
            })
            .into_any_element()
    });

    let full_search_btn = div()
        .id("cmdk-full-search").h(px(30.0)).px(px(10.0)).rounded(px(999.0))
        .bg(p.canvas).border_1().border_color(p.edge)
        .flex().items_center().gap(px(5.0)).cursor_pointer().hover(|s| s.border_color(p.accent).bg(p.active_glass))
        .child(icon_svg("cloud", 12.5, p.accent))
        .child(div().text_size(px(11.4)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(i18n::t(loc, "cmdk.open_full_search")))
        .on_click(cx.listener(|this, _, _, cx| {
            let q = this.input_text.trim().to_string();
            let init = (!q.is_empty() && !q.starts_with('/')).then_some(q);
            this.open_search(init, cx);
            cx.notify();
        }));

    let body = div()
        .w_full().min_w(px(0.0)).flex().flex_col().gap(px(10.0))
        .child(
            div().w_full().px(px(12.0)).py(px(9.0)).rounded(px(10.0)).bg(p.canvas).border_1().border_color(p.accent).overflow_hidden()
                .flex().items_center().justify_between().gap(px(8.0))
                .child(div().flex_1().min_w(px(0.0)).text_size(px(13.8)).text_color(if app.input_text.is_empty() { p.muted } else { p.ink }).truncate().child(if app.input_text.is_empty() { i18n::t(loc, "modal.search_input").into() } else { app.input_text.clone() }))
                .child(div().flex_shrink_0().flex().items_center().gap(px(6.0)).child(full_search_btn).child(voice_btn).child(ask_ai_btn)),
        )
        .child(
            div().w_full().flex().flex_wrap().items_center().justify_between().gap(px(8.0))
                .child(div().flex_1().min_w(px(180.0)).flex().flex_wrap().gap(px(6.0)).children(quick_chips))
                .child(engine_badge),
        )
        .when_some(ai_card, |el, card| el.child(card))
        .when(!prev_turns.is_empty(), |el| {
            el.child(
                div().w_full().min_w(px(0.0)).flex().flex_col().gap(px(5.0))
                    .child(div().text_size(px(10.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child("RECENT"))
                    .children(prev_turns),
            )
        })
        .children(rows)
        .into_any_element();
    (i18n::t(loc, "cmdk.title").into(), body)
}

impl OrbisApp {
    /// Strict sandboxed command dispatcher for QuickJS Deck widgets — never invokes AI, `/remote`, or `/import`.
    pub fn run_widget_command(&mut self, raw: &str, _cx: &mut Context<Self>) {
        if !orbis_deck::is_safe_widget_command(raw) {
            return;
        }
        let cmd = raw.trim().to_ascii_lowercase();
        match cmd.as_str() {
            "/peq warm" => { self.apply_dsp(DspConfig::warm_late_night()); return; }
            "/peq bypass" => { self.apply_dsp(DspConfig::default()); return; }
            "/lens" => { self.refresh_lens(); self.modal = Some(ModalKind::FacetLens); return; }
            _ => {}
        }
        if let Some(parsed) = parse_slash_command(raw) {
            match parsed {
                OrbisCommand::Play => if !self.is_playing() { self.toggle_play(); },
                OrbisCommand::Pause => if self.is_playing() { self.toggle_play(); },
                OrbisCommand::TogglePlay => self.toggle_play(),
                OrbisCommand::Next => self.move_track(1, false),
                OrbisCommand::Prev => self.move_track(-1, false),
                OrbisCommand::Seek { seconds } => self.seek_to(seconds),
                OrbisCommand::SetVolume { volume } => self.set_volume(volume),
                OrbisCommand::ApplyDsp { config } => self.apply_dsp(config),
                _ => {}
            }
        }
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
            "/search" => { self.open_search(None, cx); return; }
            "/albums" => { self.open_albums(); return; }
            "/artists" => { self.open_artists(); return; }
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
                OrbisCommand::Play => if !self.is_playing() { self.toggle_play(); },
                OrbisCommand::Pause => if self.is_playing() { self.toggle_play(); },
                OrbisCommand::TogglePlay => self.toggle_play(),
                OrbisCommand::Next => self.move_track(1, false),
                OrbisCommand::Prev => self.move_track(-1, false),
                OrbisCommand::Seek { seconds } => self.seek_to(seconds),
                OrbisCommand::SetVolume { volume } => self.set_volume(volume),
                OrbisCommand::SetMute { muted } => self.set_muted(muted),
                OrbisCommand::ApplyDsp { config } => self.apply_dsp(config),
                OrbisCommand::ApplyGearProfile { profile_id } => {
                    let loc = self.session.locale;
                    if let Some(gp) = GearProfileStore::new().get(&profile_id) {
                        self.apply_dsp(gp.dsp.clone());
                        self.toast_success(i18n::tf(loc, "toast.gear_applied", &[("name", &gp.name)]));
                    } else { self.toast_error(i18n::tf(loc, "toast.unknown_gear", &[("id", &profile_id)])); }
                }
                OrbisCommand::QueryLens { criteria } => { self.engine_ui.lens_criteria = criteria; self.refresh_lens(); self.modal = Some(ModalKind::FacetLens); return; }
                OrbisCommand::StartOrbitRadio { seed_track_id, .. } => {
                    let seed = if seed_track_id.is_empty() { self.current_track().map(|t| t.id.clone()).unwrap_or_default() } else { seed_track_id };
                    self.start_orbit_radio_from(&seed);
                }
                OrbisCommand::SwitchEdition { cluster_key, edition_label } => {
                    let _ = self.audio.send(OrbisCommand::SwitchEdition { cluster_key, edition_label: edition_label.clone() });
                    self.toast_success(i18n::tf(self.session.locale, "toast.edition_switched", &[("name", &edition_label)]));
                }
                OrbisCommand::SwitchDeck { deck_id } => self.switch_deck(&deck_id),
                OrbisCommand::ResetDeckSafe => self.reset_deck_safe(),
                _ => {}
            }
            self.close_modal();
            return;
        }
        if cmd.starts_with('/') { self.toast_error(i18n::tf(self.session.locale, "toast.unknown_cmd", &[("cmd", &cmd)])); }
        else if let Some(hit) = self.engine_ui.search_hits.first().cloned() { self.close_modal(); self.start_track_from_shelf(&hit.id); }
        else if let Some(first) = self.tracks.iter().find(|t| track_matches_query(t, &cmd)).map(|t| t.id.clone()) { self.close_modal(); self.start_track_from_shelf(&first); }
        else { self.dispatch_ai_prompt(raw.to_string(), cx); }
    }
}
