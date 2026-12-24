//! Apply a software color lookup table to a canvas region.
use std::{ffi::c_int, ptr};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Rect {
    x0: c_int,
    y0: c_int,
    x1: c_int,
    y1: c_int,
}

/// `pixels` covers `height` rows of `stride` pixels; `lut` contains 3 × 256 bytes.
#[no_mangle]
pub(crate) unsafe extern "C" fn axia_display_apply_tint(
    pixels: *mut u32,
    width: c_int,
    height: c_int,
    stride: c_int,
    mut rect: Rect,
    lut: *const u8,
) {
    if pixels.is_null() || lut.is_null() || width <= 0 || height <= 0 || stride < width {
        return;
    }
    rect.x0 = rect.x0.max(0);
    rect.y0 = rect.y0.max(0);
    rect.x1 = rect.x1.min(width);
    rect.y1 = rect.y1.min(height);
    if rect.x1 <= rect.x0 || rect.y1 <= rect.y0 {
        return;
    }
    let end = (rect.y1 as usize - 1)
        .checked_mul(stride as usize)
        .and_then(|n| n.checked_add(rect.x1 as usize));
    if end.is_none_or(|n| n > isize::MAX as usize / std::mem::size_of::<u32>()) {
        return;
    }
    // Snapshot the table so even an aliased source cannot be invalidated by pixel writes.
    let mut table = [0u8; 768];
    ptr::copy_nonoverlapping(lut, table.as_mut_ptr(), table.len());
    for y in rect.y0..rect.y1 {
        let row = pixels.add(y as usize * stride as usize);
        for x in rect.x0..rect.x1 {
            let p = row.add(x as usize);
            let v = *p;
            *p = (v & 0xff00_0000)
                | (table[((v >> 16) & 255) as usize] as u32) << 16
                | (table[256 + ((v >> 8) & 255) as usize] as u32) << 8
                | table[512 + (v & 255) as usize] as u32;
        }
    }
}
