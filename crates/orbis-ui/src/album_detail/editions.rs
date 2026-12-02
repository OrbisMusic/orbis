use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::state::{ModalKind, OrbisApp};
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, rgb, rgba};
use orbis_types::OrbisCommand;

pub(super) fn render_edition_pills(app: &OrbisApp, cluster_key: &str, p: Palette, cx: &mut Context<'_, OrbisApp>) -> Vec<AnyElement> {
    let loc = app.session.locale;
    let editions = app.engine_ui.ipc_cache.borrow_mut().album_editions(&app.audio, cluster_key).unwrap_or_default();
    let compare_ck = (editions.len() >= 2).then(|| cluster_key.to_string());
    let mut edition_pills: Vec<AnyElement> = editions
        .into_iter()
        .enumerate()
        .map(|(i, ed)| {
            let ck = ed.cluster_key.clone();
            let lbl = ed.edition_label.clone();
            // LRA is a different scale from DR: label it honestly instead of passing it off as DR.
            let dr = match (ed.avg_dr, ed.avg_lra) {
                (Some(v), _) => format!(" · DR{v:.0}"),
                (None, Some(v)) => format!(" · LRA{v:.0}"),
                _ => String::new(),
            };
            div()
                .id(("alb-ed", i))
                .px(p.px(9.0))
                .py(p.px(3.0))
                .rounded(p.r(999.0))
                .bg(if ed.preferred { rgba(0xffffff33) } else { rgba(0xffffff0f) })
                .border(p.bw())
                .border_color(if ed.preferred { rgba(0xffffff8c) } else { rgba(0xffffff26) })
                .text_size(p.text(10.6))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if ed.preferred { rgb(0xffffff) } else { rgba(0xffffffb3) })
                .cursor_pointer()
                .hover(|s| s.border_color(rgba(0xffffffcc)))
                .child(format!("{}{dr}", ed.edition_label))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.audio.dispatch(OrbisCommand::SwitchEdition { cluster_key: ck.clone(), edition_label: lbl.clone() });
                    this.engine_ui.ipc_cache.borrow_mut().album_editions = None;
                    this.toast_success(tf(this.session.locale, "toast.edition_switched", &[("name", &lbl)]));
                    this.invalidate_each([crate::region_views::Dirty::Library, crate::region_views::Dirty::Toast], cx);
                }))
                .into_any_element()
        })
        .collect();
    if let Some(ck) = compare_ck {
        edition_pills.push(
            div()
                .id("alb-ed-compare")
                .px(p.px(9.0))
                .py(p.px(3.0))
                .rounded(p.r(999.0))
                .bg(rgba(0xffffff1f))
                .border(p.bw())
                .border_color(rgba(0xffffff8c))
                .flex()
                .items_center()
                .gap(p.px(5.0))
                .cursor_pointer()
                .hover(|s| s.bg(rgba(0xffffff33)))
                .text_size(p.text(10.6))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(0xffffff))
                .child(icon_svg("audio-lines", 11.0 * p.m.zoom, rgb(0xffffff)))
                .child(t(loc, "versions.compare"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.modal = Some(ModalKind::VersionsLab(ck.clone()));
                    this.invalidate_each(crate::region_views::Dirty::modal(), cx);
                }))
                .into_any_element(),
        );
    }
    edition_pills
}
