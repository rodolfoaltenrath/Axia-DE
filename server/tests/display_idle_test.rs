//! Exercise display idle through the production Rust state and simulated C host.
use std::{
    ffi::{c_char, c_int, c_void, CStr},
    sync::{
        atomic::{AtomicBool, AtomicI32, Ordering},
        Mutex,
    },
};

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct Idle {
    off_s: i32,
    lock_s: i32,
    sleep_s: i32,
    done: i32,
    off: i32,
    last: f64,
}
#[repr(C)]
struct DisplayHost {
    kms: Option<unsafe extern "C" fn() -> *mut c_void>,
    redraw: Option<unsafe extern "C" fn()>,
    event: Option<unsafe extern "C" fn(*const c_char, *const c_char)>,
    heads: Option<unsafe extern "C" fn(*mut *mut c_void, c_int) -> c_int>,
}
extern "C" {
    fn display_init(host: *const DisplayHost);
    fn display_take_resync() -> c_int;
    fn display_set_idle(off: c_int, lock: c_int, sleep: c_int);
    fn display_activity(now: f64);
    fn display_tick(now: f64);
    fn display_timeout(now: f64) -> f64;
    fn display_is_off() -> c_int;
    fn display_detached();
    fn display_wake();
    fn axia_display_idle_tick_host(
        s: *mut Idle,
        now: f64,
        connected: i32,
        ctx: *mut c_void,
        dpms: Option<unsafe extern "C" fn(*mut c_void, i32) -> i32>,
        event: Option<unsafe extern "C" fn(*mut c_void, i32)>,
    );
    fn axia_display_idle_wake_host(
        s: *mut Idle,
        connected: i32,
        ctx: *mut c_void,
        dpms: Option<unsafe extern "C" fn(*mut c_void, i32) -> i32>,
        redraw: Option<unsafe extern "C" fn(*mut c_void)>,
        event: Option<unsafe extern "C" fn(*mut c_void, i32)>,
    );
    fn axia_display_dpms_all(
        heads: *const *mut c_void,
        n: c_int,
        on: c_int,
        set: Option<unsafe extern "C" fn(*mut c_void, c_int) -> c_int>,
    ) -> c_int;
}
static CONNECTED: AtomicBool = AtomicBool::new(true);
static DPMS_OK: AtomicBool = AtomicBool::new(true);
static REENTER: AtomicBool = AtomicBool::new(false);
static REENTER_DPMS: AtomicBool = AtomicBool::new(false);
static REENTER_KMS: AtomicBool = AtomicBool::new(false);
static INNER_RESYNC: AtomicI32 = AtomicI32::new(-1);
static MULTI: AtomicBool = AtomicBool::new(false);
static FAIL_FIRST: AtomicBool = AtomicBool::new(false);
static EVENTS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static DPMS: Mutex<Vec<i32>> = Mutex::new(Vec::new());
static REDRAW: Mutex<usize> = Mutex::new(0);
unsafe extern "C" fn kms() -> *mut c_void {
    if REENTER_KMS.swap(false, Ordering::SeqCst) {
        INNER_RESYNC.store(display_take_resync(), Ordering::SeqCst);
    }
    if CONNECTED.load(Ordering::SeqCst) {
        1usize as *mut c_void
    } else {
        std::ptr::null_mut()
    }
}
unsafe extern "C" fn heads(out: *mut *mut c_void, max: c_int) -> c_int {
    if !CONNECTED.load(Ordering::SeqCst) {
        return 0;
    }
    let count = if MULTI.load(Ordering::SeqCst) { 2 } else { 1 };
    assert!(max >= count);
    for i in 0..count {
        *out.add(i as usize) = (i as usize + 1) as *mut c_void;
    }
    count
}
unsafe extern "C" fn redraw() {
    *REDRAW.lock().unwrap() += 1;
}
unsafe extern "C" fn event(kind: *const c_char, json: *const c_char) {
    assert_eq!(CStr::from_ptr(kind).to_bytes(), b"idle");
    let json = CStr::from_ptr(json).to_str().unwrap().to_owned();
    EVENTS.lock().unwrap().push(json.clone());
    if json == "{\"stage\":\"off\"}" && REENTER.swap(false, Ordering::SeqCst) {
        display_activity(3200.0);
    }
}
#[no_mangle]
unsafe extern "C" fn kms_dpms(head: *mut c_void, on: c_int) -> c_int {
    DPMS.lock().unwrap().push(on);
    if on == 0 && REENTER_DPMS.swap(false, Ordering::SeqCst) {
        display_activity(22000.0);
    }
    if DPMS_OK.load(Ordering::SeqCst) && !(FAIL_FIRST.load(Ordering::SeqCst) && head as usize == 1)
    {
        0
    } else {
        -1
    }
}
static HOST: DisplayHost = DisplayHost {
    kms: Some(kms),
    redraw: Some(redraw),
    event: Some(event),
    heads: Some(heads),
};
static FALLBACK_HOST: DisplayHost = DisplayHost {
    kms: Some(kms),
    redraw: Some(redraw),
    event: Some(event),
    heads: None,
};

#[test]
fn simulated_host_observes_idle_wake_failure_and_reentrancy() {
    let dir = std::env::temp_dir().join(format!("axia-display-idle-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    std::env::set_var("HOME", &dir);
    unsafe {
        display_init(&HOST);
        CONNECTED.store(false, Ordering::SeqCst);
        assert_eq!(display_take_resync(), 0);
        CONNECTED.store(true, Ordering::SeqCst);
        REENTER_KMS.store(true, Ordering::SeqCst);
        assert_eq!(display_take_resync(), 1);
        assert_eq!(INNER_RESYNC.load(Ordering::SeqCst), 1);
        assert_eq!(display_take_resync(), 0);
        display_set_idle(1, 2, 3);
        display_activity(0.0);
        assert_eq!(display_timeout(0.0), 1000.0);
        display_tick(3000.0);
        assert_eq!(
            *EVENTS.lock().unwrap(),
            [
                "{\"stage\":\"off\"}",
                "{\"stage\":\"lock\"}",
                "{\"stage\":\"sleep\"}"
            ]
        );
        assert_eq!(*DPMS.lock().unwrap(), [0]);
        assert_eq!(display_is_off(), 1);
        display_activity(3100.0);
        assert_eq!(display_is_off(), 0);
        assert_eq!(*DPMS.lock().unwrap(), [0, 1]);
        assert_eq!(*REDRAW.lock().unwrap(), 1);
        assert_eq!(
            EVENTS.lock().unwrap().last().unwrap(),
            "{\"stage\":\"wake\"}"
        );
        EVENTS.lock().unwrap().clear();
        DPMS.lock().unwrap().clear();
        DPMS_OK.store(false, Ordering::SeqCst);
        display_activity(0.0);
        display_tick(1000.0);
        assert_eq!(display_is_off(), 0);
        assert_eq!(*DPMS.lock().unwrap(), [0]);
        display_tick(1000.0);
        assert_eq!(DPMS.lock().unwrap().len(), 1);
        DPMS_OK.store(true, Ordering::SeqCst);
        CONNECTED.store(false, Ordering::SeqCst);
        display_activity(0.0);
        assert_eq!(display_timeout(1000.0), -1.0);
        display_tick(3000.0);
        assert_eq!(DPMS.lock().unwrap().len(), 1);
        CONNECTED.store(true, Ordering::SeqCst);
        EVENTS.lock().unwrap().clear();
        DPMS.lock().unwrap().clear();
        display_activity(0.0);
        REENTER.store(true, Ordering::SeqCst);
        display_tick(3000.0);
        assert_eq!(
            *EVENTS.lock().unwrap(),
            [
                "{\"stage\":\"off\"}",
                "{\"stage\":\"wake\"}",
                "{\"stage\":\"lock\"}",
                "{\"stage\":\"sleep\"}"
            ]
        );
        assert_eq!(*DPMS.lock().unwrap(), [0, 1]);
        assert_eq!(display_timeout(3200.0), 1000.0);
        display_detached();
        assert_eq!(display_is_off(), 0);
        MULTI.store(true, Ordering::SeqCst);
        FAIL_FIRST.store(true, Ordering::SeqCst);
        EVENTS.lock().unwrap().clear();
        DPMS.lock().unwrap().clear();
        display_wake();
        assert!(DPMS.lock().unwrap().is_empty());
        display_activity(10000.0);
        display_tick(11000.0);
        assert_eq!(display_is_off(), 1);
        assert_eq!(*DPMS.lock().unwrap(), [0, 0]);
        display_activity(11100.0);
        assert_eq!(display_is_off(), 0);
        assert_eq!(*DPMS.lock().unwrap(), [0, 0, 1, 1]);
        assert_eq!(
            *EVENTS.lock().unwrap(),
            ["{\"stage\":\"off\"}", "{\"stage\":\"wake\"}"]
        );
        DPMS.lock().unwrap().clear();
        let handles = [1usize as *mut c_void, 2usize as *mut c_void];
        assert_eq!(
            axia_display_dpms_all(handles.as_ptr(), 2, 0, Some(kms_dpms)),
            1
        );
        assert_eq!(*DPMS.lock().unwrap(), [0, 0]);
        DPMS.lock().unwrap().clear();
        DPMS_OK.store(false, Ordering::SeqCst);
        assert_eq!(
            axia_display_dpms_all(handles.as_ptr(), 2, 0, Some(kms_dpms)),
            0
        );
        assert_eq!(*DPMS.lock().unwrap(), [0, 0]);
        assert_eq!(
            axia_display_dpms_all(handles.as_ptr(), 5, 0, Some(kms_dpms)),
            0
        );
        assert_eq!(
            axia_display_dpms_all(std::ptr::null(), 1, 0, Some(kms_dpms)),
            0
        );
        assert_eq!(axia_display_dpms_all(handles.as_ptr(), 2, 0, None), 0);
        assert_eq!(*DPMS.lock().unwrap(), [0, 0]);
        DPMS_OK.store(true, Ordering::SeqCst);
        FAIL_FIRST.store(false, Ordering::SeqCst);
        DPMS.lock().unwrap().clear();
        display_init(&FALLBACK_HOST);
        display_set_idle(1, 0, 0);
        display_activity(0.0);
        display_tick(1000.0);
        assert_eq!(display_is_off(), 1);
        assert_eq!(*DPMS.lock().unwrap(), [0]);
        display_wake();
        DPMS.lock().unwrap().clear();
        display_activity(20000.0);
        REENTER_DPMS.store(true, Ordering::SeqCst);
        display_tick(21000.0);
        assert_eq!(display_is_off(), 1);
        assert_eq!(*DPMS.lock().unwrap(), [0]);
        assert_eq!(display_timeout(22000.0), 1000.0);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn missing_callbacks_leave_idle_state_untouched() {
    let mut idle = Idle {
        off_s: 1,
        lock_s: 2,
        sleep_s: 3,
        done: 0,
        off: 1,
        last: 0.0,
    };
    let before = idle;
    unsafe {
        axia_display_idle_tick_host(&mut idle, 3000.0, 1, std::ptr::null_mut(), None, None);
        assert_eq!(idle, before);
        axia_display_idle_wake_host(&mut idle, 1, std::ptr::null_mut(), None, None, None);
        assert_eq!(idle, before);
        axia_display_idle_tick_host(
            std::ptr::null_mut(),
            3000.0,
            1,
            std::ptr::null_mut(),
            None,
            None,
        );
        axia_display_idle_wake_host(
            std::ptr::null_mut(),
            1,
            std::ptr::null_mut(),
            None,
            None,
            None,
        );
    }
}
