use super::*;

pub(super) fn render_row_menu(app: &OrbisApp, entry_id: u64, tr: &Track, p: Palette, cx: &mut Context<'_, OrbisApp>) -> AnyElement {
    let loc = app.session.locale;
    let liked = app.is_liked(&tr.id);
    let (id_q, id_like, id_pl, alb_key) = (tr.id.clone(), tr.id.clone(), tr.id.clone(), tr.cluster_key());

    let item = |id: String, ico: &'static str, lbl: &'static str, danger: bool, on_press: Box<dyn Fn(&mut OrbisApp)>, cx: &mut Context<'_, OrbisApp>| {
        menu_item(
            id,
            ico,
            lbl,
            danger,
            p,
            move |this, _| {
                this.history_view.close_menus();
                on_press(this)
            },
            cx,
        )
    };

    let card = menu_card(format!("hist-row-pop-{entry_id}"), p, cx)
        .child(item(format!("hm-play-{entry_id}"), "play-fill", t(loc, "hero.play"), false, Box::new(move |a| a.play_from_history(entry_id)), cx))
        .child(item(format!("hm-q-{entry_id}"), "list-music", t(loc, "modal.add_to_queue"), false, Box::new(move |a| a.enqueue(&id_q)), cx))
        .child(item(
            format!("hm-like-{entry_id}"),
            if liked { "heart-fill" } else { "heart" },
            t(loc, if liked { "modal.remove_favorite" } else { "modal.add_favorite" }),
            false,
            Box::new(move |a| a.toggle_like(&id_like)),
            cx,
        ))
        .child(item(
            format!("hm-pl-{entry_id}"),
            "plus",
            t(loc, "modal.add_to_playlist"),
            false,
            Box::new(move |a| a.modal = Some(ModalKind::AddToPlaylist(id_pl.clone()))),
            cx,
        ))
        .child(item(
            format!("hm-alb-{entry_id}"),
            "disc-3",
            t(loc, "modal.view_album"),
            false,
            Box::new(move |a| {
                a.open_albums();
                a.selected_album = Some(alb_key.clone());
            }),
            cx,
        ))
        .child(menu_sep(p))
        .child(item(format!("hm-rm-{entry_id}"), "trash-2", t(loc, "history.remove_entry"), true, Box::new(move |a| a.remove_history_entry(entry_id)), cx));
    anchored_menu(30.0, card, p)
}
