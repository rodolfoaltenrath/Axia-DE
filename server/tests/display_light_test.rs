//! Night Light host integration with simulated KMS; never opens a real display.
use std::{
    ffi::{c_char, c_int, c_void, CStr},
    ptr,
    sync::{
        atomic::{AtomicBool, AtomicI32, Ordering},
        Mutex,
    },
};
#[repr(C)]
struct Host {
    kms: Option<unsafe extern "C" fn() -> *mut c_void>,
    redraw: Option<unsafe extern "C" fn()>,
    event: Option<unsafe extern "C" fn(*const c_char, *const c_char)>,
    heads: Option<unsafe extern "C" fn(*mut *mut c_void, c_int) -> c_int>,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Rect {
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
}
#[repr(C)]
struct Canvas {
    pixels: *mut u32,
    width: i32,
    height: i32,
    stride: i32,
    clip: Rect,
}
extern "C" {
    fn display_init(host: *const Host);
    fn display_set_temperature(k: i32);
    fn display_temperature() -> i32;
    fn display_soft_lut() -> *const u8;
    fn display_tint(c: *mut Canvas, r: Rect);
}
static SIZE: AtomicI32 = AtomicI32::new(0);
static FAIL_SECOND: AtomicBool = AtomicBool::new(false);
static REENTER: AtomicBool = AtomicBool::new(false);
static REDRAWS: AtomicI32 = AtomicI32::new(0);
static EVENTS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static GAMMA: Mutex<Vec<(usize, Vec<u16>)>> = Mutex::new(Vec::new());
static mut KMS: [u64; 256] = [0; 256];
unsafe extern "C" fn kms() -> *mut c_void {
    ptr::addr_of_mut!(KMS).cast()
}
unsafe extern "C" fn heads(out: *mut *mut c_void, max: i32) -> i32 {
    assert!(max >= 2);
    *out = 1usize as *mut c_void;
    *out.add(1) = 2usize as *mut c_void;
    2
}
unsafe extern "C" fn redraw() {
    REDRAWS.fetch_add(1, Ordering::SeqCst);
    if REENTER.swap(false, Ordering::SeqCst) {
        display_set_temperature(6500);
    }
}
unsafe extern "C" fn event(kind: *const c_char, json: *const c_char) {
    assert_eq!(CStr::from_ptr(kind).to_bytes(), b"display");
    EVENTS
        .lock()
        .unwrap()
        .push(CStr::from_ptr(json).to_string_lossy().into_owned());
}
static HOST: Host = Host {
    kms: Some(kms),
    redraw: Some(redraw),
    event: Some(event),
    heads: Some(heads),
};
#[no_mangle]
unsafe extern "C" fn kms_gamma_size(_: *mut c_void) -> i32 {
    SIZE.load(Ordering::SeqCst)
}
#[no_mangle]
unsafe extern "C" fn kms_set_gamma(
    head: *mut c_void,
    n: i32,
    r: *const u16,
    g: *const u16,
    b: *const u16,
) -> i32 {
    if head as usize == 2 && FAIL_SECOND.swap(false, Ordering::SeqCst) {
        return -1;
    }
    let mut data = Vec::new();
    for p in [r, g, b] {
        data.extend_from_slice(std::slice::from_raw_parts(p, n as usize));
    }
    GAMMA.lock().unwrap().push((head as usize, data));
    0
}
#[no_mangle]
unsafe extern "C" fn kms_outputs(_: i32, _: *mut c_void, _: i32) -> i32 {
    0
}
#[no_mangle]
unsafe extern "C" fn kms_outputs_free(_: *mut c_void, _: i32) {}
#[no_mangle]
unsafe extern "C" fn kms_connector_type_name(_: u32) -> *const c_char {
    c"HDMI-A".as_ptr()
}
#[test]
fn software_hardware_fallback_and_reentrant_redraw() {
    let tmp = std::env::temp_dir().join(format!("axia-light-{}", std::process::id()));
    std::fs::create_dir(&tmp).unwrap();
    std::env::set_var("HOME", &tmp);
    std::env::remove_var("LORD_SOFT_GAMMA");
    unsafe {
        display_init(&HOST);
        REENTER.store(true, Ordering::SeqCst);
        display_set_temperature(3400);
        assert_eq!(display_temperature(), 6500);
        assert!(display_soft_lut().is_null());
        assert_eq!(REDRAWS.load(Ordering::SeqCst), 2);
        assert_eq!(EVENTS.lock().unwrap().len(), 1);
        EVENTS.lock().unwrap().clear();
        REDRAWS.store(0, Ordering::SeqCst);
        display_set_temperature(3400);
        assert_eq!(display_temperature(), 3400);
        let lut = display_soft_lut();
        assert!(!lut.is_null());
        let table = std::slice::from_raw_parts(lut, 768).to_vec();
        let mut pixels = [0x80ff8040u32, 0x55112233];
        let mut canvas = Canvas {
            pixels: pixels.as_mut_ptr(),
            width: 2,
            height: 1,
            stride: 2,
            clip: Rect {
                x0: 0,
                y0: 0,
                x1: 2,
                y1: 1,
            },
        };
        display_tint(
            &mut canvas,
            Rect {
                x0: 0,
                y0: 0,
                x1: 1,
                y1: 1,
            },
        );
        assert_eq!(
            pixels[0],
            0x80000000
                | ((table[255] as u32) << 16)
                | ((table[256 + 128] as u32) << 8)
                | table[512 + 64] as u32
        );
        assert_eq!(pixels[1], 0x55112233);
        assert_eq!(REDRAWS.load(Ordering::SeqCst), 1);
        assert_eq!(EVENTS.lock().unwrap().len(), 1);
        display_set_temperature(3400);
        assert_eq!(REDRAWS.load(Ordering::SeqCst), 1);
        display_set_temperature(6500);
        assert!(display_soft_lut().is_null());
        assert_eq!(REDRAWS.load(Ordering::SeqCst), 2);
        assert_eq!(EVENTS.lock().unwrap().len(), 2);
        SIZE.store(16, Ordering::SeqCst);
        GAMMA.lock().unwrap().clear();
        display_set_temperature(4000);
        assert!(display_soft_lut().is_null());
        {
            let g = GAMMA.lock().unwrap();
            assert_eq!(g.len(), 2);
            assert!(g[0].1[47] < 65535);
        }
        GAMMA.lock().unwrap().clear();
        FAIL_SECOND.store(true, Ordering::SeqCst);
        display_set_temperature(3000);
        assert!(!display_soft_lut().is_null());
        {
            let g = GAMMA.lock().unwrap();
            assert_eq!(g.iter().map(|v| v.0).collect::<Vec<_>>(), [1, 1, 2]);
            for (_, v) in &g[1..] {
                assert_eq!((v[15], v[31], v[47]), (65535, 65535, 65535));
            }
        }
        std::env::set_var("LORD_SOFT_GAMMA", "");
        GAMMA.lock().unwrap().clear();
        display_set_temperature(3200);
        assert!(!display_soft_lut().is_null());
        {
            let g = GAMMA.lock().unwrap();
            assert_eq!(g.len(), 2);
            assert_eq!((g[0].1[15], g[0].1[31], g[0].1[47]), (65535, 65535, 65535));
        }
        std::env::remove_var("LORD_SOFT_GAMMA");
        display_set_temperature(99999);
        assert_eq!(display_temperature(), 6500);
        assert!(display_soft_lut().is_null());
        display_set_temperature(-1);
        assert_eq!(display_temperature(), 1900);
        display_set_temperature(6500);
    }
    std::fs::remove_dir_all(tmp).unwrap();
}
