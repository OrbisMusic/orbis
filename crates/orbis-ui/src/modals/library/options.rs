use super::*;

pub fn render_track_options_body(app: &OrbisApp, id: &str, p: Palette, cx: &mut Context<'_, OrbisApp>) -> (String, AnyElement) {
    let loc = app.session.locale;
    let Some(tr) = app.track_by_id(id).cloned() else {
        return (t(loc, "modal.track_options").into(), div().into_any_element());
    };
    let liked = app.is_liked(&tr.id);
    let in_later = app.is_in_listen_later(ListenLaterKind::Track, &tr.id);
    let artist_later = app.is_in_listen_later(ListenLaterKind::Artist, &tr.artist);
    let (id1, id2, id3, id4, id5, id6, id7, id8, artist_name) =
        (tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.artist.clone());
    let id9 = tr.id.clone();
    let (attached_tags, existing_tags) = {
        let mut cache = app.engine_ui.ipc_cache.borrow_mut();
        (cache.track_tags(&app.audio, &tr.id).unwrap_or_default(), cache.user_tags(&app.audio).unwrap_or_default())
    };
    let mut all_tags: Vec<String> = crate::lens_bookmarks::QUICK_USER_TAGS.iter().map(|s| (*s).to_string()).collect();
    for b in existing_tags {
        if !all_tags.iter().any(|x| x.eq_ignore_ascii_case(&b.label)) {
            all_tags.push(b.label);
        }
    }
    let tag_pills: Vec<AnyElement> = all_tags
        .into_iter()
        .take(10)
        .enumerate()
        .map(|(i, tag)| {
            let has = attached_tags.iter().any(|x| x.eq_ignore_ascii_case(&tag));
            let (tid_tag, tag_click) = (tr.id.clone(), tag.clone());
            div()
                .id(("opt-utag", i))
                .px(p.px(10.0))
                .py(p.px(4.5))
                .rounded(p.r(999.0))
                .bg(if has { p.active_bg } else { p.canvas })
                .border(p.bw())
                .border_color(if has { p.accent } else { p.edge })
                .text_size(p.text(11.4))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if has { p.accent } else { p.subtle })
                .cursor_pointer()
                .hover(|s| s.border_color(p.accent))
                .child(format!("{}{tag}", if has { "✓ " } else { "# " }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_track_user_tag(&tid_tag, &tag_click, has);
                    this.invalidate_each(
                        [crate::region_views::Dirty::Layer(crate::render_counters::LayerKind::Modal), crate::region_views::Dirty::Library],
                        cx,
                    );
                }))
                .into_any_element()
        })
        .collect();

    let body = div()
        .flex()
        .flex_col()
        .gap(p.px(4.0))
        .child(
            // Same 12px inset + icon column as the choice_btn rows below.
            div()
                .mb(p.px(6.0))
                .px(p.px(12.0))
                .flex()
                .flex_wrap()
                .items_center()
                .gap_x(p.px(16.0))
                .gap_y(p.px(4.0))
                .text_size(p.text(13.0))
                .text_color(p.subtle)
                .child(div().flex().items_center().gap(p.px(8.0)).child(icon_svg("users", 15.0 * p.m.zoom, p.accent)).child(tr.artist.clone()))
                .child(div().flex().items_center().gap(p.px(8.0)).child(icon_svg("disc-3", 15.0 * p.m.zoom, p.accent)).child(tr.album.clone())),
        )
        .when(!app.engine_ui.meta.track_meta.contains_key(&tr.id) && app.is_ai_configured(), |el| {
            el.child(choice_btn(
                "opt-ai-meta",
                "sparkles",
                t(loc, "meta.ai_track_option"),
                p,
                move |this, cx| {
                    this.generate_track_metadata_ai(id7.clone(), true, cx);
                    this.invalidate_each(crate::region_views::Dirty::meta(), cx);
                },
                cx,
            ))
        })
        .child(choice_btn(
            "opt-q",
            "list-music",
            t(loc, "modal.add_to_queue"),
            p,
            move |this, cx| {
                this.enqueue(&id1);
                this.close_modal();
                this.invalidate_each(crate::region_views::Dirty::modal(), cx);
                this.invalidate(crate::region_views::Dirty::Queue, cx);
            },
            cx,
        ))
        .child(choice_btn(
            "opt-later",
            "clock-check",
            t(loc, if in_later { "later.remove_track" } else { "later.add_track" }),
            p,
            move |this, cx| {
                this.toggle_listen_later_track(&id5);
                this.close_modal();
                this.invalidate_each(crate::region_views::Dirty::modal(), cx);
                this.invalidate(crate::region_views::Dirty::Library, cx);
            },
            cx,
        ))
        .child(choice_btn(
            "opt-later-art",
            "clock-check",
            t(loc, if artist_later { "later.remove_artist" } else { "later.add_artist" }),
            p,
            move |this, cx| {
                this.toggle_listen_later_artist(&artist_name);
                this.close_modal();
                this.invalidate_each(crate::region_views::Dirty::modal(), cx);
                this.invalidate(crate::region_views::Dirty::Library, cx);
            },
            cx,
        ))
        .child(choice_btn(
            "opt-like",
            if liked { "heart-fill" } else { "heart" },
            t(loc, if liked { "modal.remove_favorite" } else { "modal.add_favorite" }),
            p,
            move |this, cx| {
                this.toggle_like_now(&id2, cx);
            },
            cx,
        ))
        .child(choice_btn(
            "opt-pl",
            "plus",
            t(loc, "modal.add_to_playlist"),
            p,
            move |this, cx| {
                this.modal = Some(ModalKind::AddToPlaylist(id3.clone()));
                this.invalidate_each(Dirty::modal(), cx);
            },
            cx,
        ))
        .child(choice_btn(
            "opt-tags",
            "tag",
            t(loc, "tags.edit_action"),
            p,
            move |this, cx| {
                this.open_tag_editor(&id6);
                this.invalidate_each(Dirty::modal(), cx);
            },
            cx,
        ))
        .child(choice_btn(
            "opt-spectro",
            "activity",
            t(loc, "track.spectrogram"),
            p,
            move |this, cx| {
                this.open_spectrogram(&id9);
                this.invalidate_each(
                    [
                        crate::region_views::Dirty::Layer(crate::render_counters::LayerKind::VizOverlay),
                        crate::region_views::Dirty::Layer(crate::render_counters::LayerKind::Modal),
                        crate::region_views::Dirty::player_right(),
                    ],
                    cx,
                );
            },
            cx,
        ))
        .child(choice_btn(
            "opt-alb",
            "disc-3",
            t(loc, "modal.view_album"),
            p,
            move |this, cx| {
                this.modal = Some(ModalKind::AlbumDetail(id4.clone()));
                this.invalidate_each(Dirty::modal(), cx);
            },
            cx,
        ))
        .child(choice_btn(
            "opt-rm",
            "trash-2",
            t(loc, "library.remove_track"),
            p,
            move |this, cx| {
                this.modal = Some(ModalKind::Confirm(ConfirmAction::RemoveTracks(vec![id8.clone()])));
                this.invalidate_each(Dirty::modal(), cx);
            },
            cx,
        ))
        .child(
            div()
                .mt(p.px(8.0))
                .pt(p.px(10.0))
                .border_t(p.bw())
                .border_color(p.edge)
                .flex()
                .flex_col()
                .gap(p.px(6.0))
                .child(div().text_size(p.text(10.6)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(t(loc, "lens.quick_tags")))
                .child(div().flex().flex_wrap().gap(p.px(6.0)).children(tag_pills)),
        )
        .into_any_element();
    (tr.title, body)
}
