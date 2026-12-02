use crate::ai_actions::compact_ai_preview;
use crate::assets::{icon_svg, render_spinner};
use crate::i18n;
use crate::library_logic::track_matches_query;
use crate::markdown::render_markdown;
use crate::state::{ModalKind, OrbisApp, SettingsTab};
use crate::theme::Palette;
use crate::tooltip::IconTip;
use crate::track_list::render_track_row;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_control::{GearProfileStore, parse_slash_command};
use orbis_types::{OrbisCommand, SearchHit, SearchHitKind};

/// 3-Tier `Cmd+K` Sonic Assistant + live `Tantivy` fuzzy search + isolated Voice PTT palette.
pub fn render_cmd_k_body(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> (String, AnyElement) {
    let q = app.input_text.trim().to_lowercase();
    let loc = app.session.locale;
    let is_slash = q.starts_with('/');

    let mut rows: Vec<AnyElement> = Vec::new();
    if !is_slash && !app.engine_ui.search_hits.is_empty() {
        // Track and credit hits share the library track row, one row per track; other kinds keep a plain row.
        let mut seen = std::collections::HashSet::new();
        for (i, hit) in app.engine_ui.search_hits.iter().enumerate() {
            if rows.len() == 8 {
                break;
            }
            if matches!(hit.kind, SearchHitKind::Track | SearchHitKind::Credit) {
                if let Some(t) = app.track_by_id(&hit.id).filter(|t| seen.insert(t.id.clone())) {
                    rows.push(render_track_row(app, t, &format!("srch-{}", t.id), None, false, p, cx));
                }
                continue;
            }
            let badge = match hit.kind {
                SearchHitKind::Album => i18n::t(loc, "cmdk.badge_album"),
                SearchHitKind::Artist => i18n::t(loc, "cmdk.badge_artist"),
                _ => i18n::t(loc, "cmdk.badge_work"),
            };
            let hit_c = hit.clone();
            rows.push(
                div()
                    .id(SharedString::from(format!("tantivy-hit-{i}")))
                    .w_full()
                    .min_h(p.px(62.0))
                    .px(p.px(8.0))
                    .py(p.px(8.0))
                    .border_b(p.bw())
                    .border_color(p.row_border)
                    .flex()
                    .items_center()
                    .gap(p.px(12.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(Rgba { a: 0.08, ..p.accent }))
                    .child(div().size(p.px(44.0)).rounded(p.r(8.0)).bg(p.active_glass).flex_shrink_0().flex().items_center().justify_center().child(icon_svg(
                        "composition",
                        18.0 * p.m.zoom,
                        p.accent,
                    )))
                    .child(
                        div()
                            .flex_1()
                            .min_w(p.px(0.0))
                            .flex()
                            .flex_col()
                            .gap(p.px(2.0))
                            .child(div().text_size(p.text(13.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).truncate().child(hit.title.clone()))
                            .child(div().text_size(p.text(12.0)).text_color(p.muted).truncate().child(hit.subtitle.clone())),
                    )
                    .child(
                        div()
                            .px(p.px(8.0))
                            .py(p.px(2.5))
                            .rounded(p.r(999.0))
                            .bg(p.badge_bg)
                            .border(p.bw())
                            .border_color(p.badge_border)
                            .text_size(p.text(10.8))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(p.accent)
                            .child(badge),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.close_modal();
                        this.open_search_hit(&hit_c);
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
    } else if q.is_empty() {
        // A typed query waits for search hits; scanning 300K tracks per keystroke frame stalls the UI.
        for t in app.tracks.iter().take(8) {
            rows.push(render_track_row(app, t, &format!("srch-{}", t.id), None, false, p, cx));
        }
    }

    let busy = app.engine_ui.ai_busy;
    let anim_secs = app.engine_ui.anim_epoch.elapsed().as_secs_f32();
    let ask_ai_btn = div()
        .id("cmdk-ask-ai")
        .h(p.px(30.0))
        .px(p.px(12.0))
        .rounded(p.r(999.0))
        .bg(p.primary_btn)
        .text_color(p.primary_ink)
        .opacity(if busy { 0.86 } else { 1.0 })
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .cursor_pointer()
        .text_size(p.text(11.8))
        .font_weight(FontWeight::SEMIBOLD)
        .child(if busy {
            render_spinner(12.5, anim_secs, Rgba { a: 0.30, ..p.primary_ink }, p.primary_ink)
        } else {
            icon_svg("sparkles", 12.5 * p.m.zoom, p.primary_ink).into_any_element()
        })
        .child(if busy { i18n::t(loc, "cmdk.thinking") } else { i18n::t(loc, "cmdk.ask_ai") })
        .on_click(cx.listener(|this, _, _, cx| {
            let prompt = this.input_text.clone();
            this.dispatch_ai_prompt(prompt, cx);
        }));

    let listening = app.engine_ui.voice_listening;
    let voice_btn = div()
        .id("cmdk-voice-ptt")
        .when(!listening, |el| el.icon_tip(i18n::t(loc, "cmdk.voice_ptt"), p))
        .h(p.px(30.0))
        .when(!listening, |el| el.w(p.px(30.0)))
        .when(listening, |el| el.px(p.px(10.0)))
        .rounded(p.r(999.0))
        .border(p.bw())
        .border_color(if listening { p.accent } else { p.edge })
        .bg(if listening { p.active_bg } else { p.canvas })
        .flex()
        .items_center()
        .justify_center()
        .gap(p.px(5.0))
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent).bg(p.active_glass))
        .text_size(p.text(11.4))
        .text_color(p.ink)
        .child(icon_svg("audio-lines", 13.0 * p.m.zoom, p.accent))
        .when(listening, |el| el.child(i18n::t(loc, "cmdk.voice_stop")))
        .on_click(cx.listener(|this, _, _, cx| {
            this.toggle_voice_ptt(cx);
            cx.notify();
        }));

    let engine_badge = div()
        .id("cmdk-ai-engine-pill")
        .flex_shrink_0()
        .h(p.px(26.0))
        .px(p.px(9.0))
        .rounded(p.r(999.0))
        .bg(p.badge_bg)
        .border(p.bw())
        .border_color(p.badge_border)
        .flex()
        .items_center()
        .gap(p.px(5.0))
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent))
        .child(icon_svg("sparkles", 11.0 * p.m.zoom, p.accent))
        .child(div().max_w(p.px(170.0)).text_size(p.text(10.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).truncate().child(app.active_ai_label()))
        .on_click(cx.listener(|this, _, _, cx| {
            this.open_settings();
            this.settings_tab = SettingsTab::AiEngine;
            this.scan_ai_engines(false, cx);
            cx.notify();
        }));

    let quick_chips: Vec<AnyElement> = [
        ("cmdk-q-curate", "cmdk.chip_curate", "Curate a relaxed late-night listening flow from my library without interrupting playback"),
        ("cmdk-q-eq", "cmdk.chip_eq", "Calibrate a warm, low-fatigue 5-band PEQ with safe negative preamp headroom for late-night listening"),
        ("cmdk-q-sig", "cmdk.chip_signal", "Explain my current audio signal path, sample rate, DSP settings, and suggest any audiophile improvement"),
        ("cmdk-q-radio", "cmdk.chip_radio", "Start Orbit Radio with 10 tracks matching the acoustic mood of the current track"),
    ]
    .into_iter()
    .map(|(id, label_key, prompt)| {
        div()
            .id(id)
            .h(p.px(26.0))
            .px(p.px(10.0))
            .rounded(p.r(999.0))
            .bg(p.canvas)
            .border(p.bw())
            .border_color(p.edge)
            .flex()
            .items_center()
            .gap(p.px(5.0))
            .cursor_pointer()
            .hover(|s| s.border_color(p.accent).bg(p.active_glass))
            .text_size(p.text(11.2))
            .text_color(p.subtle)
            .child(icon_svg("sparkles", 10.5 * p.m.zoom, p.accent))
            .child(i18n::t(loc, label_key))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.input_text = prompt.to_string();
                this.dispatch_ai_prompt(prompt.to_string(), cx);
                cx.notify();
            }))
            .into_any_element()
    })
    .collect();

    let prev_turns: Vec<AnyElement> = app
        .engine_ui
        .ai_history
        .iter()
        .rev()
        .skip(1)
        .take(2)
        .enumerate()
        .map(|(i, (q_txt, a_txt))| {
            let (q_click, a_click) = (q_txt.clone(), a_txt.clone());
            div()
                .id(("cmdk-hist", i))
                .w_full()
                .min_w(p.px(0.0))
                .px(p.px(10.0))
                .py(p.px(7.0))
                .rounded(p.r(8.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.edge)
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent).bg(p.active_glass))
                .flex()
                .flex_col()
                .gap(p.px(3.0))
                .child(
                    div()
                        .w_full()
                        .min_w(p.px(0.0))
                        .text_size(p.text(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.ink)
                        .child(format!("> {}", compact_ai_preview(q_txt, 82))),
                )
                .child(div().w_full().min_w(p.px(0.0)).text_size(p.text(11.2)).text_color(p.muted).child(compact_ai_preview(a_txt, 118)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.input_text = q_click.clone();
                    this.engine_ui.ai_reply = Some(a_click.clone());
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect();

    let ai_card = (busy || app.engine_ui.ai_reply.is_some()).then(|| {
        let lbl = app.engine_ui.ai_stream_backend.clone().unwrap_or_else(|| app.active_ai_label());
        let elapsed_s = app.engine_ui.ai_started_at.map(|t| t.elapsed().as_secs()).unwrap_or(0);
        let status = if app.engine_ui.ai_actions_pending {
            format!("{lbl} · {}", i18n::t(loc, "cmdk.applying_actions"))
        } else if app.engine_ui.ai_reply.is_some() {
            format!("{lbl} · {}", i18n::t(loc, "cmdk.streaming"))
        } else if elapsed_s > 0 {
            format!("{lbl} · {} ({elapsed_s}s)", i18n::t(loc, "cmdk.thinking"))
        } else {
            format!("{lbl} · {}", i18n::t(loc, "cmdk.thinking"))
        };
        div()
            .w_full()
            .min_w(p.px(0.0))
            .px(p.px(14.0))
            .py(p.px(12.0))
            .rounded(p.r(12.0))
            .bg(p.active_bg)
            .border(p.bw())
            .border_color(if busy { p.accent } else { p.badge_border })
            .flex()
            .flex_col()
            .gap(p.px(9.0))
            .when(busy, |box_el| {
                box_el.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(p.px(7.0))
                        .child(render_spinner(13.5, anim_secs, Rgba { a: 0.25, ..p.accent }, p.accent))
                        .child(div().text_size(p.text(11.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(status)),
                )
            })
            .when_some(app.engine_ui.ai_reply.as_deref(), |box_el, reply| box_el.child(render_markdown(reply, p)))
            .when(busy && app.engine_ui.ai_reply.is_none(), |box_el| {
                let bar = |w: f32, ph: f32| {
                    let a = 0.20 + 0.24 * (0.5 + 0.5 * (anim_secs * 3.4 - ph).sin());
                    div().w_full().max_w(p.px(w)).h(p.px(9.0)).rounded(p.r(999.0)).bg(Rgba { a, ..p.subtle })
                };
                box_el.child(div().w_full().flex().flex_col().gap(p.px(7.0)).child(bar(340.0, 0.0)).child(bar(265.0, 0.7)).child(bar(185.0, 1.4)))
            })
            .into_any_element()
    });

    let body = div()
        .w_full()
        .min_w(p.px(0.0))
        .flex()
        .flex_col()
        .gap(p.px(10.0))
        .child(
            div()
                .w_full()
                .px(p.px(12.0))
                .py(p.px(9.0))
                .rounded(p.r(10.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.accent)
                .overflow_hidden()
                .flex()
                .items_center()
                .justify_between()
                .gap(p.px(8.0))
                .child(crate::text_field::field_text(&app.input_text, i18n::t(loc, "modal.search_input"), true, 15.0, p).text_size(p.text(13.8)))
                .child(div().flex_shrink_0().flex().items_center().gap(p.px(6.0)).child(voice_btn).child(ask_ai_btn)),
        )
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(p.px(8.0))
                .child(div().flex_1().min_w(p.px(180.0)).flex().flex_wrap().gap(p.px(6.0)).children(quick_chips))
                .child(engine_badge),
        )
        .when_some(ai_card, |el, card| el.child(card))
        .when(!prev_turns.is_empty(), |el| {
            el.child(
                div()
                    .w_full()
                    .min_w(p.px(0.0))
                    .flex()
                    .flex_col()
                    .gap(p.px(5.0))
                    .child(div().text_size(p.text(10.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(i18n::t(loc, "cmdk.recent")))
                    .children(prev_turns),
            )
        })
        .children(rows)
        .into_any_element();
    (i18n::t(loc, "cmdk.title").into(), body)
}

/// "Full Search" link for the Cmd+K modal header, next to the close button.
pub fn render_full_search_btn(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    div()
        .id("cmdk-full-search")
        .h(p.px(30.0))
        .px(p.px(10.0))
        .rounded(p.r(999.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .gap(p.px(5.0))
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent).bg(p.active_glass))
        .child(icon_svg("cloud", 12.5 * p.m.zoom, p.accent))
        .child(div().text_size(p.text(11.4)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(i18n::t(loc, "cmdk.open_full_search")))
        .on_click(cx.listener(|this, _, _, cx| {
            let q = this.input_text.trim().to_string();
            let init = (!q.is_empty() && !q.starts_with('/')).then_some(q);
            this.open_search(init, cx);
            cx.notify();
        }))
        .into_any_element()
}

impl OrbisApp {
    /// Track and credit hits carry a track id; work hits a work id. Album/artist docs are not indexed today.
    fn open_search_hit(&mut self, hit: &SearchHit) {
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
                let _ = self.audio.send(OrbisCommand::SwitchEdition { cluster_key, edition_label: edition_label.clone() });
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
                let next = self.session.locale.next();
                self.set_locale(next, cx);
                self.close_modal();
                return;
            }
            "/mini" => {
                self.close_modal();
                self.toggle_mini_player();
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
        } else if let Some(first) = self.tracks.iter().find(|t| track_matches_query(t, &cmd)).map(|t| t.id.clone()) {
            self.close_modal();
            self.start_track_from_shelf(&first);
        } else {
            self.dispatch_ai_prompt(raw.to_string(), cx);
        }
    }
}
