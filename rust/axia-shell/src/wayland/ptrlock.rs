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

/// Clamp integer pointer coordinates to the scaled, half-open surface rectangle.
/// Malformed geometry and bounds outside the C integer range are ignored.
#[no_mangle]
pub unsafe extern "C" fn ptrlock_confine(
    x: *mut i32,
    y: *mut i32,
    ox: f32,
    oy: f32,
    width: i32,
    height: i32,
    sx: f32,
    sy: f32,
) {
    if x.is_null() || y.is_null() {
        return;
    }
    fn bound(v: f32) -> Option<i32> {
        let v = f64::from(v.ceil());
        if v.is_finite() && v >= f64::from(i32::MIN) && v <= f64::from(i32::MAX) {
            Some(v as i32)
        } else {
            None
        }
    }
    let Some((x0, y0, x1, y1)) = (|| {
        Some((
            bound(ox)?,
            bound(oy)?,
            bound(ox + width as f32 * sx)?.checked_sub(1)?,
            bound(oy + height as f32 * sy)?.checked_sub(1)?,
        ))
    })() else {
        return;
    };
    if x1 < x0 || y1 < y0 {
        return;
    }
    // Match the C ordering even if the two pointers alias.
    if *x < x0 {
        *x = x0;
    }
    if *y < y0 {
        *y = y0;
    }
    if *x > x1 {
        *x = x1;
    }
    if *y > y1 {
        *y = y1;
    }
}
