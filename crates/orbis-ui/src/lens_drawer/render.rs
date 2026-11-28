use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::track_list::render_track_row;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div,
};
use orbis_types::{OrbisCommand, OrbisResponse};

use super::chips::lens_chips;
use super::hist::hist_section;

/// Real SQLite `SeaQuery` Facet Lens + DR/LRA Histograms + 64-D Mel Orbit Radio modal body.
pub fn render_lens_body(
    app: &OrbisApp,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> (String, AnyElement) {
    let (loc, z) = (app.session.locale, p.m.zoom);
    let criteria = &app.engine_ui.lens_criteria;
    let lens = app.engine_ui.lens_result.clone().unwrap_or_else(|| {
        match app.audio.send(OrbisCommand::QueryLens {
            criteria: criteria.clone(),
        }) {
            OrbisResponse::Lens(r) => r,
            _ => Default::default(),
        }
    });

    let chips = lens_chips(criteria, &lens.genres, loc, p, cx);

    let total = lens.total_tracks.max(1) as f32;
    let mut track_rows = Vec::new();
    for id in lens.track_ids.iter().take(10) {
        if let Some(tr) = app.track_by_id(id) {
            track_rows.push(render_track_row(
                tr,
                &format!("lens-tr-{}", tr.id),
                None,
                false,
                false,
                p,
                cx,
            ));
        }
    }

    let seed_id = app
        .current_track()
        .map(|t| t.id.clone())
        .unwrap_or_default();
    let orbit_btn = div()
        .id("btn-start-orbit-radio")
        .h(p.px(34.0))
        .px(p.px(16.0))
        .rounded(p.r(999.0))
        .bg(p.primary_btn)
        .text_color(p.primary_ink)
        .flex()
        .items_center()
        .gap(p.px(8.0))
        .cursor_pointer()
        .child(icon_svg("orbit", 14.5 * z, p.primary_ink))
        .child(
            div()
                .text_size(p.text(12.6))
                .font_weight(FontWeight::SEMIBOLD)
                .child(t(loc, "lens.start_orbit")),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.start_orbit_radio_from(&seed_id);
            this.close_modal();
            cx.notify();
        }));

    let matching_n = lens.total_tracks.to_string();
    let body = div()
        .flex()
        .flex_col()
        .gap(p.px(14.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().text_size(p.text(12.5)).text_color(p.subtle).child(tf(
                    loc,
                    "lens.matching_tracks",
                    &[("n", &matching_n)],
                )))
                .child(orbit_btn),
        )
        .child(div().flex().flex_wrap().gap(p.px(6.0)).children(chips))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(p.px(10.0))
                .child(hist_section(
                    t(loc, "lens.hist_format"),
                    &lens.formats,
                    total,
                    p,
                ))
                .child(hist_section(
                    t(loc, "lens.hist_lra"),
                    &lens.lra_buckets,
                    total,
                    p,
                )),
        )
        .child(div().flex().flex_col().children(track_rows))
        .into_any_element();
    (t(loc, "lens.title").into(), body)
}
