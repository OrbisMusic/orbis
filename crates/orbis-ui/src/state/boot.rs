use super::OrbisApp;
use crate::display_mirror::DisplayMirror;
use crate::i18n::{t, tf};
use crate::metadata_actions::Renames;
use crate::remote_bridge::{RemoteBridge, RemoteConnectSession};
use crate::toast::{ToastKind, ToastQueue};
use anyhow::Context as _;
use orbis_control::OrbisCore;
use orbis_control::db::{OrbisDb, OrbisStore};
use orbis_types::{Mix, PersistedSession};
use std::sync::Arc;

/// The startup steps that can fail (opening the db, starting the core), run before the window opens so a failure
/// stops the launch with an error instead of a panic inside the window builder.
pub(crate) struct Boot {
    pub(super) toasts: ToastQueue,
    /// The process's one writer: the core's (local) or this Mac's own while the core is remote.
    pub(super) db: OrbisDb,
    pub(super) store: OrbisStore,
    /// Deck presets (`EngineUiState::init`).
    pub(super) decks_dir: std::path::PathBuf,
    pub(super) mixes: Vec<Mix>,
    pub(super) album_dates: Arc<crate::album_logic::AlbumDates>,
    /// The display mirror's worker (`None` on the throwaway fallback db) and the keys each of its passes moved.
    pub(super) display_sync: Option<DisplayMirror>,
    pub(super) mirrored: async_channel::Receiver<Renames>,
    pub(super) session: PersistedSession,
    pub(super) is_remote: bool,
    pub(super) remote_bridge: RemoteBridge,
}

impl OrbisApp {
    pub(crate) fn boot(remote_session: Option<RemoteConnectSession>) -> anyhow::Result<Boot> {
        let mut toasts = ToastQueue::new();
        let mut db_fallback = false;
        // The writer opens (and creates) the database before anything reads it.
        let open = |path: &std::path::Path| -> orbis_control::db::Result<(OrbisDb, OrbisStore)> {
            let db = OrbisDb::open(path)?;
            Ok((db, OrbisStore::open(path, OrbisStore::app_support_dir())?))
        };
        let (db, store) = match open(OrbisStore::default_path().as_path()) {
            Ok(opened) => opened,
            Err(_) => {
                db_fallback = true;
                let fallback = std::env::temp_dir().join(format!("orbis-fallback-{}.sqlite", std::process::id()));
                open(fallback.as_path()).context("the fallback sqlite database could not be opened")?
            }
        };
        // The demo seed only: the library itself stays in the catalog, read a page at a time.
        let (seed, mixes) = store.load_seed();
        let album_dates = Arc::new(store.track_added_and_year());
        // The catalog's display mirror is written off the UI thread; the window asks for its first pass.
        let (mirrored_tx, mirrored) = async_channel::unbounded();
        let display_sync = (!db_fallback).then(|| crate::display_mirror::spawn(db.clone(), mirrored_tx));
        let ids: Vec<String> = seed.iter().map(|t| t.id.clone()).collect();
        let session = store.load_session(&ids);
        orbis_control::db::separators::set_extra_separators(&session.extra_separators);
        if db_fallback {
            toasts.push(ToastKind::Error, t(session.locale, "toast.db_fallback"));
        }
        crate::theme::sync_native_appearance(session.color_mode);

        let is_remote = remote_session.is_some();
        let remote_bridge = match remote_session {
            Some(sess) => {
                toasts.push(ToastKind::Blank, tf(session.locale, "toast.remote_connected", &[("endpoint", &sess.endpoint)]));
                RemoteBridge::from_remote(sess)
            }
            None => {
                // The seed only fills an empty catalog; the core reads everything else from it.
                let core = OrbisCore::start(&OrbisStore::app_support_dir(), db.clone(), seed).context("the playback core could not start")?;
                RemoteBridge::local(core)
            }
        };
        let decks_dir = OrbisStore::app_support_dir().join("decks");
        Ok(Boot { toasts, db, store, decks_dir, mixes, album_dates, display_sync, mirrored, session, is_remote, remote_bridge })
    }
}
