use crate::core_bus::OrbisCore;
use orbis_library::apply_tag_patches;
use orbis_types::{CoreEvent, OrbisCommand, OrbisResponse};

impl OrbisCore {
    /// Catalog, search, deck and tag-edit commands routed from `handle_command`.
    pub(super) fn handle_catalog_command(&mut self, cmd: OrbisCommand) -> OrbisResponse {
        match cmd {
            OrbisCommand::SwitchEdition {
                cluster_key,
                edition_label,
            } => {
                if let Err(e) = self.db.set_preferred_edition(&cluster_key, &edition_label) {
                    return OrbisResponse::Error {
                        code: "db_error".into(),
                        message: e.to_string(),
                    };
                }
                self.emit_state_and_ledger();
                OrbisResponse::Ok {
                    message: format!("switched {cluster_key} to {edition_label}"),
                }
            }
            OrbisCommand::ListEditions { cluster_key } => match self.db.list_album_editions() {
                Ok(mut eds) => {
                    if let Some(ref ck) = cluster_key {
                        eds.retain(|e| &e.cluster_key == ck);
                    }
                    OrbisResponse::Editions(eds)
                }
                Err(e) => OrbisResponse::Error {
                    code: "db_error".into(),
                    message: e.to_string(),
                },
            },
            OrbisCommand::GetAlbumGraph { track_ids } => match self.db.album_graph(&track_ids) {
                Ok(details) => OrbisResponse::AlbumGraph(details),
                Err(e) => OrbisResponse::Error {
                    code: "db_error".into(),
                    message: e.to_string(),
                },
            },
            OrbisCommand::SetCuration { track_id, state } => {
                let _ = self.db.set_curation(&track_id, state);
                OrbisResponse::Ok {
                    message: format!("{track_id} marked {}", state.as_str()),
                }
            }
            OrbisCommand::QueryLens { criteria } => match self.db.query_lens(&criteria) {
                Ok(res) => OrbisResponse::Lens(res),
                Err(e) => OrbisResponse::Error {
                    code: "lens_error".into(),
                    message: e.to_string(),
                },
            },
            OrbisCommand::Search { query, limit } => {
                let _ = self.search.sync_from_db(&self.db);
                let cap = if limit == 0 { 25 } else { limit.min(100) };
                match self.search.unified_search(&query, cap) {
                    Ok(hits) => OrbisResponse::Search(hits),
                    Err(e) => OrbisResponse::Error {
                        code: "search_error".into(),
                        message: e.to_string(),
                    },
                }
            }
            OrbisCommand::SwitchDeck { deck_id } => {
                self.active_deck = deck_id.clone();
                self.emit(CoreEvent::DeckChanged { deck_id });
                OrbisResponse::Snapshot(self.snapshot())
            }
            OrbisCommand::ListDecks => OrbisResponse::Decks(self.decks.list_ids()),
            OrbisCommand::ResetDeckSafe => {
                self.active_deck = "studio-reference".into();
                self.emit(CoreEvent::DeckChanged {
                    deck_id: self.active_deck.clone(),
                });
                OrbisResponse::Snapshot(self.snapshot())
            }
            OrbisCommand::ApplyGeneratedDeck {
                slug,
                layout_json,
                theme_json,
                widget_js,
            } => self.handle_generated_deck(slug, layout_json, theme_json, widget_js),
            OrbisCommand::StageTagEdits { patches, dry_run } => {
                match apply_tag_patches(&self.tracks, &patches, dry_run) {
                    Ok(diffs) => {
                        if !dry_run && !diffs.is_empty() {
                            self.apply_tag_patches_in_memory(&patches);
                            self.emit_state_and_ledger();
                        }
                        OrbisResponse::TagPreview {
                            applied: !dry_run,
                            diffs,
                        }
                    }
                    Err(e) => OrbisResponse::Error {
                        code: "tag_error".into(),
                        message: e.to_string(),
                    },
                }
            }
            _ => unreachable!("non-catalog command routed to handle_catalog_command"),
        }
    }
}
