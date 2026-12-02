use super::state::DownloadState;
use crate::assets::{icon_svg, render_spinner};
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, Rgba, SharedString, StatefulInteractiveElement, Styled, div,
    relative, rgb,
};
use orbis_catalog::format_bytes;
use orbis_types::LocaleId;

/// Shared 1-click download / live progress / play-in-library button for online rows and release tracks.
#[allow(clippy::too_many_arguments)]
pub fn render_download_action_btn(
    id_key: &str,
    item_id: String,
    dl_state: Option<&DownloadState>,
    existing_local_id: Option<String>,
    is_remote: bool,
    is_release_unexpanded: bool,
    loc: LocaleId,
    secs: f32,
    p: Palette,
    on_download: impl Fn(&mut OrbisApp, &mut Context<'_, OrbisApp>) + 'static,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    if let Some(state) = dl_state {
        match state {
            DownloadState::Queued { .. } => {
                let cancel_id = item_id.clone();
                return div()
                    .id(SharedString::from(format!("dl-q-{id_key}")))
                    .h(p.px(30.0))
                    .px(p.px(11.0))
                    .rounded(p.r(999.0))
                    .bg(p.badge_bg)
                    .border(p.bw())
                    .border_color(p.badge_border)
                    .flex()
                    .items_center()
                    .gap(p.px(6.0))
                    .cursor_pointer()
                    .hover(|s| s.border_color(p.accent))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.cancel_download(&cancel_id);
                        this.invalidate(crate::region_views::Dirty::stage_page(), cx);
                    }))
                    .child(render_spinner(12.0, secs, p.edge, p.accent))
                    .child(div().text_size(p.text(11.4)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(t(loc, "search.dl_queued")))
                    .child(icon_svg("x", 11.0 * p.m.zoom, p.subtle))
                    .into_any_element();
            }
            DownloadState::Downloading { done, total, .. } => {
                let pct = total.filter(|&tot| tot > 0).map(|tot| (*done as f32 / tot as f32).clamp(0.0, 1.0)).unwrap_or(0.35);
                let label = match total {
                    Some(tot) if *tot > 0 => format!("{}%", (pct * 100.0).round() as u32),
                    _ => format_bytes(*done),
                };
                let cancel_id = item_id.clone();
                return div()
                    .id(SharedString::from(format!("dl-prog-{id_key}")))
                    .relative()
                    .h(p.px(30.0))
                    .min_w(p.px(112.0))
                    .px(p.px(10.0))
                    .rounded(p.r(999.0))
                    .bg(p.canvas)
                    .border(p.bw())
                    .border_color(p.accent)
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(p.px(6.0))
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.cancel_download(&cancel_id);
                        this.invalidate(crate::region_views::Dirty::stage_page(), cx);
                    }))
                    // GPUI's overflow_hidden clips to a rectangle, not the pill, so the fill rounds itself.
                    .child(div().absolute().left_0().top_0().bottom_0().w(relative(pct)).rounded(p.r(999.0)).bg(Rgba { a: 0.28, ..p.accent }))
                    .child(div().text_size(p.text(11.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(label))
                    .child(icon_svg("x", 11.5 * p.m.zoom, p.subtle))
                    .into_any_element();
            }
            DownloadState::Tagging => {
                return div()
                    .id(SharedString::from(format!("dl-tag-{id_key}")))
                    .h(p.px(30.0))
                    .px(p.px(11.0))
                    .rounded(p.r(999.0))
                    .bg(p.badge_bg)
                    .border(p.bw())
                    .border_color(p.badge_border)
                    .flex()
                    .items_center()
                    .gap(p.px(6.0))
                    .child(render_spinner(12.0, secs, p.edge, p.accent))
                    .child(div().text_size(p.text(11.4)).font_weight(FontWeight::MEDIUM).text_color(p.accent).child(t(loc, "search.dl_importing")))
                    .into_any_element();
            }
            DownloadState::Completed { track_id, remote_only } => {
                return render_in_library_btn(id_key, track_id.clone(), *remote_only, loc, p, cx);
            }
            DownloadState::Failed(_) => {
                return div()
                    .id(SharedString::from(format!("dl-retry-{id_key}")))
                    .h(p.px(30.0))
                    .px(p.px(11.0))
                    .rounded(p.r(999.0))
                    .bg(Rgba { r: 0.94, g: 0.32, b: 0.32, a: 0.14 })
                    .border(p.bw())
                    .border_color(rgb(0xf87171))
                    .flex()
                    .items_center()
                    .gap(p.px(5.0))
                    .cursor_pointer()
                    .hover(|s| s.opacity(0.9))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(icon_svg("download", 12.0 * p.m.zoom, rgb(0xf87171)))
                    .child(div().text_size(p.text(11.4)).font_weight(FontWeight::SEMIBOLD).text_color(rgb(0xf87171)).child(t(loc, "search.dl_retry")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        on_download(this, cx);
                        this.invalidate_each([crate::region_views::Dirty::stage_page(), crate::region_views::Dirty::Toast], cx);
                    }))
                    .into_any_element();
            }
        }
    }

    if let Some(local_id) = existing_local_id {
        return render_in_library_btn(id_key, local_id, is_remote, loc, p, cx);
    }

    let lbl = if is_release_unexpanded { t(loc, "search.dl_release") } else { t(loc, "search.download") };
    div()
        .id(SharedString::from(format!("dl-go-{id_key}")))
        .h(p.px(30.0))
        .px(p.px(12.0))
        .rounded(p.r(999.0))
        .bg(p.primary_btn)
        .text_color(p.primary_ink)
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .cursor_pointer()
        .hover(|s| s.opacity(0.9))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(icon_svg("download", 12.5 * p.m.zoom, p.primary_ink))
        .child(div().text_size(p.text(11.6)).font_weight(FontWeight::SEMIBOLD).child(lbl))
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            on_download(this, cx);
            this.invalidate_each([crate::region_views::Dirty::stage_page(), crate::region_views::Dirty::Toast], cx);
        }))
        .into_any_element()
}

fn render_in_library_btn(id_key: &str, track_id: String, remote_only: bool, loc: LocaleId, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    if remote_only {
        return div()
            .id(SharedString::from(format!("dl-done-{id_key}")))
            .h(p.px(30.0))
            .px(p.px(11.0))
            .rounded(p.r(999.0))
            .bg(p.badge_bg)
            .border(p.bw())
            .border_color(p.badge_border)
            .flex()
            .items_center()
            .gap(p.px(5.0))
            .child(icon_svg("check", 12.5 * p.m.zoom, p.accent))
            .child(div().text_size(p.text(11.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "search.downloaded")))
            .into_any_element();
    }
    div()
        .id(SharedString::from(format!("dl-play-{id_key}")))
        .h(p.px(30.0))
        .px(p.px(12.0))
        .rounded(p.r(999.0))
        .bg(p.badge_bg)
        .border(p.bw())
        .border_color(p.accent)
        .flex()
        .items_center()
        .gap(p.px(5.0))
        .cursor_pointer()
        .hover(|s| s.bg(p.active_glass))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(icon_svg("play-fill", 11.0 * p.m.zoom, p.accent))
        .child(div().text_size(p.text(11.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent).child(t(loc, "search.in_library_play")))
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.stop_online_preview();
            this.start_track_from_shelf(&track_id);
            this.invalidate(crate::region_views::Dirty::Queue, cx);
        }))
        .into_any_element()
}
