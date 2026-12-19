//! Hardware startup and timedated integration on the compositor thread.
//! D-Bus connection ownership and message validation remain in the backend.
use crate::dbus_reader::Reader;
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
}
thread_local! { static CALLBACK: Cell<Option<Event>> = const { Cell::new(None) }; }

/// Set the event receiver for hardware services on the compositor thread.
#[no_mangle]
pub extern "C" fn hw_set_event(callback: Option<Event>) {
    CALLBACK.with(|cb| cb.set(callback));
}

/// Forward a hardware event without holding a borrow across the callback.
/// The ABI boundary remains out of line for simulated hardware integrations.
#[no_mangle]
#[inline(never)]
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
    hw_set_event(host.as_ref().and_then(|h| h.event));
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
#[derive(Default)]
struct Timedate {
    ntp: bool,
    synced: bool,
    can: bool,
    rtc: bool,
    zone: String,
}

// The transport validates the entire D-Bus body; the reader still bounds every
// operation, including unknown variants, so a bad body cannot cause a panic.
fn parse_timedate(body: &[u8], big: bool) -> Option<Timedate> {
    let mut result = Timedate::default();
    let mut r = Reader {
        bytes: body,
        pos: 0,
        big,
    };
    r.each(8, |r| {
        r.align(8)?;
        let key = r.string()?;
        let sig = r.signature()?;
        if sig == b"b" {
            let value = r.u32()? != 0;
            match key {
                b"NTP" => result.ntp = value,
                b"NTPSynchronized" => result.synced = value,
                b"CanNTP" => result.can = value,
                b"LocalRTC" => result.rtc = value,
                _ => {}
            }
        } else if sig == b"s" && key == b"Timezone" {
            let bytes = r.string()?;
            result.zone = String::from_utf8_lossy(&bytes[..bytes.len().min(95)]).into_owned();
        } else {
            r.skip(sig, 0)?;
        }
        Some(())
    })?;
    Some(result)
}
unsafe extern "C" fn timedate_reply(message: *const Message, _: *mut c_void) {
    let available = message.as_ref().is_some_and(|m| m.kind == 2);
    let state = message
        .as_ref()
        .filter(|m| m.kind == 2 && matches(m.sig, c"a{sv}"))
        .and_then(|m| {
            if m.body.is_null() {
                return None;
            }
            let body = std::slice::from_raw_parts(m.body, m.body_len as usize);
            parse_timedate(body, m.big_endian != 0)
        })
        .unwrap_or_default();
    let value = json!({"available":available,"ntp":state.ntp,"synced":state.synced,"canNTP":state.can,"localRTC":state.rtc,"zone":state.zone}).to_string();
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

#[cfg(test)]
mod tests {
    use super::parse_timedate;
    struct Body {
        b: Vec<u8>,
        big: bool,
    }
    impl Body {
        fn pad(&mut self, n: usize) {
            while self.b.len() % n != 0 {
                self.b.push(0);
            }
        }
        fn u32(&mut self, n: u32) {
            self.pad(4);
            self.b.extend(if self.big {
                n.to_be_bytes()
            } else {
                n.to_le_bytes()
            });
        }
        fn string(&mut self, s: &str) {
            self.u32(s.len() as u32);
            self.b.extend(s.as_bytes());
            self.b.push(0);
        }
        fn sig(&mut self, s: &str) {
            self.b.push(s.len() as u8);
            self.b.extend(s.as_bytes());
            self.b.push(0);
        }
        fn property(&mut self, key: &str, sig: &str, value: impl FnOnce(&mut Self)) {
            self.pad(8);
            self.string(key);
            self.sig(sig);
            value(self);
        }
    }
    #[test]
    fn timedate_decodes_both_byte_orders_and_ignores_unknown_types() {
        for big in [false, true] {
            let mut b = Body { b: vec![], big };
            b.u32(0);
            b.pad(8);
            let start = b.b.len();
            b.property("NTP", "b", |b| b.u32(1));
            b.property("Unknown", "u", |b| b.u32(777));
            b.property("Timezone", "s", |b| b.string("America/Sao_Paulo"));
            b.property("NTPSynchronized", "b", |b| b.u32(1));
            let size = (b.b.len() - start) as u32;
            b.b[..4].copy_from_slice(&if big {
                size.to_be_bytes()
            } else {
                size.to_le_bytes()
            });
            let state = parse_timedate(&b.b, big).unwrap();
            assert!(state.ntp && state.synced);
            assert_eq!(state.zone, "America/Sao_Paulo");
            for end in 0..b.b.len() {
                assert!(parse_timedate(&b.b[..end], big).is_none());
            }
        }
    }
}
