use super::widgets::render_lcd_wave;
use super::{INFO_W, lcd_ink};
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Rgba, Styled, canvas, div, linear_color_stop, linear_gradient, prelude::*, rgb};
use orbis_types::{Track, format_clock};

/// Screen colour at the title's height, for the marquee's soft edges.
const LCD_EDGE: Rgba = Rgba { r: 0.016, g: 0.022, b: 0.03, a: 1.0 };

pub(super) fn render_lcd(app: &OrbisApp, cur: &Track, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let ink = lcd_ink(p.accent);
    let progress = (app.session.elapsed / cur.duration.max(0.1)).clamp(0.0, 1.0) as f32;
    div()
        .size_full()
        .flex()
        .flex_col()
        .justify_center()
        .gap(p.px(8.0))
        .child(render_title_marquee(app, cur, ink, p, cx))
        .child(render_lcd_wave(app.current_wave().to_vec(), progress, ink, p, cx))
        .into_any_element()
}

pub(super) const MARQUEE_GAP: f32 = 48.0;
pub(super) const MARQUEE_PAUSE_SECS: f32 = 1.6;
pub(super) const MARQUEE_PT_PER_SEC: f32 = 28.0;

/// Scroll offset for a title `text_w` wide in a `view_w` viewport: rest at the start, then glide one full
/// cycle (text + gap) so the trailing copy lands exactly where the first began, and repeat.
pub(crate) fn marquee_offset(secs: f32, text_w: f32, view_w: f32) -> f32 {
    if text_w <= view_w + 0.5 || !secs.is_finite() {
        return 0.0;
    }
    let cycle = text_w + MARQUEE_GAP;
    let t = secs % (MARQUEE_PAUSE_SECS + cycle / MARQUEE_PT_PER_SEC);
    if t < MARQUEE_PAUSE_SECS { 0.0 } else { ((t - MARQUEE_PAUSE_SECS) * MARQUEE_PT_PER_SEC).min(cycle) }
}

/// "Artist • Title" that marquees when it doesn't fit. Widths are measured on paint and used next frame.
fn render_title_marquee(app: &OrbisApp, cur: &Track, ink: Rgba, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let mp = &app.mini_player;
    let scrolling = mp.title_w > mp.title_view_w + 0.5 && mp.title_view_w > 0.0;
    let secs = mp.marquee_t0.map_or(0.0, |t| t.elapsed().as_secs_f32());
    let offset = marquee_offset(secs, mp.title_w, mp.title_view_w);
    let line = |measure: bool, cx: &mut Context<'_, OrbisApp>| {
        let entity = cx.entity().downgrade();
        div()
            .relative()
            .flex_shrink_0()
            .flex()
            .items_baseline()
            .gap(p.px(6.0))
            .whitespace_nowrap()
            .child(div().font_weight(FontWeight::BOLD).child(cur.artist.clone()))
            .child(div().child("•"))
            .child(div().child(cur.title.clone()))
            .when(measure, |el| {
                el.child(
                    canvas(
                        move |b, _, cx| {
                            let w = f32::from(b.size.width);
                            let _ = entity.update(cx, |app, _| app.mini_player.title_w = w);
                        },
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
            })
    };
    let view_entity = cx.entity().downgrade();
    let fade = |angle: f32| linear_gradient(angle, linear_color_stop(LCD_EDGE, 0.0), linear_color_stop(Rgba { a: 0.0, ..LCD_EDGE }, 1.0));
    div()
        .relative()
        .w_full()
        .h(p.px(22.0))
        .flex_shrink_0()
        .overflow_hidden()
        .text_size(p.text(17.0))
        .text_color(ink)
        .child(
            canvas(
                move |b, _, cx| {
                    let w = f32::from(b.size.width);
                    let _ = view_entity.update(cx, |app, _| app.mini_player.title_view_w = w);
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(p.px(-offset))
                .flex()
                .items_center()
                .gap(p.px(MARQUEE_GAP))
                .child(line(true, cx))
                .when(scrolling, |el| el.child(line(false, cx))),
        )
        .when(scrolling && offset > 0.0, |el| el.child(div().absolute().top_0().bottom_0().left_0().w(p.px(14.0)).bg(fade(90.0))))
        .when(scrolling, |el| el.child(div().absolute().top_0().bottom_0().right_0().w(p.px(14.0)).bg(fade(270.0))))
        .into_any_element()
}

fn file_size_label(tr: &Track, size_cache: &std::cell::RefCell<(String, String)>, cx: &mut Context<'_, OrbisApp>) -> String {
    let mut c = size_cache.borrow_mut();
    if c.0 != tr.id {
        *c = (tr.id.clone(), "—".into());
        drop(c);
        let (tid, path) = (tr.id.clone(), tr.audio_path.clone());
        cx.spawn(async move |this, cx| {
            let label = cx
                .background_executor()
                .spawn(async move {
                    match std::fs::metadata(&path) {
                        Ok(m) => format!("{:.1} MB", m.len() as f64 / 1_048_576.0),
                        Err(_) => "—".into(),
                    }
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                let mut c = app.mini_player.size_label.borrow_mut();
                if c.0 == tid {
                    c.1 = label;
                    drop(c);
                    app.invalidate(crate::region_views::Dirty::Layer(crate::render_counters::LayerKind::MiniPlayer), cx);
                }
            });
        })
        .detach();
        return "—".into();
    }
    c.1.clone()
}

pub(super) fn render_info_column(
    cur: Option<&Track>,
    size_cache: &std::cell::RefCell<(String, String)>,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let rows: [String; 3] = match cur {
        Some(tr) => [format_clock(tr.duration), tr.format.to_uppercase(), file_size_label(tr, size_cache, cx)],
        None => ["--:--".into(), "—".into(), "—".into()],
    };
    let mut col = div().w(p.px(INFO_W)).h_full().flex_shrink_0().pl(p.px(6.0)).pr(p.px(10.0)).py(p.px(6.0)).flex().flex_col();
    for (i, text) in rows.into_iter().enumerate() {
        col = col.child(
            div()
                .w_full()
                .flex_1()
                .flex()
                .items_center()
                .justify_end()
                .text_size(p.text(14.0))
                .text_color(lcd_ink(p.accent))
                .truncate()
                .when(i < 2, |el| el.border_b(p.bw()).border_color(rgb(0x3a3f48)))
                .child(text),
        );
    }
    col.into_any_element()
}
