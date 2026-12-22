//! Secrets kept in the macOS Keychain through Security.framework (never in process args), and how they are compared.
#![allow(unsafe_code)]

use crate::{Error, Result};
use std::ffi::{c_char, c_void};
use std::ptr;

const SUCCESS: i32 = 0;
const DUPLICATE_ITEM: i32 = -25299;
const ITEM_NOT_FOUND: i32 = -25300;

// SAFETY: these declarations match the Security.framework C signatures.
#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    fn SecKeychainAddGenericPassword(
        keychain: *mut c_void,
        service_len: u32,
        service: *const c_char,
        account_len: u32,
        account: *const c_char,
        password_len: u32,
        password: *const c_void,
        item_ref: *mut *mut c_void,
    ) -> i32;
    fn SecKeychainFindGenericPassword(
        keychain_or_array: *mut c_void,
        service_len: u32,
        service: *const c_char,
        account_len: u32,
        account: *const c_char,
        password_len: *mut u32,
        password: *mut *mut c_void,
        item_ref: *mut *mut c_void,
    ) -> i32;
    fn SecKeychainItemDelete(item_ref: *mut c_void) -> i32;
    fn SecKeychainItemFreeContent(attr_list: *mut c_void, data: *mut c_void) -> i32;
}

// SAFETY: this declaration matches the CoreFoundation C signature.
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(cf: *mut c_void);
}

/// A found Keychain item, released on drop; never null.
struct Item(*mut c_void);
impl Drop for Item {
    fn drop(&mut self) {
        // SAFETY: `self.0` is the non-null item reference SecKeychainFindGenericPassword handed over.
        unsafe { CFRelease(self.0) };
    }
}

/// Password bytes from the Keychain, wiped and freed on drop; never null.
struct Content(*mut c_void, usize);
impl Drop for Content {
    fn drop(&mut self) {
        // SAFETY: `self.0` is the non-null buffer of `self.1` bytes from SecKeychainFindGenericPassword, freed only here.
        unsafe {
            for b in std::slice::from_raw_parts_mut(self.0.cast::<u8>(), self.1) {
                ptr::write_volatile(b, 0);
            }
            SecKeychainItemFreeContent(ptr::null_mut(), self.0);
        }
    }
}

fn len(field: &'static str, s: &str) -> Result<u32> {
    u32::try_from(s.len()).map_err(|_| Error::KeychainFieldTooLong(field))
}

/// Stores `value` for `account`. An item already there is deleted and made again instead of updated in place, so access
/// rights another app put on it are never inherited.
pub fn set_secret(service: &str, account: &str, value: &str) -> Result<()> {
    let (svc_len, acct_len, value_len) = (len("service name", service)?, len("account name", account)?, len("API key", value)?);
    // SAFETY: every pointer is valid for the length passed beside it for this call; the item ref out-param is null.
    let add = || unsafe {
        SecKeychainAddGenericPassword(
            ptr::null_mut(),
            svc_len,
            service.as_ptr().cast(),
            acct_len,
            account.as_ptr().cast(),
            value_len,
            value.as_ptr().cast(),
            ptr::null_mut(),
        )
    };
    match add() {
        SUCCESS => Ok(()),
        DUPLICATE_ITEM => {
            delete_secret(service, account)?;
            match add() {
                SUCCESS => Ok(()),
                status => Err(Error::Keychain { op: "store after delete", status }),
            }
        }
        status => Err(Error::Keychain { op: "store", status }),
    }
}

/// The trimmed secret of `account`; `None` when there is none, it is blank, or it cannot be read.
pub fn get_secret(service: &str, account: &str) -> Option<String> {
    let (svc_len, acct_len) = (len("service name", service).ok()?, len("account name", account).ok()?);
    let (mut size, mut data) = (0_u32, ptr::null_mut());
    // SAFETY: name pointers are valid for their lengths; `size` and `data` are live out-params; the item ref is null.
    let status = unsafe {
        SecKeychainFindGenericPassword(
            ptr::null_mut(),
            svc_len,
            service.as_ptr().cast(),
            acct_len,
            account.as_ptr().cast(),
            &mut size,
            &mut data,
            ptr::null_mut(),
        )
    };
    if status != SUCCESS || data.is_null() {
        return None;
    }
    let content = Content(data, size as usize);
    // SAFETY: the buffer is valid for `content.1` bytes until `content` drops.
    let bytes = unsafe { std::slice::from_raw_parts(content.0.cast::<u8>(), content.1) };
    let text = std::str::from_utf8(bytes).ok()?.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// Deletes the secret of `account`; `Ok(false)` when there was none.
pub fn delete_secret(service: &str, account: &str) -> Result<bool> {
    let (svc_len, acct_len) = (len("service name", service)?, len("account name", account)?);
    let mut item = ptr::null_mut();
    // SAFETY: name pointers are valid for their lengths; `item` is a live out-param; the password out-params are null.
    let status = unsafe {
        SecKeychainFindGenericPassword(
            ptr::null_mut(),
            svc_len,
            service.as_ptr().cast(),
            acct_len,
            account.as_ptr().cast(),
            ptr::null_mut(),
            ptr::null_mut(),
            &mut item,
        )
    };
    if status == ITEM_NOT_FOUND {
        return Ok(false);
    }
    if status != SUCCESS || item.is_null() {
        return Err(Error::Keychain { op: "lookup", status });
    }
    let item = Item(item);
    // SAFETY: `item.0` is the non-null item just found, still owned by `item`.
    match unsafe { SecKeychainItemDelete(item.0) } {
        SUCCESS => Ok(true),
        status => Err(Error::Keychain { op: "delete", status }),
    }
}

/// Compares two secrets in a time that does not tell where they differ.
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    let mut diff = (a.len() ^ b.len()) as u64;
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        diff |= u64::from(std::hint::black_box(x ^ y));
    }
    std::hint::black_box(diff) == 0
}
