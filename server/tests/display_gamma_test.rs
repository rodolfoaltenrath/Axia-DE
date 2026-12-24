//! Exercise the production gamma controller with simulated display backends.
use std::ffi::{c_int, c_void};
use std::ptr;

#[link(name = "axia_codecs", kind = "static")]
extern "C" {
    fn axia_display_apply_gamma(
        k: c_int,
        force: c_int,
        heads: *const *mut c_void,
        n: c_int,
        lut: *mut u8,
        size: Option<unsafe extern "C" fn(*mut c_void) -> c_int>,
        set: Option<
            unsafe extern "C" fn(*mut c_void, c_int, *const u16, *const u16, *const u16) -> c_int,
        >,
    ) -> c_int;
    fn night_temp_rgb(k: c_int, r: *mut f64, g: *mut f64, b: *mut f64);
    fn night_ramp(
        n: c_int,
        r: f64,
        g: f64,
        b: f64,
        bright: f64,
        red: *mut u16,
        green: *mut u16,
        blue: *mut u16,
    );
}
#[derive(Default)]
struct Head {
    size: i32,
    failures: usize,
    always_fail: bool,
    history: Vec<Vec<u16>>,
}
unsafe extern "C" fn size(h: *mut c_void) -> i32 {
    (*(h as *mut Head)).size
}
unsafe extern "C" fn set(
    h: *mut c_void,
    n: i32,
    r: *const u16,
    g: *const u16,
    b: *const u16,
) -> i32 {
    let head = &mut *(h as *mut Head);
    if head.always_fail || head.failures > 0 {
        head.failures = head.failures.saturating_sub(1);
        return -1;
    }
    let mut values = Vec::new();
    for p in [r, g, b] {
        values.extend_from_slice(std::slice::from_raw_parts(p, n as usize));
    }
    head.history.push(values);
    0
}
fn expected(k: i32, n: usize, neutral: bool) -> Vec<u16> {
    let (mut r, mut g, mut b) = (1.0, 1.0, 1.0);
    unsafe {
        if !neutral {
            night_temp_rgb(k, &mut r, &mut g, &mut b);
        }
        let mut out = vec![0; n * 3];
        let p = out.as_mut_ptr();
        night_ramp(n as i32, r, g, b, 1.0, p, p.add(n), p.add(2 * n));
        out
    }
}
fn apply(k: i32, force: bool, heads: &mut [&mut Head], lut: &mut [u8; 768]) -> i32 {
    let handles: Vec<_> = heads
        .iter_mut()
        .map(|h| *h as *mut Head as *mut c_void)
        .collect();
    unsafe {
        axia_display_apply_gamma(
            k,
            force as i32,
            handles.as_ptr(),
            handles.len() as i32,
            lut.as_mut_ptr(),
            Some(size),
            Some(set),
        )
    }
}
#[test]
fn hardware_and_software_paths_use_expected_ramps() {
    let mut a = Head {
        size: 256,
        ..Default::default()
    };
    let mut b = Head {
        size: 128,
        ..Default::default()
    };
    let mut lut = [0xaa; 768];
    assert_eq!(apply(3400, false, &mut [&mut a, &mut b], &mut lut), 0);
    assert_eq!(a.history[0], expected(3400, 256, false));
    assert_eq!(b.history[0], expected(3400, 128, false));
    assert_eq!(lut, [0xaa; 768]);
    assert_eq!(apply(3400, true, &mut [&mut a, &mut b], &mut lut), 1);
    assert_eq!(a.history[1], expected(3400, 256, true));
    assert_eq!(b.history[1], expected(3400, 128, true));
    assert_eq!(
        lut.to_vec(),
        expected(3400, 256, false)
            .iter()
            .map(|v| (v >> 8) as u8)
            .collect::<Vec<_>>()
    );
    b.size = 1;
    assert_eq!(apply(3400, false, &mut [&mut a, &mut b], &mut lut), 1);
    assert_eq!(a.history[2], expected(3400, 256, true));
    assert_eq!(b.history.len(), 2);
    assert_eq!(apply(6500, true, &mut [&mut a], &mut lut), 0);
}
#[test]
fn partial_hardware_failure_restores_neutral_before_software_tint() {
    let mut a = Head {
        size: 64,
        ..Default::default()
    };
    let mut b = Head {
        size: 64,
        failures: 1,
        ..Default::default()
    };
    let mut lut = [0; 768];
    assert_eq!(apply(3400, false, &mut [&mut a, &mut b], &mut lut), 1);
    assert_eq!(
        a.history,
        vec![expected(3400, 64, false), expected(3400, 64, true)]
    );
    assert_eq!(b.history, vec![expected(3400, 64, true)]);
    b.always_fail = true;
    assert_eq!(apply(3400, false, &mut [&mut a, &mut b], &mut lut), 3);
    assert_eq!(a.history.last().unwrap(), &expected(3400, 64, true));
}
#[test]
fn invalid_arguments_do_not_touch_output() {
    let mut lut = [42; 768];
    unsafe {
        assert_eq!(
            axia_display_apply_gamma(
                3400,
                0,
                ptr::null(),
                1,
                lut.as_mut_ptr(),
                Some(size),
                Some(set)
            ),
            -1
        );
        assert_eq!(
            axia_display_apply_gamma(
                3400,
                0,
                ptr::null(),
                5,
                lut.as_mut_ptr(),
                Some(size),
                Some(set)
            ),
            -1
        );
        assert_eq!(
            axia_display_apply_gamma(3400, 0, ptr::null(), 0, lut.as_mut_ptr(), None, Some(set)),
            -1
        );
        assert_eq!(
            axia_display_apply_gamma(
                3400,
                0,
                ptr::null(),
                0,
                ptr::null_mut(),
                Some(size),
                Some(set)
            ),
            -1
        );
    }
    assert_eq!(lut, [42; 768]);
    assert_eq!(apply(3400, false, &mut [], &mut lut), 1);
}
