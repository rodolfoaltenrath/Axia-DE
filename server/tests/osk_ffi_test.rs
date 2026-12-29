//! Independent Rust caller of the production C ABI in the server's static archive.
use std::ffi::{c_char, c_int, c_ulong, CStr};
#[repr(C)]
#[derive(Debug, Default, PartialEq, Eq)]
struct Tap { code: c_int, level: c_int }
#[link(name = "axia_shell", kind = "static")]
extern "C" {
    fn osk_full_keyboard(keys: *const c_ulong, nlongs: usize, name: *const c_char) -> c_int;
    fn osk_key_allowed(code: c_int) -> c_int;
    fn osk_level_valid(level: c_int) -> c_int;
    fn osk_push(code: c_int, level: c_int) -> c_int;
    fn osk_push_layout(code: c_int, level: c_int) -> c_int;
    fn osk_pop(tap: *mut Tap) -> c_int;
    fn osk_clear();
    fn kb_set(layout: *const c_char, variants: *const c_char) -> c_int;
    fn kb_labels_begin() -> c_int;
    fn kb_label(code: c_int, level: c_int, out: *mut c_char, size: usize);
    fn kb_labels_end();
}
fn main() {
    unsafe {
        let words = [c_ulong::MAX; 12];
        assert_eq!(osk_full_keyboard(words.as_ptr(), words.len(), c"USB Keyboard".as_ptr()), 1);
        assert_eq!(osk_full_keyboard(words.as_ptr(), 0, c"USB Keyboard".as_ptr()), 0);
        assert_eq!(osk_key_allowed(30), 1);
        assert_eq!(osk_key_allowed(125), 0);
        assert_eq!(osk_level_valid(3), 1);
        assert_eq!(osk_level_valid(4), 0);
        osk_clear();
        assert_eq!(osk_push(30, 1), 1);
        let mut tap = Tap::default();
        assert_eq!(osk_pop(&mut tap), 1);
        assert_eq!(tap, Tap { code: 30, level: 1 });
        assert_eq!(osk_pop(&mut tap), 0);
        if kb_set(c"us".as_ptr(), c"".as_ptr()) == 0 && kb_labels_begin() != 0 {
            let mut label = [0i8; 32];
            kb_label(30, 1, label.as_mut_ptr(), label.len());
            assert_eq!(CStr::from_ptr(label.as_ptr()).to_bytes(), b"A");
            kb_labels_end();
            assert_eq!(osk_push_layout(30, 2), 0, "US has no AltGr level");
            assert_eq!(osk_pop(&mut tap), 0);
            assert_eq!(osk_push_layout(30, 1), 1);
            assert_eq!(osk_pop(&mut tap), 1);
            assert_eq!(tap, Tap {code:30, level:1});
        } else { eprintln!("OSK XKB labels skipped: xkb-data unavailable"); }
    }
    println!("osk-ffi-test: ok");
}
