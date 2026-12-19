//! Hardware startup and timedated integration on the compositor thread.
//! D-Bus connection ownership and validated wire readers remain in the backend.
use crate::power_transport::{Buffer, Message};
use serde_json::json;
use std::{
    cell::Cell,
    ffi::{c_char, c_int, c_void, CStr, CString},
    ptr,
};

type Event = unsafe extern "C" fn(*const c_char, *const c_char);
#[repr(C)]
pub struct DisplayHost {
    kms: Option<unsafe extern "C" fn() -> *mut c_void>,
    redraw: Option<unsafe extern "C" fn()>,
    event: Option<Event>,
    heads: Option<unsafe extern "C" fn(*mut *mut c_void, c_int) -> c_int>,
}
#[repr(C)]
struct Reader {
    body: *const u8,
    len: usize,
    pos: usize,
    big_endian: c_int,
    err: c_int,
}
type Reply = unsafe extern "C" fn(*const Message, *mut c_void);

extern "C" {
    fn display_init(host: *const DisplayHost);
    fn uevent_open() -> c_int;
    fn notifyd_start(event: Option<Event>) -> c_int;
    fn pwguard_start() -> c_int;
    fn sysbus_start() -> c_int;
    fn sysbus_up() -> c_int;
    fn bt_start(event: Option<Event>);
    fn ppd_start(event: Option<Event>);
    fn sysbus_on_signal(cb: Option<unsafe extern "C" fn(*const Message)>);
    fn sysbus_add_match(rule: *const c_char);
    fn sysbus_call(
        dest: *const c_char,
        path: *const c_char,
        iface: *const c_char,
        member: *const c_char,
        sig: *const c_char,
        body: *const Buffer,
        cb: Option<Reply>,
        ctx: *mut c_void,
    ) -> u32;
    fn dr_init(r: *mut Reader, msg: *const Message);
    fn dr_arr(r: *mut Reader, align: c_int) -> usize;
    fn dr_more(r: *mut Reader, end: usize) -> c_int;
    fn dr_struct(r: *mut Reader);
    fn dr_str(r: *mut Reader, len: *mut u32) -> *const c_char;
    fn dr_variant(r: *mut Reader) -> *const c_char;
    fn dr_bool(r: *mut Reader) -> c_int;
    fn dr_skip(r: *mut Reader, sig: *const c_char);
}
thread_local! { static CALLBACK: Cell<Option<Event>> = const { Cell::new(None) }; }

/// Forward a hardware event without holding a borrow across the callback.
#[no_mangle]
pub unsafe extern "C" fn hw_emit(kind: *const c_char, data: *const c_char) {
    if let Some(callback) = CALLBACK.with(Cell::get) {
        callback(kind, data);
    }
}
fn now_ms() -> f64 {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    if unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) } != 0 {
        return 0.;
    }
    t.tv_sec as f64 * 1000. + t.tv_nsec as f64 / 1e6
}
/// The host and its callbacks must remain valid for the compositor session.
#[no_mangle]
pub unsafe extern "C" fn hw_start(host: *const DisplayHost, with_bus: c_int) {
    CALLBACK.with(|cb| cb.set(host.as_ref().and_then(|h| h.event)));
    display_init(host);
    super::hw_battery_start(c"/sys/class/power_supply".as_ptr(), now_ms());
    if uevent_open() != 0 {
        eprintln!(
            "hw: no kernel uevents (battery refresh remains active; display hotplug unavailable)"
        );
    }
    if with_bus == 0 {
        return;
    }
    if notifyd_start(Some(hw_emit)) != 0 {
        eprintln!("hw: no notification server for Linux apps");
    }
    if pwguard_start() != 0 {
        eprintln!("hw: PipeWire not reachable yet (the microphone and camera restrictions of Linux apps apply once it is)");
    }
    if sysbus_start() == 0 {
        bt_start(Some(hw_emit));
        ppd_start(Some(hw_emit));
        sysbus_on_signal(Some(timedate_signal));
        sysbus_add_match(c"type='signal',sender='org.freedesktop.timedate1',interface='org.freedesktop.DBus.Properties',path='/org/freedesktop/timedate1'".as_ptr());
    }
}
unsafe fn matches(p: *const c_char, expected: &CStr) -> bool {
    !p.is_null() && CStr::from_ptr(p) == expected
}
unsafe extern "C" fn timedate_signal(m: *const Message) {
    if let Some(m) = m.as_ref() {
        if matches(m.path, c"/org/freedesktop/timedate1") && matches(m.member, c"PropertiesChanged")
        {
            hw_timedate_refresh();
        }
    }
}
unsafe extern "C" fn timedate_reply(message: *const Message, _: *mut c_void) {
    let mut ntp = false;
    let mut synced = false;
    let mut can = false;
    let mut rtc = false;
    let mut zone = String::new();
    let available = message.as_ref().is_some_and(|m| m.kind == 2);
    if let Some(m) = message
        .as_ref()
        .filter(|m| m.kind == 2 && matches(m.sig, c"a{sv}"))
    {
        let mut r = Reader {
            body: ptr::null(),
            len: 0,
            pos: 0,
            big_endian: 0,
            err: 0,
        };
        dr_init(&mut r, m);
        let end = dr_arr(&mut r, 8);
        while r.err == 0 && dr_more(&mut r, end) != 0 {
            dr_struct(&mut r);
            let key = dr_str(&mut r, ptr::null_mut());
            let sig = dr_variant(&mut r);
            if r.err != 0 || key.is_null() || sig.is_null() {
                break;
            }
            if matches(sig, c"b") {
                let value = dr_bool(&mut r) != 0;
                if matches(key, c"NTP") {
                    ntp = value;
                } else if matches(key, c"NTPSynchronized") {
                    synced = value;
                } else if matches(key, c"CanNTP") {
                    can = value;
                } else if matches(key, c"LocalRTC") {
                    rtc = value;
                }
            } else if matches(sig, c"s") && matches(key, c"Timezone") {
                let value = dr_str(&mut r, ptr::null_mut());
                if !value.is_null() {
                    let bytes = CStr::from_ptr(value).to_bytes();
                    zone = String::from_utf8_lossy(&bytes[..bytes.len().min(95)]).into_owned();
                }
            } else {
                dr_skip(&mut r, sig);
            }
        }
    }
    let value = json!({"available":available,"ntp":ntp,"synced":synced,"canNTP":can,"localRTC":rtc,"zone":zone}).to_string();
    if let Ok(value) = CString::new(value) {
        hw_emit(c"timedate".as_ptr(), value.as_ptr());
    }
}
#[no_mangle]
pub unsafe extern "C" fn hw_timedate_refresh() {
    if sysbus_up() == 0 {
        timedate_reply(ptr::null(), ptr::null_mut());
        return;
    }
    // A D-Bus string is its little-endian byte length, UTF-8 bytes and NUL.
    let name = b"org.freedesktop.timedate1";
    let mut bytes = Vec::with_capacity(4 + name.len() + 1);
    bytes.extend_from_slice(&(name.len() as u32).to_le_bytes());
    bytes.extend_from_slice(name);
    bytes.push(0);
    let body = Buffer {
        data: bytes.as_mut_ptr(),
        len: bytes.len(),
        capacity: bytes.len(),
        oom: 0,
    };
    if sysbus_call(
        c"org.freedesktop.timedate1".as_ptr(),
        c"/org/freedesktop/timedate1".as_ptr(),
        c"org.freedesktop.DBus.Properties".as_ptr(),
        c"GetAll".as_ptr(),
        c"s".as_ptr(),
        &body,
        Some(timedate_reply),
        ptr::null_mut(),
    ) == 0
    {
        timedate_reply(ptr::null(), ptr::null_mut());
    }
}
