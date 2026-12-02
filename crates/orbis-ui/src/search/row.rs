use super::action_btn::render_download_action_btn;
use crate::assets::{icon_svg, render_spinner};
use crate::cover::render_cover_fill;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString, StatefulInteractiveElement, Styled, div,
    prelude::*,
};
use orbis_catalog::{OnlineItem, format_bytes};
use orbis_types::format_clock;

pub fn render_online_row(app: &OrbisApp, idx: usize, item: &OnlineItem, secs: f32, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let st = &app.search_view;
    let thumb_path = item.cover_url.as_deref().and_then(|u| st.thumbs.get(u)).map(|pb| pb.as_path());
    let is_buffering = st.preview.is_buffering(&item.id);
    let is_previewing = st.preview.is_playing(&item.id);
    let is_expanded = item.ia_identifier.as_deref().is_some_and(|id| st.expanded_releases.contains_key(id));

    let existing_local =
        if !item.is_release { app.existing_download(&item.artist, &item.album, &item.title, None, &item.format).map(|t| t.id.clone()) } else { None };

    let item_prev = item.clone();
    let item_dl = item.clone();
    let ia_id_expand = item.ia_identifier.clone();
    let row_key = format!("on-{idx}");

    let preview_btn = div()
        .id(SharedString::from(format!("on-prev-{idx}")))
        .h(p.px(30.0))
        .px(p.px(10.0))
        .rounded(p.r(999.0))
        .bg(if is_previewing || is_buffering { p.badge_bg } else { p.canvas })
        .border(p.bw())
        .border_color(if is_previewing || is_buffering { p.accent } else { p.edge })
        .flex()
        .items_center()
        .gap(p.px(5.0))
        .cursor_pointer()
        .hover(|s| s.border_color(p.accent).bg(p.active_glass))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(if is_buffering {
            render_spinner(12.0, secs, p.edge, p.accent)
        } else {
            icon_svg(if is_previewing { "stop-fill" } else { "play-fill" }, 11.0 * p.m.zoom, if is_previewing { p.accent } else { p.subtle }).into_any_element()
        })
        .child(
            div()
                .text_size(p.text(11.4))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if is_previewing { p.accent } else { p.ink })
                .child(t(loc, if is_previewing { "radio.stop" } else { "search.preview" })),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.preview_online_item(item_prev.clone(), cx);
            this.invalidate(crate::region_views::Dirty::stage_page(), cx);
        }));

    let tracks_btn = ia_id_expand.map(|ia_id| {
        div()
            .id(SharedString::from(format!("on-exp-{idx}")))
            .h(p.px(30.0))
            .px(p.px(10.0))
            .rounded(p.r(999.0))
            .bg(if is_expanded { p.badge_bg } else { p.canvas })
            .border(p.bw())
            .border_color(if is_expanded { p.accent } else { p.edge })
            .flex()
            .items_center()
            .gap(p.px(5.0))
            .cursor_pointer()
            .hover(|s| s.border_color(p.accent).bg(p.active_glass))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(icon_svg("layers", 12.0 * p.m.zoom, if is_expanded { p.accent } else { p.subtle }))
            .child(
                div()
                    .text_size(p.text(11.4))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if is_expanded { p.accent } else { p.ink })
                    .child(t(loc, "search.tracks_btn")),
            )
            .child(icon_svg(if is_expanded { "chevron-up" } else { "chevron-down" }, 12.0 * p.m.zoom, if is_expanded { p.accent } else { p.muted }))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.toggle_release_expand(ia_id.clone(), cx);
                this.invalidate(crate::region_views::Dirty::stage_page(), cx);
            }))
    });

    let dl_btn = render_download_action_btn(
        &row_key,
        item.id.clone(),
        st.downloads.get(&item.id),
        existing_local,
        app.remote_bridge.is_remote_client(),
        item.is_release && !is_expanded,
        loc,
        secs,
        p,
        move |this, cx| this.download_online_item(item_dl.clone(), cx),
        cx,
    );

    let lossless = item.format.is_lossless();
    let mut badges = div()
        .mt(p.px(4.0))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(p.px(6.0))
        .child(
            div()
                .px(p.px(6.5))
                .py(p.px(1.5))
                .rounded(p.r(5.0))
                .bg(if lossless { p.badge_bg } else { p.canvas })
                .border(p.bw())
                .border_color(if lossless { p.badge_border } else { p.edge })
                .text_size(p.text(10.0))
                .font_weight(FontWeight::BOLD)
                .text_color(if lossless { p.accent } else { p.subtle })
                .child(item.format.label().to_string()),
        )
        .child(
            div()
                .px(p.px(6.5))
                .py(p.px(1.5))
                .rounded(p.r(5.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.edge)
                .text_size(p.text(10.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.subtle)
                .child(item.license.label.clone()),
        )
        .child(div().text_size(p.text(10.6)).text_color(p.muted).child(item.source.badge()));

    if let Some(dur) = item.duration_sec {
        badges = badges.child(div().text_size(p.text(10.6)).text_color(p.muted).child(format!("· {}", format_clock(dur))));
    }
    if let Some(sz) = item.file_size_bytes {
        badges = badges.child(div().text_size(p.text(10.6)).text_color(p.muted).child(format!("· {}", format_bytes(sz))));
    }

    let ia_row_click = item.ia_identifier.clone();
    div()
        .id(SharedString::from(format!("online-card-{idx}")))
        .w_full()
        .px(p.px(14.0))
        .py(p.px(11.0))
        .rounded(p.r(12.0))
        .bg(p.card)
        .border(p.bw())
        .border_color(if is_previewing || is_expanded { p.accent } else { p.edge })
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(p.px(12.0))
        .when(ia_row_click.is_some(), |el| el.cursor_pointer().hover(|s| s.border_color(p.badge_border)))
        .when_some(ia_row_click, |el, ia_id| {
            el.on_click(cx.listener(move |this, _, _, cx| {
                this.toggle_release_expand(ia_id.clone(), cx);
                this.invalidate(crate::region_views::Dirty::stage_page(), cx);
            }))
        })
        .child(
            div()
                .flex_1()
                .min_w(p.px(220.0))
                .flex()
                .items_center()
                .gap(p.px(12.0))
                .child(div().relative().size(p.px(50.0)).rounded(p.r(9.0)).overflow_hidden().bg(p.canvas).flex_shrink_0().child(render_cover_fill(
                    thumb_path,
                    &item.id,
                    p.r(9.0),
                )))
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(p.text(13.8))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(if is_previewing { p.accent } else { p.ink })
                                .truncate()
                                .child(item.title.clone()),
                        )
                        .child(div().text_size(p.text(11.8)).text_color(p.muted).truncate().child(format!("{} · {}", item.artist, item.album)))
                        .child(badges),
                ),
        )
        .child(div().flex_shrink_0().flex().items_center().gap(p.px(7.0)).child(preview_btn).when_some(tracks_btn, |el, b| el.child(b)).child(dl_btn))
        .into_any_element()
}
