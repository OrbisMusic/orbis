mod actions;

use super::ai_model_state::AiModelMenuState;
use orbis_mcp::ai_engine::{ActiveBackend, ApiKeySource, DetectedCli, resolve_active_backend};
use orbis_mcp::keychain;
use orbis_types::{AiApiProvider, AiCliKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiInputField {
    ApiKey,
    Endpoint,
    Model,
    /// AcoustID application key (Settings › Library); saved to the Keychain, never to the session.
    AcoustIdKey,
    /// The user's own AcoustID key (Settings › Library); lookups need it beside the application key.
    AcoustIdUserKey,
    /// Optional Discogs Personal Access Token (Settings › Library); saved to Keychain.
    DiscogsToken,
    BackupGdriveClientId,
    BackupS3Endpoint,
    BackupS3Region,
    BackupS3Bucket,
    BackupS3AccessKey,
    BackupS3SecretKey,
}

/// A key typed in Settings › Library and kept in the Keychain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibrarySecret {
    AcoustIdApp,
    AcoustIdUser,
    Discogs,
}

/// The texts of a secret's row; `LibrarySecret::text` gives their i18n keys.
#[derive(Debug, Clone, Copy)]
pub enum SecretText {
    Placeholder,
    SavedPlaceholder,
    Saved,
    Cleared,
}

impl LibrarySecret {
    pub const ALL: [Self; 3] = [Self::AcoustIdApp, Self::AcoustIdUser, Self::Discogs];

    pub fn field(self) -> AiInputField {
        match self {
            Self::AcoustIdApp => AiInputField::AcoustIdKey,
            Self::AcoustIdUser => AiInputField::AcoustIdUserKey,
            Self::Discogs => AiInputField::DiscogsToken,
        }
    }

    pub fn account(self) -> &'static str {
        match self {
            Self::AcoustIdApp => keychain::ACOUSTID_ACCOUNT,
            Self::AcoustIdUser => keychain::ACOUSTID_USER_ACCOUNT,
            Self::Discogs => keychain::DISCOGS_ACCOUNT,
        }
    }

    /// Whether the Keychain or the environment holds it; blocks on the Keychain, so never on the UI thread.
    pub fn is_stored(self) -> bool {
        match self {
            Self::AcoustIdApp => keychain::acoustid_app_key().is_some(),
            Self::AcoustIdUser => keychain::acoustid_user_key().is_some(),
            Self::Discogs => keychain::discogs_token().is_some(),
        }
    }

    pub fn text(self, which: SecretText) -> &'static str {
        use SecretText::{Cleared, Placeholder, Saved, SavedPlaceholder};
        match (self, which) {
            (Self::AcoustIdApp, Placeholder) => "settings.acoustid_placeholder",
            (Self::AcoustIdApp | Self::AcoustIdUser, SavedPlaceholder) => "settings.acoustid_saved_placeholder",
            (Self::AcoustIdApp | Self::AcoustIdUser, Saved) => "settings.acoustid_saved",
            (Self::AcoustIdApp | Self::AcoustIdUser, Cleared) => "settings.acoustid_cleared",
            (Self::AcoustIdUser, Placeholder) => "settings.acoustid_user_placeholder",
            (Self::Discogs, Placeholder) => "settings.discogs_placeholder",
            (Self::Discogs, SavedPlaceholder) => "settings.discogs_saved_placeholder",
            (Self::Discogs, Saved) => "settings.discogs_saved",
            (Self::Discogs, Cleared) => "settings.discogs_cleared",
        }
    }
}

pub struct AiEngineUiState {
    pub clis: Vec<DetectedCli>,
    pub api_keys: Vec<(AiApiProvider, ApiKeySource)>,
    pub scanning: bool,
    pub scanned_once: bool,
    pub testing: bool,
    pub last_test: Option<Result<String, String>>,
    pub active_field: Option<AiInputField>,
    pub key_draft: String,
    pub acoustid_draft: String,
    /// Whether an AcoustID key is stored (Keychain or env), refreshed with the engine scan.
    pub acoustid_saved: bool,
    pub acoustid_user_draft: String,
    pub acoustid_user_saved: bool,
    pub discogs_draft: String,
    pub discogs_saved: bool,
    pub key_epoch: u64,
    pub config_dirty: bool,
    pub model_menu: AiModelMenuState,
}

impl Default for AiEngineUiState {
    fn default() -> Self {
        Self {
            clis: AiCliKind::ALL.into_iter().map(|kind| DetectedCli { kind, installed: false, binary_path: None, version: None }).collect(),
            api_keys: AiApiProvider::ALL.into_iter().map(|p| (p, ApiKeySource::Missing)).collect(),
            scanning: false,
            scanned_once: false,
            testing: false,
            last_test: None,
            active_field: None,
            key_draft: String::new(),
            acoustid_draft: String::new(),
            acoustid_saved: false,
            acoustid_user_draft: String::new(),
            acoustid_user_saved: false,
            discogs_draft: String::new(),
            discogs_saved: false,
            key_epoch: 0,
            config_dirty: false,
            model_menu: AiModelMenuState::default(),
        }
    }
}

impl AiEngineUiState {
    pub fn secret_saved_mut(&mut self, secret: LibrarySecret) -> &mut bool {
        match secret {
            LibrarySecret::AcoustIdApp => &mut self.acoustid_saved,
            LibrarySecret::AcoustIdUser => &mut self.acoustid_user_saved,
            LibrarySecret::Discogs => &mut self.discogs_saved,
        }
    }

    pub fn key_source(&self, provider: AiApiProvider) -> &ApiKeySource {
        self.api_keys.iter().find(|(p, _)| *p == provider).map(|(_, s)| s).unwrap_or(&ApiKeySource::Missing)
    }

    pub fn set_key_source(&mut self, provider: AiApiProvider, src: ApiKeySource) {
        if let Some(entry) = self.api_keys.iter_mut().find(|(p, _)| *p == provider) {
            entry.1 = src;
        } else {
            self.api_keys.push((provider, src));
        }
    }

    pub fn active_backend(&self, cfg: &orbis_types::AiEngineConfig) -> ActiveBackend {
        let has_key = self.key_source(cfg.api_provider).is_configured();
        resolve_active_backend(cfg, &self.clis, has_key)
    }
}
