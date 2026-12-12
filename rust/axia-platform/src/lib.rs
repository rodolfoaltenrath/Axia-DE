//! Standalone sessions delegate administration to the host distribution.
//! Preserve the unavailable-helper ABI while the remaining C consumers migrate.
mod homedirs;
use std::ffi::{c_char, c_int, c_void};

#[no_mangle]
pub extern "C" fn admin_start(_: *const c_char) -> c_int {
    0
}
#[no_mangle]
pub extern "C" fn admin_fd() -> c_int {
    -1
}
#[no_mangle]
pub extern "C" fn admin_known(_: *const c_char) -> c_int {
    0
}
#[no_mangle]
pub extern "C" fn admin_send(_: *const c_char, _: *const c_char, _: usize) -> c_int {
    // errno is thread-local and is part of the caller's existing contract.
    unsafe {
        *libc::__errno_location() = libc::ENOTSUP;
    }
    -1
}
#[no_mangle]
pub extern "C" fn admin_dispatch(_: Option<extern "C" fn(c_int, *const c_char, *const c_char)>) {}
#[no_mangle]
pub extern "C" fn admin_run(_: *const *const c_char) -> c_int {
    -1
}
#[no_mangle]
pub extern "C" fn admin_run_input(_: *const *const c_char, _: *const c_char) -> c_int {
    -1
}
/// # Safety
/// If `n` is nonzero, `out` must point to a writable byte.
#[no_mangle]
pub unsafe extern "C" fn admin_run_capture(
    _: *const *const c_char,
    out: *mut c_char,
    n: usize,
) -> c_int {
    if n != 0 {
        *out = 0;
    }
    -1
}
#[no_mangle]
pub extern "C" fn admin_daemon_exec(
    _: *const c_char,
    _: *const *const c_char,
    _: *const *const c_char,
) -> c_int {
    -1
}
#[no_mangle]
pub extern "C" fn admin_daemon_fork(
    _: *const c_char,
    _: Option<extern "C" fn(*mut c_void)>,
    _: *mut c_void,
) -> c_int {
    -1
}
#[no_mangle]
pub extern "C" fn admin_daemon_stop(_: *const c_char) -> c_int {
    -1
}
#[no_mangle]
pub extern "C" fn admin_daemon_running(_: *const c_char) -> c_int {
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{ffi::CString, ptr};

    #[test]
    fn unavailable_actions_keep_the_standalone_contract() {
        assert_eq!(admin_start(c"root".as_ptr()), 0);
        assert_eq!(admin_fd(), -1);
        for action in [
            "pkg-install",
            "pkg-update",
            "net-restore",
            "net-manage",
            "install-run",
            "locale-gen",
            "langpack",
            "ssh-set",
            "users-create",
            "disk-format",
            "pkg-source-add",
            "pkg-source-remove",
            "share-mount",
            "share-unmount",
            "wallpaper-get",
            "wallpaper-login",
            "clean-apt",
            "ssh-root",
        ] {
            let action = CString::new(action).unwrap();
            assert_eq!(admin_known(action.as_ptr()), 0);
            unsafe {
                *libc::__errno_location() = 0;
            }
            assert_eq!(admin_send(action.as_ptr(), c"".as_ptr(), 0), -1);
            assert_eq!(unsafe { *libc::__errno_location() }, libc::ENOTSUP);
        }
        assert_eq!(admin_run(ptr::null()), -1);
        assert_eq!(admin_run_input(ptr::null(), ptr::null()), -1);
        assert_eq!(admin_daemon_exec(ptr::null(), ptr::null(), ptr::null()), -1);
        assert_eq!(admin_daemon_fork(ptr::null(), None, ptr::null_mut()), -1);
        assert_eq!(admin_daemon_stop(ptr::null()), -1);
        assert_eq!(admin_daemon_running(ptr::null()), 0);
        let mut output = [1, 2];
        assert_eq!(
            unsafe { admin_run_capture(ptr::null(), output.as_mut_ptr(), output.len()) },
            -1
        );
        assert_eq!(output, [0, 2]);
        assert_eq!(
            unsafe { admin_run_capture(ptr::null(), ptr::null_mut(), 0) },
            -1
        );
    }
}
