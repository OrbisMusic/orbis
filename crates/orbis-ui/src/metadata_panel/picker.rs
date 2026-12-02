use super::*;
use crate::region_views::Dirty;

/// Body of `ModalKind::ReleasePicker`: catalog candidates for an album, each pinnable.
pub fn render_release_picker_body(app: &OrbisApp, cluster_key: &str, p: Palette, cx: &mut Context<'_, OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let pinned = app.engine_ui.meta.album_meta.get(cluster_key).and_then(|m| m.pinned_release.clone());
    let state = app.engine_ui.meta.release_picker.as_ref().filter(|(ck, _)| ck == cluster_key).and_then(|(_, c)| c.as_ref());
    let anim_secs = app.engine_ui.anim_epoch.elapsed().as_secs_f32();
    let mut body = div().w_full().min_w(p.px(0.0)).flex().flex_col().gap(p.px(6.0));
    if let Some(pin) = &pinned {
        let ck = cluster_key.to_string();
        body = body.child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .gap(p.px(10.0))
                .pb(p.px(6.0))
                .child(div().min_w(p.px(0.0)).truncate().text_size(p.text(12.0)).text_color(p.subtle).child(format!(
                    "📌 {} · {} {}",
                    t(loc, "meta.pinned"),
                    pin.source,
                    pin.id
                )))
                .child(
                    div()
                        .id("relpick-clear")
                        .flex_shrink_0()
                        .cursor_pointer()
                        .text_size(p.text(11.6))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.accent)
                        .hover(|s| s.opacity(0.8))
                        .child(t(loc, "meta.clear_pin"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_release_pin(ck.clone(), None, cx);
                            this.invalidate_each(Dirty::meta(), cx);
                        })),
                ),
        );
    }
    match state {
        None => {
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .gap(p.px(8.0))
                    .py(p.px(14.0))
                    .child(render_spinner(13.0, anim_secs, Rgba { a: 0.25, ..p.accent }, p.accent))
                    .child(div().text_size(p.text(12.4)).text_color(p.subtle).child(t(loc, "meta.picker_loading"))),
            );
        }
        Some(list) if list.is_empty() => {
            body = body.child(div().py(p.px(14.0)).text_size(p.text(12.4)).text_color(p.muted).child(t(loc, "meta.picker_empty")));
        }
        Some(list) => {
            for (i, c) in list.iter().enumerate() {
                let source = if c.source == "iTunes" { "itunes" } else { "musicbrainz" };
                let is_pinned = pinned.as_ref().is_some_and(|pin| pin.source == source && pin.id == c.id);
                let details: Vec<String> = [
                    c.year.map(|y| y.to_string()),
                    c.track_count.map(|n| format!("{n} {}", t(loc, "meta.tracks").to_lowercase())),
                    c.label.clone(),
                    c.country.clone(),
                    c.format.clone(),
                ]
                .into_iter()
                .flatten()
                .collect();
                let (ck, pin) = (cluster_key.to_string(), orbis_types::PinnedRelease { source: source.into(), id: c.id.clone() });
                body = body.child(
                    div()
                        .id(("relpick", i))
                        .w_full()
                        .min_w(p.px(0.0))
                        .px(p.px(10.0))
                        .py(p.px(8.0))
                        .rounded(p.r(9.0))
                        .bg(if is_pinned { p.active_glass } else { p.canvas })
                        .border(p.bw())
                        .border_color(if is_pinned { p.accent } else { p.edge })
                        .flex()
                        .items_center()
                        .gap(p.px(10.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w(p.px(0.0))
                                .flex()
                                .flex_col()
                                .gap(p.px(2.0))
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(p.text(12.8))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(p.ink)
                                        .child(format!("{} — {}", c.title, c.artist)),
                                )
                                .child(div().truncate().text_size(p.text(11.2)).text_color(p.muted).child(details.join(" · "))),
                        )
                        .child(meta_chip(c.source, false, p))
                        .child(
                            div()
                                .id(("relpick-pin", i))
                                .flex_shrink_0()
                                .h(p.px(28.0))
                                .px(p.px(11.0))
                                .rounded(p.r(999.0))
                                .bg(if is_pinned { p.canvas } else { p.primary_btn })
                                .text_color(if is_pinned { p.muted } else { p.primary_ink })
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.9))
                                .text_size(p.text(11.4))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(t(loc, if is_pinned { "meta.pinned" } else { "meta.pin_release" }))
                                .when(!is_pinned, |el| {
                                    el.on_click(cx.listener(move |this, _, _, cx| {
                                        this.set_release_pin(ck.clone(), Some(pin.clone()), cx);
                                        this.invalidate_each(Dirty::meta(), cx);
                                    }))
                                }),
                        ),
                );
            }
        }
    }
    (t(loc, "meta.pick_release_title").into(), body.into_any_element())
}
