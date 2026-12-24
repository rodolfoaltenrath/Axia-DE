//! Select and apply Night Light gamma ramps through the host's display backend.
use crate::night::{night_ramp, temp_rgb};
use std::{
    ffi::{c_int, c_void},
    ptr, slice,
};

type GammaSize = unsafe extern "C" fn(*mut c_void) -> c_int;
type GammaSet =
    unsafe extern "C" fn(*mut c_void, c_int, *const u16, *const u16, *const u16) -> c_int;
const SOFTWARE: c_int = 1;
const RESET_FAILED: c_int = 2;

fn ramp(n: usize, rgb: (f64, f64, f64)) -> Option<Vec<u16>> {
    let mut data = Vec::new();
    data.try_reserve_exact(n.checked_mul(3)?).ok()?;
    data.resize(n * 3, 0);
    let p = data.as_mut_ptr();
    unsafe {
        night_ramp(
            n as c_int,
            rgb.0,
            rgb.1,
            rgb.2,
            1.0,
            p,
            p.add(n),
            p.add(n * 2),
        );
    }
    Some(data)
}
unsafe fn set_ramp(head: *mut c_void, n: usize, rgb: (f64, f64, f64), set: GammaSet) -> bool {
    let Some(data) = ramp(n, rgb) else {
        return false;
    };
    set(
        head,
        n as c_int,
        data.as_ptr(),
        data.as_ptr().add(n),
        data.as_ptr().add(n * 2),
    ) == 0
}
/// Returns bit 1 for software tint and bit 2 if neutral hardware reset failed.
/// `heads` has at most four valid backend handles, `lut` has 768 writable bytes.
#[no_mangle]
pub(crate) unsafe extern "C" fn axia_display_apply_gamma(
    kelvin: c_int,
    force_software: c_int,
    heads: *const *mut c_void,
    n: c_int,
    lut: *mut u8,
    size: Option<GammaSize>,
    set: Option<GammaSet>,
) -> c_int {
    if !(0..=4).contains(&n) || (n > 0 && heads.is_null()) || lut.is_null() {
        return -1;
    }
    let (Some(size), Some(set)) = (size, set) else {
        return -1;
    };
    // The host may invoke callbacks; retain no borrow of its storage across them.
    let handles: Vec<*mut c_void> = if n == 0 {
        Vec::new()
    } else {
        slice::from_raw_parts(heads, n as usize).to_vec()
    };
    let rgb = temp_rgb(kelvin);
    let mut hw = n > 0 && force_software == 0;
    for &head in &handles {
        if !hw {
            break;
        }
        if head.is_null() || !(2..=4096).contains(&size(head)) {
            hw = false;
        }
    }
    let requested_hw = hw;
    let mut reset_failed = false;
    for &head in &handles {
        if head.is_null() {
            hw = false;
            continue;
        }
        let count = size(head);
        if !(2..=4096).contains(&count) {
            hw = false;
            continue;
        }
        let colors = if hw { rgb } else { (1.0, 1.0, 1.0) };
        if !set_ramp(head, count as usize, colors, set) {
            if !hw {
                reset_failed = true;
            }
            hw = false;
        }
    }
    // If applying gamma failed midway, earlier outputs may already be tinted. Restore them
    // before using a shared software tint so they are not tinted twice.
    if requested_hw && !hw {
        for &head in &handles {
            if head.is_null() {
                reset_failed = true;
                continue;
            }
            let count = size(head);
            if !(2..=4096).contains(&count) || !set_ramp(head, count as usize, (1.0, 1.0, 1.0), set)
            {
                reset_failed = true;
            }
        }
    }
    let mut flags = if reset_failed { RESET_FAILED } else { 0 };
    if !hw && kelvin != 6500 {
        let mut data = [0u16; 768];
        let p = data.as_mut_ptr();
        night_ramp(256, rgb.0, rgb.1, rgb.2, 1.0, p, p.add(256), p.add(512));
        let mut table = [0u8; 768];
        for (dst, value) in table.iter_mut().zip(data) {
            *dst = (value >> 8) as u8;
        }
        ptr::copy_nonoverlapping(table.as_ptr(), lut, table.len());
        flags |= SOFTWARE;
    }
    flags
}
