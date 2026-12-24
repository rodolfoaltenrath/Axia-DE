//! Software display rotation, retaining the canvas ABI used by the compositor.
use std::{ffi::c_int, ptr};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Rect {
    x0: c_int,
    y0: c_int,
    x1: c_int,
    y1: c_int,
}
#[repr(C)]
struct Canvas {
    px: *mut u32,
    w: c_int,
    h: c_int,
    stride: c_int,
    clip: Rect,
}

#[no_mangle]
extern "C" fn display_rotate_rect(r: Rect, lw: c_int, lh: c_int, rot: c_int) -> Rect {
    match rot & 3 {
        1 => Rect {
            x0: lh.wrapping_sub(r.y1),
            y0: r.x0,
            x1: lh.wrapping_sub(r.y0),
            y1: r.x1,
        },
        2 => Rect {
            x0: lw.wrapping_sub(r.x1),
            y0: lh.wrapping_sub(r.y1),
            x1: lw.wrapping_sub(r.x0),
            y1: lh.wrapping_sub(r.y0),
        },
        3 => Rect {
            x0: r.y0,
            y0: lw.wrapping_sub(r.x1),
            x1: r.y1,
            y1: lw.wrapping_sub(r.x0),
        },
        _ => r,
    }
}

/// The source starts at (ox, oy); the caller guarantees its allocation covers the requested region.
#[no_mangle]
unsafe extern "C" fn display_rotate_copy_at(
    px: *const u32,
    stride: c_int,
    ox: c_int,
    oy: c_int,
    mut r: Rect,
    lw: c_int,
    lh: c_int,
    dst: *mut Canvas,
    rot: c_int,
) {
    let Some(dst) = dst.as_ref() else {
        return;
    };
    if px.is_null() || dst.px.is_null() || stride <= 0 || lw <= 0 || lh <= 0 || dst.stride <= 0 {
        return;
    }
    r.x0 = r.x0.max(0);
    r.y0 = r.y0.max(0);
    r.x1 = r.x1.min(lw);
    r.y1 = r.y1.min(lh);
    if r.x1 <= r.x0 || r.y1 <= r.y0 {
        return;
    }
    let sx0 = r.x0 as i64 - ox as i64;
    let sx1 = r.x1 as i64 - ox as i64;
    let sy0 = r.y0 as i64 - oy as i64;
    let sy1 = r.y1 as i64 - oy as i64;
    if sx0 < 0 || sy0 < 0 || sx1 > stride as i64 {
        return;
    }
    let rot = rot & 3;
    let (dw, dh) = if rot & 1 != 0 { (lh, lw) } else { (lw, lh) };
    if dst.w < dw || dst.h < dh || dst.stride < dst.w {
        return;
    }
    // Validate arithmetic before touching either buffer; allocations remain the caller's contract.
    let src_end = (sy1 as usize - 1)
        .checked_mul(stride as usize)
        .and_then(|n| n.checked_add(sx1 as usize));
    let dst_end = (dh as usize - 1)
        .checked_mul(dst.stride as usize)
        .and_then(|n| n.checked_add(dw as usize));
    let max_elements = isize::MAX as usize / std::mem::size_of::<u32>();
    if src_end.is_none_or(|n| n > max_elements) || dst_end.is_none_or(|n| n > max_elements) {
        return;
    }
    for y in r.y0..r.y1 {
        let source = px.add(((y as i64 - oy as i64) as usize) * stride as usize);
        if rot == 0 {
            let target = dst.px.add(y as usize * dst.stride as usize + r.x0 as usize);
            ptr::copy_nonoverlapping(source.add(sx0 as usize), target, (r.x1 - r.x0) as usize);
            continue;
        }
        match rot {
            1 => {
                let column = dst.px.add((lh - 1 - y) as usize);
                for x in r.x0..r.x1 {
                    *column.add(x as usize * dst.stride as usize) =
                        *source.add((x as i64 - ox as i64) as usize);
                }
            }
            2 => {
                let row = dst.px.add((lh - 1 - y) as usize * dst.stride as usize);
                for x in r.x0..r.x1 {
                    *row.add((lw - 1 - x) as usize) = *source.add((x as i64 - ox as i64) as usize);
                }
            }
            _ => {
                let column = dst.px.add(y as usize);
                for x in r.x0..r.x1 {
                    *column.add((lw - 1 - x) as usize * dst.stride as usize) =
                        *source.add((x as i64 - ox as i64) as usize);
                }
            }
        }
    }
}

#[no_mangle]
unsafe extern "C" fn display_rotate_copy(
    src: *const Canvas,
    r: Rect,
    dst: *mut Canvas,
    rot: c_int,
) {
    if let Some(src) = src.as_ref() {
        display_rotate_copy_at(src.px, src.stride, 0, 0, r, src.w, src.h, dst, rot);
    }
}
#[no_mangle]
unsafe extern "C" fn display_unrotate_point(
    rot: c_int,
    px: f64,
    py: f64,
    lx: *mut f64,
    ly: *mut f64,
) {
    let (x, y) = match rot & 3 {
        1 => (py, 1.0 - px),
        2 => (1.0 - px, 1.0 - py),
        3 => (1.0 - py, px),
        _ => (px, py),
    };
    if !lx.is_null() {
        *lx = x;
    }
    if !ly.is_null() {
        *ly = y;
    }
}
