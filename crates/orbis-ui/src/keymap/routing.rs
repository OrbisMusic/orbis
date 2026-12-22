use crate::library_logic::DEFAULT_NEW_PLAYLIST_NAME;
use crate::region_views::Dirty;
use crate::render_counters::ViewKey;
use crate::settings::ai_state::{AiInputField, LibrarySecret};
use crate::state::{ActiveNav, ModalKind, OrbisApp, SettingsTab};
use gpui::{Context, KeyDownEvent};
use orbis_deck::NativeSlot;

impl OrbisApp {
    pub(super) fn handle_escape_key(&mut self) -> bool {
        if self.modal.is_none() && self.amp_typing() {
            self.amp.library.stop_typing();
            return true;
        }
        let has_overlay = self.modal.is_some()
            || self.karaoke_open
            || self.visualizer.open
            || self.avatar_menu_open
            || self.notif_open
            || self.ai_ui.model_menu.open.is_some()
            || self.output_picker.open
            || (self.spectro_drawer.open && self.spectro_drawer.track_id.as_deref().is_some_and(|id| self.track_by_id(id).is_some()))
            || self.engine_ui.tag_inspector.open
            || self.compact_sidebar_open
            || self.has_popover_menu();
        let on_subpage = matches!(
            self.nav,
            ActiveNav::Settings
                | ActiveNav::Search
                | ActiveNav::Genres
                | ActiveNav::ListenLater
                | ActiveNav::Tags
                | ActiveNav::Queue
                | ActiveNav::History
                | ActiveNav::Albums
                | ActiveNav::Artists
                | ActiveNav::Tracks
                | ActiveNav::Favorites
                | ActiveNav::Composers
                | ActiveNav::Compositions
                | ActiveNav::LiveRadio
                | ActiveNav::Playlist(_)
                | ActiveNav::MadeForYou
                | ActiveNav::Mix(_)
        );
        if !has_overlay && !on_subpage {
            return false;
        }
        if has_overlay {
            if self.modal.is_some() {
                self.close_modal();
            } else if self.karaoke_open {
                self.karaoke_open = false;
            } else if self.visualizer.fullscreen {
                self.visualizer.fullscreen = false;
            } else if self.visualizer.open {
                self.visualizer.open = false;
            } else if self.spectro_drawer.open {
                self.close_spectrogram();
            } else if self.engine_ui.tag_inspector.open && self.engine_ui.tag_inspector.focus.take().is_none() {
                self.close_tag_inspector();
            }
            self.close_avatar_menu();
            self.ai_ui.model_menu.close();
            self.close_output_picker();
            self.compact_sidebar_open = false;
            self.close_popover_menus();
        } else if matches!(self.nav, ActiveNav::Playlist(_)) && self.playlist_view.renaming {
            self.playlist_view.renaming = false;
            self.playlist_view.rename_buf.clear();
        } else if matches!(self.nav, ActiveNav::Playlist(_)) && self.playlist_view.add_drawer_open {
            self.playlist_view.add_drawer_open = false;
            self.playlist_view.add_query.clear();
        } else if let Some(tv) = self.page_table_mut().filter(|tv| tv.popover.is_some() || tv.active_search.is_some()) {
            tv.close_popovers();
            tv.active_search = None;
        } else if self.nav == ActiveNav::Tracks && self.tracks_view.selected_track.is_some() {
            self.close_track_detail();
        } else if self.nav == ActiveNav::History && self.history_view.filter_active {
            self.history_view.clear_filter();
        } else if self.nav == ActiveNav::ListenLater && self.listen_later_view.filter_active {
            self.listen_later_view.clear_filter();
        } else if self.nav == ActiveNav::Albums && self.album_filter_active {
            self.album_filter.clear();
            self.album_filter_active = false;
        } else if self.nav == ActiveNav::Artists && self.artists_view.filter_active {
            self.artists_view.clear_filter();
        } else if self.nav == ActiveNav::Favorites && self.favorites_view.filter_active {
            self.favorites_view.clear_filter();
        } else if self.nav == ActiveNav::Albums && self.selected_album.is_some() {
            self.selected_album = None;
        } else if self.nav == ActiveNav::Artists && self.artists_view.selected_artist.is_some() {
            self.artists_view.selected_artist = None;
        } else if self.nav == ActiveNav::Settings && self.ai_ui.active_field.is_some() {
            self.flush_ai_config();
            self.ai_ui.active_field = None;
        } else if self.nav == ActiveNav::Genres && self.selected_genre.is_some() {
            self.selected_genre = None;
            self.genre_bio_expanded = false;
        } else if self.handle_extra_view_escape() {
        } else if matches!(self.nav, ActiveNav::Mix(_)) {
            self.open_made_for_you();
        } else {
            self.go_home();
        }
        true
    }

    pub(super) fn handle_active_text_field(&mut self, ev: &KeyDownEvent, cx: &mut Context<'_, Self>) -> bool {
        if self.modal.is_some() {
            return false;
        }
        let key = ev.keystroke.key.as_str();
        if let Some(tv) = self.page_table_mut().filter(|tv| tv.active_search.is_some()) {
            if key == "enter" {
                tv.active_search = None;
                self.invalidate(Dirty::Pages, cx);
            }
            return true;
        }
        let simple_filter = match self.nav {
            ActiveNav::Albums if self.album_filter_active => Some(&mut self.album_filter_active),
            ActiveNav::Artists if self.artists_view.filter_active => Some(&mut self.artists_view.filter_active),
            ActiveNav::Favorites if self.favorites_view.filter_active => Some(&mut self.favorites_view.filter_active),
            ActiveNav::History if self.history_view.filter_active => Some(&mut self.history_view.filter_active),
            ActiveNav::ListenLater if self.listen_later_view.filter_active => Some(&mut self.listen_later_view.filter_active),
            _ => None,
        };
        if let Some(active) = simple_filter {
            if key == "enter" {
                *active = false;
                self.invalidate(Dirty::Pages, cx);
            }
            return true;
        }
        if let ActiveNav::Playlist(pl_key) = self.nav.clone() {
            if self.playlist_view.renaming {
                if key == "enter" {
                    self.commit_playlist_rename(&pl_key);
                    // The sidebar lists the name, the player shows it as the source.
                    self.invalidate_each([Dirty::Pages, Dirty::Local(ViewKey::Slot(NativeSlot::Sidebar)), Dirty::Local(ViewKey::PlayerMeta), Dirty::Toast], cx);
                }
                return true;
            }
            if self.playlist_view.add_drawer_open {
                if key == "enter" {
                    self.playlist_view.add_drawer_open = false;
                    self.playlist_view.add_query.clear();
                    self.invalidate(Dirty::Pages, cx);
                }
                return true;
            }
        }
        if self.nav == ActiveNav::Settings
            && matches!(self.settings_tab, SettingsTab::AiEngine | SettingsTab::Library)
            && let Some(field) = self.ai_ui.active_field
        {
            if key == "enter" {
                match field {
                    AiInputField::ApiKey => self.save_ai_api_key(cx),
                    AiInputField::AcoustIdKey => self.save_library_secret(LibrarySecret::AcoustIdApp, cx),
                    AiInputField::AcoustIdUserKey => self.save_library_secret(LibrarySecret::AcoustIdUser, cx),
                    AiInputField::BackupGdriveClientId
                    | AiInputField::BackupS3Endpoint
                    | AiInputField::BackupS3Region
                    | AiInputField::BackupS3Bucket
                    | AiInputField::BackupS3AccessKey
                    | AiInputField::BackupS3SecretKey => {
                        self.ai_ui.active_field = None;
                        self.save_s3_backup_config(cx);
                    }
                    _ => {
                        self.flush_ai_config();
                        self.ai_ui.active_field = None;
                    }
                }
                self.invalidate_each(Dirty::settings(), cx);
            }
            return true;
        }
        self.handle_extra_view_text_field(ev, cx)
    }

    pub(super) fn submit_modal_input(&mut self, modal: ModalKind, cx: &mut Context<'_, Self>) {
        match modal {
            ModalKind::NewPlaylist(tid) => {
                let name = if self.input_text.trim().is_empty() {
                    crate::i18n::t(self.session.locale, DEFAULT_NEW_PLAYLIST_NAME).into()
                } else {
                    self.input_text.clone()
                };
                self.create_playlist(&name, tid);
            }
            ModalKind::NewTag => self.create_user_tag_from_draft(),
            ModalKind::Search => {
                let input = self.input_text.clone();
                self.run_slash_or_action(&input, cx);
            }
            _ => {}
        }
    }
}
