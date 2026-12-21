//! Session-bus notification service. The existing D-Bus codec owns wire I/O.
use super::{axia_notifyd_json, pending, Message};
use crate::dbus_reader::Reader;
use std::{
    cell::RefCell,
    ffi::{c_char, c_int, CStr, CString},
    ptr,
};

#[repr(C)]
struct Conn {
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
#[repr(C)]
struct Buffer {
    data: *mut u8,
    len: usize,
    cap: usize,
    oom: c_int,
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
type Event = unsafe extern "C" fn(*const c_char, *const c_char);
extern "C" {
    fn dbus_connect_session() -> c_int;
    fn dbus_open(c: *mut Conn, fd: c_int, timeout: c_int) -> c_int;
    fn dbus_close(c: *mut Conn);
    fn dbus_pending_out(c: *const Conn) -> c_int;
    fn dbus_send(c: *mut Conn, header: *mut Header, body: *const Buffer) -> u32;
    fn dbus_wait_reply(c: *mut Conn, serial: u32, msg: *mut Message, timeout: c_int) -> c_int;
    fn dbus_next(c: *mut Conn, msg: *mut Message) -> c_int;
    fn dbus_msg_free(msg: *mut Message);
    fn dbus_flush(c: *mut Conn) -> c_int;
    fn dbus_reply(
        c: *mut Conn,
        msg: *const Message,
        sig: *const c_char,
        body: *const Buffer,
    ) -> u32;
    fn dbus_error(
        c: *mut Conn,
        msg: *const Message,
        name: *const c_char,
        text: *const c_char,
    ) -> u32;
    fn dbus_signal(
        c: *mut Conn,
        path: *const c_char,
        iface: *const c_char,
        member: *const c_char,
        sig: *const c_char,
        body: *const Buffer,
    ) -> u32;
    fn dw_init(w: *mut Buffer);
    fn dw_free(w: *mut Buffer);
    fn dw_str(w: *mut Buffer, text: *const c_char);
    fn dw_u32(w: *mut Buffer, value: u32);
    fn dw_arr_begin(w: *mut Buffer, align: c_int) -> usize;
    fn dw_arr_end(w: *mut Buffer, mark: usize);
}
struct Writer(Buffer);
impl Writer {
    unsafe fn new() -> Self {
        let mut b = std::mem::zeroed();
        dw_init(&mut b);
        Self(b)
    }
    unsafe fn string(&mut self, s: &CStr) {
        dw_str(&mut self.0, s.as_ptr());
    }
    unsafe fn number(&mut self, n: u32) {
        dw_u32(&mut self.0, n);
    }
}
impl Drop for Writer {
    fn drop(&mut self) {
        unsafe {
            dw_free(&mut self.0);
        }
    }
}
struct Service {
    conn: Box<Conn>,
    up: bool,
    next_id: u32,
    emit: Option<Event>,
}
impl Default for Service {
    fn default() -> Self {
        let mut conn: Box<Conn> = Box::new(unsafe { std::mem::zeroed() });
        conn.fd = -1;
        Self {
            conn,
            up: false,
            next_id: 1,
            emit: None,
        }
    }
}
thread_local! { static SERVICE: RefCell<Service> = RefCell::new(Service::default()); }
fn connection() -> *mut Conn {
    SERVICE.with(|s| &mut *s.borrow_mut().conn as *mut Conn)
}
fn up() -> bool {
    SERVICE.with(|s| s.borrow().up)
}
fn emit() -> Option<Event> {
    SERVICE.with(|s| s.borrow().emit)
}
fn next_id(replaces: u32) -> u32 {
    SERVICE.with(|s| {
        let mut s = s.borrow_mut();
        let id = if replaces != 0 {
            replaces
        } else {
            let id = s.next_id;
            s.next_id = s.next_id.wrapping_add(1);
            id
        };
        if s.next_id == 0 {
            s.next_id = 1;
        }
        id
    })
}
unsafe fn reply(call: *const Message, sig: Option<&CStr>, body: Option<&Buffer>) {
    dbus_reply(
        connection(),
        call,
        sig.map_or(ptr::null(), CStr::as_ptr),
        body.map_or(ptr::null(), |b| b),
    );
}
unsafe fn error(call: *const Message, name: &CStr, text: &CStr) {
    dbus_error(connection(), call, name.as_ptr(), text.as_ptr());
}
fn bytes(message: &Message) -> Option<&[u8]> {
    if message.body_len == 0 {
        Some(&[])
    } else if message.body.is_null() {
        None
    } else {
        Some(unsafe { std::slice::from_raw_parts(message.body, message.body_len as usize) })
    }
}
fn number(message: &Message) -> u32 {
    bytes(message)
        .and_then(|bytes| {
            Reader {
                bytes,
                pos: 0,
                big: message.big != 0,
            }
            .u32()
        })
        .unwrap_or(0)
}
fn replaces(message: &Message) -> u32 {
    bytes(message)
        .and_then(|bytes| {
            let mut r = Reader {
                bytes,
                pos: 0,
                big: message.big != 0,
            };
            r.string()?;
            r.u32()
        })
        .unwrap_or(0)
}
fn mono_ms() -> f64 {
    let mut time: libc::timespec = unsafe { std::mem::zeroed() };
    unsafe {
        libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut time);
    }
    time.tv_sec as f64 * 1000. + time.tv_nsec as f64 / 1_000_000.
}

#[no_mangle]
pub extern "C" fn notifyd_fd() -> c_int {
    SERVICE.with(|s| {
        let s = s.borrow();
        if s.up {
            s.conn.fd
        } else {
            -1
        }
    })
}
#[no_mangle]
pub unsafe extern "C" fn notifyd_wants_write() -> c_int {
    if up() {
        dbus_pending_out(connection())
    } else {
        0
    }
}
unsafe fn show(call: *const Message) {
    let next = SERVICE.with(|s| s.borrow().next_id);
    let mut id = 0;
    let mut generated = 0;
    let json = axia_notifyd_json(call, next, &mut id, &mut generated);
    if json.is_null() {
        error(
            call,
            c"org.freedesktop.DBus.Error.InvalidArgs",
            c"Notify(susssasa{sv}i)",
        );
        return;
    }
    if generated != 0 {
        next_id(0);
    } else {
        SERVICE.with(|s| {
            let mut s = s.borrow_mut();
            if s.next_id == 0 {
                s.next_id = 1;
            }
        });
    }
    let mut body = Writer::new();
    body.number(id);
    reply(call, Some(c"u"), Some(&body.0));
    if let Some(emit) = emit() {
        emit(c"notify".as_ptr(), json);
    }
    libc::free(json.cast());
}
unsafe fn drop_notify(call: *const Message) {
    let id = next_id(call.as_ref().map_or(0, replaces));
    let mut body = Writer::new();
    body.number(id);
    reply(call, Some(c"u"), Some(&body.0));
    notifyd_closed(id, 3);
}
unsafe extern "C" fn finish_notify(call: *const Message, blocked: c_int) {
    if blocked != 0 {
        drop_notify(call);
    } else {
        show(call);
    }
}
unsafe fn ask_sender(message: *mut Message) -> bool {
    let m = &mut *message;
    if m.sender.is_null() || pending::axia_notifyd_pending_full() != 0 {
        error(
            message,
            c"org.freedesktop.DBus.Error.LimitsExceeded",
            c"too many notifications at once",
        );
        return false;
    }
    let mut body = Writer::new();
    body.string(CStr::from_ptr(m.sender));
    let mut header: Header = std::mem::zeroed();
    header.kind = 1;
    header.path = c"/org/freedesktop/DBus".as_ptr();
    header.iface = c"org.freedesktop.DBus".as_ptr();
    header.member = c"GetConnectionUnixProcessID".as_ptr();
    header.dest = c"org.freedesktop.DBus".as_ptr();
    header.sig = c"s".as_ptr();
    let serial = dbus_send(connection(), &mut header, &body.0);
    if serial != 0 && pending::axia_notifyd_pending_push(serial, message, mono_ms()) != 0 {
        return true;
    }
    drop_notify(message);
    false
}
#[derive(Debug, PartialEq, Eq)]
enum Route {
    Ignore,
    Sender,
    Introspect,
    UnknownObject,
    Capabilities,
    Info,
    Notify,
    Close,
    UnknownMethod,
}
unsafe fn route(message: &Message) -> Route {
    if matches!(message.kind, 2 | 3) && message.reply_serial != 0 {
        return Route::Sender;
    }
    if message.kind != 1 || message.member.is_null() {
        return Route::Ignore;
    }
    if !message.iface.is_null()
        && CStr::from_ptr(message.iface) == c"org.freedesktop.DBus.Introspectable"
    {
        return Route::Introspect;
    }
    if message.path.is_null()
        || CStr::from_ptr(message.path) != c"/org/freedesktop/Notifications"
        || (!message.iface.is_null()
            && CStr::from_ptr(message.iface) != c"org.freedesktop.Notifications")
    {
        return Route::UnknownObject;
    }
    let member = CStr::from_ptr(message.member);
    let sig = if message.signature.is_null() {
        c""
    } else {
        CStr::from_ptr(message.signature)
    };
    match (member.to_bytes(), sig.to_bytes()) {
        (b"GetCapabilities", _) => Route::Capabilities,
        (b"GetServerInformation", _) => Route::Info,
        (b"Notify", b"susssasa{sv}i") => Route::Notify,
        (b"CloseNotification", b"u") => Route::Close,
        _ => Route::UnknownMethod,
    }
}
unsafe fn handle(message: *mut Message) -> bool {
    match route(&*message) {
        Route::Ignore => {}
        Route::Sender => {
            pending::axia_notifyd_pending_reply(message, Some(finish_notify), Some(dbus_msg_free))
        }
        Route::Introspect => {
            let mut b = Writer::new();
            b.string(c"<node><interface name=\"org.freedesktop.Notifications\"><method name=\"Notify\"/><method name=\"CloseNotification\"/><method name=\"GetCapabilities\"/><method name=\"GetServerInformation\"/><signal name=\"NotificationClosed\"/><signal name=\"ActionInvoked\"/></interface></node>");
            reply(message, Some(c"s"), Some(&b.0));
        }
        Route::UnknownObject => error(
            message,
            c"org.freedesktop.DBus.Error.UnknownObject",
            c"no such object",
        ),
        Route::Capabilities => {
            let mut b = Writer::new();
            let a = dw_arr_begin(&mut b.0, 4);
            b.string(c"body");
            b.string(c"body-markup");
            b.string(c"actions");
            dw_arr_end(&mut b.0, a);
            reply(message, Some(c"as"), Some(&b.0));
        }
        Route::Info => {
            let mut b = Writer::new();
            for s in [c"Axia DE", c"Axia DE", c"0.7", c"1.2"] {
                b.string(s);
            }
            reply(message, Some(c"ssss"), Some(&b.0));
        }
        Route::Notify => return ask_sender(message),
        Route::Close => {
            let id = number(&*message);
            reply(message, None, None);
            if let Some(emit) = emit() {
                let json = CString::new(format!("{{\"id\":{id}}}")).unwrap();
                emit(c"notify-close".as_ptr(), json.as_ptr());
            }
            notifyd_closed(id, 3);
        }
        Route::UnknownMethod => error(
            message,
            c"org.freedesktop.DBus.Error.UnknownMethod",
            c"unknown method",
        ),
    }
    false
}

#[no_mangle]
pub unsafe extern "C" fn notifyd_start(event: Option<Event>) -> c_int {
    SERVICE.with(|s| s.borrow_mut().emit = event);
    let fd = dbus_connect_session();
    if fd < 0 {
        return -1;
    }
    if dbus_open(connection(), fd, 2000) != 0 {
        dbus_close(connection());
        return -1;
    }
    let mut body = Writer::new();
    body.string(c"org.freedesktop.Notifications");
    body.number(4);
    let mut header: Header = std::mem::zeroed();
    header.kind = 1;
    header.path = c"/org/freedesktop/DBus".as_ptr();
    header.iface = c"org.freedesktop.DBus".as_ptr();
    header.member = c"RequestName".as_ptr();
    header.dest = c"org.freedesktop.DBus".as_ptr();
    header.sig = c"su".as_ptr();
    let serial = dbus_send(connection(), &mut header, &body.0);
    let mut message: Message = std::mem::zeroed();
    let ok = serial != 0 && dbus_wait_reply(connection(), serial, &mut message, 2000) == 1;
    let result = if ok { number(&message) } else { 0 };
    if serial != 0 {
        dbus_msg_free(&mut message);
    }
    if !ok || !matches!(result, 1 | 4) {
        eprintln!("notifyd: another program already serves org.freedesktop.Notifications");
        dbus_close(connection());
        return -1;
    }
    SERVICE.with(|s| s.borrow_mut().up = true);
    0
}
#[no_mangle]
pub unsafe extern "C" fn notifyd_tick() {
    if !up() || pending::axia_notifyd_pending_count() == 0 {
        return;
    }
    if pending::axia_notifyd_pending_expire(mono_ms(), Some(finish_notify), Some(dbus_msg_free))
        != 0
    {
        dbus_flush(connection());
    }
}
#[no_mangle]
pub unsafe extern "C" fn notifyd_dispatch() {
    if !up() {
        return;
    }
    let mut message: Message = std::mem::zeroed();
    let result = loop {
        let r = dbus_next(connection(), &mut message);
        if r != 1 {
            break r;
        }
        if !handle(&mut message) {
            dbus_msg_free(&mut message);
        }
    };
    notifyd_tick();
    if result < 0 || dbus_flush(connection()) < 0 {
        eprintln!("notifyd: lost the session bus");
        pending::axia_notifyd_pending_clear(Some(dbus_msg_free));
        dbus_close(connection());
        SERVICE.with(|s| s.borrow_mut().up = false);
    }
}
#[no_mangle]
pub unsafe extern "C" fn notifyd_closed(id: u32, reason: u32) {
    if !up() || id == 0 {
        return;
    }
    let mut body = Writer::new();
    body.number(id);
    body.number(if (1..=4).contains(&reason) { reason } else { 4 });
    dbus_signal(
        connection(),
        c"/org/freedesktop/Notifications".as_ptr(),
        c"org.freedesktop.Notifications".as_ptr(),
        c"NotificationClosed".as_ptr(),
        c"uu".as_ptr(),
        &body.0,
    );
    dbus_flush(connection());
}
#[no_mangle]
pub unsafe extern "C" fn notifyd_action(id: u32, key: *const c_char) {
    if !up() || id == 0 || key.is_null() {
        return;
    }
    let key = CStr::from_ptr(key);
    if key.to_bytes().len() > 128 {
        return;
    }
    let mut body = Writer::new();
    body.number(id);
    body.string(key);
    dbus_signal(
        connection(),
        c"/org/freedesktop/Notifications".as_ptr(),
        c"org.freedesktop.Notifications".as_ptr(),
        c"ActionInvoked".as_ptr(),
        c"us".as_ptr(),
        &body.0,
    );
    notifyd_closed(id, 2);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn message(member: &CStr, sig: &CStr) -> Message {
        let mut m: Message = unsafe { std::mem::zeroed() };
        m.kind = 1;
        m.member = member.as_ptr();
        m.signature = sig.as_ptr();
        m.path = c"/org/freedesktop/Notifications".as_ptr();
        m.iface = c"org.freedesktop.Notifications".as_ptr();
        m
    }
    #[test]
    fn routing_checks_kind_object_interface_and_signatures() {
        let mut m = message(c"Notify", c"susssasa{sv}i");
        assert_eq!(unsafe { route(&m) }, Route::Notify);
        m.signature = c"s".as_ptr();
        assert_eq!(unsafe { route(&m) }, Route::UnknownMethod);
        m.path = c"/other".as_ptr();
        assert_eq!(unsafe { route(&m) }, Route::UnknownObject);
        m.iface = c"org.freedesktop.DBus.Introspectable".as_ptr();
        assert_eq!(unsafe { route(&m) }, Route::Introspect);
        m.kind = 3;
        m.reply_serial = 42;
        assert_eq!(unsafe { route(&m) }, Route::Sender);
        m.reply_serial = 0;
        assert_eq!(unsafe { route(&m) }, Route::Ignore);
        m = message(c"CloseNotification", c"u");
        assert_eq!(unsafe { route(&m) }, Route::Close);
        m.signature = c"s".as_ptr();
        assert_eq!(unsafe { route(&m) }, Route::UnknownMethod);
    }
    #[test]
    fn identifiers_keep_replacements_and_wrap_to_one() {
        SERVICE.with(|s| *s.borrow_mut() = Service::default());
        assert_eq!(next_id(0), 1);
        assert_eq!(next_id(77), 77);
        assert_eq!(next_id(0), 2);
        SERVICE.with(|s| s.borrow_mut().next_id = u32::MAX);
        assert_eq!(next_id(0), u32::MAX);
        assert_eq!(next_id(0), 1);
    }
}
