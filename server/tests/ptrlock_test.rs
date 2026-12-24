//! Production pointer-lock and testbench shortcut ABIs, without a graphical session.
use std::ptr;
extern "C" {
    fn ptrlock_step(
        active: *mut i32,
        spent: *mut i32,
        oneshot: i32,
        pointer_on: i32,
        keyboard_on: i32,
    ) -> i32;
    fn ptrlock_escape(active: *mut i32, spent: *mut i32) -> i32;
    fn ptrlock_confine(
        x: *mut i32,
        y: *mut i32,
        ox: f32,
        oy: f32,
        width: i32,
        height: i32,
        sx: f32,
        sy: f32,
    );
    fn tb_lock_key(key: u32, pressed: i32, ctrl: i32, locked: i32, pointer_in: i32) -> i32;
    fn tb_lock_over(locked: i32, since_ms: f64, now_ms: f64) -> i32;
}

#[test]
fn confinement_respects_fractional_half_open_scaled_bounds() {
    unsafe {
        let (mut x, mut y) = (-100, 100);
        ptrlock_confine(&mut x, &mut y, -2.5, 4.25, 10, 8, 1.5, 0.5);
        assert_eq!((x, y), (-2, 8));
        (x, y) = (100, -100);
        ptrlock_confine(&mut x, &mut y, -2.5, 4.25, 10, 8, 1.5, 0.5);
        assert_eq!((x, y), (12, 5));
        (x, y) = (12, 8);
        ptrlock_confine(&mut x, &mut y, -2.5, 4.25, 10, 8, 1.5, 0.5);
        assert_eq!((x, y), (12, 8));
    }
}

#[test]
fn confinement_ignores_empty_invalid_and_unrepresentable_rectangles() {
    unsafe {
        for (ox, oy, w, h, sx, sy) in [
            (0., 0., 0, 10, 1., 1.),
            (0., 0., 10, 0, 1., 1.),
            (0., 0., 10, 10, -1., 1.),
            (f32::NAN, 0., 10, 10, 1., 1.),
            (0., f32::INFINITY, 10, 10, 1., 1.),
            (i32::MAX as f32, 0., 1, 1, 1., 1.),
            (i32::MIN as f32, 0., 0, 1, 1., 1.),
        ] {
            let (mut x, mut y) = (42, -42);
            ptrlock_confine(&mut x, &mut y, ox, oy, w, h, sx, sy);
            assert_eq!((x, y), (42, -42));
        }
        let mut x = 4;
        ptrlock_confine(&mut x, ptr::null_mut(), 0., 0., 1, 1, 1., 1.);
        assert_eq!(x, 4);
        let mut shared = -20;
        let p = ptr::addr_of_mut!(shared);
        ptrlock_confine(p, p, 10., 20., 10, 10, 1., 1.);
        assert_eq!(shared, 19); // sequential C writes: x lower, y lower, x upper
    }
}

#[test]
fn confinement_matches_reference_over_a_grid_of_rectangles() {
    unsafe {
        for ox in [-5.5_f32, -1., 0.25, 2., 7.75] {
            for oy in [-2.25_f32, 0., 3.5] {
                for width in [0, 1, 3, 12] {
                    for height in [0, 1, 5] {
                        for scale in [0.5_f32, 1., 1.25, 2.] {
                            for (x, y) in [(-50, 50), (0, 0), (50, -50), (3, 4)] {
                                let (x0, y0) = (ox.ceil() as i32, oy.ceil() as i32);
                                let x1 = (ox + width as f32 * scale).ceil() as i32 - 1;
                                let y1 = (oy + height as f32 * scale).ceil() as i32 - 1;
                                let expected = if x1 < x0 || y1 < y0 {
                                    (x, y)
                                } else {
                                    (x.clamp(x0, x1), y.clamp(y0, y1))
                                };
                                let (mut actual_x, mut actual_y) = (x, y);
                                ptrlock_confine(
                                    &mut actual_x,
                                    &mut actual_y,
                                    ox,
                                    oy,
                                    width,
                                    height,
                                    scale,
                                    scale,
                                );
                                assert_eq!((actual_x, actual_y), expected);
                            }
                        }
                    }
                }
            }
        }
    }
}
const SAME: i32 = 0;
const ON: i32 = 1;
const OFF: i32 = 2;
#[test]
fn persistent_lock_tracks_both_pointer_and_keyboard_focus() {
    unsafe {
        let (mut active, mut spent) = (0, 0);
        assert_eq!(ptrlock_step(&mut active, &mut spent, 0, 1, 0), SAME);
        assert_eq!(ptrlock_step(&mut active, &mut spent, 0, 0, 1), SAME);
        assert_eq!(ptrlock_step(&mut active, &mut spent, 0, 1, 1), ON);
        assert_eq!((active, spent), (1, 0));
        assert_eq!(ptrlock_step(&mut active, &mut spent, 0, 1, 1), SAME);
        assert_eq!(ptrlock_step(&mut active, &mut spent, 0, 1, 0), OFF);
        assert_eq!((active, spent), (0, 0));
        assert_eq!(ptrlock_step(&mut active, &mut spent, 0, 1, 1), ON);
        assert_eq!(ptrlock_step(&mut active, &mut spent, 0, 0, 1), OFF);
        assert_eq!((active, spent), (0, 0));
    }
}
#[test]
fn one_shot_and_escape_cannot_rearm() {
    unsafe {
        let (mut active, mut spent) = (0, 0);
        assert_eq!(ptrlock_step(&mut active, &mut spent, 1, 1, 1), ON);
        assert_eq!(ptrlock_step(&mut active, &mut spent, 1, 1, 0), OFF);
        assert_eq!((active, spent), (0, 1));
        assert_eq!(ptrlock_step(&mut active, &mut spent, 1, 1, 1), SAME);
        (active, spent) = (1, 0);
        assert_eq!(ptrlock_escape(&mut active, &mut spent), OFF);
        assert_eq!((active, spent), (0, 1));
        assert_eq!(ptrlock_step(&mut active, &mut spent, 0, 1, 1), SAME);
        assert_eq!(ptrlock_escape(&mut active, &mut spent), SAME);
        assert_eq!(spent, 1);
    }
}
#[test]
fn abi_accepts_nonzero_flags_null_and_aliased_outputs() {
    unsafe {
        let (mut active, mut spent) = (0, 0);
        assert_eq!(ptrlock_step(&mut active, &mut spent, 0, -3, 2), ON);
        assert_eq!(active, 1);
        assert_eq!(ptrlock_step(ptr::null_mut(), &mut spent, 0, 0, 0), SAME);
        assert_eq!(ptrlock_escape(&mut active, ptr::null_mut()), SAME);
        assert_eq!((active, spent), (1, 0));
        let mut shared = 1;
        let p = ptr::addr_of_mut!(shared);
        assert_eq!(ptrlock_escape(p, p), OFF);
        assert_eq!(shared, 1);
        shared = 0;
        let p = ptr::addr_of_mut!(shared);
        assert_eq!(ptrlock_step(p, p, 0, 1, 1), ON);
        assert_eq!(shared, 1);
    }
}
#[test]
fn testbench_requires_ctrl_l_and_releases_after_timeout() {
    unsafe {
        const KEY_L: u32 = 38;
        assert_eq!(tb_lock_key(KEY_L, 1, 0, 0, 1), 0);
        assert_eq!(tb_lock_key(KEY_L, 0, 1, 0, 1), 0);
        assert_eq!(tb_lock_key(KEY_L, 1, 1, 0, 1), 1);
        assert_eq!(tb_lock_key(KEY_L, 1, 1, 0, 0), 0);
        assert_eq!(tb_lock_key(KEY_L, 1, 1, 1, 0), 1);
        assert_eq!(tb_lock_key(37, 1, 1, 0, 1), 0);
        assert_eq!(tb_lock_key(KEY_L, -1, -2, 0, -3), 1);
        assert_eq!(tb_lock_over(1, 1000., 10999.), 0);
        assert_eq!(tb_lock_over(1, 1000., 11000.), 1);
        assert_eq!(tb_lock_over(0, 1000., 21000.), 0);
        assert_eq!(tb_lock_over(1, f64::NAN, 21000.), 0);
        assert_eq!(tb_lock_over(1, f64::INFINITY, f64::INFINITY), 0);
    }
}
