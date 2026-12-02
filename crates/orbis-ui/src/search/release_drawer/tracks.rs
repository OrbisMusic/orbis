use super::super::action_btn::render_download_action_btn;
use crate::assets::{icon_svg, render_spinner};
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::tooltip::IconTip;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, prelude::*, rgb,
};
use orbis_catalog::{OnlineItem, ReleaseTrack, format_bytes};
use orbis_types::format_clock;

pub(super) fn render_loaded_tracks(
    app: &OrbisApp,
    parent_idx: usize,
    item: &OnlineItem,
    tracks: &[ReleaseTrack],
    secs: f32,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.search_view;
    let total_bytes: u64 = tracks.iter().filter_map(|t| t.file_size_bytes).sum();
    let count_s = tracks.len().to_string();
    let size_s = if total_bytes > 0 { format_bytes(total_bytes) } else { "—".into() };
    let confirming = st.confirm_album_id.as_deref() == Some(item.id.as_str());

    let album_btn_lbl = if confirming {
        tf(loc, "search.confirm_album_dl", &[("size", &size_s)])
    } else {
        tf(loc, "search.download_album", &[("n", &count_s), ("size", &size_s)])
    };

    let item_all = item.clone();
    let tracks_all = tracks.to_vec();
    let hdr = div()
        .pb(p.px(9.0))
        .mb(p.px(6.0))
        .border_b(p.bw())
        .border_color(p.row_border)
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(8.0))
        .child(div().flex().items_center().gap(p.px(8.0)).child(icon_svg("disc-3", 13.5 * p.m.zoom, p.accent)).child(
            div().text_size(p.text(12.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(tf(
                loc,
                "search.release_summary",
                &[("n", &count_s), ("size", &size_s)],
            )),
        ))
        .child(
            div()
                .id(SharedString::from(format!("rel-dl-all-{parent_idx}")))
                .h(p.px(28.0))
                .px(p.px(12.0))
                .rounded(p.r(999.0))
                .bg(if confirming { rgb(0xf59e0b) } else { p.primary_btn })
                .text_color(p.primary_ink)
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .cursor_pointer()
                .hover(|s| s.opacity(0.9))
                .child(icon_svg("download", 12.0 * p.m.zoom, p.primary_ink))
                .child(div().text_size(p.text(11.4)).font_weight(FontWeight::SEMIBOLD).child(album_btn_lbl))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.download_full_release(&item_all, &tracks_all, cx);
                    this.invalidate_each([crate::region_views::Dirty::stage_page(), crate::region_views::Dirty::Toast], cx);
                })),
        );

    let rows: Vec<AnyElement> = tracks
        .iter()
        .enumerate()
        .map(|(ti, tr)| {
            let row_key = format!("rel-{parent_idx}-{ti}");
            let is_buf = st.preview.is_buffering(&tr.id);
            let is_play = st.preview.is_playing(&tr.id);
            let existing = app.existing_download(&tr.artist, &tr.album, &tr.title, tr.track_num, &tr.format).map(|t| t.id.clone());

            let (pid, ptitle, partist, purl, pext) =
                (tr.id.clone(), tr.title.clone(), tr.artist.clone(), tr.preview_url.clone(), tr.preview_format.extension().to_string());
            let parent_c = item.clone();
            let tr_c = tr.clone();

            let prev_btn = div()
                .id(SharedString::from(format!("rel-prev-{parent_idx}-{ti}")))
                .icon_tip(t(loc, if is_play { "radio.stop" } else { "search.preview" }), p)
                .size(p.px(28.0))
                .rounded(p.r(999.0))
                .bg(if is_play || is_buf { p.badge_bg } else { p.card })
                .border(p.bw())
                .border_color(if is_play || is_buf { p.accent } else { p.edge })
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(if is_buf {
                    render_spinner(11.5, secs, p.edge, p.accent)
                } else {
                    icon_svg(if is_play { "stop-fill" } else { "play-fill" }, 10.5 * p.m.zoom, if is_play { p.accent } else { p.subtle }).into_any_element()
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.start_online_preview(pid.clone(), ptitle.clone(), partist.clone(), purl.clone(), pext.clone(), cx);
                    this.invalidate(crate::region_views::Dirty::stage_page(), cx);
                }));

            let dl_btn = render_download_action_btn(
                &row_key,
                tr.id.clone(),
                st.downloads.get(&tr.id),
                existing,
                app.remote_bridge.is_remote_client(),
                false,
                loc,
                secs,
                p,
                move |this, cx| this.download_release_track(&parent_c, &tr_c, cx),
                cx,
            );

            let num_lbl = format!("{:02}", tr.track_num.unwrap_or((ti + 1) as u16));
            let meta = match (tr.duration_sec, tr.file_size_bytes) {
                (Some(d), Some(sz)) => format!("{} · {}", format_clock(d), format_bytes(sz)),
                (Some(d), None) => format_clock(d),
                (None, Some(sz)) => format_bytes(sz),
                (None, None) => String::new(),
            };

            div()
                .id(SharedString::from(format!("rel-row-{parent_idx}-{ti}")))
                .w_full()
                .py(p.px(6.0))
                .border_b(p.bw())
                .border_color(p.row_border)
                .flex()
                .items_center()
                .justify_between()
                .gap(p.px(10.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .flex()
                        .items_center()
                        .gap(p.px(10.0))
                        .child(div().w(p.px(24.0)).text_size(p.text(11.2)).text_color(p.muted).child(num_lbl))
                        .child(
                            div()
                                .flex_1()
                                .min_w(p.px(0.0))
                                .text_size(p.text(12.8))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if is_play { p.accent } else { p.ink })
                                .truncate()
                                .child(tr.title.clone()),
                        )
                        .child(
                            div()
                                .px(p.px(6.0))
                                .py(p.px(1.5))
                                .rounded(p.r(5.0))
                                .bg(p.badge_bg)
                                .text_size(p.text(9.8))
                                .font_weight(FontWeight::BOLD)
                                .text_color(p.accent)
                                .child(tr.format.label().to_string()),
                        )
                        .when(!meta.is_empty(), |el| el.child(div().text_size(p.text(11.0)).text_color(p.muted).child(meta))),
                )
                .child(div().flex_shrink_0().flex().items_center().gap(p.px(6.0)).child(prev_btn).child(dl_btn))
                .into_any_element()
        })
        .collect();

    div().w_full().flex().flex_col().child(hdr).children(rows).into_any_element()
}
