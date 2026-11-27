use super::choice_btn;
use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::library_logic::DEFAULT_NEW_PLAYLIST_NAME;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::track_list::render_track_row;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Rgba,
    StatefulInteractiveElement, Styled, div, img, prelude::*, px,
};
use orbis_types::LocaleId;
use std::path::Path;
use std::sync::Arc;

pub fn render_playlist_body(app: &OrbisApp, key: &str, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let Some(pl) = app.session.playlists.iter().find(|x| x.key == key).cloned() else {
        return ("Playlist".into(), div().into_any_element());
    };
    let songs: Vec<_> = pl.songs.iter().filter_map(|id| app.track_by_id(id)).collect();
    let n = songs.len().to_string();
    let mut song_rows = Vec::with_capacity(songs.len());
    let ids: Vec<String> = songs.iter().map(|tr| tr.id.clone()).collect();
    for tr in songs {
        song_rows.push(render_track_row(tr, &format!("pl-tr-{}", tr.id), None, false, false, p, cx));
    }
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
                        this.close_modal();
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
                    let name = if this.input_text.trim().is_empty() {
                        DEFAULT_NEW_PLAYLIST_NAME.into()
                    } else {
                        this.input_text.clone()
                    };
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
            this.close_modal();
            cx.notify();
        }, cx));
    }
    (t(loc, "modal.add_to_playlist").into(), div().flex().flex_col().gap(px(4.0)).children(rows).into_any_element())
}

pub fn render_fidelity_body(app: &OrbisApp, p: Palette) -> (String, AnyElement) {
    let loc = app.session.locale;
    let Some(cur) = app.current_track() else {
        return (t(loc, "modal.fidelity_title").into(), div().into_any_element());
    };
    let cover = cur.cover_path.as_deref().map(Arc::<Path>::from);
    let source_badge = t(loc, if cur.is_lossy { "modal.signal_source_standard" } else { "modal.signal_source_lossless" });
    let track_rate = format!("{:.1}", f64::from(cur.sample_rate) / 1000.0);
    let dev_rate = format!("{:.1}", f64::from(app.audio.device_rate) / 1000.0);
    let player_detail = if app.session.dsp.is_identity() {
        t(loc, "modal.signal_player_detail").to_string()
    } else {
        tf(loc, "modal.signal_player_dsp", &[("preset", &app.session.dsp.preset_name)])
    };
    let steps = [
        ("disc-3", tf(loc, "modal.signal_source_format", &[("fmt", &cur.format)]), format!("{}-bit · {track_rate} kHz · Stereo", cur.bit_depth)),
        ("audio-lines", t(loc, "modal.signal_player_title").to_string(), player_detail),
        ("speaker", t(loc, "modal.signal_output_title").to_string(), tf(loc, "modal.signal_output_detail", &[("device", &app.audio.device_name), ("rate", &dev_rate)])),
    ];
    let step_bg = Rgba { a: 0.12, ..p.accent };
    let last_idx = steps.len() - 1;
    let stages_ui = steps.into_iter().enumerate().map(|(idx, (ico, title, detail))| {
        let is_last = idx == last_idx;
        div()
            .ml(px(8.0)).flex().gap(px(12.0))
            .child(
                div()
                    .w(px(28.0)).flex_shrink_0().flex().flex_col().items_center()
                    .child(div().size(px(28.0)).rounded(px(999.0)).bg(step_bg).flex().items_center().justify_center().flex_shrink_0().child(icon_svg(ico, 14.0, p.accent)))
                    .when(!is_last, |el| el.child(div().w(px(1.0)).flex_1().min_h(px(16.0)).bg(p.badge_border))),
            )
            .child(
                div()
                    .flex_1().min_w(px(0.0)).pb(px(if is_last { 4.0 } else { 16.0 })).flex().flex_col()
                    .child(div().text_size(px(14.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(title))
                    .child(div().mt(px(4.0)).text_size(px(12.0)).text_color(p.muted).child(detail)),
            )
            .into_any_element()
    });
    let header = div()
        .mb(px(20.0)).flex().items_center().gap(px(16.0))
        .child(div().size(px(88.0)).rounded(px(8.0)).overflow_hidden().bg(p.card).flex_shrink_0().when_some(cover, |el, path| el.child(img(path).size_full().object_fit(gpui::ObjectFit::Cover))))
        .child(
            div()
                .flex_1().min_w(px(0.0)).flex().flex_col()
                .child(div().text_size(px(10.8)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(source_badge))
                .child(div().mt(px(4.0)).text_size(px(20.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(cur.title.clone()))
                .child(div().mt(px(3.0)).text_size(px(13.6)).text_color(p.subtle).truncate().child(cur.artist.clone())),
        );
    (t(loc, "modal.fidelity_title").into(), div().flex().flex_col().child(header).children(stages_ui).into_any_element())
}

pub fn render_shortcuts_body(loc: LocaleId, p: Palette) -> (String, AnyElement) {
    let pairs = [
        ("shortcut.settings", "⌘ ,"),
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
