// Security.framework and CoreFoundation (Apple APIs) declarations and RAII guards for the Keychain.
#![allow(unsafe_code)]

use std::ffi::{c_char, c_void};
use std::ptr;

pub const ERR_SEC_SUCCESS: i32 = 0;
pub const ERR_SEC_DUPLICATE_ITEM: i32 = -25299;

// SAFETY: these declarations match the Security.framework C signatures.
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

// SAFETY: this declaration matches the CoreFoundation C signature.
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
