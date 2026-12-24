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
    fn tb_lock_key(key: u32, pressed: i32, ctrl: i32, locked: i32, pointer_in: i32) -> i32;
    fn tb_lock_over(locked: i32, since_ms: f64, now_ms: f64) -> i32;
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
