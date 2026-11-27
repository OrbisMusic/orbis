use super::choice_btn;
use crate::assets::icon_svg;
use crate::i18n::{locale_name, t, tf};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use crate::track_list::render_track_row;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*, px,
};
use orbis_types::{ColorMode, DeckThemeId, DspConfig, LocaleId};

pub fn render_playlist_body(app: &OrbisApp, key: &str, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let Some(pl) = app.session.playlists.iter().find(|x| x.key == key).cloned() else {
        return ("Playlist".into(), div().into_any_element());
    };
    let songs: Vec<_> = pl.songs.iter().filter_map(|id| app.track_by_id(id)).collect();
    let n = songs.len().to_string();
    let mut song_rows = Vec::with_capacity(songs.len());
    for tr in songs {
        song_rows.push(render_track_row(tr, &format!("pl-tr-{}", tr.id), None, false, false, p, cx));
    }
    let ids = pl.songs.clone();
    let pl_name = pl.name.clone();
    let body = div()
        .flex().flex_col().gap(px(10.0))
        .child(div().text_size(px(13.0)).text_color(p.subtle).child(tf(loc, "modal.tracks_count", &[("n", &n)])))
        .when(!ids.is_empty(), |el| {
            el.child(
                div().id("play-pl-btn").w(px(156.0)).h(px(38.0)).rounded(px(999.0)).bg(p.primary_btn).text_color(p.primary_ink).flex().items_center().justify_center().gap(px(8.0)).cursor_pointer()
                    .child(icon_svg("play-fill", 14.0, p.primary_ink))
                    .child(div().text_size(px(13.2)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "modal.play_playlist")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.modal = None;
                        this.start_queue(ids.clone(), 0, pl_name.clone(), None);
                        cx.notify();
                    })),
            )
        })
        .children(song_rows)
        .into_any_element();
    (pl.name, body)
}

pub fn render_new_playlist_body(app: &OrbisApp, track_id: Option<String>, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let body = div()
        .flex().flex_col().gap(px(12.0))
        .child(div().text_size(px(13.0)).text_color(p.subtle).child(t(loc, "modal.create_playlist_hint")))
        .child(div().w_full().px(px(12.0)).py(px(10.0)).rounded(px(8.0)).bg(p.canvas).border_1().border_color(p.accent).text_size(px(14.0)).text_color(if app.input_text.is_empty() { p.muted } else { p.ink }).child(if app.input_text.is_empty() { t(loc, "modal.create_playlist_placeholder").into() } else { app.input_text.clone() }))
        .child(
            div().id("confirm-create-pl").w(px(156.0)).h(px(38.0)).rounded(px(999.0)).bg(p.primary_btn).text_color(p.primary_ink).flex().items_center().justify_center().cursor_pointer().font_weight(FontWeight::SEMIBOLD).text_size(px(13.2))
                .child(t(loc, "modal.create_playlist_btn"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let name = if this.input_text.trim().is_empty() { "New Session".into() } else { this.input_text.clone() };
                    this.create_playlist(&name, track_id.clone());
                    cx.notify();
                })),
        )
        .into_any_element();
    (t(loc, "modal.create_playlist_title").into(), body)
}

pub fn render_add_to_playlist_body(app: &OrbisApp, track_id: &str, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let tid = track_id.to_string();
    let mut rows = Vec::with_capacity(app.session.playlists.len());
    for pl in &app.session.playlists {
        let (key, name, has, t_copy) = (pl.key.clone(), pl.name.clone(), pl.songs.contains(&tid), tid.clone());
        rows.push(choice_btn(format!("add-pl-{key}"), if has { "check" } else { "list-music" }, name.clone(), p, move |this, cx| {
            if let Some(target) = this.session.playlists.iter_mut().find(|x| x.key == key) && !target.songs.contains(&t_copy) {
                target.songs.push(t_copy.clone());
                this.persist();
                this.notify_toast(tf(this.session.locale, "toast.added_to_playlist", &[("name", &name)]));
            }
            this.modal = None;
            cx.notify();
        }, cx));
    }
    (t(loc, "modal.add_to_playlist").into(), div().flex().flex_col().gap(px(4.0)).children(rows).into_any_element())
}

pub fn render_fidelity_body(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let Some(cur) = app.current_track() else {
        return (t(loc, "modal.fidelity_title").into(), div().into_any_element());
    };
    let ledger = app.audio.build_ledger(cur, &app.session.dsp, app.session.volume_mode, app.session.volume);
    let tier = ledger.derive_tier();
    let mut stages_ui = Vec::with_capacity(ledger.stages.len());
    for st in &ledger.stages {
        let ico = if st.icon == "disc-3" { "disc-3" } else if st.icon == "speaker" { "speaker" } else { "audio-lines" };
        stages_ui.push(
            div().py(px(8.0)).flex().items_start().gap(px(12.0))
                .child(div().size(px(28.0)).rounded(px(999.0)).bg(p.active_bg).flex().items_center().justify_center().child(icon_svg(ico, 14.0, p.accent)))
                .child(div().flex_1().flex().flex_col().child(div().text_size(px(13.8)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(st.title.clone())).child(div().mt(px(2.0)).text_size(px(12.0)).text_color(p.muted).child(st.detail.clone())))
                .into_any_element(),
        );
    }
    let (x_str, c_str) = (format!("{:.0}", ledger.compute_headroom_x), ledger.clipped_samples.to_string());
    let body = div()
        .flex().flex_col().gap(px(10.0))
        .child(
            div().p(px(12.0)).rounded(px(10.0)).bg(p.card).border_1().border_color(p.edge).flex().items_center().justify_between()
                .child(div().flex().flex_col().child(div().text_size(px(11.0)).font_weight(FontWeight::BOLD).text_color(p.accent).child(tier.subtitle())).child(div().text_size(px(14.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(cur.title.clone())))
                .child(div().text_size(px(12.0)).text_color(p.subtle).child(tf(loc, "modal.headroom_clips", &[("x", &x_str), ("c", &c_str)]))),
        )
        .children(stages_ui)
        .child(div().mt(px(6.0)).text_size(px(11.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "modal.dsp_presets")))
        .child(choice_btn("dsp-bypass", "check", t(loc, "modal.dsp_bypass"), p, |this, cx| { this.apply_dsp(DspConfig::default()); cx.notify(); }, cx))
        .child(choice_btn("dsp-warm", "sliders", t(loc, "modal.dsp_warm"), p, |this, cx| { this.apply_dsp(DspConfig::warm_late_night()); cx.notify(); }, cx))
        .child(choice_btn("dsp-ref", "sliders", t(loc, "modal.dsp_ref"), p, |this, cx| { this.apply_dsp(DspConfig::studio_reference_eq()); cx.notify(); }, cx))
        .into_any_element();
    (t(loc, "modal.fidelity_title").into(), body)
}

pub fn render_deck_studio_body(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let (s, loc, mode) = (app.session.slots, app.session.locale, app.session.color_mode);
    let mut langs = Vec::with_capacity(LocaleId::ALL.len());
    for l in LocaleId::ALL {
        langs.push(choice_btn(format!("lang-{}", l.code()), if loc == l { "check" } else { "globe" }, locale_name(l), p, move |this, cx| {
            this.session.locale = l;
            this.persist();
            cx.notify();
        }, cx));
    }
    let mut themes = Vec::with_capacity(DeckThemeId::ALL.len());
    for th in DeckThemeId::ALL {
        themes.push(choice_btn(format!("th-{:?}", th), if app.session.theme == th { "check" } else { "disc-3" }, th.name(), p, move |this, cx| {
            this.session.theme = th;
            this.persist();
            cx.notify();
        }, cx));
    }
    let body = div()
        .flex().flex_col().gap(px(4.0))
        .child(div().mb(px(4.0)).text_size(px(11.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "modal.appearance_mode")))
        .child(choice_btn("mode-dark", if mode == ColorMode::Dark { "check" } else { "moon" }, t(loc, "modal.mode_dark"), p, |this, cx| { this.session.color_mode = ColorMode::Dark; this.persist(); cx.notify(); }, cx))
        .child(choice_btn("mode-light", if mode == ColorMode::Light { "check" } else { "sun" }, t(loc, "modal.mode_light"), p, |this, cx| { this.session.color_mode = ColorMode::Light; this.persist(); cx.notify(); }, cx))
        .child(div().mt(px(10.0)).mb(px(4.0)).text_size(px(11.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "modal.language_section")))
        .children(langs)
        .child(div().mt(px(10.0)).mb(px(4.0)).text_size(px(11.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "modal.themes_section")))
        .children(themes)
        .child(div().mt(px(10.0)).mb(px(4.0)).text_size(px(11.5)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "modal.slots_section")))
        .child(choice_btn("sl-side", if s.show_sidebar { "check" } else { "plus" }, t(loc, "modal.slot_sidebar"), p, |this, cx| { this.session.slots.show_sidebar = !this.session.slots.show_sidebar; this.persist(); cx.notify(); }, cx))
        .child(choice_btn("sl-vu", if s.show_vu_strip { "check" } else { "plus" }, t(loc, "modal.slot_vu"), p, |this, cx| { this.session.slots.show_vu_strip = !this.session.slots.show_vu_strip; this.persist(); cx.notify(); }, cx))
        .child(choice_btn("sl-hero", if s.show_hero { "check" } else { "plus" }, t(loc, "modal.slot_hero"), p, |this, cx| { this.session.slots.show_hero = !this.session.slots.show_hero; this.persist(); cx.notify(); }, cx))
        .child(choice_btn("sl-shelf", if s.show_shelf { "check" } else { "plus" }, t(loc, "modal.slot_shelf"), p, |this, cx| { this.session.slots.show_shelf = !this.session.slots.show_shelf; this.persist(); cx.notify(); }, cx))
        .child(choice_btn("sl-next", if s.show_up_next { "check" } else { "plus" }, t(loc, "modal.slot_up_next"), p, |this, cx| { this.session.slots.show_up_next = !this.session.slots.show_up_next; this.persist(); cx.notify(); }, cx))
        .child(choice_btn("sl-reset", "repeat", t(loc, "modal.slot_reset"), p, |this, cx| { this.reset_deck_safe(); cx.notify(); }, cx))
        .into_any_element();
    (t(loc, "modal.deck_title").into(), body)
}

pub fn render_profile_body(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let n = app.tracks.len().to_string();
    let body = div()
        .flex().flex_col().gap(px(6.0))
        .child(div().mb(px(8.0)).text_size(px(13.5)).text_color(p.subtle).child(tf(loc, "modal.profile_subtitle", &[("n", &n)])))
        .child(choice_btn("pr-deck", "sliders", t(loc, "modal.profile_deck"), p, |this, cx| { this.modal = Some(ModalKind::DeckStudio); cx.notify(); }, cx))
        .child(choice_btn("pr-sig", "audio-lines", t(loc, "modal.profile_fidelity"), p, |this, cx| { this.modal = Some(ModalKind::FidelityLedger); cx.notify(); }, cx))
        .child(choice_btn("pr-imp", "folder", t(loc, "modal.profile_import"), p, |this, cx| { this.import_default_music_folder(); this.modal = None; cx.notify(); }, cx))
        .child(choice_btn("pr-keys", "search", t(loc, "modal.profile_shortcuts"), p, |this, cx| { this.modal = Some(ModalKind::Shortcuts); cx.notify(); }, cx))
        .into_any_element();
    (t(loc, "modal.profile_title").into(), body)
}

pub fn render_shortcuts_body(loc: LocaleId, p: Palette) -> (String, AnyElement) {
    let pairs = [
        ("shortcut.search", "⌘ K"),
        ("shortcut.play", "Space"),
        ("shortcut.seek", "← / →"),
        ("shortcut.mute", "M"),
        ("shortcut.reset", "⌘ ⇧ R"),
        ("shortcut.close", "Esc"),
    ];
    let rows = pairs.into_iter().map(|(key, k)| {
        div().py(px(9.0)).border_b_1().border_color(p.edge).flex().items_center().justify_between().child(div().text_size(px(13.5)).text_color(p.subtle).child(t(loc, key))).child(div().px(px(7.0)).py(px(2.0)).rounded(px(4.0)).border_1().border_color(p.edge).text_size(px(11.5)).text_color(p.ink).child(k))
    });
    (t(loc, "modal.shortcuts_title").into(), div().flex().flex_col().children(rows).into_any_element())
}
