// Calls Security.framework and CoreFoundation (Apple APIs) to keep API keys in the macOS Keychain.
#![allow(unsafe_code)]

use crate::Error;

const SERVICE_NAME: &str = "app.orbis.music.byok";

#[cfg(target_os = "macos")]
mod mac_sec;

/// Stores a Cloud BYOK API key via macOS Security.framework FFI.
/// On duplicate items, deletes and recreates rather than updating in place so pre-squatted ACLs are never inherited.
pub fn store_api_key(provider: &str, api_key: &str) -> crate::Result<()> {
    #[cfg(target_os = "macos")]
    {
        use std::ffi::{c_char, c_void};
        use std::ptr;
        let svc = SERVICE_NAME.as_bytes();
        let acct = provider.as_bytes();
        let pass = api_key.as_bytes();
        let svc_len = u32::try_from(svc.len()).map_err(|_| Error::KeychainFieldTooLong("service name"))?;
        let acct_len = u32::try_from(acct.len()).map_err(|_| Error::KeychainFieldTooLong("account name"))?;
        let pass_len = u32::try_from(pass.len()).map_err(|_| Error::KeychainFieldTooLong("API key"))?;

        // SAFETY: every pointer is valid for the u32 length passed beside it for this call; the item ref out-param is null.
        let add_once = || unsafe {
            mac_sec::SecKeychainAddGenericPassword(
                ptr::null_mut(),
                svc_len,
                svc.as_ptr().cast::<c_char>(),
                acct_len,
                acct.as_ptr().cast::<c_char>(),
                pass_len,
                pass.as_ptr().cast::<c_void>(),
                ptr::null_mut(),
            )
        };

        let status = add_once();
        if status == mac_sec::ERR_SEC_SUCCESS {
            return Ok(());
        }
        if status == mac_sec::ERR_SEC_DUPLICATE_ITEM {
            let mut item_ref: *mut c_void = ptr::null_mut();
            // SAFETY: name pointers are valid for their lengths; `item_ref` is a live out-param; password out-params are null.
            let find_st = unsafe {
                mac_sec::SecKeychainFindGenericPassword(
                    ptr::null_mut(),
                    svc_len,
                    svc.as_ptr().cast::<c_char>(),
                    acct_len,
                    acct.as_ptr().cast::<c_char>(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    &mut item_ref,
                )
            };
            if find_st != mac_sec::ERR_SEC_SUCCESS || item_ref.is_null() {
                return Err(Error::Keychain { op: "lookup for replace", status: find_st });
            }
            let _guard = mac_sec::CfItemGuard(item_ref);
            // SAFETY: `item_ref` is the non-null item just found, still owned by `_guard`.
            let del_st = unsafe { mac_sec::SecKeychainItemDelete(item_ref) };
            drop(_guard);
            if del_st != mac_sec::ERR_SEC_SUCCESS {
                return Err(Error::Keychain { op: "delete before replace", status: del_st });
            }
            let readd_st = add_once();
            if readd_st != mac_sec::ERR_SEC_SUCCESS {
                return Err(Error::Keychain { op: "store after delete", status: readd_st });
            }
            return Ok(());
        }
        Err(Error::Keychain { op: "store", status })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (provider, api_key);
        Err(Error::KeychainUnsupported)
    }
}

/// Retrieves a Cloud BYOK API key directly from macOS Keychain (no env override).
pub fn load_api_key_from_keychain(provider: &str) -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        use std::ffi::{c_char, c_void};
        use std::ptr;
        let svc = SERVICE_NAME.as_bytes();
        let acct = provider.as_bytes();
        let svc_len = u32::try_from(svc.len()).ok()?;
        let acct_len = u32::try_from(acct.len()).ok()?;
        let mut len: u32 = 0;
        let mut data: *mut c_void = ptr::null_mut();
        // SAFETY: name pointers are valid for their lengths; `len` and `data` are live out-params; the item ref is null.
        let st = unsafe {
            mac_sec::SecKeychainFindGenericPassword(
                ptr::null_mut(),
                svc_len,
                svc.as_ptr().cast::<c_char>(),
                acct_len,
                acct.as_ptr().cast::<c_char>(),
                &mut len,
                &mut data,
                ptr::null_mut(),
            )
        };
        if st != mac_sec::ERR_SEC_SUCCESS || data.is_null() {
            return None;
        }
        let _guard = mac_sec::SecContentGuard { ptr: data, len: len as usize };
        // SAFETY: `data` is valid for `len` bytes until `_guard` drops.
        let slice = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), len as usize) };
        let key = std::str::from_utf8(slice).ok()?.trim().to_string();
        if key.is_empty() { None } else { Some(key) }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = provider;
        None
    }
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

pub fn delete_api_key(provider: &str) -> bool {
    #[cfg(target_os = "macos")]
    {
        use std::ffi::{c_char, c_void};
        use std::ptr;
        let svc = SERVICE_NAME.as_bytes();
        let acct = provider.as_bytes();
        let (Ok(svc_len), Ok(acct_len)) = (u32::try_from(svc.len()), u32::try_from(acct.len())) else {
            return false;
        };
        let mut item_ref: *mut c_void = ptr::null_mut();
        // SAFETY: name pointers are valid for their lengths; `item_ref` is a live out-param; password out-params are null.
        let st = unsafe {
            mac_sec::SecKeychainFindGenericPassword(
                ptr::null_mut(),
                svc_len,
                svc.as_ptr().cast::<c_char>(),
                acct_len,
                acct.as_ptr().cast::<c_char>(),
                ptr::null_mut(),
                ptr::null_mut(),
                &mut item_ref,
            )
        };
        if st != mac_sec::ERR_SEC_SUCCESS || item_ref.is_null() {
            return false;
        }
        let _guard = mac_sec::CfItemGuard(item_ref);
        // SAFETY: `item_ref` is the non-null item just found, still owned by `_guard`.
        unsafe { mac_sec::SecKeychainItemDelete(item_ref) == mac_sec::ERR_SEC_SUCCESS }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = provider;
        false
    }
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
