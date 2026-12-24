//! Exercise the multi-monitor geometry ABI without changing physical displays.
use std::ffi::{c_double, c_float, c_int};

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect {
    x0: c_int,
    y0: c_int,
    x1: c_int,
    y1: c_int,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct ORect {
    x: c_int,
    y: c_int,
    w: c_int,
    h: c_int,
}
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct OutView {
    x: c_int,
    y: c_int,
    w: c_int,
    h: c_int,
    pw: c_int,
    ph: c_int,
    k: c_double,
    dx: c_int,
    dy: c_int,
}
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct LayoutOutput {
    view: OutView,
    rect: ORect,
    placed: c_int,
}
#[link(name = "axia_codecs", kind = "static")]
extern "C" {
    fn axia_display_plan_layout(
        outputs: *mut LayoutOutput,
        n: c_int,
        mirror: c_int,
        bw: *mut c_int,
        bh: *mut c_int,
    ) -> c_int;
    fn out_scale_valid(pct: c_int) -> c_int;
    fn out_scale_round(f: c_double) -> c_int;
    fn out_scale_recommended(pw: c_int, ph: c_int, mw: c_int, mh: c_int) -> c_int;
    fn out_logical_size(pw: c_int, ph: c_int, pct: c_int, w: *mut c_int, h: *mut c_int);
    fn out_view(x: c_int, y: c_int, pw: c_int, ph: c_int, pct: c_int) -> OutView;
    fn out_view_mirror(lw: c_int, lh: c_int, pw: c_int, ph: c_int) -> OutView;
    fn out_to_phys(
        v: *const OutView,
        x: c_double,
        y: c_double,
        px: *mut c_double,
        py: *mut c_double,
    );
    fn out_to_logical(
        v: *const OutView,
        x: c_double,
        y: c_double,
        lx: *mut c_double,
        ly: *mut c_double,
    );
    fn out_phys_rect(v: *const OutView, x0: c_float, y0: c_float, x1: c_float, y1: c_float)
        -> Rect;
    fn out_logical_box(
        v: *const OutView,
        r: Rect,
        x0: *mut c_float,
        y0: *mut c_float,
        x1: *mut c_float,
        y1: *mut c_float,
    );
    fn out_snap(
        r: *const ORect,
        n: c_int,
        moving: c_int,
        x: c_int,
        y: c_int,
        snap: c_int,
        ox: *mut c_int,
        oy: *mut c_int,
    );
    fn out_fits(r: *const ORect, n: c_int, moving: c_int, x: c_int, y: c_int) -> c_int;
    fn out_valid(r: *const ORect, n: c_int) -> c_int;
    fn out_fix(r: *mut ORect, n: c_int);
    fn out_normalize(r: *mut ORect, n: c_int, w: *mut c_int, h: *mut c_int);
    fn out_auto(r: *mut ORect, n: c_int);
    fn out_at(r: *const ORect, n: c_int, x: c_int, y: c_int) -> c_int;
    fn out_clamp(r: *const ORect, n: c_int, x: *mut c_int, y: *mut c_int);
    fn out_best(
        r: *const ORect,
        n: c_int,
        x0: c_float,
        y0: c_float,
        x1: c_float,
        y1: c_float,
    ) -> c_int;
}
fn r(x: i32, y: i32, w: i32, h: i32) -> ORect {
    ORect { x, y, w, h }
}
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} != {b}");
}

#[test]
fn scale_and_logical_size() {
    unsafe {
        for p in [100, 125, 150, 175, 200] {
            assert_ne!(out_scale_valid(p), 0);
        }
        for p in [0, 75, 110, 225] {
            assert_eq!(out_scale_valid(p), 0);
        }
        for (value, expected) in [
            (1.0, 100),
            (1.12, 100),
            (1.13, 125),
            (1.37, 125),
            (1.38, 150),
            (1.62, 150),
            (1.63, 175),
            (1.9, 200),
            (3.0, 200),
            (0.5, 100),
            (-1.0, 100),
        ] {
            assert_eq!(out_scale_round(value), expected);
        }
        for (pw, ph, mw, mh, expected) in [
            (1920, 1080, 531, 299, 100),
            (2560, 1440, 597, 336, 100),
            (3840, 2160, 597, 336, 150),
            (3840, 2160, 344, 194, 200),
            (1920, 1080, 344, 194, 125),
            (2880, 1800, 302, 189, 200),
            (1366, 768, 293, 165, 100),
            (1920, 1080, 0, 0, 100),
            (1920, 1080, 10, 6, 100),
            (1280, 800, 325, 203, 100),
        ] {
            assert_eq!(out_scale_recommended(pw, ph, mw, mh), expected);
        }
        for (pw, ph, scale, w, h) in [
            (3840, 2160, 150, 2560, 1440),
            (2560, 1600, 175, 1463, 914),
            (1366, 768, 125, 1093, 614),
            (1920, 1080, 133, 1920, 1080),
        ] {
            let (mut a, mut b) = (0, 0);
            out_logical_size(pw, ph, scale, &mut a, &mut b);
            assert_eq!((a, b), (w, h));
        }
    }
}

#[test]
fn views_and_damage() {
    unsafe {
        let v = out_view(1280, 0, 3840, 2160, 150);
        assert_eq!((v.w, v.h, v.dx, v.dy), (2560, 1440, 0, 0));
        near(v.k, 1.5);
        let (mut px, mut py, mut lx, mut ly) = (0.0, 0.0, 0.0, 0.0);
        for (x, y) in [(1280.0, 0.0), (1380.5, 10.0)] {
            out_to_phys(&v, x, y, &mut px, &mut py);
            out_to_logical(&v, px, py, &mut lx, &mut ly);
            near(lx, x);
            near(ly, y);
        }
        near(px, 150.75);
        near(py, 15.0);
        out_to_logical(&v, 3840.0, 2160.0, &mut lx, &mut ly);
        near(lx, 3840.0);
        near(ly, 1440.0);
        for i in 0..50 {
            let (x, y) = (1280.0 + i as f64 * 37.25, i as f64 * 11.5);
            out_to_phys(&v, x, y, &mut px, &mut py);
            out_to_logical(&v, px, py, &mut lx, &mut ly);
            near(lx, x);
            near(ly, y);
        }
        assert_eq!(
            out_phys_rect(&v, 1290.0, 10.0, 1300.0, 20.0),
            Rect {
                x0: 14,
                y0: 14,
                x1: 31,
                y1: 31
            }
        );
        let empty = out_phys_rect(&v, 0.0, 0.0, 1280.0, 800.0);
        assert!(empty.x1 <= empty.x0);
        assert_eq!(
            out_phys_rect(&v, 1000.0, -50.0, 5000.0, 3000.0),
            Rect {
                x0: 0,
                y0: 0,
                x1: 3840,
                y1: 2160
            }
        );
        let one = out_view(0, 0, 1280, 800, 100);
        assert_eq!(
            out_phys_rect(&one, 10.5, 10.0, 20.0, 20.5),
            Rect {
                x0: 10,
                y0: 10,
                x1: 20,
                y1: 21
            }
        );
        let (mut a, mut b, mut c, mut d) = (0.0, 0.0, 0.0, 0.0);
        out_logical_box(
            &v,
            Rect {
                x0: 15,
                y0: 15,
                x1: 30,
                y1: 30,
            },
            &mut a,
            &mut b,
            &mut c,
            &mut d,
        );
        assert_eq!((a, b, c, d), (1290.0, 10.0, 1300.0, 20.0));
        out_logical_box(
            &v,
            Rect {
                x0: 1,
                y0: 1,
                x1: 2,
                y1: 2,
            },
            &mut a,
            &mut b,
            &mut c,
            &mut d,
        );
        assert_eq!((a, b, c, d), (1280.0, 0.0, 1282.0, 2.0));
        let q = out_view(0, 0, 1920, 1080, 125);
        assert_eq!((q.w, q.h), (1536, 864));
        near(q.k, 1.25);
        let m = out_view_mirror(1280, 800, 1920, 1080);
        near(m.k, 1.35);
        assert_eq!((m.dx, m.dy, m.x, m.w), (96, 0, 0, 1280));
        for (x, y, ex, ey) in [(0.0, 0.0, 96.0, 0.0), (1280.0, 800.0, 1824.0, 1080.0)] {
            out_to_phys(&m, x, y, &mut px, &mut py);
            near(px, ex);
            near(py, ey);
        }
        let same = out_view_mirror(1280, 800, 1280, 800);
        near(same.k, 1.0);
        assert_eq!((same.dx, same.dy), (0, 0));
        let tall = out_view_mirror(1280, 800, 1280, 1024);
        near(tall.k, 1.0);
        assert_eq!((tall.dx, tall.dy), (0, 112));
    }
}

unsafe fn snap(rects: &[ORect], moving: i32, x: i32, y: i32, margin: i32) -> (i32, i32) {
    let (mut a, mut b) = (0, 0);
    out_snap(
        rects.as_ptr(),
        rects.len() as i32,
        moving,
        x,
        y,
        margin,
        &mut a,
        &mut b,
    );
    (a, b)
}
fn overlap(a: ORect, b: ORect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}
#[test]
fn arrangements() {
    unsafe {
        let mut a = [r(0, 0, 1280, 800), r(0, 0, 2560, 1440), r(0, 0, 1920, 1080)];
        assert_eq!(snap(&a[..2], 1, 1300, 12, 24), (1280, 0));
        let (x, y) = snap(&a[..2], 1, 1500, 2000, 24);
        assert!(y == 800 || x == 1280);
        assert!(!overlap(a[0], r(x, y, 2560, 1440)));
        assert_eq!(snap(&a[..2], 1, -2000, 100, 24), (-2560, 100));
        assert_eq!(snap(&a[..2], 1, -635, -1500, 24), (-640, -1440));
        assert_eq!(snap(&a[..2], 1, 1300, 12, 0), (1280, 12));
        let corner = snap(&a[..2], 1, 1280, 900, 0);
        assert!(corner == (1280, 799) || corner == (1279, 800));
        a[1].x = 1280;
        let (x, y) = snap(&a, 2, 1400, 100, 24);
        for other in &a[..2] {
            assert!(!overlap(*other, r(x, y, 1920, 1080)));
        }
        let mut f = [r(0, 0, 1280, 800), r(1000, 0, 2560, 1440)];
        out_fix(f.as_mut_ptr(), 2);
        assert_eq!((f[0].x, f[0].y, f[1].x, f[1].y), (0, 0, 1280, 0));
        let mut gap = [r(0, 0, 1024, 768), r(1280, 0, 1920, 1080)];
        out_fix(gap.as_mut_ptr(), 2);
        assert_eq!((gap[1].x, gap[1].y), (1024, 0));
        let q = [r(0, 0, 1280, 800), r(0, 0, 1920, 1080)];
        for (x, y, fit) in [
            (1280, 0, true),
            (1280, 799, true),
            (-320, 800, true),
            (1280, 800, false),
            (1281, 0, false),
            (1000, 0, false),
        ] {
            assert_eq!(out_fits(q.as_ptr(), 2, 1, x, y) != 0, fit);
        }
        assert_eq!(snap(&q, 1, -320, 800, 0), (-320, 800));
        assert_eq!(snap(&q, 1, 1280, 500, 0), (1280, 500));
        let mut chain = [
            r(0, 0, 1280, 800),
            r(3200, 0, 1024, 768),
            r(1280, 0, 1920, 1080),
        ];
        assert_ne!(out_valid(chain.as_ptr(), 3), 0);
        out_fix(chain.as_mut_ptr(), 3);
        assert_eq!(
            (chain[1].x, chain[1].y, chain[2].x, chain[2].y),
            (3200, 0, 1280, 0)
        );
        for bad in [
            [r(0, 0, 1280, 800), r(1300, 0, 1920, 1080)],
            [r(0, 0, 1280, 800), r(1200, 0, 1920, 1080)],
        ] {
            assert_eq!(out_valid(bad.as_ptr(), 2), 0);
        }
        let mut n = [r(0, 0, 1280, 800), r(-2560, -200, 2560, 1440)];
        let (mut w, mut h) = (0, 0);
        out_normalize(n.as_mut_ptr(), 2, &mut w, &mut h);
        assert_eq!(
            (n[0].x, n[0].y, n[1].x, n[1].y, w, h),
            (2560, 200, 0, 0, 3840, 1440)
        );
        let mut auto = [r(9, 9, 1280, 800), r(9, 9, 1920, 1080), r(9, 9, 800, 600)];
        out_auto(auto.as_mut_ptr(), 3);
        assert_eq!(
            (auto[0].x, auto[1].x, auto[2].x, auto[2].y),
            (0, 1280, 3200, 0)
        );
    }
}
#[test]
fn pointer_and_windows() {
    unsafe {
        let screens = [r(0, 0, 1280, 800), r(1280, 0, 1920, 1080)];
        for (x, y, expected) in [(0, 0, 0), (1279, 799, 0), (1280, 799, 1), (100, 900, -1)] {
            assert_eq!(out_at(screens.as_ptr(), 2, x, y), expected);
        }
        for (x, y, ex, ey) in [
            (100, 900, 100, 799),
            (1290, 1000, 1290, 1000),
            (1270, 1000, 1280, 1000),
            (-50, -50, 0, 0),
            (9999, 9999, 3199, 1079),
        ] {
            let (mut a, mut b) = (x, y);
            out_clamp(screens.as_ptr(), 2, &mut a, &mut b);
            assert_eq!((a, b), (ex, ey));
        }
        for (x0, y0, x1, y1, expected) in [
            (1000., 100., 1500., 400., 0),
            (1100., 100., 1700., 400., 1),
            (5000., 0., 6000., 10., -1),
        ] {
            assert_eq!(out_best(screens.as_ptr(), 2, x0, y0, x1, y1), expected);
        }
    }
}

#[test]
fn boundaries_and_aliased_output_positions() {
    unsafe {
        let mut screens = [r(0, 0, 1280, 800), r(0, 0, 1920, 1080)];
        let p = screens.as_mut_ptr();
        out_snap(
            p,
            2,
            1,
            1300,
            12,
            24,
            &raw mut (*p.add(1)).x,
            &raw mut (*p.add(1)).y,
        );
        assert_eq!((screens[1].x, screens[1].y), (1280, 0));
        let mut chain: Vec<_> = (0..64).map(|i| r(i * 100, 0, 100, 100)).collect();
        assert_ne!(out_valid(chain.as_ptr(), chain.len() as i32), 0);
        chain[32].x += 1;
        assert_eq!(out_valid(chain.as_ptr(), chain.len() as i32), 0);
        assert_eq!(out_valid(std::ptr::null(), 2), 0);
        assert_eq!(out_valid(screens.as_ptr(), 65), 0);
        let (mut width, mut height) = (1, 1);
        out_normalize(std::ptr::null_mut(), -1, &mut width, &mut height);
        assert_eq!((width, height), (0, 0));
        assert_eq!(out_at(std::ptr::null(), 0, 0, 0), -1);
        let extreme = [r(i32::MAX - 10, i32::MAX - 10, 100, 100)];
        assert_eq!(out_at(extreme.as_ptr(), 1, i32::MAX, i32::MAX), 0);
        for (threshold, lower, upper) in [
            (1.125_f64, 100, 125),
            (1.375, 125, 150),
            (1.625, 150, 175),
            (1.875, 175, 200),
        ] {
            assert_eq!(
                out_scale_round(f64::from_bits(threshold.to_bits() - 1)),
                lower
            );
            assert_eq!(out_scale_round(threshold), upper);
            assert_eq!(
                out_scale_round(f64::from_bits(threshold.to_bits() + 1)),
                upper
            );
        }
        assert_eq!(out_scale_round(f64::NAN), 100);
        assert_eq!(out_scale_round(f64::INFINITY), 200);
        let (mut x, mut y) = (9, 10);
        out_snap(std::ptr::null(), 2, 0, 0, 0, 0, &mut x, &mut y);
        assert_eq!((x, y), (9, 10));
    }
}

#[test]
fn snapping_and_pointer_remain_on_a_display_for_many_positions() {
    unsafe {
        let screens = [r(-1200, 300, 1200, 800), r(0, 0, 1900, 1100)];
        let mut seed = 0x8a31_f217u32;
        for _ in 0..5000 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let x = (seed % 12001) as i32 - 6000;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let y = (seed % 10001) as i32 - 5000;
            let (sx, sy) = snap(&screens, 1, x, y, 24);
            assert_ne!(out_fits(screens.as_ptr(), 2, 1, sx, sy), 0);
            let (mut px, mut py) = (x, y);
            out_clamp(screens.as_ptr(), 2, &mut px, &mut py);
            assert!(out_at(screens.as_ptr(), 2, px, py) >= 0);
        }
    }
}

#[test]
fn plan_layout_handles_extend_mirror_and_invalid_input() {
    unsafe {
        let alignment = std::mem::align_of::<LayoutOutput>();
        assert_eq!(
            std::mem::size_of::<LayoutOutput>(),
            (60 + alignment - 1) & !(alignment - 1)
        );
        assert_eq!(std::mem::offset_of!(LayoutOutput, rect), 40);
        assert_eq!(std::mem::offset_of!(LayoutOutput, placed), 56);
        let mut outputs = [
            LayoutOutput {
                view: out_view(0, 0, 1280, 800, 100),
                rect: r(20, 30, 1280, 800),
                placed: 1,
            },
            LayoutOutput {
                view: out_view(0, 0, 1920, 1080, 100),
                rect: r(0, 0, 1920, 1080),
                placed: 0,
            },
            LayoutOutput {
                view: out_view(0, 0, 800, 600, 100),
                rect: r(-800, 0, 800, 600),
                placed: 1,
            },
        ];
        let original = outputs;
        let (mut bw, mut bh) = (-1, -1);
        assert_eq!(
            axia_display_plan_layout(outputs.as_mut_ptr(), 3, 0, &mut bw, &mut bh),
            0
        );
        assert_eq!(
            (
                outputs[0].view.x,
                outputs[1].view.x,
                outputs[2].view.x,
                bw,
                bh
            ),
            (800, 2080, 0, 4000, 1080)
        );
        let mut mirror = original;
        assert_eq!(
            axia_display_plan_layout(mirror.as_mut_ptr(), 3, 1, &mut bw, &mut bh),
            0
        );
        assert_eq!(
            (
                bw,
                bh,
                mirror[1].view.w,
                mirror[1].view.h,
                mirror[1].view.dx
            ),
            (1280, 800, 1280, 800, 96)
        );
        near(mirror[1].view.k, 1.35);
        let before = (mirror[0].view.w, mirror[1].view.dx, bw, bh);
        assert_eq!(
            axia_display_plan_layout(mirror.as_mut_ptr(), 5, 0, &mut bw, &mut bh),
            -1
        );
        assert_eq!(
            axia_display_plan_layout(std::ptr::null_mut(), 1, 0, &mut bw, &mut bh),
            -1
        );
        assert_eq!((mirror[0].view.w, mirror[1].view.dx, bw, bh), before);
    }
}
