use crate::assets::icon_svg;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div,
};

mod dossier;
mod lists;

use dossier::render_dossier_card;

pub(crate) fn meta_chip(label: impl Into<SharedString>, accent: bool, p: Palette) -> AnyElement {
    div()
        .px(p.px(9.0))
        .py(p.px(3.5))
        .rounded(p.r(999.0))
        .bg(if accent { p.badge_bg } else { p.canvas })
        .border(p.bw())
        .border_color(if accent { p.badge_border } else { p.edge })
        .text_size(p.text(11.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(if accent { p.accent } else { p.subtle })
        .child(label.into())
        .into_any_element()
}

pub(crate) fn meta_stat_cell(
    label: &'static str,
    value: impl Into<SharedString>,
    min_w: f32,
    p: Palette,
) -> AnyElement {
    div()
        .min_w(p.px(min_w))
        .flex_1()
        .px(p.px(11.0))
        .py(p.px(8.5))
        .rounded(p.r(9.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .flex_col()
        .gap(p.px(2.0))
        .child(
            div()
                .text_size(p.text(9.8))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.muted)
                .child(label),
        )
        .child(
            div()
                .text_size(p.text(12.6))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.ink)
                .child(value.into()),
        )
        .into_any_element()
}

pub(crate) fn meta_credit_pill(
    role: &str,
    name: &str,
    instrument: Option<&str>,
    p: Palette,
) -> AnyElement {
    let right = match instrument.map(str::trim).filter(|s| !s.is_empty()) {
        Some(inst) => format!("{name} ({inst})"),
        None => name.to_string(),
    };
    div()
        .px(p.px(9.5))
        .py(p.px(4.5))
        .rounded(p.r(999.0))
        .bg(p.canvas)
        .border(p.bw())
        .border_color(p.edge)
        .flex()
        .items_center()
        .gap(p.px(5.5))
        .child(
            div()
                .text_size(p.text(9.8))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.accent)
                .child(role.to_string()),
        )
        .child(div().text_size(p.text(11.5)).text_color(p.ink).child(right))
        .into_any_element()
}

/// Renders the rich AI-generated Album Metadata Dossier card inside Album Detail.
pub fn render_album_metadata_section(
    app: &OrbisApp,
    cluster_key: &str,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Option<AnyElement> {
    let busy = app.engine_ui.meta.busy_albums.contains(cluster_key);
    let meta = app.engine_ui.meta.album_meta.get(cluster_key);
    if !busy && meta.is_none() {
        return None;
    }
    let ck_regen = cluster_key.to_string();

    if let Some(m) = meta {
        return Some(render_dossier_card(m, busy, ck_regen, p, cx));
    }

    Some(
        div()
            .w_full()
            .p(p.px(16.0))
            .rounded(p.r(12.0))
            .bg(p.card)
            .border(p.bw())
            .border_color(p.badge_border)
            .flex()
            .items_center()
            .gap(p.px(10.0))
            .child(icon_svg("sparkles", 15.0 * p.m.zoom, p.accent))
            .child(
                div()
                    .text_size(p.text(13.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.ink)
                    .child("Generating detailed album dossier, credits & track lyrics..."),
            )
            .into_any_element(),
    )
}
