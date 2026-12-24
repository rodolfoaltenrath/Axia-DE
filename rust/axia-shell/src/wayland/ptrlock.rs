//! Pointer lock transitions. The compositor supplies focus facts on the UI thread.
const SAME: i32 = 0;
const ON: i32 = 1;
const OFF: i32 = 2;

/// Apply focus changes. A released one-shot constraint cannot rearm.
/// The two writable pointers follow the C ABI and may alias.
#[no_mangle]
pub unsafe extern "C" fn ptrlock_step(
    active: *mut i32,
    spent: *mut i32,
    oneshot: i32,
    pointer_on: i32,
    keyboard_on: i32,
) -> i32 {
    if active.is_null() || spent.is_null() {
        return SAME;
    }
    let want = i32::from(pointer_on != 0 && keyboard_on != 0 && *spent == 0);
    if want == *active {
        return SAME;
    }
    *active = want;
    if want == 0 && oneshot != 0 {
        *spent = 1;
    }
    if want != 0 {
        ON
    } else {
        OFF
    }
}

/// Release a constraint and prevent it from rearming until a new one is requested.
#[no_mangle]
pub unsafe extern "C" fn ptrlock_escape(active: *mut i32, spent: *mut i32) -> i32 {
    if active.is_null() || spent.is_null() {
        return SAME;
    }
    let was = *active;
    *active = 0;
    *spent = 1;
    if was != 0 {
        OFF
    } else {
        SAME
    }
}
