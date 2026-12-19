//! Production hardware startup and timedated ABI with simulated services and
//! the compositor's real D-Bus encoder/reader. Never connects to a live bus.
use std::{
    cell::RefCell,
    ffi::{c_char, c_int, c_void, CStr},
    ptr,
};
type Event = unsafe extern "C" fn(*const c_char, *const c_char);
#[repr(C)]
struct Host {
    kms: Option<unsafe extern "C" fn() -> *mut c_void>,
    redraw: Option<unsafe extern "C" fn()>,
    event: Option<Event>,
    heads: Option<unsafe extern "C" fn(*mut *mut c_void, c_int) -> c_int>,
}
#[repr(C)]
struct Msg {
    kind: u8,
    flags: u8,
    be: u8,
    serial: u32,
    reply_serial: u32,
    path: *const c_char,
    iface: *const c_char,
    member: *const c_char,
    error: *const c_char,
    dest: *const c_char,
    sender: *const c_char,
    sig: *const c_char,
    body: *const u8,
    body_len: u32,
    raw: *mut u8,
    raw_len: usize,
}
#[repr(C)]
struct Buf {
    p: *mut u8,
    n: usize,
    cap: usize,
    oom: c_int,
}
type Reply = unsafe extern "C" fn(*const Msg, *mut c_void);
type Signal = unsafe extern "C" fn(*const Msg);
#[link(name = "axia_shell", kind = "static")]
extern "C" {
    fn hw_start(h: *const Host, bus: c_int);
    fn hw_emit(kind: *const c_char, data: *const c_char);
    fn hw_timedate_refresh();
}
extern "C" {
    fn dw_init(b: *mut Buf);
    fn dw_free(b: *mut Buf);
    fn dw_arr_begin(b: *mut Buf, align: c_int) -> usize;
    fn dw_arr_end(b: *mut Buf, mark: usize);
    fn dw_struct(b: *mut Buf);
    fn dw_str(b: *mut Buf, s: *const c_char);
    fn dw_variant(b: *mut Buf, s: *const c_char);
    fn dw_bool(b: *mut Buf, value: c_int);
    fn dw_u32(b: *mut Buf, value: u32);
    fn dbus_body_valid(sig: *const c_char, body: *const u8, len: usize, be: c_int) -> c_int;
}
#[derive(Default)]
struct State {
    calls: Vec<String>,
    events: Vec<(String, String)>,
    up: bool,
    fail: bool,
    reply: Option<Reply>,
    signal: Option<Signal>,
}
thread_local! { static S: RefCell<State> = RefCell::new(State::default()); }
fn call(s: &str) {
    S.with(|v| v.borrow_mut().calls.push(s.into()));
}
#[no_mangle]
extern "C" fn display_init(_: *const Host) {
    call("display");
}
#[no_mangle]
unsafe extern "C" fn hw_battery_start(root: *const c_char, now: f64) {
    assert_eq!(CStr::from_ptr(root).to_bytes(), b"/sys/class/power_supply");
    assert!(now.is_finite());
    call("battery");
}
#[no_mangle]
extern "C" fn uevent_open() -> c_int {
    call("uevent");
    0
}
#[no_mangle]
extern "C" fn notifyd_start(event: Option<Event>) -> c_int {
    assert!(event.is_some());
    call("notify");
    0
}
#[no_mangle]
extern "C" fn pwguard_start() -> c_int {
    call("guard");
    0
}
#[no_mangle]
extern "C" fn sysbus_start() -> c_int {
    call("bus");
    0
}
#[no_mangle]
extern "C" fn sysbus_up() -> c_int {
    S.with(|s| i32::from(s.borrow().up))
}
#[no_mangle]
extern "C" fn bt_start(event: Option<Event>) {
    assert!(event.is_some());
    call("bluetooth");
}
#[no_mangle]
extern "C" fn ppd_start(event: Option<Event>) {
    assert!(event.is_some());
    call("profiles");
}
#[no_mangle]
extern "C" fn sysbus_on_signal(signal: Option<Signal>) {
    S.with(|s| s.borrow_mut().signal = signal);
    call("signal");
}
#[no_mangle]
unsafe extern "C" fn sysbus_add_match(rule: *const c_char) {
    assert!(CStr::from_ptr(rule).to_str().unwrap().contains("timedate1"));
    call("match");
}
#[no_mangle]
unsafe extern "C" fn sysbus_call(
    dest: *const c_char,
    path: *const c_char,
    iface: *const c_char,
    member: *const c_char,
    sig: *const c_char,
    body: *const Buf,
    reply: Option<Reply>,
    ctx: *mut c_void,
) -> u32 {
    assert_eq!(
        CStr::from_ptr(dest).to_bytes(),
        b"org.freedesktop.timedate1"
    );
    assert_eq!(
        CStr::from_ptr(path).to_bytes(),
        b"/org/freedesktop/timedate1"
    );
    assert_eq!(
        CStr::from_ptr(iface).to_bytes(),
        b"org.freedesktop.DBus.Properties"
    );
    assert_eq!(CStr::from_ptr(member).to_bytes(), b"GetAll");
    assert_eq!(CStr::from_ptr(sig).to_bytes(), b"s");
    assert!(ctx.is_null());
    let b = &*body;
    assert_eq!(b.oom, 0);
    assert_eq!(dbus_body_valid(sig, b.p, b.n, 0), 1);
    let bytes = std::slice::from_raw_parts(b.p, b.n);
    assert_eq!(&bytes[4..bytes.len() - 1], b"org.freedesktop.timedate1");
    S.with(|s| {
        let mut s = s.borrow_mut();
        s.calls.push("getall".into());
        s.reply = reply;
        if s.fail {
            0
        } else {
            12
        }
    })
}
unsafe extern "C" fn event(kind: *const c_char, data: *const c_char) {
    let k = CStr::from_ptr(kind).to_str().unwrap().to_owned();
    let d = CStr::from_ptr(data).to_str().unwrap().to_owned();
    S.with(|s| s.borrow_mut().events.push((k, d)));
}
fn message() -> Msg {
    Msg {
        kind: 2,
        flags: 0,
        be: 0,
        serial: 0,
        reply_serial: 0,
        path: ptr::null(),
        iface: ptr::null(),
        member: ptr::null(),
        error: ptr::null(),
        dest: ptr::null(),
        sender: ptr::null(),
        sig: ptr::null(),
        body: ptr::null(),
        body_len: 0,
        raw: ptr::null_mut(),
        raw_len: 0,
    }
}
unsafe fn prop_bool(b: &mut Buf, key: &CStr, v: bool) {
    dw_struct(b);
    dw_str(b, key.as_ptr());
    dw_variant(b, c"b".as_ptr());
    dw_bool(b, i32::from(v));
}
fn main() {
    unsafe {
        let host = Host {
            kms: None,
            redraw: None,
            event: Some(event),
            heads: None,
        };
        hw_start(&host, 0);
        S.with(|s| assert_eq!(&s.borrow().calls, &["display", "battery", "uevent"]));
        hw_emit(c"test".as_ptr(), c"{}".as_ptr());
        S.with(|s| {
            let mut s = s.borrow_mut();
            assert_eq!(s.events.len(), 1);
            s.calls.clear();
            s.events.clear();
        });
        hw_start(&host, 1);
        S.with(|s| {
            assert_eq!(
                &s.borrow().calls,
                &[
                    "display",
                    "battery",
                    "uevent",
                    "notify",
                    "guard",
                    "bus",
                    "bluetooth",
                    "profiles",
                    "signal",
                    "match"
                ]
            )
        });
        hw_timedate_refresh();
        S.with(|s|assert_eq!(s.borrow().events.last().unwrap().1,r#"{"available":false,"canNTP":false,"localRTC":false,"ntp":false,"synced":false,"zone":""}"#));
        S.with(|s| s.borrow_mut().up = true);
        hw_timedate_refresh();
        let cb = S.with(|s| s.borrow_mut().reply.take().unwrap());
        let mut b = Buf {
            p: ptr::null_mut(),
            n: 0,
            cap: 0,
            oom: 0,
        };
        dw_init(&mut b);
        let mark = dw_arr_begin(&mut b, 8);
        prop_bool(&mut b, c"NTP", true);
        prop_bool(&mut b, c"NTPSynchronized", true);
        prop_bool(&mut b, c"CanNTP", true);
        prop_bool(&mut b, c"LocalRTC", false);
        dw_struct(&mut b);
        dw_str(&mut b, c"Timezone".as_ptr());
        dw_variant(&mut b, c"s".as_ptr());
        dw_str(&mut b, c"America/Sao_Paulo".as_ptr());
        dw_struct(&mut b);
        dw_str(&mut b, c"Other".as_ptr());
        dw_variant(&mut b, c"u".as_ptr());
        dw_u32(&mut b, 5);
        dw_arr_end(&mut b, mark);
        assert_eq!(dbus_body_valid(c"a{sv}".as_ptr(), b.p, b.n, 0), 1);
        let mut m = message();
        m.sig = c"a{sv}".as_ptr();
        m.body = b.p;
        m.body_len = b.n as u32;
        cb(&m, ptr::null_mut());
        dw_free(&mut b);
        S.with(|s|assert_eq!(s.borrow().events.last().unwrap().1,r#"{"available":true,"canNTP":true,"localRTC":false,"ntp":true,"synced":true,"zone":"America/Sao_Paulo"}"#));
        let signal = S.with(|s| s.borrow().signal.unwrap());
        let mut msg = message();
        msg.path = c"/org/freedesktop/timedate1".as_ptr();
        msg.member = c"PropertiesChanged".as_ptr();
        let before = S.with(|s| s.borrow().calls.len());
        msg.path = c"/unrelated".as_ptr();
        signal(&msg);
        assert_eq!(S.with(|s| s.borrow().calls.len()), before);
        msg.path = c"/org/freedesktop/timedate1".as_ptr();
        signal(&msg);
        assert_eq!(S.with(|s| s.borrow().calls.len()), before + 1);
        let cb = S.with(|s| s.borrow_mut().reply.take().unwrap());
        cb(ptr::null(), ptr::null_mut());
        S.with(|s| assert!(s.borrow().events.last().unwrap().1.contains("\"available\":false")));
        S.with(|s| s.borrow_mut().fail = true);
        hw_timedate_refresh();
        S.with(|s| {
            assert!(s
                .borrow()
                .events
                .last()
                .unwrap()
                .1
                .contains("\"available\":false"))
        });
        println!(
            "hardware-start: Rust ABI initializes simulated services and parses real D-Bus bodies"
        );
    }
}
