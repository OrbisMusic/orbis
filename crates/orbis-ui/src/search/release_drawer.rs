mod tracks;

use super::state::ReleaseExpandState;
use crate::assets::render_spinner;
use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div, rgb};
use orbis_catalog::OnlineItem;
use tracks::render_loaded_tracks;

/// Renders the inline expanded tracklist drawer under an Internet Archive release card.
#[allow(clippy::too_many_arguments)] // GPUI render fn: view state passed explicitly
pub fn render_release_drawer(
    app: &OrbisApp,
    parent_idx: usize,
    item: &OnlineItem,
    ia_id: &str,
    state: &ReleaseExpandState,
    secs: f32,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let loc = app.session.locale;
    let body: AnyElement = match state {
        ReleaseExpandState::Loading => div()
            .py(p.px(14.0))
            .flex()
            .items_center()
            .gap(p.px(8.0))
            .child(render_spinner(14.0, secs, p.edge, p.accent))
            .child(div().text_size(p.text(12.2)).text_color(p.muted).child(t(loc, "search.release_loading")))
            .into_any_element(),
        ReleaseExpandState::Error(msg) => {
            let retry_id = ia_id.to_string();
            div()
                .py(p.px(10.0))
                .flex()
                .items_center()
                .justify_between()
                .gap(p.px(10.0))
                .child(div().text_size(p.text(12.2)).text_color(rgb(0xf87171)).truncate().child(msg.clone()))
                .child(
                    div()
                        .id(SharedString::from(format!("rel-retry-{parent_idx}")))
                        .h(p.px(28.0))
                        .px(p.px(11.0))
                        .rounded(p.r(999.0))
                        .bg(p.card)
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .text_size(p.text(11.4))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.ink)
                        .child(t(loc, "search.dl_retry"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.search_view.expanded_releases.remove(&retry_id);
                            this.toggle_release_expand(retry_id.clone(), cx);
                            this.invalidate(crate::region_views::Dirty::stage_page(), cx);
                        })),
                )
                .into_any_element()
        }
        ReleaseExpandState::Loaded(tracks) if tracks.is_empty() => {
            div().py(p.px(12.0)).text_size(p.text(12.2)).text_color(p.muted).child(t(loc, "search.no_playable_tracks")).into_any_element()
        }
        ReleaseExpandState::Loaded(tracks) => render_loaded_tracks(app, parent_idx, item, tracks, secs, p, cx),
    };

    div()
        .w_full()
        .mt(p.px(4.0))
        .pl(p.px(18.0))
        .child(div().w_full().px(p.px(14.0)).py(p.px(10.0)).rounded(p.r(10.0)).bg(p.canvas).border(p.bw()).border_color(p.badge_border).child(body))
        .into_any_element()
}
