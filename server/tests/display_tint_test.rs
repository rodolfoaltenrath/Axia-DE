//! Verify software Night Light tint through the optimized production ABI.
use std::ffi::c_int;
#[repr(C)]
#[derive(Clone, Copy)]
struct Rect {
    x0: c_int,
    y0: c_int,
    x1: c_int,
    y1: c_int,
}
#[link(name = "axia_codecs", kind = "static")]
extern "C" {
    fn axia_display_apply_tint(
        pixels: *mut u32,
        width: c_int,
        height: c_int,
        stride: c_int,
        r: Rect,
        lut: *const u8,
    );
}
fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> Rect {
    Rect { x0, y0, x1, y1 }
}
fn table() -> [u8; 768] {
    let mut lut = [0; 768];
    for i in 0..256 {
        lut[i] = 255 - i as u8;
        lut[256 + i] = (i / 2) as u8;
        lut[512 + i] = (i as u8).wrapping_add(13);
    }
    lut
}
fn tint(v: u32, lut: &[u8; 768]) -> u32 {
    (v & 0xff00_0000)
        | (lut[((v >> 16) & 255) as usize] as u32) << 16
        | (lut[256 + ((v >> 8) & 255) as usize] as u32) << 8
        | lut[512 + (v & 255) as usize] as u32
}
#[test]
fn tinted_pixels_preserve_alpha_and_padding() {
    unsafe {
        let (w, h, stride) = (256, 3, 260);
        let lut = table();
        let mut pixels: Vec<u32> = (0..h * stride)
            .map(|i| {
                0x8100_0000
                    | ((i as u32 & 255) << 16)
                    | (((i * 13) as u32 & 255) << 8)
                    | ((i * 7) as u32 & 255)
            })
            .collect();
        let before = pixels.clone();
        axia_display_apply_tint(
            pixels.as_mut_ptr(),
            w,
            h,
            stride,
            rect(0, 0, w, h),
            lut.as_ptr(),
        );
        for y in 0..h {
            for x in 0..stride {
                let i = (y * stride + x) as usize;
                assert_eq!(
                    pixels[i],
                    if x < w {
                        tint(before[i], &lut)
                    } else {
                        before[i]
                    }
                );
            }
        }
    }
}
#[test]
fn clipping_and_invalid_buffers_leave_other_pixels_untouched() {
    unsafe {
        let lut = table();
        let mut pixels = vec![0x42aabbcc; 24];
        let before = pixels.clone();
        axia_display_apply_tint(
            pixels.as_mut_ptr(),
            5,
            4,
            6,
            rect(-5, 1, 3, 8),
            lut.as_ptr(),
        );
        for y in 0..4 {
            for x in 0..6 {
                let i = (y * 6 + x) as usize;
                assert_eq!(
                    pixels[i],
                    if y >= 1 && x < 3 {
                        tint(before[i], &lut)
                    } else {
                        before[i]
                    }
                );
            }
        }
        let valid = pixels.clone();
        axia_display_apply_tint(pixels.as_mut_ptr(), 5, 4, 4, rect(0, 0, 5, 4), lut.as_ptr());
        axia_display_apply_tint(
            pixels.as_mut_ptr(),
            5,
            4,
            6,
            rect(0, 0, 5, 4),
            std::ptr::null(),
        );
        axia_display_apply_tint(
            std::ptr::null_mut(),
            5,
            4,
            6,
            rect(0, 0, 5, 4),
            lut.as_ptr(),
        );
        axia_display_apply_tint(pixels.as_mut_ptr(), 5, 4, 6, rect(4, 3, 2, 1), lut.as_ptr());
        assert_eq!(pixels, valid);
    }
}
#[test]
fn randomized_regions_match_reference() {
    unsafe {
        let lut = table();
        let mut seed = 0x84b2c21du32;
        for _ in 0..2000 {
            let mut next = || {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                seed
            };
            let w = (next() % 37 + 1) as i32;
            let h = (next() % 31 + 1) as i32;
            let stride = w + (next() % 4) as i32;
            let r = rect(
                (next() % (w as u32 + 10)) as i32 - 5,
                (next() % (h as u32 + 10)) as i32 - 5,
                (next() % (w as u32 + 10)) as i32 - 5,
                (next() % (h as u32 + 10)) as i32 - 5,
            );
            let mut pixels: Vec<u32> = (0..stride * h).map(|_| next()).collect();
            let mut expected = pixels.clone();
            for y in 0..h {
                for x in 0..w {
                    if x >= r.x0 && x < r.x1 && y >= r.y0 && y < r.y1 {
                        let i = (y * stride + x) as usize;
                        expected[i] = tint(expected[i], &lut);
                    }
                }
            }
            axia_display_apply_tint(pixels.as_mut_ptr(), w, h, stride, r, lut.as_ptr());
            assert_eq!(pixels, expected);
        }
    }
}

#[test]
fn lookup_table_can_alias_pixels() {
    unsafe {
        let mut pixels: Vec<u32> = (0..192).map(|i| 0x80301200 | i).collect();
        let before = pixels.clone();
        let mut lut = [0u8; 768];
        std::ptr::copy_nonoverlapping(pixels.as_ptr().cast::<u8>(), lut.as_mut_ptr(), lut.len());
        axia_display_apply_tint(
            pixels.as_mut_ptr(),
            192,
            1,
            192,
            rect(0, 0, 192, 1),
            pixels.as_ptr().cast(),
        );
        for (actual, previous) in pixels.iter().zip(before) {
            assert_eq!(*actual, tint(previous, &lut));
        }
    }
}
