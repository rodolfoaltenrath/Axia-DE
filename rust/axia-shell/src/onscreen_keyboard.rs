//! On-screen keyboard tap queue and physical keyboard detection.
use std::{
    ffi::{c_char, c_int, c_ulong, CStr},
    sync::Mutex,
};

const QUEUE_MAX: usize = 16;

// Linux evdev codes in the fixed visual order used by lord.input.keyLabels.
#[export_name = "osk_label_codes"]
pub static LABEL_CODES: [u16; 49] = [
    41, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 30,
    31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 43, 86, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 57,
];
#[export_name = "osk_label_count"]
pub static LABEL_COUNT: usize = LABEL_CODES.len();

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tap {
    code: c_int,
    level: c_int,
}

struct Queue {
    taps: [Tap; QUEUE_MAX],
    head: usize,
    len: usize,
}
impl Queue {
    const fn new() -> Self {
        Self {
            taps: [Tap { code: 0, level: 0 }; QUEUE_MAX],
            head: 0,
            len: 0,
        }
    }
    fn push(&mut self, code: c_int, level: c_int) -> bool {
        if osk_key_allowed(code) == 0 || osk_level_valid(level) == 0 || self.len == QUEUE_MAX {
            return false;
        }
        self.taps[(self.head + self.len) % QUEUE_MAX] = Tap { code, level };
        self.len += 1;
        true
    }
    fn pop(&mut self) -> Option<Tap> {
        if self.len == 0 {
            return None;
        }
        let tap = std::mem::take(&mut self.taps[self.head]);
        self.head = (self.head + 1) % QUEUE_MAX;
        self.len -= 1;
        Some(tap)
    }
}
static QUEUE: Mutex<Queue> = Mutex::new(Queue::new());

#[no_mangle]
pub extern "C" fn osk_key_allowed(code: c_int) -> c_int {
    (u16::try_from(code).is_ok_and(|code| LABEL_CODES.contains(&code))
        || matches!(code, 14 | 28 | 15 | 1 | 105 | 106 | 103 | 108)) as c_int
}
#[no_mangle]
pub extern "C" fn osk_level_valid(level: c_int) -> c_int {
    (0..=3).contains(&level) as c_int
}
#[no_mangle]
pub extern "C" fn osk_push(code: c_int, level: c_int) -> c_int {
    QUEUE.lock().unwrap().push(code, level) as c_int
}
/// Queue a tap only if the active XKB layout can supply AltGr. Without a
/// third level Right Alt is ordinary Alt and could trigger a shortcut.
#[no_mangle]
pub extern "C" fn osk_push_layout(code: c_int, level: c_int) -> c_int {
    if level & 2 != 0 && crate::keyboard::kb_has_altgr() == 0 { return 0; }
    osk_push(code, level)
}
/// # Safety
/// When the queue is nonempty, `out` must point to writable, aligned OskTap storage.
#[no_mangle]
pub unsafe extern "C" fn osk_pop(out: *mut Tap) -> c_int {
    if let Some(tap) = QUEUE.lock().unwrap().pop() {
        out.write(tap);
        1
    } else {
        0
    }
}
#[no_mangle]
pub extern "C" fn osk_clear() {
    *QUEUE.lock().unwrap() = Queue::new();
}

/// # Safety
/// `keys` must hold `nlongs` readable capability words (may be null for zero words).
/// `name` must be null or a valid NUL-terminated kernel device name.
#[no_mangle]
pub unsafe extern "C" fn osk_full_keyboard(
    keys: *const c_ulong,
    nlongs: usize,
    name: *const c_char,
) -> c_int {
    const REQUIRED: [usize; 30] = [
        57, 28, 14, 42, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 30, 31, 32, 33, 34, 35, 36, 37, 38,
        44, 45, 46, 47, 48, 49, 50,
    ];
    for code in REQUIRED {
        let index = code / c_ulong::BITS as usize;
        if index >= nlongs || (*keys.add(index) >> (code % c_ulong::BITS as usize)) & 1 == 0 {
            return 0;
        }
    }
    let name = if name.is_null() {
        &[][..]
    } else {
        CStr::from_ptr(name).to_bytes()
    };
    let tokens: &[&[u8]] = &[
        b"YubiKey",
        b"Yubico",
        b"Nitrokey",
        b"SoloKey",
        b"OnlyKey",
        b"Token",
    ];
    (!tokens
        .iter()
        .any(|token| name.windows(token.len()).any(|part| part == *token))) as c_int
}
#[no_mangle]
pub extern "C" fn osk_keyboard_counts(bus: c_int, portable: c_int, typed: c_int) -> c_int {
    (bus != 0x11 || portable != 0 || typed != 0) as c_int
}
#[no_mangle]
pub extern "C" fn osk_chassis_portable(chassis: c_int) -> c_int {
    matches!(chassis, 8 | 9 | 10 | 14 | 31 | 32) as c_int
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taps_are_bounded_ordered_and_erased_after_consumption() {
        let mut queue = Queue::new();
        for level in 0..4 {
            assert!(queue.push(30, level));
        }
        for level in 0..4 {
            assert_eq!(queue.pop(), Some(Tap { code: 30, level }));
        }
        assert!(queue.taps.iter().all(|tap| *tap == Tap::default()));
        for i in 0..QUEUE_MAX {
            assert!(queue.push(30, (i % 4) as i32));
        }
        assert!(!queue.push(30, 0));
        for i in 0..QUEUE_MAX * 4 {
            assert_eq!(queue.pop().unwrap().level, (i % 4) as i32);
            assert!(queue.push(48, (i % 4) as i32));
        }
        for _ in 0..QUEUE_MAX {
            assert!(queue.pop().is_some());
        }
        assert_eq!(queue.pop(), None);
        for code in [-1, 65566, 29, 42, 56, 125, 59, 116, 272] {
            assert!(!queue.push(code, 0));
        }
        for level in [-1, 4, i32::MAX] {
            assert!(!queue.push(30, level));
        }
    }

    #[test]
    fn token_names_and_incomplete_capabilities_do_not_hide_virtual_keyboard() {
        let full = [c_ulong::MAX; 12];
        unsafe {
            assert_eq!(
                osk_full_keyboard(full.as_ptr(), full.len(), c"USB Keyboard".as_ptr()),
                1
            );
            assert_eq!(
                osk_full_keyboard(full.as_ptr(), 0, c"USB Keyboard".as_ptr()),
                0
            );
            for name in [
                c"YubiKey",
                c"Yubico token",
                c"Nitrokey",
                c"SoloKey",
                c"OnlyKey",
                c"USB Token",
            ] {
                assert_eq!(
                    osk_full_keyboard(full.as_ptr(), full.len(), name.as_ptr()),
                    0
                );
            }
            let mut missing_q = full;
            missing_q[0] &= !(1 << 16);
            assert_eq!(
                osk_full_keyboard(missing_q.as_ptr(), missing_q.len(), std::ptr::null()),
                0
            );
        }
        assert_eq!(osk_keyboard_counts(0x11, 0, 0), 0);
        assert_eq!(osk_keyboard_counts(0x11, 0, -1), 1);
        assert_eq!(osk_keyboard_counts(3, 0, 0), 1);
        assert_eq!(osk_chassis_portable(31), 1);
        assert_eq!(osk_chassis_portable(30), 0);
    }
}

#[cfg(test)]
mod ffi_regression_tests {
    use super::*;
    use crate::keyboard::{self, KeyInfo};

    #[test]
    fn devices_tap_queue_and_real_xkb_labels_through_server_entry_points() {
        const BITS: usize = c_ulong::BITS as usize;
        let mut keys = [0 as c_ulong; 12];
        let mut full = |clear: Option<usize>| {
            keys.fill(0);
            for code in 1..=83 { keys[code / BITS] |= (1 as c_ulong) << (code % BITS); }
            if let Some(code) = clear { keys[code / BITS] &= !((1 as c_ulong) << (code % BITS)); }
            keys
        };
        unsafe {
            let all = full(None);
            for name in [c"USB Keyboard".as_ptr(), c"".as_ptr(), std::ptr::null()] {
                assert_eq!(osk_full_keyboard(all.as_ptr(), all.len(), name), 1);
            }
            assert_eq!(osk_full_keyboard(all.as_ptr(), all.len(), c"Yubico YubiKey OTP+FIDO+CCID".as_ptr()), 0);
            for missing in [16, 42] {
                let partial = full(Some(missing));
                assert_eq!(osk_full_keyboard(partial.as_ptr(), partial.len(), c"incomplete".as_ptr()), 0);
            }
            let mut media = [0 as c_ulong; 12];
            for code in [116, 115] { media[code / BITS] |= (1 as c_ulong) << (code % BITS); }
            assert_eq!(osk_full_keyboard(media.as_ptr(), media.len(), c"Power Button".as_ptr()), 0);
            assert_eq!(osk_full_keyboard(all.as_ptr(), 0, c"short".as_ptr()), 0);
        }
        for (bus, portable, typed, expected) in [(3,0,0,1),(5,0,0,1),(0x11,0,0,0),(0x11,0,1,1),(0x11,1,0,1)] {
            assert_eq!(osk_keyboard_counts(bus, portable, typed), expected);
        }
        for chassis in [9,10,31] { assert_eq!(osk_chassis_portable(chassis), 1); }
        for chassis in [0,1,3,30] { assert_eq!(osk_chassis_portable(chassis), 0); }
        for code in [30,44,2,57,28,14,15,1,105,108,86,39] { assert_eq!(osk_key_allowed(code), 1, "{code}"); }
        for code in [0,-1,125,126,29,97,56,100,42,54,59,88,99,116,111,164,272,100000] { assert_eq!(osk_key_allowed(code), 0, "{code}"); }
        for (level, allowed) in [(0,1),(3,1),(4,0),(-1,0)] { assert_eq!(osk_level_valid(level), allowed); }
        unsafe {
            let mut tap = Tap::default();
            osk_clear();
            assert_eq!(osk_pop(&mut tap), 0);
            assert_eq!(osk_push(125, 0), 0);
            assert_eq!(osk_push(30, 4), 0);
            assert_eq!(osk_pop(&mut tap), 0);
            for i in 0..QUEUE_MAX { assert_eq!(osk_push(30 + (i % 3) as i32, 1), 1); }
            assert_eq!(osk_push(30, 0), 0);
            for i in 0..QUEUE_MAX {
                assert_eq!(osk_pop(&mut tap), 1);
                assert_eq!(tap, Tap { code: 30 + (i % 3) as i32, level: 1 });
            }
            assert_eq!(osk_pop(&mut tap), 0);
            for _ in 0..QUEUE_MAX * 3 {
                assert_eq!(osk_push(48, 0), 1);
                assert_eq!(osk_pop(&mut tap), 1);
                assert_eq!(tap, Tap { code: 48, level: 0 });
            }
            assert_eq!(osk_push(46, 0), 1);
            osk_clear();
            assert_eq!(osk_pop(&mut tap), 0);

            // Match the former C fixture's optional dependency on installed XKB data.
            if keyboard::kb_set(c"us".as_ptr(), c"".as_ptr()) != 0 || keyboard::kb_labels_begin() == 0 {
                eprintln!("OSK XKB labels skipped: xkb-data unavailable");
                return;
            }
            fn label(code: i32, level: i32) -> String {
                let mut out = [0i8; 32];
                unsafe { keyboard::kb_label(code, level, out.as_mut_ptr(), out.len()); }
                unsafe { CStr::from_ptr(out.as_ptr()) }.to_str().unwrap().to_owned()
            }
            assert_eq!(label(30,0), "a");
            assert_eq!(label(30,1), "A");
            assert_eq!(label(3,1), "@");
            assert_eq!(label(57,0), " ");
            assert_eq!(label(28,0), "");
            assert_eq!(label(30,9), "");
            assert_eq!(keyboard::kb_has_altgr(), 0);
            keyboard::kb_labels_end();
            assert_eq!(keyboard::kb_set(c"latam".as_ptr(), c"".as_ptr()), 0);
            assert_eq!(keyboard::kb_labels_begin(), 1);
            assert_eq!(keyboard::kb_has_altgr(), 1);
            assert_eq!(label(39,0), "ñ");
            assert_eq!(label(26,0), "dead:´");
            assert_eq!(label(16,2), "@");
            keyboard::kb_labels_end();
            assert_eq!(keyboard::kb_set(c"us,ara".as_ptr(), c"".as_ptr()), 0);
            keyboard::kb_set_group(1);
            assert_eq!(keyboard::kb_labels_begin(), 1);
            assert_eq!(label(35,0), "ا");
            keyboard::kb_labels_end();
            let mut key = KeyInfo::default();
            keyboard::kb_key(35, 1, &mut key);
            assert_eq!((key.shift, key.altgr), (0,0));
            keyboard::kb_key(35, 0, &mut key);
        }
    }
}
