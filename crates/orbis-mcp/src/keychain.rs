//! The user's own API keys, kept in the macOS Keychain.

use orbis_control::secrets;

const SERVICE_NAME: &str = "app.orbis.music.byok";

pub fn store_api_key(provider: &str, api_key: &str) -> crate::Result<()> {
    Ok(secrets::set_secret(SERVICE_NAME, provider, api_key)?)
}

/// Reads an API key from the Keychain only (no env override).
pub fn load_api_key_from_keychain(provider: &str) -> Option<String> {
    secrets::get_secret(SERVICE_NAME, provider)
}

/// Whether a key was there and is gone now.
pub fn delete_api_key(provider: &str) -> bool {
    secrets::delete_secret(SERVICE_NAME, provider).unwrap_or(false)
}

/// Keychain account holding the user's AcoustID application key.
pub const ACOUSTID_ACCOUNT: &str = "acoustid";
/// Keychain account holding the user's own AcoustID key, which lookups need from 2027-01-01.
pub const ACOUSTID_USER_ACCOUNT: &str = "acoustid-user";
/// Keychain account holding the user's optional Discogs personal access token.
pub const DISCOGS_ACCOUNT: &str = "discogs";

/// What an AcoustID lookup needs: which application asks, and for whom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcoustIdKeys {
    pub app: String,
    pub user: String,
}

/// The AcoustID application key: Keychain first, then `ORBIS_ACOUSTID_KEY`.
pub fn acoustid_app_key() -> Option<String> {
    first_key(load_api_key_from_keychain(ACOUSTID_ACCOUNT), std::env::var("ORBIS_ACOUSTID_KEY").ok())
}

/// The AcoustID user key: Keychain first, then `ORBIS_ACOUSTID_USER_KEY`.
pub fn acoustid_user_key() -> Option<String> {
    first_key(load_api_key_from_keychain(ACOUSTID_USER_ACCOUNT), std::env::var("ORBIS_ACOUSTID_USER_KEY").ok())
}

/// Both AcoustID keys; `None` (one is missing) means fingerprinting is off.
pub fn acoustid_keys() -> Option<AcoustIdKeys> {
    key_pair(acoustid_app_key(), acoustid_user_key())
}

fn key_pair(app: Option<String>, user: Option<String>) -> Option<AcoustIdKeys> {
    Some(AcoustIdKeys { app: app?, user: user? })
}

/// The Discogs Personal Access Token: Keychain first, then `ORBIS_DISCOGS_TOKEN`; `None` uses unauthenticated rate-limited queries.
pub fn discogs_token() -> Option<String> {
    first_key(load_api_key_from_keychain(DISCOGS_ACCOUNT), std::env::var("ORBIS_DISCOGS_TOKEN").ok())
}

fn first_key(keychain: Option<String>, env: Option<String>) -> Option<String> {
    [keychain, env].into_iter().flatten().map(|k| k.trim().to_string()).find(|k| !k.is_empty())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod acoustid_tests {
    #[test]
    fn a_key_prefers_keychain_and_ignores_blank_values() {
        use super::first_key as k;
        assert_eq!(k(None, Some("   ".into())), None, "a blank env var means off");
        assert_eq!(k(Some("kc".into()), Some("env".into())).as_deref(), Some("kc"));
        assert_eq!(k(Some(" ".into()), Some(" env ".into())).as_deref(), Some("env"));
        assert_eq!(k(None, None), None);
    }

    #[test]
    fn both_acoustid_keys_are_needed() {
        use super::{AcoustIdKeys, key_pair};
        let (app, user) = (Some("a".to_string()), Some("u".to_string()));
        assert_eq!(key_pair(app.clone(), None), None);
        assert_eq!(key_pair(None, user.clone()), None);
        assert_eq!(key_pair(app, user), Some(AcoustIdKeys { app: "a".into(), user: "u".into() }));
    }
}
