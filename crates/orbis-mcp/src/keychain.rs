const SERVICE_NAME: &str = "app.orbis.music.byok";

#[cfg(target_os = "macos")]
mod mac_sec {
    use std::ffi::{c_char, c_void};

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

        pub fn SecKeychainItemModifyAttributesAndData(
            item_ref: *mut c_void,
            attr_list: *const c_void,
            length: u32,
            data: *const c_void,
        ) -> i32;

        pub fn SecKeychainItemDelete(item_ref: *mut c_void) -> i32;

        pub fn SecKeychainItemFreeContent(attr_list: *mut c_void, data: *mut c_void) -> i32;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        pub fn CFRelease(cf: *mut c_void);
    }
}

/// Stores a Cloud BYOK API key directly via macOS Security.framework FFI
/// (never passed through CLI argv or plaintext files).
pub fn store_api_key(provider: &str, api_key: &str) -> anyhow::Result<()> {
    #[cfg(target_os = "macos")]
    {
        use std::ffi::{c_char, c_void};
        use std::ptr;
        let svc = SERVICE_NAME.as_bytes();
        let acct = provider.as_bytes();
        let pass = api_key.as_bytes();
        let status = unsafe {
            mac_sec::SecKeychainAddGenericPassword(
                ptr::null_mut(),
                svc.len() as u32,
                svc.as_ptr() as *const c_char,
                acct.len() as u32,
                acct.as_ptr() as *const c_char,
                pass.len() as u32,
                pass.as_ptr() as *const c_void,
                ptr::null_mut(),
            )
        };
        if status == mac_sec::ERR_SEC_SUCCESS {
            return Ok(());
        }
        if status == mac_sec::ERR_SEC_DUPLICATE_ITEM {
            let mut item_ref: *mut c_void = ptr::null_mut();
            let find_st = unsafe {
                mac_sec::SecKeychainFindGenericPassword(
                    ptr::null_mut(),
                    svc.len() as u32,
                    svc.as_ptr() as *const c_char,
                    acct.len() as u32,
                    acct.as_ptr() as *const c_char,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    &mut item_ref,
                )
            };
            if find_st != mac_sec::ERR_SEC_SUCCESS || item_ref.is_null() {
                anyhow::bail!("macOS Keychain lookup for update failed (OSStatus {find_st})");
            }
            let mod_st = unsafe {
                let st = mac_sec::SecKeychainItemModifyAttributesAndData(
                    item_ref,
                    ptr::null(),
                    pass.len() as u32,
                    pass.as_ptr() as *const c_void,
                );
                mac_sec::CFRelease(item_ref);
                st
            };
            if mod_st != mac_sec::ERR_SEC_SUCCESS {
                anyhow::bail!("macOS Keychain update failed (OSStatus {mod_st})");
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
        let mut len: u32 = 0;
        let mut data: *mut c_void = ptr::null_mut();
        let st = unsafe {
            mac_sec::SecKeychainFindGenericPassword(
                ptr::null_mut(),
                svc.len() as u32,
                svc.as_ptr() as *const c_char,
                acct.len() as u32,
                acct.as_ptr() as *const c_char,
                &mut len,
                &mut data,
                ptr::null_mut(),
            )
        };
        if st != mac_sec::ERR_SEC_SUCCESS || data.is_null() {
            return None;
        }
        let key = unsafe {
            let slice = std::slice::from_raw_parts(data as *const u8, len as usize);
            let s = String::from_utf8_lossy(slice).trim().to_string();
            mac_sec::SecKeychainItemFreeContent(ptr::null_mut(), data);
            s
        };
        if key.is_empty() { None } else { Some(key) }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = provider;
        None
    }
}

/// Retrieves a Cloud BYOK API key from macOS Keychain (or `ORBIS_AI_API_KEY` env override for headless tests).
pub fn load_api_key(provider: &str) -> Option<String> {
    if let Ok(env_key) = std::env::var("ORBIS_AI_API_KEY")
        && !env_key.trim().is_empty()
    {
        return Some(env_key.trim().to_string());
    }
    load_api_key_from_keychain(provider)
}

pub fn delete_api_key(provider: &str) -> bool {
    #[cfg(target_os = "macos")]
    {
        use std::ffi::{c_char, c_void};
        use std::ptr;
        let svc = SERVICE_NAME.as_bytes();
        let acct = provider.as_bytes();
        let mut item_ref: *mut c_void = ptr::null_mut();
        let st = unsafe {
            mac_sec::SecKeychainFindGenericPassword(
                ptr::null_mut(),
                svc.len() as u32,
                svc.as_ptr() as *const c_char,
                acct.len() as u32,
                acct.as_ptr() as *const c_char,
                ptr::null_mut(),
                ptr::null_mut(),
                &mut item_ref,
            )
        };
        if st != mac_sec::ERR_SEC_SUCCESS || item_ref.is_null() {
            return false;
        }
        unsafe {
            let del_st = mac_sec::SecKeychainItemDelete(item_ref);
            mac_sec::CFRelease(item_ref);
            del_st == mac_sec::ERR_SEC_SUCCESS
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = provider;
        false
    }
}
