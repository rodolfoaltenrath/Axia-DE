//! Exercise the exported C ABI from a separate Rust integration-test crate.
use axia_platform as _;
use std::ffi::{c_char, c_int};
use std::sync::atomic::{AtomicBool, Ordering};

unsafe extern "C" {
    fn admin_dispatch(callback: Option<extern "C" fn(c_int, *const c_char, *const c_char)>);
    fn admin_send(action: *const c_char, arg: *const c_char, len: usize) -> c_int;
}
static CALLED: AtomicBool = AtomicBool::new(false);
extern "C" fn callback(_: c_int, _: *const c_char, _: *const c_char) {
    CALLED.store(true, Ordering::SeqCst);
}

#[test]
fn no_helper_emits_no_callback_and_refuses_sends() {
    unsafe {
        admin_dispatch(Some(callback));
        assert_eq!(
            admin_send(c"time-set".as_ptr(), c"2026-01-01 00:00:00".as_ptr(), 19),
            -1
        );
        assert_eq!(*libc::__errno_location(), libc::ENOTSUP);
    }
    assert!(!CALLED.load(Ordering::SeqCst));
}
