//! ABI integration against the production Rust static library. All system bus
//! and seat functions are simulated: this never contacts logind or powers off.
use std::{
    cell::RefCell,
    ffi::{c_char, c_int, c_void, CStr},
    ptr,
};

#[repr(C)]
struct Message {
    kind: u8,
    flags: u8,
    big_endian: u8,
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
struct Buffer {
    data: *mut u8,
    len: usize,
    cap: usize,
    oom: c_int,
}
type Reply = unsafe extern "C" fn(*const Message, *mut c_void);

#[derive(Default)]
struct State {
    local: bool,
    connected: bool,
    fail: bool,
    calls: usize,
    method: String,
    reply: Option<Reply>,
    events: Vec<String>,
}
thread_local! { static STATE: RefCell<State> = RefCell::new(State::default()); }

#[link(name = "axia_shell", kind = "static")]
extern "C" {
    fn host_power_available() -> c_int;
    fn host_power_request(action: *const c_char) -> c_int;
}
#[no_mangle]
extern "C" fn seat_managed() -> c_int {
    STATE.with(|s| i32::from(s.borrow().local))
}
#[no_mangle]
extern "C" fn sysbus_up() -> c_int {
    STATE.with(|s| i32::from(s.borrow().connected))
}
#[no_mangle]
unsafe extern "C" fn hw_emit(kind: *const c_char, json: *const c_char) {
    assert_eq!(CStr::from_ptr(kind).to_bytes(), b"session-power");
    STATE.with(|s| {
        s.borrow_mut()
            .events
            .push(CStr::from_ptr(json).to_str().unwrap().into())
    });
}
#[no_mangle]
unsafe extern "C" fn sysbus_call(
    dest: *const c_char,
    path: *const c_char,
    iface: *const c_char,
    member: *const c_char,
    sig: *const c_char,
    body: *const Buffer,
    reply: Option<Reply>,
    context: *mut c_void,
) -> u32 {
    assert_eq!(CStr::from_ptr(dest).to_bytes(), b"org.freedesktop.login1");
    assert_eq!(CStr::from_ptr(path).to_bytes(), b"/org/freedesktop/login1");
    assert_eq!(
        CStr::from_ptr(iface).to_bytes(),
        b"org.freedesktop.login1.Manager"
    );
    assert_eq!(CStr::from_ptr(sig).to_bytes(), b"b");
    assert!(context.is_null());
    let b = &*body;
    assert_eq!(b.oom, 0);
    assert_eq!(b.len, 4);
    assert_eq!(std::slice::from_raw_parts(b.data, b.len), [1, 0, 0, 0]);
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.calls += 1;
        s.method = CStr::from_ptr(member).to_str().unwrap().into();
        s.reply = reply;
        if s.fail {
            0
        } else {
            42
        }
    })
}
fn answer(error: Option<&CStr>, success: bool) {
    let reply = STATE.with(|s| s.borrow_mut().reply.take().unwrap());
    let msg = Message {
        kind: if success { 2 } else { 3 },
        flags: 0,
        big_endian: 0,
        serial: 0,
        reply_serial: 0,
        path: ptr::null(),
        iface: ptr::null(),
        member: ptr::null(),
        error: error.map_or(ptr::null(), CStr::as_ptr),
        dest: ptr::null(),
        sender: ptr::null(),
        sig: ptr::null(),
        body: ptr::null(),
        body_len: 0,
        raw: ptr::null_mut(),
        raw_len: 0,
    };
    unsafe { reply(&msg, ptr::null_mut()) }
}
fn main() {
    unsafe {
        assert_eq!(host_power_available(), 0);
        assert_eq!(host_power_request(c"reboot".as_ptr()), 0);
        STATE.with(|s| s.borrow_mut().connected = true);
        assert_eq!(host_power_available(), 0);
        STATE.with(|s| s.borrow_mut().local = true);
        assert_eq!(host_power_available(), 1);
        assert_eq!(host_power_request(ptr::null()), 0);
        assert_eq!(host_power_request(c"reboot --force".as_ptr()), 0);
        assert_eq!(host_power_request(c"reboot".as_ptr()), 1);
        assert_eq!(host_power_request(c"poweroff".as_ptr()), 0);
        STATE.with(|s| {
            let s = s.borrow();
            assert_eq!(s.calls, 1);
            assert_eq!(s.method, "Reboot");
        });
        answer(Some(c"org.freedesktop.DBus.Error.AccessDenied"), false);
        assert_eq!(host_power_request(c"poweroff".as_ptr()), 1);
        STATE.with(|s| assert_eq!(s.borrow().method, "PowerOff"));
        answer(Some(c"org.freedesktop.login1.OperationInhibited"), false);
        assert_eq!(host_power_request(c"reboot".as_ptr()), 1);
        let reply = STATE.with(|s| s.borrow_mut().reply.take().unwrap());
        reply(ptr::null(), ptr::null_mut());
        STATE.with(|s| s.borrow_mut().fail = true);
        assert_eq!(host_power_request(c"reboot".as_ptr()), 0);
        STATE.with(|s| s.borrow_mut().fail = false);
        assert_eq!(host_power_request(c"poweroff".as_ptr()), 1);
        answer(None, true);
    }
    STATE.with(|s| {
        assert_eq!(
            s.borrow().events,
            [
                "{\"ok\":false,\"why\":\"denied\"}",
                "{\"ok\":false,\"why\":\"inhibited\"}",
                "{\"ok\":false,\"why\":\"unavailable\"}",
                "{\"ok\":true}"
            ]
        )
    });
    println!("host-power: Rust ABI integration passed with a simulated bus");
}
