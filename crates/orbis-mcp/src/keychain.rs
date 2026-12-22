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
/// Keychain account holding the user's optional Discogs personal access token.
pub const DISCOGS_ACCOUNT: &str = "discogs";

/// The AcoustID key to fingerprint with: Keychain first, then `ORBIS_ACOUSTID_KEY`; `None` means fingerprinting is off.
pub fn acoustid_key() -> Option<String> {
    acoustid_key_from(load_api_key_from_keychain(ACOUSTID_ACCOUNT), std::env::var("ORBIS_ACOUSTID_KEY").ok())
}

/// The Discogs Personal Access Token: Keychain first, then `ORBIS_DISCOGS_TOKEN`; `None` uses unauthenticated rate-limited queries.
pub fn discogs_token() -> Option<String> {
    acoustid_key_from(load_api_key_from_keychain(DISCOGS_ACCOUNT), std::env::var("ORBIS_DISCOGS_TOKEN").ok())
}

fn acoustid_key_from(keychain: Option<String>, env: Option<String>) -> Option<String> {
    [keychain, env].into_iter().flatten().map(|k| k.trim().to_string()).find(|k| !k.is_empty())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod acoustid_tests {
    #[test]
    fn acoustid_key_prefers_keychain_and_ignores_blank_values() {
        use super::acoustid_key_from as k;
        assert_eq!(k(None, Some("   ".into())), None, "a blank env var means off");
        assert_eq!(k(Some("kc".into()), Some("env".into())).as_deref(), Some("kc"));
        assert_eq!(k(Some(" ".into()), Some(" env ".into())).as_deref(), Some("env"));
        assert_eq!(k(None, None), None);
    }
}
