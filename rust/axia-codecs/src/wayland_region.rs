//! Surface-local Wayland input regions, allocated with libc for the C host.
use std::{mem, ptr};

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct InputRect {
    x1: i64,
    y1: i64,
    x2: i64,
    y2: i64,
}

#[repr(C)]
pub struct InputRegion {
    rects: *mut InputRect,
    len: usize,
    cap: usize,
}

#[no_mangle]
pub unsafe extern "C" fn input_region_new() -> *mut InputRegion {
    libc::calloc(1, mem::size_of::<InputRegion>()).cast()
}

#[no_mangle]
pub unsafe extern "C" fn input_region_free(region: *mut InputRegion) {
    if !region.is_null() {
        libc::free((*region).rects.cast());
        libc::free(region.cast());
    }
}

#[no_mangle]
pub unsafe extern "C" fn input_region_append(region: *mut InputRegion, rect: InputRect) -> i32 {
    if region.is_null() {
        return 0;
    }
    let r = &mut *region;
    if r.len == r.cap {
        let cap = if r.cap == 0 {
            Some(8)
        } else {
            r.cap.checked_mul(2)
        };
        let bytes = cap.and_then(|c| c.checked_mul(mem::size_of::<InputRect>()));
        let (Some(cap), Some(bytes)) = (cap, bytes) else {
            return 0;
        };
        if bytes > isize::MAX as usize {
            return 0;
        }
        let p = libc::realloc(r.rects.cast(), bytes).cast::<InputRect>();
        if p.is_null() {
            return 0;
        }
        r.rects = p;
        r.cap = cap;
    }
    r.rects.add(r.len).write(rect);
    r.len += 1;
    1
}

#[no_mangle]
pub unsafe extern "C" fn input_region_copy(region: *const InputRegion) -> *mut InputRegion {
    if region.is_null() {
        return ptr::null_mut();
    }
    let copy = libc::calloc(1, mem::size_of::<InputRegion>()).cast::<InputRegion>();
    if copy.is_null() {
        return copy;
    }
    let r = &*region;
    if r.len != 0 {
        let Some(bytes) = r.len.checked_mul(mem::size_of::<InputRect>()) else {
            input_region_free(copy);
            return ptr::null_mut();
        };
        let p = libc::malloc(bytes).cast::<InputRect>();
        if p.is_null() {
            input_region_free(copy);
            return ptr::null_mut();
        }
        ptr::copy_nonoverlapping(r.rects, p, r.len);
        (*copy).rects = p;
        (*copy).len = r.len;
        (*copy).cap = r.len;
    }
    copy
}

#[no_mangle]
pub unsafe extern "C" fn input_region_contains(region: *const InputRegion, x: f32, y: f32) -> i32 {
    if region.is_null() {
        return 1;
    }
    let r = &*region;
    for i in 0..r.len {
        let b = *r.rects.add(i);
        if (x as f64) >= b.x1 as f64
            && (y as f64) >= b.y1 as f64
            && (x as f64) < b.x2 as f64
            && (y as f64) < b.y2 as f64
        {
            return 1;
        }
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn input_region_subtract(region: *mut InputRegion, cut: InputRect) -> i32 {
    if region.is_null() {
        return 0;
    }
    let mut next = InputRegion {
        rects: ptr::null_mut(),
        len: 0,
        cap: 0,
    };
    for i in 0..(*region).len {
        let b = *(*region).rects.add(i);
        let x1 = b.x1.max(cut.x1);
        let y1 = b.y1.max(cut.y1);
        let x2 = b.x2.min(cut.x2);
        let y2 = b.y2.min(cut.y2);
        let mut append = |r| input_region_append(&mut next, r) != 0;
        let ok = if x1 >= x2 || y1 >= y2 {
            append(b)
        } else {
            (b.y1 >= y1
                || append(InputRect {
                    x1: b.x1,
                    y1: b.y1,
                    x2: b.x2,
                    y2: y1,
                }))
                && (y2 >= b.y2
                    || append(InputRect {
                        x1: b.x1,
                        y1: y2,
                        x2: b.x2,
                        y2: b.y2,
                    }))
                && (b.x1 >= x1
                    || append(InputRect {
                        x1: b.x1,
                        y1,
                        x2: x1,
                        y2,
                    }))
                && (x2 >= b.x2
                    || append(InputRect {
                        x1: x2,
                        y1,
                        x2: b.x2,
                        y2,
                    }))
        };
        if !ok {
            libc::free(next.rects.cast());
            return 0;
        }
    }
    libc::free((*region).rects.cast());
    *region = next;
    1
}

/// The zero-initialized state accepts input everywhere until committed otherwise.
#[repr(C)]
pub struct InputRegionState {
    current: *mut InputRegion,
    pending: *mut InputRegion,
    pending_set: i32,
}

#[no_mangle]
pub unsafe extern "C" fn input_region_state_set(
    state: *mut InputRegionState,
    region: *const InputRegion,
    has_region: i32,
) -> i32 {
    if state.is_null() {
        return 0;
    }
    // Copy first: an allocation failure must not disturb an earlier pending value.
    let copy = if has_region != 0 {
        let copy = input_region_copy(region);
        if copy.is_null() {
            return 0;
        }
        copy
    } else {
        ptr::null_mut()
    };
    let old = (*state).pending;
    (*state).pending = copy;
    (*state).pending_set = 1;
    input_region_free(old);
    1
}

#[no_mangle]
pub unsafe extern "C" fn input_region_state_commit(state: *mut InputRegionState) {
    if state.is_null() || (*state).pending_set == 0 {
        return;
    }
    let old = (*state).current;
    (*state).current = (*state).pending;
    (*state).pending = ptr::null_mut();
    (*state).pending_set = 0;
    input_region_free(old);
}

#[no_mangle]
pub unsafe extern "C" fn input_region_state_contains(
    state: *const InputRegionState,
    x: f32,
    y: f32,
) -> i32 {
    if state.is_null() {
        return 1;
    }
    input_region_contains((*state).current, x, y)
}

#[no_mangle]
pub unsafe extern "C" fn input_region_state_clear(state: *mut InputRegionState) {
    if state.is_null() {
        return;
    }
    let current = (*state).current;
    let pending = (*state).pending;
    (*state).current = ptr::null_mut();
    (*state).pending = ptr::null_mut();
    (*state).pending_set = 0;
    input_region_free(current);
    input_region_free(pending);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(x1: i64, y1: i64, x2: i64, y2: i64) -> InputRect {
        InputRect { x1, y1, x2, y2 }
    }
    #[test]
    fn subtract_copy_and_boundaries() {
        unsafe {
            let mut r = InputRegion {
                rects: ptr::null_mut(),
                len: 0,
                cap: 0,
            };
            assert_eq!(input_region_contains(ptr::null(), 0., 0.), 1);
            assert_eq!(input_region_append(&mut r, rect(-5, -5, 15, 15)), 1);
            let copy = input_region_copy(&r);
            assert!(!copy.is_null());
            assert_eq!(input_region_subtract(&mut r, rect(0, 0, 10, 10)), 1);
            for y in -7..17 {
                for x in -7..17 {
                    let expected = x >= -5
                        && x < 15
                        && y >= -5
                        && y < 15
                        && !(x >= 0 && x < 10 && y >= 0 && y < 10);
                    assert_eq!(input_region_contains(&r, x as f32, y as f32) != 0, expected);
                }
            }
            assert_eq!(input_region_contains(copy, 5., 5.), 1);
            assert_eq!(input_region_contains(&r, f32::NAN, 0.), 0);
            input_region_free(copy);
            libc::free(r.rects.cast());
        }
    }
    #[test]
    fn sequences_match_pixel_reference() {
        unsafe {
            let mut seed = 937u32;
            for _ in 0..100 {
                let mut region = InputRegion {
                    rects: ptr::null_mut(),
                    len: 0,
                    cap: 0,
                };
                let mut pixels = [[false; 16]; 16];
                for step in 0..50 {
                    let mut next = || {
                        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                        (seed >> 24) as i64 % 20 - 2
                    };
                    let x = next();
                    let y = next();
                    let w = next().abs() + 1;
                    let h = next().abs() + 1;
                    let b = rect(x, y, x + w, y + h);
                    if step % 2 == 0 {
                        assert_eq!(input_region_append(&mut region, b), 1);
                    } else {
                        assert_eq!(input_region_subtract(&mut region, b), 1);
                    }
                    for py in 0..16 {
                        for px in 0..16 {
                            if (px as i64) >= x
                                && (px as i64) < x + w
                                && (py as i64) >= y
                                && (py as i64) < y + h
                            {
                                pixels[py][px] = step % 2 == 0;
                            }
                            assert_eq!(
                                input_region_contains(&region, px as f32, py as f32) != 0,
                                pixels[py][px]
                            );
                        }
                    }
                }
                libc::free(region.rects.cast());
            }
        }
    }
    #[test]
    fn capacity_overflow_is_rejected_without_mutation() {
        unsafe {
            let mut region = InputRegion {
                rects: ptr::null_mut(),
                len: usize::MAX,
                cap: usize::MAX,
            };
            assert_eq!(input_region_append(&mut region, rect(0, 0, 1, 1)), 0);
            assert_eq!(region.len, usize::MAX);
            assert_eq!(region.cap, usize::MAX);
            assert!(region.rects.is_null());
        }
    }
    #[test]
    fn surface_state_preserves_pending_and_current_on_copy_failure() {
        unsafe {
            let mut state = InputRegionState {
                current: ptr::null_mut(),
                pending: ptr::null_mut(),
                pending_set: 0,
            };
            let region = input_region_new();
            assert!(!region.is_null());
            assert_eq!(input_region_append(region, rect(0, 0, 10, 10)), 1);
            assert_eq!(input_region_state_set(&mut state, region, 1), 1);
            assert_eq!(input_region_state_contains(&state, 20., 20.), 1);
            input_region_state_commit(&mut state);
            assert_eq!(input_region_state_contains(&state, 2., 2.), 1);
            assert_eq!(input_region_state_contains(&state, 20., 20.), 0);
            assert_eq!(input_region_state_set(&mut state, ptr::null(), 0), 1);
            let bad = InputRegion {
                rects: ptr::null_mut(),
                len: usize::MAX,
                cap: usize::MAX,
            };
            assert_eq!(input_region_state_set(&mut state, &bad, 1), 0);
            assert_eq!(input_region_state_contains(&state, 20., 20.), 0);
            assert_eq!(state.pending_set, 1);
            input_region_state_commit(&mut state);
            assert_eq!(input_region_state_contains(&state, 20., 20.), 1);
            assert_eq!(input_region_state_set(&mut state, region, 1), 1);
            assert_eq!(input_region_state_set(&mut state, ptr::null(), 0), 1);
            input_region_state_commit(&mut state);
            assert_eq!(input_region_state_contains(&state, 20., 20.), 1);
            assert_eq!(input_region_state_set(&mut state, region, 1), 1);
            input_region_free(region);
            input_region_state_commit(&mut state);
            assert_eq!(input_region_state_contains(&state, 2., 2.), 1);
            assert_eq!(input_region_state_contains(&state, 20., 20.), 0);
            input_region_state_clear(&mut state);
            input_region_state_clear(&mut state);
            assert_eq!(input_region_state_contains(&state, 20., 20.), 1);
        }
    }
}
