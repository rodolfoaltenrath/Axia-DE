//! Compositor-thread system-bus coordinator. The existing D-Bus backend owns
//! wire encoding, validation, sockets and message allocation.
//! ABI functions used as hardware test boundaries stay out of line so the
//! linker can substitute simulated services in optimized integration tests.
use crate::{
    dbus_reader::Reader,
    power_transport::{Buffer, Message},
};
use std::{
    cell::RefCell,
    ffi::{c_char, c_int, c_void, CStr, CString},
    ptr,
};

const MAX_PENDING: usize = 64;
const MAX_HANDLERS: usize = 4;
const MAX_WATCH: usize = 4;
type Reply = unsafe extern "C" fn(*const Message, *mut c_void);
type Signal = unsafe extern "C" fn(*const Message);
type Call = unsafe extern "C" fn(*mut Message) -> c_int;
type Owner = unsafe extern "C" fn(*const c_char, *const c_char);

#[repr(C)]
pub(super) struct Conn {
    fd: c_int,
    serial: u32,
    unique: [u8; 256],
    input: *mut u8,
    input_len: usize,
    input_cap: usize,
    output: *mut u8,
    output_len: usize,
    output_off: usize,
    output_cap: usize,
    dead: c_int,
}
impl Default for Conn {
    fn default() -> Self {
        Self {
            fd: -1,
            serial: 0,
            unique: [0; 256],
            input: ptr::null_mut(),
            input_len: 0,
            input_cap: 0,
            output: ptr::null_mut(),
            output_len: 0,
            output_off: 0,
            output_cap: 0,
            dead: 0,
        }
    }
}
#[repr(C)]
struct Header {
    kind: u8,
    flags: u8,
    serial: u32,
    reply_serial: u32,
    path: *const c_char,
    iface: *const c_char,
    member: *const c_char,
    error: *const c_char,
    dest: *const c_char,
    sig: *const c_char,
    sender: *const c_char,
}
#[repr(C)]
pub struct ReadState {
    bytes: *const u8,
    len: usize,
    pos: usize,
    big: c_int,
    err: c_int,
}
#[derive(Clone, Copy)]
struct Pending {
    serial: u32,
    callback: Reply,
    context: *mut c_void,
}
struct Watch {
    name: CString,
    callback: Owner,
}
struct Bus {
    conn: Box<Conn>,
    up: bool,
    pending: [Option<Pending>; MAX_PENDING],
    signals: Vec<Signal>,
    calls: Vec<Call>,
    watches: Vec<Watch>,
}
impl Default for Bus {
    fn default() -> Self {
        Self {
            conn: Box::new(Conn::default()),
            up: false,
            pending: [None; MAX_PENDING],
            signals: vec![],
            calls: vec![],
            watches: vec![],
        }
    }
}
thread_local! { static BUS: RefCell<Bus> = RefCell::new(Bus::default()); }
extern "C" {
    fn dbus_connect_system() -> c_int;
    fn dbus_open(conn: *mut Conn, fd: c_int, timeout: c_int) -> c_int;
    fn dbus_close(conn: *mut Conn);
    fn dbus_pending_out(conn: *const Conn) -> c_int;
    fn dbus_flush(conn: *mut c_void) -> c_int;
    fn dbus_send(conn: *mut Conn, header: *mut Header, body: *const Buffer) -> u32;
    fn dbus_next(conn: *mut Conn, msg: *mut Message) -> c_int;
    fn dbus_msg_free(msg: *mut Message);
    fn dbus_error(
        conn: *mut Conn,
        msg: *const Message,
        name: *const c_char,
        text: *const c_char,
    ) -> u32;
}
fn connection() -> *mut Conn {
    BUS.with(|s| &mut *s.borrow_mut().conn as *mut Conn)
}
#[no_mangle]
#[inline(never)]
pub extern "C" fn sysbus_up() -> c_int {
    BUS.with(|s| i32::from(s.borrow().up))
}
#[no_mangle]
#[inline(never)]
pub extern "C" fn sysbus_fd() -> c_int {
    BUS.with(|s| {
        let s = s.borrow();
        if s.up {
            s.conn.fd
        } else {
            -1
        }
    })
}
#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn sysbus_wants_write() -> c_int {
    if sysbus_up() == 0 {
        0
    } else {
        i32::from(dbus_pending_out(connection()) != 0)
    }
}
#[no_mangle]
#[inline(never)]
pub extern "C" fn sysbus_conn() -> *mut c_void {
    connection().cast()
}

/// The reader and its bytes belong to the caller; they stay valid during this call.
#[no_mangle]
pub unsafe extern "C" fn sb_i16(reader: *mut ReadState) -> i16 {
    let Some(r) = reader.as_mut() else {
        return 0;
    };
    let Some(pos) = r.pos.checked_add(1).map(|n| n & !1) else {
        r.err = 1;
        return 0;
    };
    r.pos = pos;
    if r.err != 0 || r.bytes.is_null() || pos.checked_add(2).is_none_or(|end| end > r.len) {
        r.err = 1;
        return 0;
    }
    let bytes = [*r.bytes.add(pos), *r.bytes.add(pos + 1)];
    r.pos += 2;
    if r.big != 0 {
        i16::from_be_bytes(bytes)
    } else {
        i16::from_le_bytes(bytes)
    }
}
#[no_mangle]
pub unsafe extern "C" fn sb_u16(reader: *mut ReadState) -> u16 {
    sb_i16(reader) as u16
}

/// All pointer arguments are borrowed for this call. The backend copies the body
/// before returning and calls `callback` later on the compositor thread.
#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn sysbus_call(
    dest: *const c_char,
    path: *const c_char,
    iface: *const c_char,
    member: *const c_char,
    sig: *const c_char,
    body: *const Buffer,
    callback: Option<Reply>,
    context: *mut c_void,
) -> u32 {
    if sysbus_up() == 0 {
        return 0;
    }
    let slot = if callback.is_some() {
        BUS.with(|s| s.borrow().pending.iter().position(Option::is_none))
    } else {
        Some(0)
    };
    let Some(slot) = slot else {
        return 0;
    };
    let mut header = Header {
        kind: 1,
        flags: if callback.is_some() { 0 } else { 1 },
        serial: 0,
        reply_serial: 0,
        path,
        iface,
        member,
        error: ptr::null(),
        dest,
        sig: if sig.is_null() || *sig == 0 {
            ptr::null()
        } else {
            sig
        },
        sender: ptr::null(),
    };
    let serial = dbus_send(connection(), &mut header, body);
    if let (Some(callback), true) = (callback, serial != 0) {
        BUS.with(|s| {
            s.borrow_mut().pending[slot] = Some(Pending {
                serial,
                callback,
                context,
            })
        });
    }
    serial
}
unsafe fn send_string(
    member: &CStr,
    value: &CStr,
    callback: Option<Reply>,
    context: *mut c_void,
) -> u32 {
    let value = value.to_bytes();
    let mut bytes = Vec::with_capacity(value.len() + 5);
    bytes.extend_from_slice(&(value.len() as u32).to_le_bytes());
    bytes.extend_from_slice(value);
    bytes.push(0);
    let body = Buffer {
        data: bytes.as_mut_ptr(),
        len: bytes.len(),
        capacity: bytes.len(),
        oom: 0,
    };
    sysbus_call(
        c"org.freedesktop.DBus".as_ptr(),
        c"/org/freedesktop/DBus".as_ptr(),
        c"org.freedesktop.DBus".as_ptr(),
        member.as_ptr(),
        c"s".as_ptr(),
        &body,
        callback,
        context,
    )
}
#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn sysbus_add_match(rule: *const c_char) {
    if let Some(rule) = rule.as_ref().map(|_| CStr::from_ptr(rule)) {
        send_string(c"AddMatch", rule, None, ptr::null_mut());
    }
}
#[no_mangle]
#[inline(never)]
pub extern "C" fn sysbus_on_signal(callback: Option<Signal>) {
    if let Some(callback) = callback {
        BUS.with(|s| {
            let mut s = s.borrow_mut();
            if s.signals.len() < MAX_HANDLERS {
                s.signals.push(callback)
            }
        });
    }
}
#[no_mangle]
pub extern "C" fn sysbus_on_call(callback: Option<Call>) {
    if let Some(callback) = callback {
        BUS.with(|s| {
            let mut s = s.borrow_mut();
            if s.calls.len() < MAX_HANDLERS {
                s.calls.push(callback)
            }
        });
    }
}
unsafe fn body_strings<'a>(m: &'a Message, count: usize) -> Option<Vec<&'a [u8]>> {
    if m.body.is_null() {
        return None;
    }
    let bytes = std::slice::from_raw_parts(m.body, m.body_len as usize);
    let mut r = Reader {
        bytes,
        pos: 0,
        big: m.big_endian != 0,
    };
    (0..count).map(|_| r.string()).collect()
}
unsafe extern "C" fn got_owner(message: *const Message, context: *mut c_void) {
    let Some(index) = (context as usize).checked_sub(1) else {
        return;
    };
    let owner = message
        .as_ref()
        .filter(|m| m.kind == 2 && !m.sig.is_null() && CStr::from_ptr(m.sig) == c"s")
        .and_then(|m| body_strings(m, 1))
        .and_then(|s| CString::new(s[0]).ok())
        .unwrap_or_default();
    let watch = BUS.with(|s| {
        s.borrow()
            .watches
            .get(index)
            .map(|w| (w.name.clone(), w.callback))
    });
    if let Some((name, callback)) = watch {
        callback(name.as_ptr(), owner.as_ptr());
    }
}
#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn sysbus_watch_name(name: *const c_char, callback: Option<Owner>) {
    if name.is_null() || callback.is_none() {
        return;
    }
    let name = CStr::from_ptr(name);
    if name.to_bytes().len() >= 64 {
        return;
    }
    let index = BUS.with(|s| {
        let mut s = s.borrow_mut();
        if s.watches.len() >= MAX_WATCH {
            return None;
        }
        let i = s.watches.len();
        s.watches.push(Watch {
            name: name.to_owned(),
            callback: callback.unwrap(),
        });
        Some(i)
    });
    let Some(index) = index else { return };
    let rule = format!(
        "type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0='{}'",
        name.to_string_lossy()
    );
    if let Ok(rule) = CString::new(rule) {
        sysbus_add_match(rule.as_ptr());
    }
    send_string(
        c"GetNameOwner",
        name,
        Some(got_owner),
        (index + 1) as *mut c_void,
    );
}
#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn sysbus_start() -> c_int {
    if sysbus_up() != 0 {
        return 0;
    }
    let fd = dbus_connect_system();
    if fd < 0 || dbus_open(connection(), fd, 2000) != 0 {
        if fd >= 0 {
            dbus_close(connection());
        }
        eprintln!("sysbus: no system bus (Bluetooth and power profiles unavailable)");
        return -1;
    }
    BUS.with(|s| s.borrow_mut().up = true);
    0
}
unsafe fn lost() {
    BUS.with(|s| s.borrow_mut().up = false);
    dbus_close(connection());
    for index in 0..MAX_PENDING {
        let pending = BUS.with(|s| s.borrow_mut().pending[index].take());
        if let Some(p) = pending {
            (p.callback)(ptr::null(), p.context);
        }
    }
    let mut index = 0;
    loop {
        let watch = BUS.with(|s| {
            s.borrow()
                .watches
                .get(index)
                .map(|w| (w.name.clone(), w.callback))
        });
        let Some((name, callback)) = watch else { break };
        callback(name.as_ptr(), c"".as_ptr());
        index += 1;
    }
    eprintln!("sysbus: the system bus connection was lost");
}
unsafe fn handle(message: *mut Message) {
    let m = &*message;
    if m.kind == 2 || m.kind == 3 {
        let pending = BUS.with(|s| {
            let mut s = s.borrow_mut();
            let index = s
                .pending
                .iter()
                .position(|p| p.is_some_and(|p| p.serial == m.reply_serial));
            index.and_then(|i| s.pending[i].take())
        });
        if let Some(p) = pending {
            (p.callback)(message, p.context);
        }
        return;
    }
    if m.kind == 4 {
        if !m.member.is_null()
            && CStr::from_ptr(m.member) == c"NameOwnerChanged"
            && !m.sender.is_null()
            && CStr::from_ptr(m.sender) == c"org.freedesktop.DBus"
            && !m.sig.is_null()
            && CStr::from_ptr(m.sig) == c"sss"
        {
            if let Some(strings) = body_strings(m, 3) {
                if let (Ok(name), Ok(owner)) = (CString::new(strings[0]), CString::new(strings[2]))
                {
                    let mut index = 0;
                    loop {
                        let callback = BUS.with(|s| {
                            s.borrow()
                                .watches
                                .get(index)
                                .map(|w| (w.name.as_bytes() == name.as_bytes(), w.callback))
                        });
                        let Some((matching, callback)) = callback else {
                            break;
                        };
                        if matching {
                            callback(name.as_ptr(), owner.as_ptr());
                        }
                        index += 1;
                    }
                }
            }
            return;
        }
        let signals = BUS.with(|s| s.borrow().signals.clone());
        for callback in signals {
            callback(message);
        }
        return;
    }
    if m.kind == 1 {
        let calls = BUS.with(|s| s.borrow().calls.clone());
        for callback in calls {
            if callback(message) != 0 {
                return;
            }
        }
        if (*message).flags & 1 == 0 {
            dbus_error(
                connection(),
                message,
                c"org.freedesktop.DBus.Error.UnknownMethod".as_ptr(),
                c"unknown method".as_ptr(),
            );
        }
    }
}
#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn sysbus_dispatch() {
    if sysbus_up() == 0 {
        return;
    }
    let mut message: Message = std::mem::zeroed();
    loop {
        let result = dbus_next(connection(), &mut message);
        if result == 1 {
            handle(&mut message);
            dbus_msg_free(&mut message);
        } else {
            if result < 0 || dbus_flush(connection().cast()) < 0 {
                lost();
            }
            break;
        }
    }
}
