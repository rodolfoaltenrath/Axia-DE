//! Production sysbus ABI, exercised against a simulated asynchronous D-Bus backend.
use std::{
    cell::RefCell,
    collections::VecDeque,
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
struct Header {
    kind: u8,
    flags: u8,
    serial: u32,
    reply: u32,
    path: *const c_char,
    iface: *const c_char,
    member: *const c_char,
    error: *const c_char,
    dest: *const c_char,
    sig: *const c_char,
    sender: *const c_char,
}
#[repr(C)]
struct Buf {
    data: *mut u8,
    len: usize,
    cap: usize,
    oom: c_int,
}
#[repr(C)]
struct Reader {
    data: *const u8,
    len: usize,
    pos: usize,
    big: c_int,
    err: c_int,
}
type Reply = unsafe extern "C" fn(*const Msg, *mut c_void);
type Signal = unsafe extern "C" fn(*const Msg);
type Call = unsafe extern "C" fn(*mut Msg) -> c_int;
type Owner = unsafe extern "C" fn(*const c_char, *const c_char);
#[link(name = "axia_shell", kind = "static")]
extern "C" {
    fn sysbus_start() -> c_int;
    fn sysbus_up() -> c_int;
    fn sysbus_fd() -> c_int;
    fn sysbus_dispatch();
    fn sysbus_call(
        dest: *const c_char,
        path: *const c_char,
        iface: *const c_char,
        member: *const c_char,
        sig: *const c_char,
        body: *const Buf,
        cb: Option<Reply>,
        ctx: *mut c_void,
    ) -> u32;
    fn sysbus_watch_name(name: *const c_char, cb: Option<Owner>);
    fn sysbus_on_signal(cb: Option<Signal>);
    fn sysbus_on_call(cb: Option<Call>);
    fn sb_i16(reader: *mut Reader) -> i16;
    fn sb_u16(reader: *mut Reader) -> u16;
}
#[derive(Default)]
struct State {
    serial: u32,
    sent: Vec<(String, u32)>,
    queue: VecDeque<Msg>,
    events: Vec<String>,
    fail_read: bool,
    closed: usize,
    frees: usize,
    errors: usize,
}
thread_local! { static STATE:RefCell<State>=RefCell::new(State::default()); }
fn note(s: &str) {
    STATE.with(|s0| s0.borrow_mut().events.push(s.into()));
}
#[no_mangle]
extern "C" fn dbus_connect_system() -> c_int {
    42
}
#[no_mangle]
unsafe extern "C" fn dbus_open(c: *mut c_void, fd: c_int, timeout: c_int) -> c_int {
    assert_eq!(timeout, 2000);
    *(c as *mut c_int) = fd;
    0
}
#[no_mangle]
extern "C" fn dbus_close(_: *mut c_void) {
    STATE.with(|s| s.borrow_mut().closed += 1);
}
#[no_mangle]
extern "C" fn dbus_pending_out(_: *const c_void) -> c_int {
    0
}
#[no_mangle]
extern "C" fn dbus_flush(_: *mut c_void) -> c_int {
    0
}
#[no_mangle]
unsafe extern "C" fn dbus_send(_: *mut c_void, h: *mut Header, _: *const Buf) -> u32 {
    let h = &*h;
    let method = CStr::from_ptr(h.member).to_str().unwrap().to_owned();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.serial += 1;
        let id = s.serial;
        s.sent.push((method, id));
        id
    })
}
#[no_mangle]
unsafe extern "C" fn dbus_next(_: *mut c_void, out: *mut Msg) -> c_int {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        if let Some(m) = s.queue.pop_front() {
            *out = m;
            1
        } else if s.fail_read {
            -1
        } else {
            0
        }
    })
}
#[no_mangle]
extern "C" fn dbus_msg_free(_: *mut Msg) {
    STATE.with(|s| s.borrow_mut().frees += 1);
}
#[no_mangle]
extern "C" fn dbus_error(_: *mut c_void, _: *const Msg, _: *const c_char, _: *const c_char) -> u32 {
    STATE.with(|s| s.borrow_mut().errors += 1);
    1
}
fn message(kind: u8) -> Msg {
    Msg {
        kind,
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
fn str_body(strings: &[&str]) -> &'static [u8] {
    let mut b = Vec::new();
    for s in strings {
        while b.len() % 4 != 0 {
            b.push(0)
        }
        b.extend((s.len() as u32).to_le_bytes());
        b.extend(s.as_bytes());
        b.push(0);
    }
    Box::leak(b.into_boxed_slice())
}
unsafe extern "C" fn reply(msg: *const Msg, ctx: *mut c_void) {
    note(if msg.is_null() { "lost reply" } else { "reply" });
    if ctx as usize == 1 && !msg.is_null() {
        assert_ne!(send(c"reentrant", None, ptr::null_mut()), 0);
    }
}
unsafe extern "C" fn owner(name: *const c_char, value: *const c_char) {
    let name = CStr::from_ptr(name).to_str().unwrap();
    let value = CStr::from_ptr(value).to_str().unwrap();
    note(&format!("owner:{name}:{value}"));
}
unsafe extern "C" fn signal(_: *const Msg) {
    note("signal");
}
unsafe extern "C" fn unhandled(_: *mut Msg) -> c_int {
    note("call");
    0
}
unsafe fn send(member: &CStr, cb: Option<Reply>, ctx: *mut c_void) -> u32 {
    sysbus_call(
        c"a.b".as_ptr(),
        c"/a".as_ptr(),
        c"a.b".as_ptr(),
        member.as_ptr(),
        ptr::null(),
        ptr::null(),
        cb,
        ctx,
    )
}
fn enqueue(m: Msg) {
    STATE.with(|s| s.borrow_mut().queue.push_back(m));
}
fn main() {
    unsafe {
        assert_eq!(sysbus_up(), 0);
        assert_eq!(sysbus_fd(), -1);
        assert_eq!(send(c"x", None, ptr::null_mut()), 0);
        assert_eq!(sysbus_start(), 0);
        assert_eq!(sysbus_start(), 0);
        assert_eq!(sysbus_fd(), 42);
        let raw = [0, 0x80, 0x01];
        let mut r = Reader {
            data: raw.as_ptr(),
            len: 3,
            pos: 1,
            big: 1,
            err: 0,
        };
        assert_eq!(sb_i16(&mut r), 0);
        assert_eq!(r.err, 1);
        let raw = [0, 0, 0x80, 0x01];
        let mut r = Reader {
            data: raw.as_ptr(),
            len: 4,
            pos: 1,
            big: 1,
            err: 0,
        };
        assert_eq!(sb_u16(&mut r), 0x8001);
        sysbus_watch_name(c"org.bluez".as_ptr(), Some(owner));
        let owner_serial = STATE.with(|s| {
            s.borrow()
                .sent
                .iter()
                .find(|(m, _)| m == "GetNameOwner")
                .unwrap()
                .1
        });
        let serial = send(c"Get", Some(reply), 1usize as *mut c_void);
        assert_ne!(serial, 0);
        let body = str_body(&[":1.234"]);
        let mut own = message(2);
        own.reply = owner_serial;
        own.sig = c"s".as_ptr();
        own.body = body.as_ptr();
        own.len = body.len() as u32;
        enqueue(own);
        let mut result = message(2);
        result.reply = serial;
        enqueue(result);
        sysbus_on_signal(Some(signal));
        sysbus_on_call(Some(unhandled));
        let mut changed = message(4);
        changed.member = c"NameOwnerChanged".as_ptr();
        changed.sender = c"org.freedesktop.DBus".as_ptr();
        changed.sig = c"sss".as_ptr();
        let b = str_body(&["org.bluez", ":1.234", ":1.235"]);
        changed.body = b.as_ptr();
        changed.len = b.len() as u32;
        enqueue(changed);
        enqueue(message(4));
        enqueue(message(1));
        let mut no_reply = message(1);
        no_reply.flags = 1;
        enqueue(no_reply);
        sysbus_dispatch();
        STATE.with(|s| {
            let s = s.borrow();
            assert_eq!(
                s.events,
                [
                    "owner:org.bluez::1.234",
                    "reply",
                    "owner:org.bluez::1.235",
                    "signal",
                    "call",
                    "call"
                ]
            );
            assert_eq!(s.errors, 1);
            assert_eq!(s.frees, 6);
            assert!(s.sent.iter().any(|(m, _)| m == "reentrant"));
        });
        for _ in 0..64 {
            assert_ne!(send(c"pending", Some(reply), ptr::null_mut()), 0);
        }
        assert_eq!(send(c"overflow", Some(reply), ptr::null_mut()), 0);
        assert_ne!(send(c"no-reply", None, ptr::null_mut()), 0);
        STATE.with(|s| s.borrow_mut().fail_read = true);
        sysbus_dispatch();
        assert_eq!(sysbus_up(), 0);
        assert_eq!(sysbus_fd(), -1);
        STATE.with(|s| {
            let s = s.borrow();
            assert_eq!(
                s.events
                    .iter()
                    .filter(|v| v.as_str() == "lost reply")
                    .count(),
                64
            );
            assert_eq!(s.events.last().unwrap(), "owner:org.bluez:");
            assert_eq!(s.closed, 1);
        });
        STATE.with(|s| s.borrow_mut().fail_read = false);
        assert_eq!(sysbus_start(), 0);
        let serial = send(c"after-reconnect", Some(reply), ptr::null_mut());
        assert_ne!(serial, 0);
        let mut result = message(2);
        result.reply = serial;
        enqueue(result);
        sysbus_dispatch();
        STATE.with(|s| assert_eq!(s.borrow().events.last().unwrap(), "reply"));
        println!("sysbus: Rust ABI routes replies, ownership, calls and disconnect with reentrant callbacks");
    }
}
