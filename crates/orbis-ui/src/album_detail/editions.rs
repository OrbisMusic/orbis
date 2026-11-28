use crate::i18n::tf;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div,
};
use orbis_types::{OrbisCommand, OrbisResponse};

pub(super) fn render_edition_pills(
    app: &OrbisApp,
    cluster_key: &str,
    p: Palette,
    cx: &mut Context<OrbisApp>,
) -> Vec<AnyElement> {
    let editions = match app.audio.send(OrbisCommand::ListEditions {
        cluster_key: Some(cluster_key.to_string()),
    }) {
        OrbisResponse::Editions(eds) => eds,
        _ => Vec::new(),
    };
    editions
        .into_iter()
        .enumerate()
        .map(|(i, ed)| {
            let (ck, lbl) = (ed.cluster_key.clone(), ed.edition_label.clone());
            let dr = ed
                .avg_lra
                .map(|v| format!(" · DR {:.0}", v))
                .unwrap_or_default();
            div()
                .id(("alb-ed", i))
                .px(p.px(9.0))
                .py(p.px(3.0))
                .rounded(p.r(999.0))
                .bg(if ed.preferred { p.active_bg } else { p.canvas })
                .border(p.bw())
                .border_color(if ed.preferred { p.accent } else { p.edge })
                .text_size(p.text(10.6))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if ed.preferred { p.accent } else { p.subtle })
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(format!("{}{dr}", ed.edition_label))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let _ = this.audio.send(OrbisCommand::SwitchEdition {
                        cluster_key: ck.clone(),
                        edition_label: lbl.clone(),
                    });
                    this.toast_success(tf(
                        this.session.locale,
                        "toast.edition_switched",
                        &[("name", &lbl)],
                    ));
                    cx.notify();
                }))
                .into_any_element()
        })
        .collect()
}
