use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::track_list::render_track_row;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div};
use orbis_types::{LensCriteria, OrbisCommand, OrbisResponse, PlaybackPolicy};

impl OrbisApp {
    /// Starts acoustic 64-D Mel `Orbit Radio` through `OrbisCore` (`Accelerate` `cblas_sgemv`)
    /// with active playback protection (`EnqueueNext`).
    pub fn start_orbit_radio_from(&mut self, seed_id: &str) {
        let policy = if self.is_playing() { PlaybackPolicy::EnqueueNext } else { PlaybackPolicy::InterruptCurrent };
        let cmd = OrbisCommand::StartOrbitRadio { seed_track_id: seed_id.to_string(), limit: 15, policy };
        let loc = self.session.locale;
        if self.remote_bridge.is_remote_client() {
            self.remote_bridge.send_async(cmd);
            self.notify_toast(t(loc, "lens.toast_remote"));
            return;
        }
        if let OrbisResponse::Snapshot(snap) = self.audio.send(cmd) {
            self.audio.apply_snapshot(&snap);
            self.queue.apply(&snap);
            if policy == PlaybackPolicy::EnqueueNext {
                self.notify_toast(t(loc, "lens.toast_queued"));
            } else {
                self.toast_success(t(loc, "lens.toast_started"));
            }
        }
    }
}

/// Real SQLite `SeaQuery` Facet Lens + DR/LRA Histograms + 64-D Mel Orbit Radio modal body.
pub fn render_lens_body(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let criteria = &app.engine_ui.lens_criteria;
    let lens = app.engine_ui.lens_result.clone().unwrap_or_else(|| match app.audio.send(OrbisCommand::QueryLens { criteria: criteria.clone() }) {
        OrbisResponse::Lens(r) => r,
        _ => Default::default(),
    });

    let no_lossy = criteria.exclude_formats.iter().any(|f| f == "MP3");
    let hi_res = criteria.min_sample_rate.is_some_and(|r| r >= 88_200);
    let dr_12 = criteria.min_dr.or(criteria.min_lra).is_some_and(|v| v >= 12.0);
    let is_all = criteria.include_genres.is_empty()
        && criteria.include_tags.is_empty()
        && criteria.exclude_tags.is_empty()
        && criteria.credit_person.is_none()
        && criteria.min_bpm.is_none()
        && criteria.max_bpm.is_none()
        && criteria.keys.is_empty()
        && !no_lossy
        && !hi_res
        && !dr_12;

    let mut chips: Vec<AnyElement> = vec![
        lens_chip(
            "lens-all".into(),
            t(loc, "lens.all_online").into(),
            is_all,
            p,
            |a| {
                a.engine_ui.lens_criteria = LensCriteria { exclude_hidden: true, online_only: true, limit: 50, ..Default::default() };
                a.refresh_lens();
            },
            cx,
        ),
        lens_chip(
            "lens-lossless".into(),
            "-MP3 -AAC".into(),
            no_lossy,
            p,
            |a| {
                let c = &mut a.engine_ui.lens_criteria;
                if c.exclude_formats.is_empty() {
                    c.exclude_formats = vec!["MP3".into(), "AAC".into(), "OGG".into()];
                } else {
                    c.exclude_formats.clear();
                }
                a.refresh_lens();
            },
            cx,
        ),
        lens_chip(
            "lens-hires".into(),
            "+SR>=88.2kHz".into(),
            hi_res,
            p,
            |a| {
                let c = &mut a.engine_ui.lens_criteria;
                c.min_sample_rate = if c.min_sample_rate.is_some() { None } else { Some(88_200) };
                a.refresh_lens();
            },
            cx,
        ),
        lens_chip(
            "lens-dr12".into(),
            "+DR>=12".into(),
            dr_12,
            p,
            |a| {
                let c = &mut a.engine_ui.lens_criteria;
                c.min_dr = if c.min_dr.is_some() || c.min_lra.is_some() { None } else { Some(12.0) };
                c.min_lra = None;
                a.refresh_lens();
            },
            cx,
        ),
    ];

    for b in lens.genres.iter().take(6) {
        let genre = b.label.clone();
        let active = criteria.include_genres.iter().any(|g| g.eq_ignore_ascii_case(&genre));
        let g2 = genre.clone();
        chips.push(lens_chip(
            format!("lens-g-{genre}"),
            format!("+{genre} ({})", b.count),
            active,
            p,
            move |a| {
                let inc = &mut a.engine_ui.lens_criteria.include_genres;
                if let Some(pos) = inc.iter().position(|x| x.eq_ignore_ascii_case(&g2)) {
                    inc.remove(pos);
                } else {
                    inc.push(g2.clone());
                }
                a.refresh_lens();
            },
            cx,
        ));
    }

    for (lo, hi, label) in [(None, Some(90.0), "BPM <90"), (Some(90.0), Some(120.0), "BPM 90–120"), (Some(120.0), None, "BPM >120")] {
        let active = criteria.min_bpm == lo && criteria.max_bpm == hi;
        chips.push(lens_chip(
            format!("lens-bpm-{label}"),
            label.into(),
            active,
            p,
            move |a| {
                let c = &mut a.engine_ui.lens_criteria;
                (c.min_bpm, c.max_bpm) = if active { (None, None) } else { (lo, hi) };
                a.refresh_lens();
            },
            cx,
        ));
    }
    for b in lens.keys.iter().take(6) {
        let key = b.label.clone();
        let active = criteria.keys.iter().any(|k| k.eq_ignore_ascii_case(&key));
        chips.push(lens_chip(
            format!("lens-key-{key}"),
            format!("♪ {key} ({})", b.count),
            active,
            p,
            move |a| {
                let keys = &mut a.engine_ui.lens_criteria.keys;
                if let Some(pos) = keys.iter().position(|k| k.eq_ignore_ascii_case(&key)) {
                    keys.remove(pos);
                } else {
                    keys.push(key.clone());
                }
                a.refresh_lens();
            },
            cx,
        ));
    }

    let total = lens.total_tracks.max(1) as f32;
    let hist_section = |title: &'static str, buckets: &[orbis_types::FacetBucket]| {
        let rows = buckets.iter().take(5).map(|b| {
            let frac = (b.count as f32 / total).clamp(0.05, 1.0);
            div()
                .flex()
                .items_center()
                .gap(p.px(10.0))
                .child(div().w(p.px(130.0)).text_size(p.text(11.4)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).truncate().child(b.label.clone()))
                .child(
                    div().flex_1().h(p.px(7.0)).rounded(p.r(999.0)).bg(p.canvas).child(div().h_full().w(gpui::relative(frac)).rounded(p.r(999.0)).bg(p.accent)),
                )
                .child(div().w(p.px(28.0)).text_size(p.text(11.2)).text_color(p.muted).child(b.count.to_string()))
        });
        div()
            .flex_1()
            .min_w(p.px(220.0))
            .p(p.px(12.0))
            .rounded(p.r(10.0))
            .bg(p.card)
            .border(p.bw())
            .border_color(p.edge)
            .flex()
            .flex_col()
            .gap(p.px(6.0))
            .child(div().text_size(p.text(10.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(title))
            .children(rows)
    };

    let mut track_rows = Vec::new();
    for id in lens.track_ids.iter().take(10) {
        if let Some(tr) = app.track_by_id(id) {
            track_rows.push(render_track_row(app, tr, &format!("lens-tr-{}", tr.id), None, false, p, cx));
        }
    }

    let seed_id = app.current_track().map(|t| t.id.clone()).unwrap_or_default();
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
        .child(icon_svg("orbit", 14.5 * p.m.zoom, p.primary_ink))
        .child(div().text_size(p.text(12.6)).font_weight(FontWeight::SEMIBOLD).child(t(loc, "lens.start_orbit")))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.start_orbit_radio_from(&seed_id);
            this.close_modal();
            cx.notify();
        }));

    let matching_n = lens.total_tracks.to_string();
    let bm_tags_section = crate::lens_bookmarks::render_bookmarks_and_tags_section(app, p, cx);
    let body = div()
        .flex()
        .flex_col()
        .gap(p.px(14.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(div().text_size(p.text(12.5)).text_color(p.subtle).child(tf(loc, "lens.matching_tracks", &[("n", &matching_n)])))
                .child(orbit_btn),
        )
        .child(bm_tags_section)
        .child(div().flex().flex_wrap().gap(p.px(6.0)).children(chips))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(p.px(10.0))
                .child(hist_section(t(loc, "lens.hist_format"), &lens.formats))
                .child(hist_section(t(loc, "lens.hist_lra"), &lens.lra_buckets)),
        )
        .child(div().flex().flex_col().children(track_rows))
        .into_any_element();
    (t(loc, "lens.title").into(), body)
}

fn lens_chip(id: String, label: String, active: bool, p: Palette, on_press: impl Fn(&mut OrbisApp) + 'static, cx: &mut Context<OrbisApp>) -> AnyElement {
    div()
        .id(SharedString::from(id))
        .px(p.px(11.0))
        .py(p.px(5.0))
        .rounded(p.r(999.0))
        .bg(if active { p.active_bg } else { p.canvas })
        .border(p.bw())
        .border_color(if active { p.accent } else { p.edge })
        .text_size(p.text(12.0))
        .text_color(if active { p.accent } else { p.subtle })
        .cursor_pointer()
        .child(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            on_press(this);
            cx.notify();
        }))
        .into_any_element()
}
