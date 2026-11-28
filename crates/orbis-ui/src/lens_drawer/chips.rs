use crate::i18n::t;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div,
};
use orbis_types::LensCriteria;

use orbis_types::FacetBucket;
use orbis_types::LocaleId;

pub(super) fn lens_chips(
    criteria: &LensCriteria,
    genres: &[FacetBucket],
    loc: LocaleId,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Vec<AnyElement> {
    let no_lossy = criteria.exclude_formats.iter().any(|f| f == "MP3");
    let hi_res = criteria.min_sample_rate.is_some_and(|r| r >= 88_200);
    let dr_12 = criteria.min_lra.is_some_and(|v| v >= 12.0);
    let is_all = criteria.include_genres.is_empty() && !no_lossy && !hi_res && !dr_12;

    let mut chips: Vec<AnyElement> = vec![
        lens_chip(
            "lens-all".into(),
            t(loc, "lens.all_online").into(),
            is_all,
            p,
            |a| {
                a.engine_ui.lens_criteria = LensCriteria {
                    exclude_hidden: true,
                    online_only: true,
                    limit: 50,
                    ..Default::default()
                };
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
                c.min_sample_rate = if c.min_sample_rate.is_some() {
                    None
                } else {
                    Some(88_200)
                };
                a.refresh_lens();
            },
            cx,
        ),
        lens_chip(
            "lens-dr12".into(),
            "+LRA>=12 LU".into(),
            dr_12,
            p,
            |a| {
                let c = &mut a.engine_ui.lens_criteria;
                c.min_lra = if c.min_lra.is_some() {
                    None
                } else {
                    Some(12.0)
                };
                a.refresh_lens();
            },
            cx,
        ),
    ];

    for b in genres.iter().take(6) {
        let genre = b.label.clone();
        let active = criteria
            .include_genres
            .iter()
            .any(|g| g.eq_ignore_ascii_case(&genre));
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
    chips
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
