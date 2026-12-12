use super::OrbisApp;
use crate::i18n::{t, tf};
use crate::remote_bridge::{RemoteBridge, RemoteConnectSession};
use crate::toast::{ToastKind, ToastQueue};
use anyhow::Context as _;
use orbis_control::LocalCatalog;
use orbis_types::catalog_keys::Renames;
use orbis_types::{Mix, PersistedSession, UserProfile};

/// The startup steps that can fail (opening the db, starting the core), run before the window opens so a failure
/// stops the launch with an error instead of a panic inside the window builder.
pub(crate) struct Boot {
    pub(super) toasts: ToastQueue,
    /// This Mac's catalog: the core's (local), or read and written here while the core is remote.
    pub(super) catalog: LocalCatalog,
    /// Deck presets (`EngineUiState::init`).
    pub(super) decks_dir: std::path::PathBuf,
    pub(super) mixes: Vec<Mix>,
    /// The keys each write that changed what the library shows moved (see `LocalCatalog::watch_display`).
    pub(super) mirrored: async_channel::Receiver<Renames>,
    pub(super) session: PersistedSession,
    pub(super) user_profile: UserProfile,
    pub(super) is_remote: bool,
    pub(super) remote_bridge: RemoteBridge,
}

impl OrbisApp {
    pub(crate) fn boot(remote_session: Option<RemoteConnectSession>) -> anyhow::Result<Boot> {
        let mut toasts = ToastQueue::new();
        // The writer opens (and creates) the database before anything reads it.
        let (catalog, db_fallback) = LocalCatalog::open_default().context("the fallback sqlite database could not be opened")?;
        let (seed, mixes) = catalog.seed();
        // The writer computes what the library shows with each write; the launch pass catches up on volumes and old rows.
        let mirrored = catalog.watch_display(!db_fallback);
        let ids: Vec<String> = seed.iter().map(|t| t.id.clone()).collect();
        let session = catalog.session(&ids).context("the saved session could not be read")?;
        let user_profile = catalog.user_profile();
        if db_fallback {
            toasts.push(ToastKind::Error, t(session.locale, "toast.db_fallback"));
        }
        crate::theme::sync_native_appearance(session.color_mode);

        let is_remote = remote_session.is_some();
        let remote_bridge = match remote_session {
            Some(mut sess) => {
                toasts.push(ToastKind::Blank, tf(session.locale, "toast.remote_connected", &[("endpoint", &sess.endpoint)]));
                // The remote core serves no catalog reads and owns its own Mac's database: read and write this one.
                sess.handle = catalog.attach(sess.handle, true);
                RemoteBridge::from_remote(sess)
            }
            None => {
                // The seed only fills an empty catalog; the core reads everything else from it.
                let core = catalog.start_core(seed).context("the playback core could not start")?;
                RemoteBridge::local(core)
            }
        };
        let decks_dir = orbis_types::OrbisPaths::current().decks;
        Ok(Boot { toasts, catalog, decks_dir, mixes, mirrored, session, user_profile, is_remote, remote_bridge })
    }
}
