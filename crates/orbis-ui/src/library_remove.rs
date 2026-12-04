// Moves files to the Trash through NSFileManager (objc).
#![allow(unsafe_code)]
use crate::i18n::{t, tf};
use crate::library_view::{album_tracks_query, read_query_tracks};
use crate::region_views::Dirty;
use crate::state::OrbisApp;
use gpui::Context;
use orbis_types::{ListenLaterKind, OrbisCommand, OrbisResponse};
use std::collections::HashSet;
use std::path::Path;

impl OrbisApp {
    /// Drops tracks from the library; `delete_files` also moves their files to the Trash.
    /// Library-only removals are remembered so the next folder scan does not re-import them.
    pub fn remove_library_tracks(&mut self, ids: Vec<String>, delete_files: bool) {
        let loc = self.session.locale;
        // Files and the DB live on the host Mac; a remote client cannot touch them.
        if self.remote_bridge.is_remote_client() {
            self.toast_error(t(loc, "library.remove_remote"));
            return;
        }
        if !delete_files {
            self.remove_tracks_from_catalog(ids, false);
            return;
        }
        // The files' paths come from the catalog; trashing runs off the UI thread so large NAS deletions never stall frames.
        let queries = self.queries.clone();
        let read = async move {
            let rows = queries.ask(|r| orbis_types::QueryRequest::Rows(ids.clone(), r)).await;
            let paths: std::collections::HashMap<String, std::path::PathBuf> = rows.unwrap_or_default().into_iter().map(|t| (t.id, t.audio_path)).collect();
            let total = ids.len();
            let (tx, rx) = async_channel::bounded(1);
            if std::thread::Builder::new()
                .name("orbis-trash".into())
                .spawn(move || {
                    let mut failed = 0_usize;
                    let kept: Vec<String> = ids
                        .into_iter()
                        .filter(|id| {
                            let ok = paths.get(id).is_some_and(|p| trash_if_present(p));
                            failed += usize::from(!ok);
                            ok
                        })
                        .collect();
                    let _ = tx.try_send((kept, failed));
                })
                .is_err()
            {
                return (Vec::new(), total);
            }
            rx.recv().await.unwrap_or((Vec::new(), total))
        };
        self.audio.when(read, |app, (ids, failed), _| {
            if failed > 0 {
                app.toast_error(tf(app.session.locale, "library.toast_delete_failed", &[("n", &failed.to_string())]));
            }
            app.remove_tracks_from_catalog(ids, true);
        });
    }

    fn remove_tracks_from_catalog(&mut self, ids: Vec<String>, delete_files: bool) {
        if ids.is_empty() {
            return;
        }
        self.audio.request(OrbisCommand::RemoveTracks { track_ids: ids.clone() }, move |app, resp, cx| {
            if let OrbisResponse::Error { message, .. } = resp {
                app.toast_error(message);
                return;
            }
            app.forget_removed_tracks(&ids, delete_files, cx);
            // Library, likes, playlists and Listen Later all lose the tracks.
            app.invalidate(Dirty::All, cx);
        });
    }

    /// The UI side of a removal the core accepted: library, queue, likes, playlists, Listen Later.
    fn forget_removed_tracks(&mut self, ids: &[String], delete_files: bool, cx: &mut Context<'_, Self>) {
        let loc = self.session.locale;
        let gone: HashSet<&str> = ids.iter().map(String::as_str).collect();
        let is_gone = |id: &String| gone.contains(id.as_str());

        let queries = self.queries.clone();
        self.audio.when(async move { queries.ask(orbis_types::QueryRequest::ClassicalGraph).await }, |app, graph, cx| {
            if let Some(graph) = graph {
                app.classical_graph = graph;
                app.invalidate(Dirty::Library, cx);
            }
        });
        self.engine_ui.ipc_cache.borrow_mut().clear();

        let cur_gone = self.queue.current.as_ref().is_some_and(is_gone);
        let was_playing = self.is_playing();
        self.queue_cmd(OrbisCommand::QueueEdit { edit: orbis_types::QueueEdit::RemoveIds { ids: ids.to_vec() } }, move |app| {
            if cur_gone && !app.queue.is_empty() {
                app.load_current(was_playing, 0.0);
            } else if app.queue.is_empty() {
                app.session.elapsed = 0.0;
                app.mark_persist_dirty();
            }
        });
        let s = &mut self.session;
        s.liked.retain(|id| !is_gone(id));
        self.liked_rev = self.liked_rev.wrapping_add(1);
        for pl in &mut s.playlists {
            pl.songs.retain(|id| !is_gone(id));
        }
        s.listen_later.retain(|it| !(it.kind == ListenLaterKind::Track && is_gone(&it.key)));
        if !delete_files {
            s.removed_tracks.extend(ids.iter().cloned());
        }

        // The open album page closes once the catalog has no track of it.
        if let Some(key) = self.selected_album.clone() {
            let queries = self.queries.clone();
            cx.spawn(async move |this, cx| {
                if read_query_tracks(&queries, album_tracks_query(&key), 1).await.is_some_and(|rows| rows.is_empty()) {
                    let _ = this.update(cx, |app, cx| {
                        if app.selected_album.as_ref() == Some(&key) {
                            app.selected_album = None;
                            app.invalidate(Dirty::All, cx);
                        }
                    });
                }
            })
            .detach();
        }
        self.persist();
        self.toast_success(tf(loc, "library.toast_removed", &[("n", &ids.len().to_string())]));
    }
}

/// Moves a file to the Trash; a file that cannot be trashed stays on disk and counts as failed.
/// A file that is already gone counts as removed, unless its folder is missing too (unmounted volume).
fn trash_if_present(path: &Path) -> bool {
    trash(path) || (!path.exists() && path.parent().is_some_and(Path::exists))
}

#[cfg(target_os = "macos")]
#[allow(deprecated, unexpected_cfgs)]
fn trash(path: &Path) -> bool {
    use cocoa::base::{BOOL, NO, id, nil};
    use objc::{class, msg_send, rc::autoreleasepool, sel, sel_impl};
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let Ok(cstr) = CString::new(path.as_os_str().as_bytes()) else { return false };
    autoreleasepool(|| {
        // SAFETY: `cstr` is a valid NUL-terminated POSIX path; Foundation messages use valid class/instance receivers.
        unsafe {
            let fm: id = msg_send![class!(NSFileManager), defaultManager];
            let url: id = msg_send![class!(NSURL), fileURLWithFileSystemRepresentation: cstr.as_ptr() isDirectory: NO relativeToURL: nil];
            if url == nil {
                return false;
            }
            let ok: BOOL = msg_send![fm, trashItemAtURL: url resultingItemURL: nil error: nil];
            ok != NO
        }
    })
}

#[cfg(not(target_os = "macos"))]
fn trash(_path: &Path) -> bool {
    false
}
