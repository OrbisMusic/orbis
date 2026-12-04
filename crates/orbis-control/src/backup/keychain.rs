//! Credential storage backed directly by macOS Security.framework FFI (never exposes secrets in process args).
#![allow(unsafe_code)]

const SERVICE: &str = "app.orbis.music.backup";

#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::{c_char, c_void};
    use std::ptr;

    const ERR_SEC_SUCCESS: i32 = 0;
    const ERR_SEC_DUPLICATE_ITEM: i32 = -25299;

    // SAFETY: declarations match Apple's Security.framework C headers.
    #[link(name = "Security", kind = "framework")]
    unsafe extern "C" {
        fn SecKeychainAddGenericPassword(
            keychain: *mut c_void,
            service_len: u32,
            service: *const c_char,
            account_len: u32,
            account: *const c_char,
            pass_len: u32,
            pass_data: *const c_void,
            item_ref: *mut *mut c_void,
        ) -> i32;
        fn SecKeychainFindGenericPassword(
            keychain_or_array: *mut c_void,
            service_len: u32,
            service: *const c_char,
            account_len: u32,
            account: *const c_char,
            pass_len: *mut u32,
            pass_data: *mut *mut c_void,
            item_ref: *mut *mut c_void,
        ) -> i32;
        fn SecKeychainItemDelete(item_ref: *mut c_void) -> i32;
        fn SecKeychainItemFreeContent(attr_list: *mut c_void, data: *mut c_void) -> i32;
    }

    // SAFETY: matches CoreFoundation's CFRelease signature.
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(cf: *mut c_void);
    }

    struct CfItem(*mut c_void);
    impl Drop for CfItem {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: `self.0` is an owned SecKeychainItemRef from FindGenericPassword.
                unsafe { CFRelease(self.0) };
                self.0 = ptr::null_mut();
            }
        }
    }

    struct SecContent(*mut c_void, usize);
    impl Drop for SecContent {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: wipes buffer then frees it via SecKeychainItemFreeContent.
                unsafe {
                    for b in std::slice::from_raw_parts_mut(self.0.cast::<u8>(), self.1) {
                        std::ptr::write_volatile(b, 0);
                    }
                    SecKeychainItemFreeContent(ptr::null_mut(), self.0);
                }
                self.0 = ptr::null_mut();
            }
        }
    }

    fn lens(account: &str, extra: usize) -> Result<(u32, u32, u32), String> {
        let s = u32::try_from(super::SERVICE.len()).map_err(|_| "keychain service too long".to_string())?;
        let a = u32::try_from(account.len()).map_err(|_| "keychain account too long".to_string())?;
        let e = u32::try_from(extra).map_err(|_| "keychain secret too long".to_string())?;
        Ok((s, a, e))
    }

    pub(super) fn set(account: &str, value: &str) -> Result<(), String> {
        let (svc, acct, pass) = (super::SERVICE.as_bytes(), account.as_bytes(), value.as_bytes());
        let (svc_len, acct_len, pass_len) = lens(account, pass.len())?;
        // SAFETY: slice pointers remain valid for their u32 lengths across the FFI call.
        let add = || unsafe {
            SecKeychainAddGenericPassword(
                ptr::null_mut(),
                svc_len,
                svc.as_ptr().cast(),
                acct_len,
                acct.as_ptr().cast(),
                pass_len,
                pass.as_ptr().cast(),
                ptr::null_mut(),
            )
        };
        let st = add();
        if st == ERR_SEC_SUCCESS {
            return Ok(());
        }
        if st == ERR_SEC_DUPLICATE_ITEM {
            delete(account)?;
            let st2 = add();
            if st2 == ERR_SEC_SUCCESS {
                return Ok(());
            }
            return Err(format!("keychain write failed: OSStatus {st2}"));
        }
        Err(format!("keychain write failed: OSStatus {st}"))
    }

    pub(super) fn get(account: &str) -> Option<String> {
        let (svc, acct) = (super::SERVICE.as_bytes(), account.as_bytes());
        let (svc_len, acct_len, _) = lens(account, 0).ok()?;
        let (mut len, mut data) = (0_u32, ptr::null_mut());
        // SAFETY: service/account pointers match lengths; out-params are stack locals.
        let st = unsafe {
            SecKeychainFindGenericPassword(ptr::null_mut(), svc_len, svc.as_ptr().cast(), acct_len, acct.as_ptr().cast(), &mut len, &mut data, ptr::null_mut())
        };
        if st != ERR_SEC_SUCCESS || data.is_null() {
            return None;
        }
        let _guard = SecContent(data, len as usize);
        // SAFETY: `data` points to `len` valid bytes while `_guard` is alive.
        let text = std::str::from_utf8(unsafe { std::slice::from_raw_parts(data.cast::<u8>(), len as usize) }).ok()?.trim().to_string();
        (!text.is_empty()).then_some(text)
    }

    pub(super) fn delete(account: &str) -> Result<(), String> {
        let (svc, acct) = (super::SERVICE.as_bytes(), account.as_bytes());
        let Ok((svc_len, acct_len, _)) = lens(account, 0) else { return Ok(()) };
        let mut item: *mut c_void = ptr::null_mut();
        // SAFETY: pointers match lengths; `item` receives owned keychain ref.
        let st = unsafe {
            SecKeychainFindGenericPassword(
                ptr::null_mut(),
                svc_len,
                svc.as_ptr().cast(),
                acct_len,
                acct.as_ptr().cast(),
                ptr::null_mut(),
                ptr::null_mut(),
                &mut item,
            )
        };
        if st == ERR_SEC_SUCCESS && !item.is_null() {
            let _guard = CfItem(item);
            // SAFETY: `item` is non-null and owned by `_guard`.
            let _ = unsafe { SecKeychainItemDelete(item) };
        }
        Ok(())
    }
}

pub fn set_secret(account: &str, value: &str) -> Result<(), String> {
    if value.is_empty() {
        return delete_secret(account);
    }
    #[cfg(target_os = "macos")]
    {
        mac::set(account, value)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (account, value);
        Err("Keychain storage is only supported on macOS".into())
    }
}

pub fn get_secret(account: &str) -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        mac::get(account)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = account;
        None
    }
}

pub fn delete_secret(account: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        mac::delete(account)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = account;
        Ok(())
    }
}
