use crate::assets::icon_svg;
use crate::state::OrbisApp;
use crate::theme::Palette;
use crate::track_list::render_track_row;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};
use std::collections::BTreeMap;

impl OrbisApp {
    pub fn start_orbit_radio_from(&mut self, seed_id: &str) {
        let seed_genre = self.track_by_id(seed_id).map(|t| t.genre.clone()).unwrap_or_default();
        let mut picks: Vec<String> = self
            .tracks
            .iter()
            .filter(|t| t.id != seed_id && (seed_genre.is_empty() || t.genre.eq_ignore_ascii_case(&seed_genre)))
            .map(|t| t.id.clone())
            .collect();
        if picks.is_empty() {
            picks = self.tracks.iter().filter(|t| t.id != seed_id).map(|t| t.id.clone()).collect();
        }
        if picks.is_empty() {
            self.notify_toast("Orbit Radio needs more tracks in library");
            return;
        }
        if self.audio.is_playing() {
            let mut at = (self.session.slot + 1).min(self.session.queue.len());
            for id in picks.into_iter().take(12) {
                self.session.queue.insert(at, id);
                at += 1;
            }
            self.persist();
            self.notify_toast("Orbit Radio queued next (active playback protected)");
        } else {
            self.start_queue(picks, 0, "Orbit Radio", None);
            self.notify_toast("Started Orbit Radio");
        }
    }
}

/// Native Facet Lens + Edition Switcher + Orbit Radio modal body.
pub fn render_lens_body(app: &OrbisApp, p: Palette, cx: &mut Context<OrbisApp>) -> (String, AnyElement) {
    let active_filter = app.lens_filter.clone();
    let mut format_counts = BTreeMap::<String, usize>::new();
    let mut genre_counts = BTreeMap::<String, usize>::new();
    for tr in &app.tracks {
        *format_counts.entry(tr.format.to_uppercase()).or_insert(0) += 1;
        *genre_counts.entry(tr.genre.clone()).or_insert(0) += 1;
    }

    let filtered: Vec<_> = app
        .tracks
        .iter()
        .filter(|tr| match active_filter.as_str() {
            "lossless" => !tr.is_lossy,
            "hires" => tr.sample_rate >= 88_200 || tr.bit_depth >= 24 || tr.is_dsd,
            "" => true,
            other => tr.genre.eq_ignore_ascii_case(other) || tr.format.eq_ignore_ascii_case(other),
        })
        .collect();

    let mut chips: Vec<AnyElement> = Vec::new();
    let presets = [
        ("", "All Tracks"),
        ("lossless", "+Lossless -MP3"),
        ("hires", "+Hi-Res >=24/96"),
    ];
    for (val, label) in presets {
        let on = active_filter == val;
        let v = val.to_string();
        chips.push(lens_chip(format!("lens-p-{val}"), label.to_string(), on, p, move |this| this.lens_filter = v.clone(), cx));
    }
    for (genre, cnt) in genre_counts.into_iter().take(5) {
        let on = active_filter.eq_ignore_ascii_case(&genre);
        let g = genre.clone();
        chips.push(lens_chip(format!("lens-g-{genre}"), format!("+{genre} ({cnt})"), on, p, move |this| this.lens_filter = g.clone(), cx));
    }

    let hist_rows = format_counts.into_iter().map(|(fmt, cnt)| {
        let frac = (cnt as f32 / app.tracks.len().max(1) as f32).clamp(0.05, 1.0);
        div()
            .flex().items_center().gap(px(10.0))
            .child(div().w(px(56.0)).text_size(px(11.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(fmt))
            .child(div().flex_1().h(px(8.0)).rounded(px(999.0)).bg(p.canvas).child(div().h_full().w(gpui::relative(frac)).rounded(px(999.0)).bg(p.accent)))
            .child(div().w(px(30.0)).text_size(px(11.4)).text_color(p.muted).child(cnt.to_string()))
    });

    let mut track_rows = Vec::new();
    for tr in filtered.iter().take(10) {
        track_rows.push(render_track_row(tr, &format!("lens-tr-{}", tr.id), None, false, false, p, cx));
    }

    let seed_id = app.current_track().map(|t| t.id.clone()).unwrap_or_default();
    let orbit_btn = div()
        .id("btn-start-orbit-radio")
        .h(px(34.0)).px(px(16.0)).rounded(px(999.0)).bg(p.primary_btn).text_color(p.primary_ink)
        .flex().items_center().gap(px(8.0)).cursor_pointer()
        .child(icon_svg("orbit", 14.5, p.primary_ink))
        .child(div().text_size(px(12.6)).font_weight(FontWeight::SEMIBOLD).child("Start Orbit Radio"))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.start_orbit_radio_from(&seed_id);
            this.close_modal();
            cx.notify();
        }));

    let body = div()
        .flex().flex_col().gap(px(14.0))
        .child(div().flex().items_center().justify_between().child(div().text_size(px(12.5)).text_color(p.subtle).child(format!("{} matching tracks", filtered.len()))).child(orbit_btn))
        .child(div().flex().flex_wrap().gap(px(6.0)).children(chips))
        .child(div().p(px(12.0)).rounded(px(10.0)).bg(p.card).border_1().border_color(p.edge).flex().flex_col().gap(px(6.0)).child(div().text_size(px(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child("FORMAT HISTOGRAM")).children(hist_rows))
        .child(div().flex().flex_col().children(track_rows))
        .into_any_element();
    ("Facet Lens & Orbit Radio".into(), body)
}

fn lens_chip(
    id: String,
    label: String,
    active: bool,
    p: Palette,
    on_press: impl Fn(&mut OrbisApp) + 'static,
    cx: &mut Context<OrbisApp>,
) -> AnyElement {
    div()
        .id(SharedString::from(id))
        .px(px(11.0)).py(px(5.0)).rounded(px(999.0))
        .bg(if active { p.active_bg } else { p.canvas })
        .border_1().border_color(if active { p.accent } else { p.edge })
        .text_size(px(12.0)).text_color(if active { p.accent } else { p.subtle })
        .cursor_pointer()
        .child(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            on_press(this);
            cx.notify();
        }))
        .into_any_element()
}
