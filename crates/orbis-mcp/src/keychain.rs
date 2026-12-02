const SERVICE_NAME: &str = "app.orbis.music.byok";

#[cfg(target_os = "macos")]
mod mac_sec {
    use std::ffi::{c_char, c_void};
    use std::ptr;

    pub const ERR_SEC_SUCCESS: i32 = 0;
    pub const ERR_SEC_DUPLICATE_ITEM: i32 = -25299;

    #[link(name = "Security", kind = "framework")]
    unsafe extern "C" {
        pub fn SecKeychainAddGenericPassword(
            keychain: *mut c_void,
            service_name_len: u32,
            service_name: *const c_char,
            account_name_len: u32,
            account_name: *const c_char,
            password_len: u32,
            password_data: *const c_void,
            item_ref: *mut *mut c_void,
        ) -> i32;

        pub fn SecKeychainFindGenericPassword(
            keychain_or_array: *mut c_void,
            service_name_len: u32,
            service_name: *const c_char,
            account_name_len: u32,
            account_name: *const c_char,
            password_len: *mut u32,
            password_data: *mut *mut c_void,
            item_ref: *mut *mut c_void,
        ) -> i32;

        pub fn SecKeychainItemDelete(item_ref: *mut c_void) -> i32;
        pub fn SecKeychainItemFreeContent(attr_list: *mut c_void, data: *mut c_void) -> i32;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        pub fn CFRelease(cf: *mut c_void);
    }

    pub struct CfItemGuard(pub *mut c_void);
    impl Drop for CfItemGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: `self.0` is an owned CF/SecKeychainItemRef from a Create/Copy/Find API.
                unsafe {
                    CFRelease(self.0);
                }
                self.0 = ptr::null_mut();
            }
        }
    }

    pub struct SecContentGuard {
        pub ptr: *mut c_void,
        pub len: usize,
    }
    impl Drop for SecContentGuard {
        fn drop(&mut self) {
            if !self.ptr.is_null() {
                // SAFETY: Wipe secret bytes before releasing Security.framework buffer.
                unsafe {
                    let bytes = std::slice::from_raw_parts_mut(self.ptr.cast::<u8>(), self.len);
                    for b in bytes {
                        std::ptr::write_volatile(b, 0);
                    }
                    SecKeychainItemFreeContent(ptr::null_mut(), self.ptr);
                }
                self.ptr = ptr::null_mut();
            }
        }
    }
}

/// Stores a Cloud BYOK API key via macOS Security.framework FFI.
/// On duplicate items, deletes and recreates rather than updating in place so pre-squatted ACLs are never inherited.
pub fn store_api_key(provider: &str, api_key: &str) -> anyhow::Result<()> {
    #[cfg(target_os = "macos")]
    {
        use std::ffi::{c_char, c_void};
        use std::ptr;
        let svc = SERVICE_NAME.as_bytes();
        let acct = provider.as_bytes();
        let pass = api_key.as_bytes();
        let svc_len = u32::try_from(svc.len()).map_err(|_| anyhow::anyhow!("service name too long"))?;
        let acct_len = u32::try_from(acct.len()).map_err(|_| anyhow::anyhow!("account name too long"))?;
        let pass_len = u32::try_from(pass.len()).map_err(|_| anyhow::anyhow!("API key too long"))?;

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
                anyhow::bail!("macOS Keychain lookup for replace failed (OSStatus {find_st})");
            }
            let _guard = mac_sec::CfItemGuard(item_ref);
            let del_st = unsafe { mac_sec::SecKeychainItemDelete(item_ref) };
            drop(_guard);
            if del_st != mac_sec::ERR_SEC_SUCCESS {
                anyhow::bail!("macOS Keychain delete before replace failed (OSStatus {del_st})");
            }
            let readd_st = add_once();
            if readd_st != mac_sec::ERR_SEC_SUCCESS {
                anyhow::bail!("macOS Keychain store after delete failed (OSStatus {readd_st})");
            }
            return Ok(());
        }
        anyhow::bail!("macOS Keychain store failed (OSStatus {status})")
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (provider, api_key);
        anyhow::bail!("Keychain storage is only supported on macOS")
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

/// The AcoustID key to fingerprint with: Keychain first, then `ORBIS_ACOUSTID_KEY`; `None` means fingerprinting is off.
pub fn acoustid_key() -> Option<String> {
    acoustid_key_from(load_api_key_from_keychain(ACOUSTID_ACCOUNT), std::env::var("ORBIS_ACOUSTID_KEY").ok())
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
        unsafe { mac_sec::SecKeychainItemDelete(item_ref) == mac_sec::ERR_SEC_SUCCESS }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = provider;
        false
    }
}

#[cfg(test)]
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
