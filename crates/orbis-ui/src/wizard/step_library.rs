use crate::assets::icon_svg;
use crate::i18n::{t, tf};
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div};
use orbis_types::SEPARATOR_CHOICES;

pub(super) fn render_library_step(app: &OrbisApp, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    crate::library_view::after_render(cx, |pages, cx| pages.want_facets(cx));
    let loc = app.session.locale;
    let folders = &app.session.library_folders;
    let track_count = app.pages.facets().map_or(0, |f| f.total);

    let folder_rows = if folders.is_empty() {
        vec![
            div()
                .w_full()
                .p(p.px(14.0))
                .rounded(p.r(12.0))
                .bg(p.canvas)
                .border(p.bw())
                .border_color(p.edge)
                .text_size(p.text(13.0))
                .text_color(p.muted)
                .child(t(loc, "wizard.library.no_folders"))
                .into_any_element(),
        ]
    } else {
        folders
            .iter()
            .enumerate()
            .map(|(idx, path)| {
                div()
                    .id(("wiz-folder", idx))
                    .w_full()
                    .px(p.px(14.0))
                    .py(p.px(10.0))
                    .rounded(p.r(12.0))
                    .bg(p.canvas)
                    .border(p.bw())
                    .border_color(p.edge)
                    .flex()
                    .items_center()
                    .gap(p.px(10.0))
                    .child(icon_svg("folder", 16.0 * p.m.zoom, p.accent))
                    .child(div().flex_1().min_w(p.px(0.0)).text_size(p.text(13.0)).text_color(p.ink).truncate().child(path.display().to_string()))
                    .child(
                        div()
                            .id(("wiz-folder-del", idx))
                            .p(p.px(4.0))
                            .rounded(p.r(6.0))
                            .cursor_pointer()
                            .hover(|s| s.bg(p.active_bg))
                            .child(icon_svg("x", 13.0 * p.m.zoom, p.muted))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.wizard.touch();
                                this.remove_library_folder(idx);
                                this.invalidate(Dirty::All, cx);
                            })),
                    )
                    .into_any_element()
            })
            .collect()
    };

    let sep_chips = SEPARATOR_CHOICES.into_iter().enumerate().map(|(idx, sep)| {
        let active = app.session.extra_separators.iter().any(|s| s == sep);
        div()
            .id(("wiz-sep", idx))
            .px(p.px(12.0))
            .py(p.px(6.0))
            .rounded(p.r(8.0))
            .bg(if active { p.active_bg } else { p.canvas })
            .border(p.bw())
            .border_color(if active { p.accent } else { p.edge })
            .text_size(p.text(12.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if active { p.accent } else { p.ink })
            .cursor_pointer()
            .child(sep)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.wizard.touch();
                if let Some(pos) = this.session.extra_separators.iter().position(|s| s == sep) {
                    this.session.extra_separators.remove(pos);
                } else {
                    this.session.extra_separators.push(sep.to_string());
                }
                this.persist();
                this.audio.dispatch(orbis_types::OrbisCommand::SetExtraSeparators { separators: this.session.extra_separators.clone() });
                this.invalidate(Dirty::All, cx);
            }))
    });

    let scan_lbl = if app.importing {
        t(loc, "wizard.library.scanning").to_string()
    } else if track_count > 0 {
        tf(loc, "wizard.library.scanned_n", &[("n", &track_count.to_string())])
    } else {
        t(loc, "wizard.library.scan_now").to_string()
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(p.px(18.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(p.px(6.0))
                .child(div().text_size(p.text(26.0)).font_weight(FontWeight::BOLD).text_color(p.ink).child(t(loc, "wizard.library.title")))
                .child(div().text_size(p.text(14.0)).line_height(p.px(21.0)).text_color(p.muted).child(t(loc, "wizard.library.subtitle"))),
        )
        .child(div().flex().flex_col().gap(p.px(8.0)).children(folder_rows))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(p.px(10.0))
                .child(
                    div()
                        .id("wiz-add-folder")
                        .h(p.px(40.0))
                        .px(p.px(14.0))
                        .rounded(p.r(10.0))
                        .bg(p.canvas)
                        .border(p.bw())
                        .border_color(p.edge)
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .cursor_pointer()
                        .hover(|s| s.border_color(p.accent))
                        .child(icon_svg("plus", 15.0 * p.m.zoom, p.accent))
                        .child(div().text_size(p.text(13.0)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(t(loc, "tracks.choose_folder")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.wizard.touch();
                            this.add_library_folders(cx);
                        })),
                )
                .child(
                    div()
                        .id("wiz-scan-now")
                        .h(p.px(40.0))
                        .px(p.px(16.0))
                        .rounded(p.r(10.0))
                        .bg(p.accent)
                        .flex()
                        .items_center()
                        .gap(p.px(8.0))
                        .cursor_pointer()
                        .child(icon_svg("download", 15.0 * p.m.zoom, p.accent_ink))
                        .child(div().text_size(p.text(13.0)).font_weight(FontWeight::SEMIBOLD).text_color(p.accent_ink).child(scan_lbl))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.wizard.touch();
                            this.import_library_folders(cx);
                        })),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(p.px(12.0))
                .child(div().text_size(p.text(12.2)).text_color(p.muted).child(t(loc, "wizard.library.separators")))
                .child(div().flex().items_center().gap(p.px(6.0)).children(sep_chips)),
        )
        .into_any_element()
}
