//! Production power-profile ABI with a simulated system bus and real D-Bus encoder.
use std::{
    cell::RefCell,
    ffi::{c_char, c_int, c_void, CStr},
    ptr,
};
#[repr(C)]
struct Msg {
    kind: u8,
    flags: u8,
    be: u8,
    serial: u32,
    reply: u32,
    path: *const c_char,
    iface: *const c_char,
    member: *const c_char,
    error: *const c_char,
    dest: *const c_char,
    sender: *const c_char,
    sig: *const c_char,
    body: *const u8,
    len: u32,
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
type Event = unsafe extern "C" fn(*const c_char, *const c_char);
type Signal = unsafe extern "C" fn(*const Msg);
type Owner = unsafe extern "C" fn(*const c_char, *const c_char);
type Reply = unsafe extern "C" fn(*const Msg, *mut c_void);
#[link(name = "axia_shell", kind = "static")]
extern "C" {
    fn ppd_start(cb: Option<Event>);
    fn ppd_set(p: *const c_char) -> c_int;
    fn ppd_profile_valid(p: *const c_char) -> c_int;
    fn ppd_state_json() -> *mut c_char;
}
extern "C" {
    fn free(p: *mut c_void);
    fn dw_init(b: *mut Buf);
    fn dw_free(b: *mut Buf);
    fn dw_arr_begin(b: *mut Buf, align: c_int) -> usize;
    fn dw_arr_end(b: *mut Buf, mark: usize);
    fn dw_struct(b: *mut Buf);
    fn dw_str(b: *mut Buf, s: *const c_char);
    fn dw_variant(b: *mut Buf, s: *const c_char);
    fn dbus_body_valid(sig: *const c_char, body: *const u8, len: usize, big: c_int) -> c_int;
}
struct Pending {
    method: String,
    cb: Option<Reply>,
    ctx: *mut c_void,
}
#[derive(Default)]
struct State {
    up: bool,
    owners: Vec<(String, Owner)>,
    signal: Option<Signal>,
    pending: Vec<Pending>,
    events: Vec<(String, String)>,
}
thread_local! {static S:RefCell<State>=RefCell::new(State::default());}
#[no_mangle]
extern "C" fn sysbus_up() -> c_int {
    S.with(|s| i32::from(s.borrow().up))
}
#[no_mangle]
extern "C" fn sysbus_on_signal(cb: Option<Signal>) {
    S.with(|s| s.borrow_mut().signal = cb);
}
#[no_mangle]
unsafe extern "C" fn sysbus_add_match(rule: *const c_char) {
    assert!(CStr::from_ptr(rule)
        .to_bytes()
        .windows(17)
        .any(|x| x == b"PropertiesChanged"));
}
#[no_mangle]
unsafe extern "C" fn sysbus_watch_name(name: *const c_char, cb: Option<Owner>) {
    let n = CStr::from_ptr(name).to_str().unwrap().to_owned();
    S.with(|s| s.borrow_mut().owners.push((n, cb.unwrap())));
}
#[no_mangle]
unsafe extern "C" fn sysbus_call(
    _dest: *const c_char,
    _path: *const c_char,
    _iface: *const c_char,
    member: *const c_char,
    sig: *const c_char,
    body: *const Buf,
    cb: Option<Reply>,
    ctx: *mut c_void,
) -> u32 {
    let method = CStr::from_ptr(member).to_str().unwrap().to_owned();
    let b = &*body;
    assert_eq!(dbus_body_valid(sig, b.p, b.n, 0), 1);
    assert_eq!(
        CStr::from_ptr(sig).to_bytes(),
        if method == "Set" {
            b"ssv".as_slice()
        } else {
            b"s".as_slice()
        }
    );
    S.with(|s| {
        let mut s = s.borrow_mut();
        s.pending.push(Pending { method, cb, ctx });
        s.pending.len() as u32
    })
}
unsafe extern "C" fn emit(kind: *const c_char, json: *const c_char) {
    let k = CStr::from_ptr(kind).to_str().unwrap().to_owned();
    let j = CStr::from_ptr(json).to_str().unwrap().to_owned();
    S.with(|s| s.borrow_mut().events.push((k, j)));
}
fn owner(index: usize, present: bool) {
    let (name, cb) = S.with(|s| s.borrow().owners[index].clone());
    let n = std::ffi::CString::new(name).unwrap();
    unsafe {
        cb(
            n.as_ptr(),
            if present {
                c":1.5".as_ptr()
            } else {
                c"".as_ptr()
            },
        )
    }
}
fn message() -> Msg {
    Msg {
        kind: 2,
        flags: 0,
        be: 0,
        serial: 0,
        reply: 0,
        path: ptr::null(),
        iface: ptr::null(),
        member: ptr::null(),
        error: ptr::null(),
        dest: ptr::null(),
        sender: ptr::null(),
        sig: ptr::null(),
        body: ptr::null(),
        len: 0,
        raw: ptr::null_mut(),
        raw_len: 0,
    }
}
unsafe fn string_prop(b: &mut Buf, key: &CStr, value: &CStr) {
    dw_struct(b);
    dw_str(b, key.as_ptr());
    dw_variant(b, c"s".as_ptr());
    dw_str(b, value.as_ptr());
}
unsafe fn response(index: usize, profile: &CStr) {
    let (cb, ctx) = S.with(|s| {
        let s = s.borrow();
        (s.pending[index].cb.unwrap(), s.pending[index].ctx)
    });
    let mut b = Buf {
        p: ptr::null_mut(),
        n: 0,
        cap: 0,
        oom: 0,
    };
    dw_init(&mut b);
    let outer = dw_arr_begin(&mut b, 8);
    string_prop(&mut b, c"ActiveProfile", profile);
    string_prop(&mut b, c"PerformanceDegraded", c"lap-detected");
    dw_struct(&mut b);
    dw_str(&mut b, c"Profiles".as_ptr());
    dw_variant(&mut b, c"aa{sv}".as_ptr());
    let profiles = dw_arr_begin(&mut b, 4);
    for p in [c"power-saver", c"balanced", c"performance"] {
        let items = dw_arr_begin(&mut b, 8);
        string_prop(&mut b, c"Profile", p);
        dw_arr_end(&mut b, items);
    }
    dw_arr_end(&mut b, profiles);
    dw_arr_end(&mut b, outer);
    assert_eq!(dbus_body_valid(c"a{sv}".as_ptr(), b.p, b.n, 0), 1);
    let mut msg = message();
    msg.sig = c"a{sv}".as_ptr();
    msg.body = b.p;
    msg.len = b.n as u32;
    cb(&msg, ctx);
    dw_free(&mut b);
}
unsafe fn snapshot() -> String {
    let p = ppd_state_json();
    assert!(!p.is_null());
    let s = CStr::from_ptr(p).to_str().unwrap().to_owned();
    free(p.cast());
    s
}
fn main() {
    unsafe {
        assert_eq!(ppd_profile_valid(ptr::null()), 0);
        assert_eq!(ppd_profile_valid(c"reboot".as_ptr()), 0);
        assert_eq!(ppd_profile_valid(c"balanced".as_ptr()), 1);
        ppd_start(Some(emit));
        assert_eq!(ppd_set(c"balanced".as_ptr()), -1);
        S.with(|s| s.borrow_mut().up = true);
        ppd_start(Some(emit));
        assert_eq!(S.with(|s| s.borrow().owners.len()), 2);
        owner(1, true);
        owner(0, true);
        assert_eq!(S.with(|s| s.borrow().pending.len()), 2);
        response(0, c"power-saver");
        assert!(
            S.with(|s| s.borrow().events.is_empty()),
            "old daemon reply must be ignored"
        );
        response(1, c"balanced");
        let state = snapshot();
        assert!(state.contains("\"active\":\"balanced\""));
        assert!(state.contains("\"degraded\":\"lap-detected\""));
        assert!(state.contains("\"profiles\":[\"power-saver\",\"balanced\",\"performance\"]"));
        assert_eq!(ppd_set(c"turbo".as_ptr()), -1);
        assert_eq!(ppd_set(c"performance".as_ptr()), 0);
        let (cb, ctx) = S.with(|s| {
            let s = s.borrow();
            let p = s.pending.last().unwrap();
            assert_eq!(p.method, "Set");
            (p.cb.unwrap(), p.ctx)
        });
        let ok = message();
        cb(&ok, ctx);
        assert!(S.with(|s| s
            .borrow()
            .events
            .iter()
            .any(|(k, v)| k == "ppd-result" && v.contains("\"ok\":true"))));
        assert_eq!(ppd_set(c"balanced".as_ptr()), 0);
        let (cb, ctx) = S.with(|s| {
            let s = s.borrow();
            let p = s.pending.last().unwrap();
            (p.cb.unwrap(), p.ctx)
        });
        let mut denied = message();
        denied.kind = 3;
        denied.error = c"org.freedesktop.DBus.Error.AccessDenied".as_ptr();
        cb(&denied, ctx);
        assert!(S.with(|s| s.borrow().events.last().unwrap().1.contains("AccessDenied")));
        let old = S.with(|s| {
            s.borrow()
                .pending
                .iter()
                .rposition(|p| p.method == "GetAll")
                .unwrap()
        });
        owner(0, false);
        owner(0, true);
        response(old, c"power-saver");
        assert!(
            !snapshot().contains("\"active\":\"power-saver\""),
            "reply before daemon restart ignored"
        );
        owner(0, false);
        assert_eq!(ppd_set(c"balanced".as_ptr()), -1);
        println!("ppd: Rust ABI handles profile replies, daemon priority, stale requests and Set");
    }
}
