use super::*;
use crate::region_views::Dirty;
use crate::render_counters::LayerKind;

/// Sheet that slides up from the player bar (same curve as the output picker); fills in live while analysing.
pub fn render_spectro_drawer(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Option<AnyElement> {
    let t_anim = app.spectro_drawer.progress;
    if t_anim < 0.002 {
        return None;
    }
    let tr = app.track_by_id(app.spectro_drawer.track_id.as_deref()?)?;
    let loc = app.session.locale;
    let layout = app.layout;
    let left = if layout.sidebar_shown() && !layout.sidebar_overlay() { layout.sidebar_w } else { 0.0 };
    let content_alpha = ((t_anim - 0.14) / 0.86).clamp(0.0, 1.0);
    let amber = gpui::rgb(AMBER);

    let (image, fraction, verdict, failed) = match app.spectro.status(&tr.id) {
        SpectroStatus::Ready(s, v) => (Some(s), 1.0, Some(v), None),
        SpectroStatus::Pending(snap) => (snap.as_ref().map(|(s, _)| s.clone()), snap.map_or(0.0, |(_, f)| f), None, None),
        SpectroStatus::Failed(e) => (None, 0.0, None, Some(e)),
        SpectroStatus::Missing => (None, 0.0, None, None),
    };
    let analysing = verdict.is_none() && failed.is_none();
    let sample_rate = image.as_ref().map_or(orbis_control::analysis::spectrogram::analysis_rate(tr.sample_rate, tr.is_dsd), |s| s.sample_rate);
    let nyquist = sample_rate / 2;
    let duration = image.as_ref().map_or(tr.duration as f32, |s| s.duration_s);
    let y_of = |hz: f32| (1.0 - hz / nyquist as f32) * PLOT_H;
    let cd_edge = show_cd_edge(sample_rate, tr.is_dsd);
    let cutoff = verdict.as_ref().filter(|v| v.sharp && !v.findings.contains(&Finding::Consistent)).and_then(|v| v.cutoff_hz);
    let playhead = app.current_track().filter(|c| c.id == tr.id).map(|_| (app.session.elapsed as f32 / duration.max(0.1)).clamp(0.0, 1.0));

    let mut meta = format!("{} · {:.1} kHz · {}-bit", tr.format, f64::from(tr.sample_rate) / 1000.0, tr.bit_depth);
    if tr.is_dsd {
        meta = format!("{meta} · {}", t(loc, "spectrogram.dsd_note"));
    }
    let header = div()
        .flex()
        .items_center()
        .gap(p.px(10.0))
        .child(crate::assets::icon_svg("activity", 16.0 * p.m.zoom, p.accent))
        .child(div().text_size(p.text(14.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.ink).child(t(loc, "modal.spectrogram_title")))
        .child(div().flex_1().min_w_0().truncate().text_size(p.text(12.0)).text_color(p.muted).child(format!("{} — {meta}", tr.title)))
        .child(
            div()
                .id("spectro-close")
                .size(p.px(26.0))
                .rounded(p.r(999.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(p.active_bg))
                .child(crate::assets::icon_svg("x", 14.0 * p.m.zoom, p.muted))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.close_spectrogram();
                    this.invalidate_each([Dirty::Layer(LayerKind::Drawers), Dirty::player_right()], cx);
                })),
        );

    let mut badges = div().flex().flex_wrap().items_center().gap(p.px(8.0));
    if let Some(e) = &failed {
        badges = badges.child(badge(tf(loc, "spectrogram.failed", &[("reason", e)]), gpui::rgb(0xf87171), p));
    } else if analysing {
        let pct = format!("{}", (fraction * 100.0).round() as u32);
        badges = badges.child(badge(tf(loc, "spectrogram.analysing_pct", &[("pct", &pct)]), p.accent, p));
    }
    for f in verdict.as_ref().map(|v| v.findings.as_slice()).unwrap_or_default() {
        let text = match f {
            Finding::Upsampled { from_hz } => tf(loc, finding_key(f), &[("from", &format!("{:.1}", *from_hz as f32 / 1000.0))]),
            Finding::LossyOrigin { kbps_hint } => tf(loc, finding_key(f), &[("kbps", kbps_hint)]),
            _ => t(loc, finding_key(f)).to_string(),
        };
        badges = badges.child(badge(text, if *f == Finding::Consistent { p.accent } else { amber }, p));
    }

    let labels = div()
        .relative()
        .w(p.px(44.0))
        .h(p.px(PLOT_H))
        .flex_shrink_0()
        .text_size(p.text(10.4))
        .text_color(p.muted)
        .children(
            freq_ticks_khz(nyquist)
                .into_iter()
                .map(|k| div().absolute().right(p.px(6.0)).top(p.px((y_of(k as f32 * 1000.0) - 12.0).max(0.0))).child(format!("{k}k"))),
        )
        .child(div().absolute().right(p.px(6.0)).top(p.px(0.0)).text_color(p.ink).child(format!("{:.1}k", nyquist as f32 / 1000.0)));

    let accent = p.accent;
    let scan = analysing.then_some(fraction);
    let plot = div()
        .relative()
        .flex_1()
        .h(p.px(PLOT_H))
        .rounded(p.r(6.0))
        .overflow_hidden()
        .bg(gpui::rgb(0x000004))
        .child(
            canvas(
                |_, _, _| {},
                move |bounds: Bounds<gpui::Pixels>, _, window, _| {
                    if let Some(s) = &image {
                        let img = sprite(s, window);
                        let _ = window.paint_image(bounds, Corners::default(), img, 0, false);
                    }
                    let (x0, y0, w, h) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y), f32::from(bounds.size.width), f32::from(bounds.size.height));
                    let y_at = |hz: f32| y0 + (1.0 - hz / nyquist as f32) * h;
                    if cd_edge {
                        hline(window, x0, w, y_at(22_050.0), Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.45 });
                    }
                    if let Some(hz) = cutoff {
                        hline(window, x0, w, y_at(hz as f32), Rgba { a: 0.95, ..gpui::rgb(AMBER) });
                    }
                    if let Some(f) = scan {
                        // Glowing scan line at the analysis front: two soft halos and a bright core.
                        let x = x0 + f * w;
                        for (half, a) in [(14.0, 0.10), (5.0, 0.28), (1.0, 1.0)] {
                            window.paint_quad(fill(Bounds { origin: point(px(x - half), px(y0)), size: size(px(half * 2.0), px(h)) }, Rgba { a, ..accent }));
                        }
                    }
                    if let Some(f) = playhead {
                        window.paint_quad(fill(
                            Bounds { origin: point(px(x0 + f * w), px(y0)), size: size(px(1.5), px(h)) },
                            Rgba { r: 1.0, g: 1.0, b: 1.0, a: 0.9 },
                        ));
                    }
                },
            )
            .size_full(),
        )
        .when(cd_edge, |el| {
            el.child(
                div()
                    .absolute()
                    .left(p.px(8.0))
                    .top(p.px((y_of(22_050.0) - 16.0).max(0.0)))
                    .text_size(p.text(10.4))
                    .text_color(gpui::rgb(0xffffff))
                    .child(t(loc, "spectrogram.cd_edge")),
            )
        })
        .when_some(cutoff, |el, hz| {
            el.child(
                div()
                    .absolute()
                    .right(p.px(8.0))
                    .top(p.px((y_of(hz as f32) - 16.0).max(0.0)))
                    .text_size(p.text(10.4))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(amber)
                    .child(tf(loc, "spectrogram.cutoff", &[("khz", &format!("{:.1}", hz as f32 / 1000.0))])),
            )
        });

    let times = div()
        .flex()
        .justify_between()
        .ml(p.px(44.0))
        .text_size(p.text(10.4))
        .text_color(p.muted)
        .children((0..5).map(|i| div().child(mmss(duration * i as f32 / 4.0))));

    let shadow: gpui::Hsla = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.34 * t_anim }.into();
    Some(
        div()
            .id("spectro-drawer")
            .occlude()
            .absolute()
            .left(p.px(left))
            .right_0()
            .bottom(p.px(layout.player_h))
            .h(p.px(DRAWER_H * t_anim))
            .overflow_hidden()
            .rounded_t(p.r(14.0))
            .bg(p.modal)
            .border_t(p.bw())
            .border_color(p.badge_border)
            .shadow(vec![gpui::BoxShadow { color: shadow, offset: point(px(0.0), px(-8.0 * t_anim)), blur_radius: px(24.0 * t_anim), spread_radius: px(-2.0) }])
            // Like the modal/karaoke overlays: nothing under the sheet scrolls or opens a context menu.
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(gpui::MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top_0()
                    .h(p.px(DRAWER_H))
                    .px(p.px(18.0))
                    .pt(p.px(14.0 + (1.0 - t_anim) * 8.0))
                    .opacity(content_alpha)
                    .flex()
                    .flex_col()
                    .gap(p.px(10.0))
                    .child(header)
                    .child(badges)
                    .child(div().flex().child(labels).child(plot))
                    .child(times),
            )
            .into_any_element(),
    )
}
