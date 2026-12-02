use super::fmt_opt;
use super::logic::VersionRow;
use crate::i18n::t;
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, div};
use orbis_types::{AlbumEdition, LocaleId};

#[allow(clippy::too_many_arguments)]
pub(super) fn render_versions_table(
    editions: &[AlbumEdition],
    orders: &[Vec<usize>],
    ordered_ids: &[Vec<String>],
    rows: &[VersionRow],
    cur_id: Option<&str>,
    loc: LocaleId,
    p: Palette,
    cx: &mut Context<'_, OrbisApp>,
) -> AnyElement {
    let col_w = 92.0;
    let header = div()
        .flex()
        .items_center()
        .gap(p.px(6.0))
        .py(p.px(6.0))
        .border_b(p.bw())
        .border_color(p.edge)
        .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(11.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "versions.song")))
        .children((0..editions.len()).map(|e| {
            div()
                .w(p.px(col_w))
                .flex_shrink_0()
                .text_size(p.text(11.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.muted)
                .child(format!("V{}", e + 1))
                .into_any_element()
        }));

    let table_rows: Vec<AnyElement> = rows
        .iter()
        .enumerate()
        .map(|(ri, row)| {
            let stat = |e: usize, i: usize| editions[e].track_stats.get(orders[e][i]).copied().unwrap_or_default();
            let best =
                row.cells.iter().enumerate().filter_map(|(e, c)| c.and_then(|i| stat(e, i).dr).map(|d| (e, d))).max_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0);
            // The song's take that is playing right now (any edition), so a click can resume at the same moment.
            let playing_here = row.cells.iter().enumerate().any(|(e, c)| c.is_some_and(|i| cur_id == Some(ordered_ids[e][i].as_str())));
            div()
                .flex()
                .items_center()
                .gap(p.px(6.0))
                .py(p.px(5.0))
                .border_b(p.bw())
                .border_color(p.row_border)
                .child(
                    div()
                        .flex_1()
                        .min_w(p.px(0.0))
                        .text_size(p.text(12.4))
                        .text_color(if playing_here { p.accent } else { p.ink })
                        .truncate()
                        .child(row.title.clone()),
                )
                .children(row.cells.iter().enumerate().map(|(e, c)| {
                    let Some(i) = *c else {
                        return div().w(p.px(col_w)).flex_shrink_0().text_size(p.text(11.4)).text_color(p.subtle).child("—").into_any_element();
                    };
                    let s = stat(e, i);
                    let is_cur = cur_id == Some(ordered_ids[e][i].as_str());
                    let (ids, source) = (ordered_ids[e].clone(), editions[e].edition_label.clone());
                    div()
                        .id(SharedString::from(format!("ver-cell-{ri}-{e}")))
                        .w(p.px(col_w))
                        .flex_shrink_0()
                        .px(p.px(6.0))
                        .py(p.px(3.0))
                        .rounded(p.r(6.0))
                        .bg(if is_cur { p.active_glass } else { p.canvas })
                        .cursor_pointer()
                        .hover(|st| st.bg(p.active_glass))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_size(p.text(11.6))
                                .font_weight(if best == Some(e) { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                                .text_color(if best == Some(e) { p.accent } else { p.ink })
                                .child(format!("DR {}", fmt_opt(s.dr, 0))),
                        )
                        .child(div().text_size(p.text(10.6)).text_color(p.muted).child(format!("{} LUFS", fmt_opt(s.lufs, 1))))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let resume = if playing_here { this.session.elapsed } else { 0.0 };
                            this.start_queue(ids.clone(), i, source.clone(), None);
                            if resume > 0.0 {
                                this.seek_to(resume);
                            }
                            this.invalidate_each([Dirty::Queue, Dirty::ClockSecond], cx);
                        }))
                        .into_any_element()
                }))
                .into_any_element()
        })
        .collect();

    div().flex().flex_col().child(header).children(table_rows).into_any_element()
}
