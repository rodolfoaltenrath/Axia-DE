//! Verify the production display rotation ABI without a physical monitor.
use std::ffi::c_int;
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
#[link(name = "axia_codecs", kind = "static")]
extern "C" {
    fn display_rotate_rect(r: Rect, w: c_int, h: c_int, rot: c_int) -> Rect;
    fn display_rotate_copy(src: *const Canvas, r: Rect, dst: *mut Canvas, rot: c_int);
    fn display_rotate_copy_at(
        px: *const u32,
        stride: c_int,
        ox: c_int,
        oy: c_int,
        r: Rect,
        w: c_int,
        h: c_int,
        dst: *mut Canvas,
        rot: c_int,
    );
    fn display_unrotate_point(rot: c_int, x: f64, y: f64, ox: *mut f64, oy: *mut f64);
}
fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> Rect {
    Rect { x0, y0, x1, y1 }
}
#[test]
fn rotations_copy_partial_and_full_frames_with_padding() {
    unsafe {
        let (w, h) = (7, 5);
        let stride = 11;
        let source: Vec<u32> = (0..h * stride).map(|v| v as u32 + 1).collect();
        for rot in 0..4 {
            let (dw, dh) = if rot % 2 == 0 { (w, h) } else { (h, w) };
            let ds = dw + 3;
            let mut pixels = vec![0xabcdef01u32; (ds * dh + 4) as usize];
            let mut dst = Canvas {
                px: pixels.as_mut_ptr(),
                w: dw,
                h: dh,
                stride: ds,
                clip: rect(0, 0, dw, dh),
            };
            let src = Canvas {
                px: source.as_ptr() as *mut _,
                w,
                h,
                stride,
                clip: rect(0, 0, w, h),
            };
            let area = rect(1, 1, 6, 4);
            display_rotate_copy(&src, area, &mut dst, rot);
            let mut expected = vec![0xabcdef01u32; pixels.len()];
            for y in area.y0..area.y1 {
                for x in area.x0..area.x1 {
                    let (dx, dy) = match rot {
                        0 => (x, y),
                        1 => (h - 1 - y, x),
                        2 => (w - 1 - x, h - 1 - y),
                        _ => (y, w - 1 - x),
                    };
                    expected[(dy * ds + dx) as usize] = source[(y * stride + x) as usize];
                }
            }
            assert_eq!(pixels, expected, "rotation {rot}");
            let bounds = display_rotate_rect(area, w, h, rot);
            let expected_bounds = match rot {
                0 => area,
                1 => rect(1, 1, 4, 6),
                2 => rect(1, 1, 6, 4),
                _ => rect(1, 1, 4, 6),
            };
            assert_eq!(bounds, expected_bounds);
            let (mut x, mut y) = (0.0, 0.0);
            display_unrotate_point(rot, 0.2, 0.3, &mut x, &mut y);
            let (ex, ey) = match rot {
                0 => (0.2, 0.3),
                1 => (0.3, 0.8),
                2 => (0.8, 0.7),
                _ => (0.7, 0.2),
            };
            assert!((x - ex).abs() < 1e-9 && (y - ey).abs() < 1e-9);
        }
    }
}
#[test]
fn subregion_origins_clipping_and_invalid_buffers() {
    unsafe {
        let (w, h) = (6, 5);
        let ox = 2;
        let oy = 1;
        let stride = 5;
        let source: Vec<u32> = (0..stride * 3).map(|v| v as u32 + 10).collect();
        for rot in 0..4 {
            let (dw, dh) = if rot % 2 == 0 { (w, h) } else { (h, w) };
            let ds = dw + 2;
            let mut pixels = vec![0x99999999; (ds * dh) as usize];
            let mut dst = Canvas {
                px: pixels.as_mut_ptr(),
                w: dw,
                h: dh,
                stride: ds,
                clip: Rect::default(),
            };
            let area = rect(ox, oy, 6, 4);
            display_rotate_copy_at(source.as_ptr(), stride, ox, oy, area, w, h, &mut dst, rot);
            let mut expected = vec![0x99999999; pixels.len()];
            for y in area.y0..area.y1 {
                for x in area.x0..area.x1 {
                    let (dx, dy) = match rot {
                        0 => (x, y),
                        1 => (h - 1 - y, x),
                        2 => (w - 1 - x, h - 1 - y),
                        _ => (y, w - 1 - x),
                    };
                    expected[(dy * ds + dx) as usize] =
                        source[((y - oy) * stride + x - ox) as usize];
                }
            }
            assert_eq!(pixels, expected, "origin rotation {rot}");
            display_rotate_copy_at(
                source.as_ptr(),
                stride,
                ox,
                oy,
                rect(1, 1, 6, 4),
                w,
                h,
                &mut dst,
                rot,
            );
            assert_eq!(pixels, expected, "invalid source origin must not write");
            dst.stride = dw - 1;
            display_rotate_copy_at(source.as_ptr(), stride, ox, oy, area, w, h, &mut dst, rot);
            assert_eq!(
                pixels, expected,
                "invalid destination stride must not write"
            );
        }
        let mut pixels = vec![0u32; (w * h) as usize];
        let mut dst = Canvas {
            px: pixels.as_mut_ptr(),
            w,
            h,
            stride: w,
            clip: Rect::default(),
        };
        let full: Vec<u32> = (1..=w * h).map(|n| n as u32).collect();
        display_rotate_copy_at(
            full.as_ptr(),
            w,
            0,
            0,
            rect(-5, -4, 2, 2),
            w,
            h,
            &mut dst,
            0,
        );
        assert_eq!(
            (
                pixels[0],
                pixels[1],
                pixels[w as usize],
                pixels[w as usize + 1]
            ),
            (1, 2, 7, 8)
        );
        assert_eq!(pixels.iter().filter(|&&p| p != 0).count(), 4);
    }
}

#[test]
fn aliases_of_rotation_and_missing_buffers_are_safe() {
    unsafe {
        let area = rect(1, 2, 4, 5);
        assert_eq!(
            display_rotate_rect(area, 6, 7, -1),
            display_rotate_rect(area, 6, 7, 3)
        );
        assert_eq!(display_rotate_rect(area, 6, 7, 4), area);
        let (mut x, mut y) = (-1.0, -1.0);
        display_unrotate_point(-1, 0.2, 0.3, &mut x, &mut y);
        assert!((x - 0.7).abs() < 1e-9 && (y - 0.2).abs() < 1e-9);
        let mut pixels = vec![17u32; 9];
        let mut dst = Canvas {
            px: pixels.as_mut_ptr(),
            w: 3,
            h: 3,
            stride: 3,
            clip: Rect::default(),
        };
        display_rotate_copy_at(
            std::ptr::null(),
            3,
            0,
            0,
            rect(0, 0, 3, 3),
            3,
            3,
            &mut dst,
            0,
        );
        display_rotate_copy_at(
            pixels.as_ptr(),
            0,
            0,
            0,
            rect(0, 0, 3, 3),
            3,
            3,
            &mut dst,
            0,
        );
        display_rotate_copy(std::ptr::null(), area, &mut dst, 0);
        assert_eq!(pixels, vec![17; 9]);
    }
}
