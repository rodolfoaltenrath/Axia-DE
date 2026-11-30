//! Live non-network firewall restrictions shared by brokers and the shell.
use crate::fwrules::{fw_blocks, FwStore};
use std::ffi::{c_char, c_int, CStr, CString};
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::Mutex;

const CAMERA: u32 = 1 << 4;
const MICROPHONE: u32 = 1 << 5;
const SCREEN: u32 = 1 << 6;
const USB: u32 = 1 << 7;
const BLUETOOTH: u32 = 1 << 8;
const FILES: u32 = 1 << 9;
const NOTIFICATIONS: u32 = 1 << 10;
const CLIPBOARD: u32 = 1 << 11;
const APP_MAX: usize = 128; // FW_APP_MAX in server/src/fw/rules.h
const DENY: c_int = 2;

static STORE: AtomicPtr<FwStore> = AtomicPtr::new(std::ptr::null_mut());
type LocalHook = unsafe extern "C" fn(u32);
static LOCAL_HOOK: Mutex<Option<LocalHook>> = Mutex::new(None);

#[cfg(not(test))]
mod host {
    use std::ffi::{c_char, c_int};
    extern "C" {
        pub fn perm_get(id: *const c_char, permission: c_int) -> c_int;
        pub fn brokersrv_revoke(id: *const c_char, permission: *const c_char);
    }
}

#[no_mangle]
pub extern "C" fn restrict_set_store(store: *const FwStore) {
    STORE.store(store.cast_mut(), Ordering::Release);
}

#[no_mangle]
pub extern "C" fn restrict_set_local_hook(hook: Option<LocalHook>) {
    *LOCAL_HOOK.lock().unwrap_or_else(|e| e.into_inner()) = hook;
}

/// # Safety
/// `fwid` is null or a valid C string. The registered store must remain valid
/// until detached, and access to it must follow the caller's existing thread rules.
#[no_mangle]
pub unsafe extern "C" fn restrict_blocks(fwid: *const c_char, flag: u32) -> c_int {
    let store = STORE.load(Ordering::Acquire);
    if store.is_null() || fwid.is_null() || flag == 0 {
        return 0;
    }
    fw_blocks(store, fwid, flag)
}

/// # Safety
/// `id` is null or a valid C string; the store follows `restrict_blocks`' contract.
#[no_mangle]
pub unsafe extern "C" fn restrict_blocks_pkg(id: *const c_char, flag: u32) -> c_int {
    if id.is_null() {
        return 0;
    }
    let id = CStr::from_ptr(id).to_bytes();
    if id.is_empty() || id.len() >= APP_MAX - 4 {
        return 0;
    }
    let mut name = b"lpk:".to_vec();
    name.extend_from_slice(id);
    let name = CString::new(name).unwrap();
    restrict_blocks(name.as_ptr(), flag)
}

#[no_mangle]
pub extern "C" fn restrict_flag_of(permission: c_int) -> u32 {
    match permission {
        0 => FILES,
        1 => CLIPBOARD,
        2 => NOTIFICATIONS,
        4 => CAMERA,
        5 => MICROPHONE,
        6 => SCREEN,
        8 => USB,
        9 => BLUETOOTH,
        _ => 0,
    }
}

#[no_mangle]
pub extern "C" fn restrict_code(flag: u32) -> *const c_char {
    match flag {
        CAMERA => c"fw.restricted.camera".as_ptr(),
        MICROPHONE => c"fw.restricted.microphone".as_ptr(),
        SCREEN => c"fw.restricted.screen".as_ptr(),
        USB => c"fw.restricted.usb".as_ptr(),
        FILES => c"fw.restricted.files".as_ptr(),
        CLIPBOARD => c"fw.restricted.clipboard".as_ptr(),
        BLUETOOTH => c"fw.restricted.bluetooth".as_ptr(),
        NOTIFICATIONS => c"fw.restricted.notifications".as_ptr(),
        _ => std::ptr::null(),
    }
}

/// # Safety
/// `id` satisfies the host permission store's contract.
#[no_mangle]
pub unsafe extern "C" fn restrict_perm_pkg(id: *const c_char, permission: c_int) -> c_int {
    let flag = restrict_flag_of(permission);
    if flag != 0 && restrict_blocks_pkg(id, flag) != 0 {
        DENY
    } else {
        host::perm_get(id, permission)
    }
}

/// # Safety
/// `fwid` is null or a valid C string. Registered callbacks must remain valid.
#[no_mangle]
pub unsafe extern "C" fn restrict_changed(fwid: *const c_char, before: u32, after: u32) {
    let added = after & !before;
    if fwid.is_null() || added == 0 {
        return;
    }
    let id = CStr::from_ptr(fwid).to_bytes();
    if id.starts_with(b"lpk:") && id.len() > 4 {
        let pkg = fwid.add(4);
        if added & CAMERA != 0 {
            host::brokersrv_revoke(pkg, c"camera".as_ptr());
        }
        if added & MICROPHONE != 0 {
            host::brokersrv_revoke(pkg, c"microphone".as_ptr());
        }
    } else if id == b"lordos" {
        // Copy the hook before calling it: callbacks may replace or clear themselves.
        let hook = *LOCAL_HOOK.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(hook) = hook {
            hook(added);
        }
    }
}

#[cfg(test)]
mod host {
    use std::ffi::{c_char, c_int, CStr};
    use std::sync::Mutex;
    pub static REVOKED: Mutex<Vec<(Vec<u8>, Vec<u8>)>> = Mutex::new(Vec::new());
    pub unsafe fn perm_get(_: *const c_char, _: c_int) -> c_int {
        1
    }
    pub unsafe fn brokersrv_revoke(id: *const c_char, permission: *const c_char) {
        REVOKED.lock().unwrap().push((
            CStr::from_ptr(id).to_bytes().to_vec(),
            CStr::from_ptr(permission).to_bytes().to_vec(),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fwrules::{fw_set_restricted, fw_store_free, fw_store_new};
    use std::sync::atomic::{AtomicU32, Ordering};

    static ADDED: AtomicU32 = AtomicU32::new(0);
    unsafe extern "C" fn hook(bits: u32) {
        ADDED.fetch_or(bits, Ordering::Relaxed);
        restrict_set_local_hook(None); // Reentrant registration must not deadlock.
    }

    #[test]
    fn mappings_have_only_the_expected_permissions_and_error_codes() {
        let expected = [
            FILES,
            CLIPBOARD,
            NOTIFICATIONS,
            0,
            CAMERA,
            MICROPHONE,
            SCREEN,
            0,
            USB,
            BLUETOOTH,
            0,
        ];
        for (permission, flag) in expected.into_iter().enumerate() {
            assert_eq!(restrict_flag_of(permission as c_int), flag);
        }
        for (flag, code) in [
            (CAMERA, "fw.restricted.camera"),
            (MICROPHONE, "fw.restricted.microphone"),
            (SCREEN, "fw.restricted.screen"),
            (USB, "fw.restricted.usb"),
            (FILES, "fw.restricted.files"),
            (CLIPBOARD, "fw.restricted.clipboard"),
            (BLUETOOTH, "fw.restricted.bluetooth"),
            (NOTIFICATIONS, "fw.restricted.notifications"),
        ] {
            unsafe {
                assert_eq!(
                    CStr::from_ptr(restrict_code(flag)).to_bytes(),
                    code.as_bytes()
                );
            }
        }
        assert!(restrict_code(CAMERA | MICROPHONE).is_null());
        assert!(restrict_code(0).is_null());
        assert_eq!(restrict_flag_of(-1), 0);
    }

    #[test]
    fn store_denials_and_live_revocation_use_current_restrictions() {
        unsafe {
            let store = fw_store_new();
            restrict_set_store(store);
            assert_eq!(
                fw_set_restricted(store, c"lpk:game".as_ptr(), CAMERA | MICROPHONE),
                0
            );
            assert_eq!(restrict_blocks_pkg(c"game".as_ptr(), CAMERA), 1);
            assert_eq!(restrict_blocks_pkg(c"other".as_ptr(), CAMERA), 0);
            assert_eq!(restrict_blocks_pkg(c"game".as_ptr(), FILES), 0);
            assert_eq!(restrict_blocks_pkg(std::ptr::null(), CAMERA), 0);
            assert_eq!(restrict_blocks_pkg(c"".as_ptr(), CAMERA), 0);
            let long = CString::new(vec![b'x'; 124]).unwrap();
            assert_eq!(restrict_blocks_pkg(long.as_ptr(), CAMERA), 0);
            let longest = CString::new(vec![b'x'; 123]).unwrap();
            let canonical = CString::new(format!("lpk:{}", "x".repeat(123))).unwrap();
            assert_eq!(fw_set_restricted(store, canonical.as_ptr(), CAMERA), 0);
            assert_eq!(restrict_blocks_pkg(longest.as_ptr(), CAMERA), 1);
            assert_eq!(restrict_perm_pkg(c"game".as_ptr(), 4), DENY);
            assert_eq!(restrict_perm_pkg(c"game".as_ptr(), 0), 1);
            host::REVOKED.lock().unwrap().clear();
            restrict_changed(c"lpk:game".as_ptr(), 0, CAMERA | MICROPHONE);
            restrict_changed(c"lpk:game".as_ptr(), CAMERA | MICROPHONE, CAMERA);
            assert_eq!(
                *host::REVOKED.lock().unwrap(),
                vec![
                    (b"game".to_vec(), b"camera".to_vec()),
                    (b"game".to_vec(), b"microphone".to_vec())
                ]
            );
            ADDED.store(0, Ordering::Relaxed);
            restrict_set_local_hook(Some(hook));
            restrict_changed(c"lordos".as_ptr(), CAMERA, CAMERA | SCREEN);
            assert_eq!(ADDED.load(Ordering::Relaxed), SCREEN);
            restrict_changed(c"lordos".as_ptr(), 0, MICROPHONE);
            assert_eq!(ADDED.load(Ordering::Relaxed), SCREEN);
            restrict_set_store(std::ptr::null());
            assert_eq!(restrict_blocks(c"lpk:game".as_ptr(), CAMERA), 0);
            fw_store_free(store);
        }
    }
}
