//! Asynchronous logind transport for the session's Rust power service.
//! The compositor's system bus retains ownership of the connection and replies.
use std::ffi::{c_char, c_int, c_void};
use std::ptr;

#[repr(C)]
pub(crate) struct Message {
    pub(crate) kind: u8,
    pub(crate) flags: u8,
    pub(crate) big_endian: u8,
    pub(crate) serial: u32,
    pub(crate) reply_serial: u32,
    pub(crate) path: *const c_char,
    pub(crate) iface: *const c_char,
    pub(crate) member: *const c_char,
    pub(crate) error: *const c_char,
    pub(crate) dest: *const c_char,
    pub(crate) sender: *const c_char,
    pub(crate) sig: *const c_char,
    pub(crate) body: *const u8,
    pub(crate) body_len: u32,
    pub(crate) raw: *mut u8,
    pub(crate) raw_len: usize,
}

#[repr(C)]
pub(crate) struct Buffer {
    pub(crate) data: *mut u8,
    pub(crate) len: usize,
    pub(crate) capacity: usize,
    pub(crate) oom: c_int,
}
type Reply = unsafe extern "C" fn(*const Message, *mut c_void);

#[cfg(not(test))]
extern "C" {
    fn seat_managed() -> c_int;
    fn sysbus_up() -> c_int;
    fn sysbus_call(
        dest: *const c_char,
        path: *const c_char,
        iface: *const c_char,
        member: *const c_char,
        signature: *const c_char,
        body: *const Buffer,
        reply: Option<Reply>,
        context: *mut c_void,
    ) -> u32;
    fn hw_emit(kind: *const c_char, json: *const c_char);
}
#[cfg(test)]
use tests::mock::{hw_emit, seat_managed, sysbus_call, sysbus_up};

const DISCONNECTED: &[u8] = b"org.freedesktop.DBus.Error.Disconnected\0";
const FAILED: &[u8] = b"org.freedesktop.DBus.Error.Failed\0";

#[no_mangle]
pub extern "C" fn host_power_available() -> c_int {
    // Both functions are UI-thread services and do not retain any pointers.
    unsafe { i32::from(seat_managed() != 0 && sysbus_up() != 0) }
}

// The system bus owns `message` and its error string until the callback returns.
unsafe extern "C" fn power_reply(message: *const Message, _: *mut c_void) {
    let error = match message.as_ref() {
        None => DISCONNECTED.as_ptr().cast(),
        Some(m) if m.kind == 2 => ptr::null(), // DBUS_RETURN
        Some(m) if !m.error.is_null() => m.error,
        Some(_) => FAILED.as_ptr().cast(),
    };
    let result = super::power::axia_host_power_finish(error);
    let json: &[u8] = match result {
        1 => b"{\"ok\":true}\0",
        2 => b"{\"ok\":false,\"why\":\"denied\"}\0",
        3 => b"{\"ok\":false,\"why\":\"inhibited\"}\0",
        _ => b"{\"ok\":false,\"why\":\"unavailable\"}\0",
    };
    hw_emit(b"session-power\0".as_ptr().cast(), json.as_ptr().cast());
}

/// The caller supplies a null pointer or a live NUL-terminated action string.
#[no_mangle]
pub unsafe extern "C" fn host_power_request(action: *const c_char) -> c_int {
    if host_power_available() == 0 {
        return 0;
    }
    let method = super::power::axia_host_power_begin(action);
    if method.is_null() {
        return 0;
    }

    // A D-Bus boolean is a little-endian u32. sysbus_call copies the body
    // synchronously, so this stack buffer is never retained by the bus.
    let mut body_bytes = 1u32.to_le_bytes();
    let body = Buffer {
        data: body_bytes.as_mut_ptr(),
        len: 4,
        capacity: 4,
        oom: 0,
    };
    let serial = sysbus_call(
        b"org.freedesktop.login1\0".as_ptr().cast(),
        b"/org/freedesktop/login1\0".as_ptr().cast(),
        b"org.freedesktop.login1.Manager\0".as_ptr().cast(),
        method,
        b"b\0".as_ptr().cast(),
        &body,
        Some(power_reply),
        ptr::null_mut(),
    );
    if serial == 0 {
        super::power::axia_host_power_finish(DISCONNECTED.as_ptr().cast());
    }
    i32::from(serial != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;

    pub(super) mod mock {
        use super::*;
        use std::cell::RefCell;
        #[derive(Default)]
        pub struct State {
            pub local: bool,
            pub bus: bool,
            pub fail: bool,
            pub calls: usize,
            pub method: String,
            pub response: Option<Reply>,
            pub events: Vec<String>,
        }
        thread_local! { pub static STATE: RefCell<State> = RefCell::new(State::default()); }
        pub unsafe fn seat_managed() -> c_int {
            STATE.with(|s| i32::from(s.borrow().local))
        }
        pub unsafe fn sysbus_up() -> c_int {
            STATE.with(|s| i32::from(s.borrow().bus))
        }
        pub unsafe fn hw_emit(kind: *const c_char, json: *const c_char) {
            assert_eq!(CStr::from_ptr(kind).to_bytes(), b"session-power");
            STATE.with(|s| {
                s.borrow_mut()
                    .events
                    .push(CStr::from_ptr(json).to_str().unwrap().to_owned())
            });
        }
        pub unsafe fn sysbus_call(
            dest: *const c_char,
            path: *const c_char,
            iface: *const c_char,
            member: *const c_char,
            signature: *const c_char,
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
            assert_eq!(CStr::from_ptr(signature).to_bytes(), b"b");
            assert!(context.is_null());
            let b = &*body;
            assert_eq!(b.oom, 0);
            assert_eq!(std::slice::from_raw_parts(b.data, b.len), &[1, 0, 0, 0]);
            STATE.with(|state| {
                let mut s = state.borrow_mut();
                s.calls += 1;
                s.method = CStr::from_ptr(member).to_str().unwrap().into();
                s.response = reply;
                if s.fail {
                    0
                } else {
                    42
                }
            })
        }
    }
    fn reply(error: Option<&CStr>, is_return: bool) {
        let callback = mock::STATE.with(|s| s.borrow_mut().response.take().unwrap());
        let message = Message {
            kind: if is_return { 2 } else { 3 },
            flags: 0,
            big_endian: 0,
            serial: 1,
            reply_serial: 1,
            path: ptr::null(),
            iface: ptr::null(),
            member: ptr::null(),
            error: error.map_or(ptr::null(), |s| s.as_ptr()),
            dest: ptr::null(),
            sender: ptr::null(),
            sig: ptr::null(),
            body: ptr::null(),
            body_len: 0,
            raw: ptr::null_mut(),
            raw_len: 0,
        };
        unsafe { callback(&message, ptr::null_mut()) }
    }
    #[test]
    fn async_transport_gates_requests_and_releases_pending_on_every_outcome() {
        mock::STATE.with(|s| *s.borrow_mut() = mock::State::default());
        let reboot = c"reboot";
        let off = c"poweroff";
        unsafe {
            assert_eq!(host_power_available(), 0);
            assert_eq!(host_power_request(reboot.as_ptr()), 0);
            mock::STATE.with(|s| s.borrow_mut().bus = true);
            assert_eq!(host_power_request(reboot.as_ptr()), 0);
            mock::STATE.with(|s| s.borrow_mut().local = true);
            assert_eq!(host_power_request(ptr::null()), 0);
            assert_eq!(host_power_request(c"reboot --force".as_ptr()), 0);
            assert_eq!(host_power_request(reboot.as_ptr()), 1);
            assert_eq!(host_power_request(off.as_ptr()), 0);
            mock::STATE.with(|s| assert_eq!(s.borrow().method, "Reboot"));
            reply(Some(c"org.freedesktop.DBus.Error.AccessDenied"), false);
            assert_eq!(host_power_request(off.as_ptr()), 1);
            mock::STATE.with(|s| assert_eq!(s.borrow().method, "PowerOff"));
            reply(Some(c"org.freedesktop.login1.OperationInhibited"), false);
            assert_eq!(host_power_request(reboot.as_ptr()), 1);
            let callback = mock::STATE.with(|s| s.borrow_mut().response.take().unwrap());
            callback(ptr::null(), ptr::null_mut());
            mock::STATE.with(|s| s.borrow_mut().fail = true);
            assert_eq!(host_power_request(reboot.as_ptr()), 0);
            mock::STATE.with(|s| s.borrow_mut().fail = false);
            assert_eq!(host_power_request(off.as_ptr()), 1);
            reply(None, true);
        }
        mock::STATE.with(|s| {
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
    }
}
