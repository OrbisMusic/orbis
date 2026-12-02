use super::choice_btn;
use crate::assets::icon_svg;
use crate::cover::render_track_cover;
use crate::i18n::{localize_dsp_preset, t, tf, tier_badge, tier_subtitle};
use crate::library_logic::DEFAULT_NEW_PLAYLIST_NAME;
use crate::state::{ConfirmAction, OrbisApp};
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba, StatefulInteractiveElement, Styled, div, prelude::*};
use orbis_types::{ChainStage, LocaleId};

pub fn render_new_playlist_body(app: &OrbisApp, track_id: Option<String>, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let body = div()
        .flex()
        .flex_col()
        .gap(p.px(12.0))
        .child(div().text_size(p.text(13.0)).text_color(p.subtle).child(t(loc, "modal.create_playlist_hint")))
        .child(
            div()
                .w_full()
                .px(p.px(12.0))
                .py(p.px(10.0))
                .rounded(p.r(8.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.accent)
                .text_size(p.text(14.0))
                .flex()
                .child(crate::text_field::field_text(&app.input_text, t(loc, "modal.create_playlist_placeholder"), true, 16.0, p)),
        )
        .child(
            div()
                .id("confirm-create-pl")
                .w(p.px(156.0))
                .h(p.px(38.0))
                .rounded(p.r(999.0))
                .bg(p.primary_btn)
                .text_color(p.primary_ink)
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(p.text(13.2))
                .child(t(loc, "modal.create_playlist_btn"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let name =
                        if this.input_text.trim().is_empty() { t(this.session.locale, DEFAULT_NEW_PLAYLIST_NAME).into() } else { this.input_text.clone() };
                    this.create_playlist(&name, track_id.clone());
                    cx.notify();
                })),
        )
        .into_any_element();
    (t(loc, "modal.create_playlist_title").into(), body)
}

pub fn render_confirm_body(app: &OrbisApp, action: &ConfirmAction, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let (title, msg) = match action {
        ConfirmAction::DeleteTag(id) => {
            let name = app.user_tags_view.tags.iter().find(|tg| &tg.id == id).map_or("", |tg| tg.name.as_str());
            (t(loc, "tip.delete_tag"), tf(loc, "confirm.delete_tag_body", &[("name", name)]))
        }
        ConfirmAction::DeletePlaylist(key) => {
            let name = app.session.playlists.iter().find(|pl| &pl.key == key).map_or("", |pl| pl.name.as_str());
            (t(loc, "playlist.delete"), tf(loc, "confirm.delete_playlist_body", &[("name", name)]))
        }
        ConfirmAction::ClearListenLater => {
            (t(loc, "later.clear_all"), tf(loc, "confirm.clear_later_body", &[("n", &app.session.listen_later.len().to_string())]))
        }
        ConfirmAction::RemoveTracks(ids) => (t(loc, "library.delete_files"), tf(loc, "confirm.remove_tracks_body", &[("n", &ids.len().to_string())])),
    };
    let forget_ids = match action {
        ConfirmAction::RemoveTracks(ids) => Some(ids.clone()),
        _ => None,
    };
    let action = action.clone();
    let pill = |id: &'static str| {
        div()
            .id(id)
            .h(p.px(38.0))
            .px(p.px(18.0))
            .rounded(p.r(999.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(p.text(13.2))
    };
    let body = div()
        .flex()
        .flex_col()
        .gap(p.px(16.0))
        .child(div().text_size(p.text(14.0)).text_color(p.ink).child(msg))
        .child(
            div()
                .flex()
                .justify_end()
                .gap(p.px(10.0))
                .child(
                    pill("confirm-cancel")
                        .border(p.bw())
                        .border_color(p.edge)
                        .text_color(p.ink)
                        .hover(|s| s.bg(p.active_bg))
                        .child(t(loc, "common.cancel"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.close_modal();
                            cx.notify();
                        })),
                )
                .when_some(forget_ids, |el, ids| {
                    el.child(
                        pill("confirm-forget")
                            .border(p.bw())
                            .border_color(p.edge)
                            .text_color(p.ink)
                            .hover(|s| s.bg(p.active_bg))
                            .child(t(loc, "library.forget"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.close_modal();
                                this.remove_library_tracks(ids.clone(), false);
                                cx.notify();
                            })),
                    )
                })
                .child(pill("confirm-ok").bg(p.danger).text_color(gpui::rgb(0xffffff)).child(title).on_click(cx.listener(move |this, _, _, cx| {
                    this.run_confirmed(action.clone());
                    cx.notify();
                }))),
        )
        .into_any_element();
    (title.into(), body)
}

pub fn render_add_to_playlist_body(app: &OrbisApp, track_id: &str, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let tid = track_id.to_string();
    let mut rows = Vec::with_capacity(app.session.playlists.len());
    for pl in app.session.playlists.iter().filter(|pl| pl.smart.is_none()) {
        let (key, name, has, t_copy) = (pl.key.clone(), pl.name.clone(), pl.songs.contains(&tid), tid.clone());
        rows.push(choice_btn(
            format!("add-pl-{key}"),
            if has { "check" } else { "list-music" },
            name.clone(),
            p,
            move |this, cx| {
                if let Some(target) = this.session.playlists.iter_mut().find(|x| x.key == key)
                    && !target.songs.contains(&t_copy)
                {
                    target.songs.push(t_copy.clone());
                    this.mark_persist_dirty();
                    this.toast_success(tf(this.session.locale, "toast.added_to_playlist", &[("name", &name)]));
                }
                this.close_modal();
                cx.notify();
            },
            cx,
        ));
    }
    (t(loc, "modal.add_to_playlist").into(), div().flex().flex_col().gap(p.px(4.0)).children(rows).into_any_element())
}

fn localize_stage(loc: LocaleId, st: &ChainStage) -> (String, String) {
    let title = if let Some(fmt) = st.title.strip_suffix(" Source") {
        tf(loc, "modal.signal_source_format", &[("fmt", fmt)])
    } else if st.title == "DsdToPcm64 Interlock" {
        t(loc, "signal.dsd_interlock").into()
    } else if let Some(preset) = st.title.strip_prefix("64-Bit Matrix DSP (").and_then(|s| s.strip_suffix(')')) {
        tf(loc, "signal.dsp_stage", &[("preset", localize_dsp_preset(loc, preset))])
    } else if st.title == "64-Bit Polyphase Sinc Resampler" {
        t(loc, "signal.resampler").into()
    } else if st.title == "64-Bit Sigma-Delta Modulator" {
        t(loc, "signal.sdm_stage").into()
    } else if st.title == "64-Bit Digital Volume" {
        t(loc, "signal.volume_stage").into()
    } else {
        st.title.clone()
    };
    let detail = if st.detail == "Hardware-Safe DSD -> 64-Bit f64 PCM Decimation" {
        t(loc, "signal.dsd_interlock_desc").into()
    } else {
        st.detail
            .replace("macOS applies its own speaker EQ and limiter after this stage", t(loc, "signal.builtin_speaker_dsp"))
            .replace("CoreAudio Exclusive DoP v1.1", t(loc, "signal.out_excl_dop"))
            .replace("CoreAudio Exclusive Integer", t(loc, "signal.out_excl_int"))
            .replace("CoreAudio Exclusive", t(loc, "signal.out_excl"))
            .replace("CoreAudio Shared Bus", t(loc, "settings.toast_shared_bus"))
            .replace("Preamp ", &format!("{} ", t(loc, "signal.preamp_short")))
            .replace("Resync ", &format!("{} ", t(loc, "signal.resync")))
            .replace("· Stereo", &format!("· {}", t(loc, "signal.stereo")))
    };
    (title, detail)
}

pub fn render_fidelity_body(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let Some(cur) = app.current_track() else {
        return (t(loc, "modal.fidelity_title").into(), div().into_any_element());
    };
    let ledger = app.audio.build_ledger(cur, &app.session.dsp, app.session.volume_mode, app.session.volume);
    let tier = ledger.derive_tier();
    let verdict_ok = ledger.bit_perfect_breaker().is_none();
    let verdict = match ledger.bit_perfect_breaker() {
        None => t(loc, "signal.verdict_yes").to_string(),
        Some(st) => tf(loc, "signal.verdict_no", &[("stage", &localize_stage(loc, st).0)]),
    };
    let spectro_id = cur.id.clone();
    let explain_prompt = format!(
        "Explain the current Orbis Signal Path for '{}' ({}, {}-bit/{:.1}kHz, tier={}, headroom={:.1}x, clips={}) and recommend if any DSP or bit-perfect setting should change.",
        cur.title,
        cur.format,
        cur.bit_depth,
        f64::from(cur.sample_rate) / 1000.0,
        tier.badge(),
        ledger.compute_headroom_x,
        ledger.clipped_samples
    );
    let step_bg = Rgba { a: 0.12, ..p.accent };
    let last_idx = ledger.stages.len().saturating_sub(1);
    let stages_ui = ledger.stages.into_iter().enumerate().map(|(idx, st)| {
        let is_last = idx == last_idx;
        let ico: &'static str = match st.icon.as_str() {
            "disc-3" => "disc-3",
            "speaker" => "speaker",
            _ => "audio-lines",
        };
        let (st_title, st_detail) = localize_stage(loc, &st);
        let st_badge = tier_badge(loc, st.tier);
        div()
            .ml(p.px(8.0))
            .flex()
            .gap(p.px(12.0))
            .child(
                div()
                    .w(p.px(28.0))
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(div().size(p.px(28.0)).rounded(p.r(999.0)).bg(step_bg).flex().items_center().justify_center().flex_shrink_0().child(icon_svg(
                        ico,
                        14.0 * p.m.zoom,
                        p.accent,
                    )))
                    .when(!is_last, |el| el.child(div().w(p.px(1.0)).flex_1().min_h(p.px(16.0)).bg(p.badge_border))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(p.px(0.0))
                    .pb(p.px(if is_last { 4.0 } else { 16.0 }))
                    .flex()
                    .flex_col()
                    .child(div().text_size(p.text(14.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(st_title))
                    .child(div().mt(p.px(4.0)).text_size(p.text(12.0)).text_color(p.muted).child(format!("{st_detail} · {st_badge}"))),
            )
            .into_any_element()
    });
    let headroom = format!("{:.1}", ledger.compute_headroom_x);
    let clips = ledger.clipped_samples.to_string();
    let has_clips = ledger.clipped_samples > 0;
    let telemetry_bar = div()
        .mb(p.px(14.0))
        .px(p.px(12.0))
        .py(p.px(8.0))
        .rounded(p.r(10.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(if has_clips { gpui::rgba(0xef4444cc) } else { p.edge })
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(10.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(2.0))
                .child(div().text_size(p.text(12.4)).font_weight(FontWeight::SEMIBOLD).text_color(if verdict_ok { p.accent } else { p.ink }).child(verdict))
                .child(div().text_size(p.text(11.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(format!(
                    "{} · {}",
                    tier_badge(loc, tier),
                    tier_subtitle(loc, tier)
                ))),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(p.px(10.0))
                .child(div().text_size(p.text(11.4)).text_color(if has_clips { gpui::rgba(0xf87171ff) } else { p.subtle }).child(tf(
                    loc,
                    "signal.telemetry",
                    &[("headroom", &headroom), ("clips", &clips)],
                )))
                .when(has_clips, |el| {
                    el.child(
                        div()
                            .id("fidelity-fix-clip")
                            .h(p.px(26.0))
                            .px(p.px(10.0))
                            .rounded(p.r(999.0))
                            .bg(gpui::rgba(0xef444424))
                            .border(p.bw())
                            .border_color(gpui::rgba(0xef4444cc))
                            .flex()
                            .items_center()
                            .flex_shrink_0()
                            .cursor_pointer()
                            .text_size(p.text(11.2))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gpui::rgba(0xf87171ff))
                            .child(t(loc, "signal.fix_clip_btn"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let mut cfg = this.session.dsp.clone();
                                cfg.preamp_db = (cfg.preamp_db - 3.0).clamp(-24.0, 0.0);
                                cfg.preset_name = "Custom Matrix".into();
                                if this.apply_dsp_silent(cfg) {
                                    this.toast_success(t(this.session.locale, "signal.toast_clip_fixed"));
                                }
                                cx.notify();
                            })),
                    )
                })
                .child(
                    div()
                        .id("fidelity-spectrogram")
                        .h(p.px(26.0))
                        .px(p.px(10.0))
                        .rounded(p.r(999.0))
                        .bg(p.badge_bg)
                        .border(p.bw())
                        .border_color(p.badge_border)
                        .flex()
                        .items_center()
                        .gap(p.px(5.0))
                        .flex_shrink_0()
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .text_size(p.text(11.2))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.accent)
                        .child(icon_svg("activity", 11.0 * p.m.zoom, p.accent))
                        .child(t(loc, "track.spectrogram"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_spectrogram(&spectro_id);
                            cx.notify();
                        })),
                )
                .child(
                    div()
                        .id("fidelity-ai-explain")
                        .h(p.px(26.0))
                        .px(p.px(10.0))
                        .rounded(p.r(999.0))
                        .bg(p.badge_bg)
                        .border(p.bw())
                        .border_color(p.badge_border)
                        .flex()
                        .items_center()
                        .gap(p.px(5.0))
                        .flex_shrink_0()
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .text_size(p.text(11.2))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.accent)
                        .child(icon_svg("sparkles", 11.0 * p.m.zoom, p.accent))
                        .child(t(loc, "signal.ai_explain"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.ask_ai_with_prompt(explain_prompt.clone(), true, cx);
                            cx.notify();
                        })),
                ),
        );
    let header = div()
        .mb(p.px(14.0))
        .flex()
        .items_center()
        .gap(p.px(16.0))
        .child(div().size(p.px(82.0)).rounded(p.r(10.0)).overflow_hidden().bg(p.card).flex_shrink_0().child(render_track_cover(cur, p.r(10.0))))
        .child(
            div()
                .flex_1()
                .min_w(p.px(0.0))
                .flex()
                .flex_col()
                .child(div().text_size(p.text(10.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(tier_badge(loc, tier)))
                .child(div().mt(p.px(4.0)).text_size(p.text(19.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(cur.title.clone()))
                .child(div().mt(p.px(3.0)).text_size(p.text(13.2)).text_color(p.subtle).truncate().child(cur.artist.clone())),
        );
    (t(loc, "modal.fidelity_title").into(), div().flex().flex_col().child(header).child(telemetry_bar).children(stages_ui).into_any_element())
}

/// Read-only cheat sheet of the live bindings (plus the fixed plain keys), with a way into the editor.
pub fn render_shortcuts_body(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    use crate::settings::keycap;
    use crate::shortcuts::{CATALOG, Group, glyphs};
    let loc = app.session.locale;
    let row = |label: String, caps: Vec<String>| {
        div()
            .py(p.px(6.0))
            .flex()
            .items_center()
            .justify_between()
            .gap(p.px(12.0))
            .child(div().min_w(p.px(0.0)).truncate().text_size(p.text(13.0)).text_color(p.subtle).child(label))
            .child(div().flex().gap(p.px(3.0)).flex_shrink_0().children(caps.into_iter().map(|g| keycap(g, false, p))))
            .into_any_element()
    };
    let section = |title: &'static str, rows: Vec<AnyElement>| {
        div()
            .flex()
            .flex_col()
            .child(div().pb(p.px(4.0)).text_size(p.text(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, title)))
            .children(rows)
            .into_any_element()
    };
    let mut sections: Vec<AnyElement> = Group::ALL
        .iter()
        .filter_map(|&g| {
            let rows: Vec<AnyElement> = CATALOG
                .iter()
                .filter(|s| s.group == g)
                .filter_map(|s| app.shortcut_chord(s.id).map(|c| (s, c)))
                .filter(|(s, _)| {
                    g != Group::Playlists
                        || s.id.strip_prefix("nav.playlist.").and_then(|n| n.parse::<usize>().ok()).is_some_and(|n| n <= app.session.playlists.len())
                })
                .map(|(s, c)| row(app.shortcut_label(s), glyphs(&c)))
                .collect();
            (!rows.is_empty()).then(|| section(g.label_key(), rows))
        })
        .collect();
    sections.push(section(
        "shortcuts.group_keys",
        vec![
            row(t(loc, "shortcut.play").into(), vec!["Space".into()]),
            row(t(loc, "shortcut.seek").into(), vec!["←".into(), "→".into()]),
            row(t(loc, "shortcut.mute").into(), vec!["M".into()]),
            row(t(loc, "shortcut.close").into(), vec!["Esc".into()]),
            row(t(loc, "shortcut.reset").into(), vec!["⇧".into(), "⌘".into(), "R".into()]),
        ],
    ));
    if crate::visualizer::VisualizerState::AVAILABLE {
        sections.push(section("viz.keys_section", crate::visualizer::KEYS.iter().map(|(k, l)| row(t(loc, l).into(), vec![(*k).into()])).collect()));
    }
    let customize = div()
        .id("sc-customize")
        .h(p.px(34.0))
        .px(p.px(14.0))
        .rounded(p.r(999.0))
        .bg(p.primary_btn)
        .text_color(p.primary_ink)
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .cursor_pointer()
        .text_size(p.text(12.8))
        .font_weight(FontWeight::SEMIBOLD)
        .child(icon_svg("keyboard", 14.0 * p.m.zoom, p.primary_ink))
        .child(t(loc, "shortcuts.customize"))
        .on_click(cx.listener(|this, _, _, cx| {
            this.open_settings_tab(crate::state::SettingsTab::Shortcuts);
            cx.notify();
        }));
    let body = div()
        .flex()
        .flex_col()
        .gap(p.px(18.0))
        .child(div().flex().flex_col().gap(p.px(18.0)).children(sections))
        .child(div().flex().justify_end().child(customize))
        .into_any_element();
    (t(loc, "modal.shortcuts_title").into(), body)
}
