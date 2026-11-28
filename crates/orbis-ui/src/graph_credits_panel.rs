use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::toast::ToastKind;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::*,
};
use orbis_library::fetch_album_credits_mb;
use orbis_types::{AlbumGraphDetails, OrbisCommand, OrbisResponse};

impl OrbisApp {
    /// Politely fetches real Producer / Engineer / Mastering / Composer / Label credits from MusicBrainz and saves them into SQLite.
    pub fn fetch_album_credits_musicbrainz(
        &mut self,
        artist: String,
        album: String,
        track_ids: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        let key = format!("{}::{}", artist.to_ascii_lowercase(), album.to_ascii_lowercase());
        if !self.engine_ui.mb_busy_albums.insert(key.clone()) {
            return;
        }
        let loc = self.session.locale;
        let toast_id = self.toast_loading(tf(loc, "graph.mb_fetching", &[("album", &album)]));
        let (tx, rx) = async_channel::bounded(1);
        self.remote_bridge.spawn_bg(async move {
            let res = fetch_album_credits_mb(&artist, &album, &track_ids).await.map_err(|e| e.to_string());
            let _ = tx.send(res).await;
        });
        cx.spawn(async move |this, cx| {
            let outcome = rx.recv().await;
            let _ = this.update(cx, |app, cx| {
                app.engine_ui.mb_busy_albums.remove(&key);
                let loc = app.session.locale;
                match outcome {
                    Ok(Ok(credits)) if !credits.is_empty() => {
                        let uniq = credits.iter().map(|c| (&c.person, c.role.as_str())).collect::<std::collections::HashSet<_>>().len();
                        match app.audio.send(OrbisCommand::SaveTrackCredits { credits }) {
                            OrbisResponse::Error { message, .. } => app.resolve_toast(toast_id, ToastKind::Error, message),
                            _ => {
                                app.engine_ui.ipc_cache.borrow_mut().album_graph = None;
                                app.classical_graph = app.store.load_classical_graph();
                                app.tracks_rev = app.tracks_rev.wrapping_add(1);
                                app.tracks_view.invalidate_cache();
                                let n = uniq.to_string();
                                app.resolve_toast(toast_id, ToastKind::Success, tf(loc, "graph.mb_saved", &[("n", &n)]));
                            }
                        }
                    }
                    Ok(Ok(_)) => app.resolve_toast(toast_id, ToastKind::Blank, t(loc, "graph.mb_none")),
                    Ok(Err(err)) => app.resolve_toast(toast_id, ToastKind::Error, err),
                    Err(_) => app.resolve_toast(toast_id, ToastKind::Error, t(loc, "graph.mb_none")),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

/// Renders Classical `Works / Movements`, clickable `Credits` lineage pills (hyperlink -> Facet Lens), and 1-click MusicBrainz credit fetch.
pub fn render_album_graph_section(
    app: &OrbisApp,
    artist: &str,
    album: &str,
    album_ids: &[String],
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Option<AnyElement> {
    let key = format!("{}::{}::{}", artist.to_ascii_lowercase(), album.to_ascii_lowercase(), album_ids.len());
    let details = app.engine_ui.ipc_cache.borrow_mut().album_graph(&app.audio, &key, album_ids);
    render_album_graph_details(app, artist, album, album_ids, &details, p, cx)
}

/// Renders pre-fetched Classical `Works / Movements` and clickable `Credits` without hitting IPC per frame.
pub fn render_album_graph_details(
    app: &OrbisApp,
    artist: &str,
    album: &str,
    album_ids: &[String],
    details: &AlbumGraphDetails,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Option<AnyElement> {
    let loc = app.session.locale;
    let cur_id = app.current_track().map(|tr| tr.id.as_str()).unwrap_or("");
    let playing = app.is_playing();
    let mb_key = format!("{}::{}", artist.to_ascii_lowercase(), album.to_ascii_lowercase());
    let mb_busy = app.engine_ui.mb_busy_albums.contains(&mb_key);
    let (mb_art, mb_alb, mb_ids) = (artist.to_string(), album.to_string(), album_ids.to_vec());

    let work_cards: Vec<AnyElement> = details
        .works
        .iter()
        .enumerate()
        .map(|(wi, (work, movements))| {
            let sub = match work.catalog_no.as_deref() {
                Some(cat) if !cat.is_empty() => format!("{} · {cat}", work.composer),
                _ => work.composer.clone(),
            };
            let mv_rows: Vec<AnyElement> = movements
                .iter()
                .enumerate()
                .map(|(mi, mv)| {
                    let active = playing && mv.track_id == cur_id;
                    let tid = mv.track_id.clone();
                    div()
                        .id(("alb-mv", wi * 128 + mi))
                        .w_full().px(p.px(10.0)).py(p.px(6.0)).rounded(p.r(7.0))
                        .flex().items_center().gap(p.px(10.0)).cursor_pointer()
                        .when(active, |el| el.bg(p.active_glass))
                        .hover(|s| s.bg(p.active_bg))
                        .child(div().w(p.px(22.0)).text_size(p.text(11.4)).font_weight(FontWeight::SEMIBOLD).text_color(if active { p.accent } else { p.muted }).child(format!("{}.", mv.index)))
                        .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(12.8)).text_color(if active { p.accent } else { p.ink }).truncate().child(mv.title.clone()))
                        .child(icon_svg("play-fill", 10.0 * p.m.zoom, if active { p.accent } else { p.muted }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.start_track_from_shelf(&tid);
                            cx.notify();
                        }))
                        .into_any_element()
                })
                .collect();

            div()
                .w_full().p(p.px(14.0)).rounded(p.r(12.0)).bg(p.card).border(p.bw()).border_color(p.edge)
                .flex().flex_col().gap(p.px(6.0))
                .child(div().text_size(p.text(14.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(work.title.clone()))
                .child(div().text_size(p.text(11.8)).text_color(p.subtle).child(sub))
                .when(!mv_rows.is_empty(), |el| {
                    el.child(div().mt(p.px(4.0)).pt(p.px(6.0)).border_t(p.bw()).border_color(p.edge).flex().flex_col().gap(p.px(2.0)).children(mv_rows))
                })
                .into_any_element()
        })
        .collect();

    let mut seen_credits = std::collections::HashSet::<(String, &'static str)>::new();
    let credit_pills: Vec<AnyElement> = details
        .credits
        .iter()
        .filter(|cr| seen_credits.insert((cr.person.to_ascii_lowercase(), cr.role.as_str())))
        .enumerate()
        .map(|(ci, cr)| {
            let person_click = cr.person.clone();
            div()
                .id(("alb-credit", ci))
                .px(p.px(10.0)).py(p.px(5.0)).rounded(p.r(999.0))
                .bg(p.card).border(p.bw()).border_color(p.edge)
                .flex().items_center().gap(p.px(6.0)).cursor_pointer()
                .hover(|s| s.border_color(p.accent).bg(p.active_glass))
                .child(div().text_size(p.text(10.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(cr.role.as_str().to_uppercase()))
                .child(div().text_size(p.text(11.8)).text_color(p.ink).child(cr.person.clone()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_credit_lens(&person_click);
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect();

    let mb_btn = div()
        .id("alb-mb-credits")
        .h(p.px(26.0)).px(p.px(10.0)).rounded(p.r(999.0))
        .bg(p.canvas).border(p.bw()).border_color(p.edge)
        .flex().items_center().gap(p.px(5.0)).cursor_pointer().hover(|s| s.border_color(p.accent))
        .child(icon_svg("disc-3", 11.5 * p.m.zoom, p.accent))
        .child(div().text_size(p.text(11.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, if mb_busy { "graph.mb_loading" } else { "graph.mb_fetch_btn" })))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.fetch_album_credits_musicbrainz(mb_art.clone(), mb_alb.clone(), mb_ids.clone(), cx);
            cx.notify();
        }));

    Some(
        div()
            .w_full().flex().flex_col().gap(p.px(14.0))
            .when(!work_cards.is_empty(), |el| {
                el.child(
                    div().flex().flex_col().gap(p.px(10.0))
                        .child(div().text_size(p.text(16.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "graph.works_title")))
                        .children(work_cards),
                )
            })
            .child(
                div().flex().flex_col().gap(p.px(8.0))
                    .child(
                        div().flex().items_center().justify_between().gap(p.px(10.0))
                            .child(div().text_size(p.text(12.2)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "graph.credits_title")))
                            .child(mb_btn),
                    )
                    .when(!credit_pills.is_empty(), |el| {
                        el.child(div().flex().flex_wrap().gap(p.px(8.0)).children(credit_pills))
                    }),
            )
            .into_any_element(),
    )
}
