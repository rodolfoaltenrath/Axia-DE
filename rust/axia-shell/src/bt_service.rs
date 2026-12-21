//! BlueZ system-bus lifecycle and event publication, on the compositor thread.
use super::{
    bt_agent::{axia_bt_agent_drop, axia_bt_agent_on_call, axia_bt_agent_snapshot, Snapshot},
    bt_model::{axia_bt_model_device, axia_bt_signal, axia_bt_state_json, bt_parse_managed, Model},
};
use crate::power_transport::{Buffer, Message};
use std::{
    cell::RefCell,
    ffi::{c_char, c_int, c_void, CStr, CString},
    ptr,
};

type Event = unsafe extern "C" fn(*const c_char, *const c_char);
type Reply = unsafe extern "C" fn(*const Message, *mut c_void);
type Signal = unsafe extern "C" fn(*const Message);
type Call = unsafe extern "C" fn(*mut Message) -> c_int;
type Owner = unsafe extern "C" fn(*const c_char, *const c_char);

#[cfg(not(test))]
extern "C" {
    fn sysbus_up() -> c_int;
    fn sysbus_on_signal(callback: Option<Signal>);
    fn sysbus_on_call(callback: Option<Call>);
    fn sysbus_add_match(rule: *const c_char);
    fn sysbus_watch_name(name: *const c_char, callback: Option<Owner>);
    fn sysbus_call(
        dest: *const c_char,
        path: *const c_char,
        iface: *const c_char,
        member: *const c_char,
        signature: *const c_char,
        body: *const Buffer,
        callback: Option<Reply>,
        context: *mut c_void,
    ) -> u32;
}
#[cfg(test)]
use tests::mock::{
    sysbus_add_match, sysbus_call, sysbus_on_call, sysbus_on_signal, sysbus_up, sysbus_watch_name,
};

struct Service {
    model: Box<Model>,
    owner: CString,
    emit: Option<Event>,
    dirty: bool,
    agent: bool,
}
impl Default for Service {
    fn default() -> Self {
        Self {
            model: Box::new(unsafe { std::mem::zeroed() }),
            owner: CString::default(),
            emit: None,
            dirty: false,
            agent: false,
        }
    }
}
thread_local! { static SERVICE: RefCell<Service> = RefCell::new(Service::default()); }

#[no_mangle]
pub extern "C" fn bt_model() -> *mut Model {
    SERVICE.with(|s| &mut *s.borrow_mut().model as *mut Model)
}
#[no_mangle]
pub extern "C" fn bt_available() -> c_int {
    SERVICE.with(|s| i32::from(!s.borrow().owner.to_bytes().is_empty()))
}
#[no_mangle]
pub unsafe extern "C" fn bt_state_json() -> *mut c_char {
    let mut prompt = Snapshot::default();
    axia_bt_agent_snapshot(&mut prompt);
    SERVICE.with(|s| {
        let s = s.borrow();
        axia_bt_state_json(
            &*s.model,
            i32::from(!s.owner.to_bytes().is_empty()),
            i32::from(s.agent),
            prompt.active,
            prompt.id,
            prompt.kind.as_ptr(),
            prompt.device.as_ptr(),
            prompt.value.as_ptr(),
        )
    })
}
#[no_mangle]
pub unsafe extern "C" fn bt_flush_events() {
    let emit = SERVICE.with(|s| {
        let mut s = s.borrow_mut();
        if !s.dirty || s.emit.is_none() {
            None
        } else {
            s.dirty = false;
            s.emit
        }
    });
    if let Some(emit) = emit {
        let json = bt_state_json();
        if !json.is_null() {
            emit(c"bt".as_ptr(), json);
            libc::free(json.cast());
        }
    }
}
#[no_mangle]
pub extern "C" fn axia_bt_agent_dirty() {
    SERVICE.with(|s| s.borrow_mut().dirty = true);
}
#[no_mangle]
pub extern "C" fn axia_bt_agent_release() {
    SERVICE.with(|s| {
        let mut s = s.borrow_mut();
        s.agent = false;
        s.dirty = true;
    });
}
#[no_mangle]
pub unsafe extern "C" fn axia_bt_agent_publish() {
    axia_bt_agent_dirty();
    bt_flush_events();
    let emit = SERVICE.with(|s| s.borrow().emit);
    let json = bt_state_json();
    if !json.is_null() {
        if let Some(emit) = emit {
            emit(c"bt-prompt".as_ptr(), json);
        }
        libc::free(json.cast());
    }
}
#[no_mangle]
pub unsafe extern "C" fn axia_bt_result(
    op: *const c_char,
    path: *const c_char,
    ok: c_int,
    error: *const c_char,
) {
    let Some(emit) = SERVICE.with(|s| s.borrow().emit) else {
        return;
    };
    let text = |p: *const c_char| {
        if p.is_null() {
            &[][..]
        } else {
            CStr::from_ptr(p).to_bytes()
        }
    };
    let mut json = b"{\"op\":".to_vec();
    axia_codecs::json::quote(text(op), &mut json);
    json.extend_from_slice(b",\"path\":");
    axia_codecs::json::quote(text(path), &mut json);
    json.extend_from_slice(if ok != 0 {
        b",\"ok\":true,\"error\":"
    } else {
        b",\"ok\":false,\"error\":"
    });
    axia_codecs::json::quote(text(error), &mut json);
    json.push(b'}');
    if let Ok(json) = CString::new(json) {
        emit(c"bt-result".as_ptr(), json.as_ptr());
    }
}
unsafe extern "C" fn on_signal(message: *const Message) {
    let owner = SERVICE.with(|s| s.borrow().owner.clone());
    if axia_bt_signal(bt_model(), owner.as_ptr(), message) != 0 {
        axia_bt_agent_dirty();
    }
}
unsafe extern "C" fn on_call(message: *mut Message) -> c_int {
    let owner = SERVICE.with(|s| s.borrow().owner.clone());
    axia_bt_agent_on_call(bt_model(), owner.as_ptr(), message)
}
unsafe fn call(
    path: &CStr,
    iface: &CStr,
    method: &CStr,
    signature: Option<&CStr>,
    bytes: Option<&mut Vec<u8>>,
    callback: Option<Reply>,
) {
    let body = bytes.map(|b| Buffer {
        data: b.as_mut_ptr(),
        len: b.len(),
        capacity: b.len(),
        oom: 0,
    });
    sysbus_call(
        c"org.bluez".as_ptr(),
        path.as_ptr(),
        iface.as_ptr(),
        method.as_ptr(),
        signature.map_or(ptr::null(), CStr::as_ptr),
        body.as_ref().map_or(ptr::null(), |b| b),
        callback,
        ptr::null_mut(),
    );
}
fn append_string(bytes: &mut Vec<u8>, value: &CStr) {
    while bytes.len() % 4 != 0 {
        bytes.push(0);
    }
    bytes.extend_from_slice(&(value.to_bytes().len() as u32).to_le_bytes());
    bytes.extend_from_slice(value.to_bytes_with_nul());
}
unsafe extern "C" fn got_managed(message: *const Message, _: *mut c_void) {
    if !message.as_ref().is_some_and(|m| m.kind == 2) {
        return;
    }
    let mut fresh: Box<Model> = Box::new(std::mem::zeroed());
    if bt_parse_managed(&mut *fresh, message) == 0 {
        SERVICE.with(|s| {
            let mut s = s.borrow_mut();
            for device in &mut fresh.devices[..fresh.ndevices as usize] {
                let old = axia_bt_model_device(&mut *s.model, device.path.as_ptr(), 0);
                if let Some(old) = old.as_ref() {
                    device.busy = old.busy;
                }
            }
            // Preserve the address exposed by bt_model() to existing callers.
            *s.model = *fresh;
        });
    }
    axia_bt_agent_dirty();
}
unsafe fn error_name(message: *const Message) -> String {
    match message.as_ref() {
        None => "org.freedesktop.DBus.Error.Disconnected".into(),
        Some(m) if m.kind == 3 && !m.error.is_null() => {
            CStr::from_ptr(m.error).to_string_lossy().into_owned()
        }
        Some(_) => "?".into(),
    }
}
unsafe extern "C" fn got_default(message: *const Message, _: *mut c_void) {
    let ok = message.as_ref().is_some_and(|m| m.kind == 2);
    SERVICE.with(|s| {
        let mut s = s.borrow_mut();
        s.agent = ok;
        s.dirty = true;
    });
    if !ok {
        eprintln!(
            "bluetooth: could not become the default agent ({})",
            error_name(message)
        );
    }
}
unsafe extern "C" fn got_register(message: *const Message, _: *mut c_void) {
    if !message.as_ref().is_some_and(|m| m.kind == 2) {
        eprintln!("bluetooth: RegisterAgent failed ({})", error_name(message));
        return;
    }
    let mut body = Vec::new();
    append_string(&mut body, c"/org/lordos/BluetoothAgent");
    call(
        c"/org/bluez",
        c"org.bluez.AgentManager1",
        c"RequestDefaultAgent",
        Some(c"o"),
        Some(&mut body),
        Some(got_default),
    );
}
unsafe extern "C" fn on_owner(_: *const c_char, now: *const c_char) {
    let mut owner = if now.is_null() {
        Vec::new()
    } else {
        CStr::from_ptr(now).to_bytes().to_vec()
    };
    owner.truncate(127);
    let present = !owner.is_empty();
    SERVICE.with(|s| {
        let mut s = s.borrow_mut();
        s.owner = CString::new(owner).unwrap_or_default();
        s.dirty = true;
        if !present {
            *s.model = std::mem::zeroed();
            s.agent = false;
        }
    });
    if !present {
        let mut prompt = Snapshot::default();
        axia_bt_agent_snapshot(&mut prompt);
        if prompt.active != 0 {
            axia_bt_agent_drop();
        }
        return;
    }
    call(
        c"/",
        c"org.freedesktop.DBus.ObjectManager",
        c"GetManagedObjects",
        None,
        None,
        Some(got_managed),
    );
    let mut body = Vec::new();
    append_string(&mut body, c"/org/lordos/BluetoothAgent");
    append_string(&mut body, c"KeyboardDisplay");
    call(
        c"/org/bluez",
        c"org.bluez.AgentManager1",
        c"RegisterAgent",
        Some(c"os"),
        Some(&mut body),
        Some(got_register),
    );
}
#[no_mangle]
pub unsafe extern "C" fn bt_start(event: Option<Event>) {
    SERVICE.with(|s| s.borrow_mut().emit = event);
    if sysbus_up() == 0 {
        return;
    }
    sysbus_on_signal(Some(on_signal));
    sysbus_on_call(Some(on_call));
    sysbus_add_match(
        c"type='signal',sender='org.bluez',interface='org.freedesktop.DBus.ObjectManager'".as_ptr(),
    );
    sysbus_add_match(c"type='signal',sender='org.bluez',interface='org.freedesktop.DBus.Properties',member='PropertiesChanged',path_namespace='/org/bluez'".as_ptr());
    sysbus_watch_name(c"org.bluez".as_ptr(), Some(on_owner));
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) mod mock {
        use super::*;
        pub struct Sent {
            pub method: String,
            pub sig: String,
            pub body: Vec<u8>,
            pub reply: Option<Reply>,
        }
        #[derive(Default)]
        pub struct State {
            pub up: bool,
            pub signal: Option<Signal>,
            pub call: Option<Call>,
            pub owner: Option<Owner>,
            pub matches: Vec<String>,
            pub sent: Vec<Sent>,
            pub events: Vec<(String, String)>,
        }
        thread_local! { pub static STATE: RefCell<State> = RefCell::new(State::default()); }
        pub unsafe fn sysbus_up() -> c_int {
            STATE.with(|s| i32::from(s.borrow().up))
        }
        pub unsafe fn sysbus_on_signal(f: Option<Signal>) {
            STATE.with(|s| s.borrow_mut().signal = f);
        }
        pub unsafe fn sysbus_on_call(f: Option<Call>) {
            STATE.with(|s| s.borrow_mut().call = f);
        }
        pub unsafe fn sysbus_add_match(rule: *const c_char) {
            STATE.with(|s| {
                s.borrow_mut()
                    .matches
                    .push(CStr::from_ptr(rule).to_string_lossy().into_owned())
            });
        }
        pub unsafe fn sysbus_watch_name(name: *const c_char, f: Option<Owner>) {
            assert_eq!(CStr::from_ptr(name), c"org.bluez");
            STATE.with(|s| s.borrow_mut().owner = f);
        }
        pub unsafe fn sysbus_call(
            dest: *const c_char,
            _: *const c_char,
            _: *const c_char,
            method: *const c_char,
            sig: *const c_char,
            body: *const Buffer,
            reply: Option<Reply>,
            context: *mut c_void,
        ) -> u32 {
            assert_eq!(CStr::from_ptr(dest), c"org.bluez");
            assert!(context.is_null());
            let bytes = if body.is_null() {
                vec![]
            } else {
                let b = &*body;
                std::slice::from_raw_parts(b.data, b.len).to_vec()
            };
            STATE.with(|s| {
                s.borrow_mut().sent.push(Sent {
                    method: CStr::from_ptr(method).to_string_lossy().into_owned(),
                    sig: if sig.is_null() {
                        String::new()
                    } else {
                        CStr::from_ptr(sig).to_string_lossy().into_owned()
                    },
                    body: bytes,
                    reply,
                })
            });
            1
        }
    }
    unsafe extern "C" fn event(kind: *const c_char, json: *const c_char) {
        // Event handlers may synchronously query the service.
        let _ = bt_available();
        mock::STATE.with(|s| {
            s.borrow_mut().events.push((
                CStr::from_ptr(kind).to_string_lossy().into_owned(),
                CStr::from_ptr(json).to_string_lossy().into_owned(),
            ))
        });
    }
    fn reset() {
        SERVICE.with(|s| *s.borrow_mut() = Service::default());
        mock::STATE.with(|s| *s.borrow_mut() = mock::State::default());
    }
    fn returned() -> Message {
        let mut m: Message = unsafe { std::mem::zeroed() };
        m.kind = 2;
        m
    }
    fn reply(index: usize, message: Option<&Message>) {
        let cb = mock::STATE.with(|s| s.borrow_mut().sent[index].reply.take().unwrap());
        unsafe { cb(message.map_or(ptr::null(), |m| m), ptr::null_mut()) }
    }
    fn owner(value: &CStr) {
        let cb = mock::STATE.with(|s| s.borrow().owner.unwrap());
        unsafe { cb(c"org.bluez".as_ptr(), value.as_ptr()) }
    }
    fn begin_array(bytes: &mut Vec<u8>) -> (usize, usize) {
        while bytes.len() % 4 != 0 {
            bytes.push(0);
        }
        let header = bytes.len();
        bytes.extend_from_slice(&[0; 4]);
        while bytes.len() % 8 != 0 {
            bytes.push(0);
        }
        (header, bytes.len())
    }
    fn end_array(bytes: &mut [u8], (header, start): (usize, usize)) {
        let length = (bytes.len() - start) as u32;
        bytes[header..header + 4].copy_from_slice(&length.to_le_bytes());
    }
    #[test]
    fn registration_tracks_owner_and_default_agent_and_emits_once_per_change() {
        reset();
        unsafe {
            bt_start(Some(event));
        }
        mock::STATE.with(|s| assert!(s.borrow().owner.is_none()));
        mock::STATE.with(|s| s.borrow_mut().up = true);
        unsafe {
            bt_start(Some(event));
        }
        mock::STATE.with(|s| {
            let s = s.borrow();
            assert!(s.signal.is_some() && s.call.is_some() && s.owner.is_some());
            assert_eq!(s.matches.len(), 2);
        });
        owner(c":1.44");
        assert_eq!(bt_available(), 1);
        mock::STATE.with(|s| {
            let s = s.borrow();
            assert_eq!(
                (
                    &s.sent[0].method[..],
                    &s.sent[1].method[..],
                    &s.sent[1].sig[..]
                ),
                ("GetManagedObjects", "RegisterAgent", "os")
            );
            assert!(s.sent[1].body.windows(15).any(|s| s == b"KeyboardDisplay"));
        });
        reply(1, Some(&returned()));
        mock::STATE.with(|s| {
            assert_eq!(
                (&s.borrow().sent[2].method[..], &s.borrow().sent[2].sig[..]),
                ("RequestDefaultAgent", "o")
            )
        });
        reply(2, Some(&returned()));
        unsafe {
            bt_flush_events();
            bt_flush_events();
        }
        mock::STATE.with(|s| {
            let s = s.borrow();
            assert_eq!(s.events.len(), 1);
            assert!(s.events[0].1.contains("\"agent\":true"));
        });
        owner(c"");
        assert_eq!(bt_available(), 0);
        unsafe {
            bt_flush_events();
        }
        mock::STATE.with(|s| assert!(s.borrow().events[1].1.contains("\"available\":false")));
    }
    #[test]
    fn managed_objects_keep_busy_and_owner_loss_clears_the_same_model() {
        reset();
        let model = bt_model();
        let path = c"/org/bluez/hci0/dev_00_AA_01_01_00_01";
        let device = unsafe { axia_bt_model_device(model, path.as_ptr(), 1) };
        unsafe {
            (*device).busy = 1;
        }
        let mut body = Vec::new();
        let objects = begin_array(&mut body);
        append_string(&mut body, path);
        let interfaces = begin_array(&mut body);
        append_string(&mut body, c"org.bluez.Device1");
        let props = begin_array(&mut body);
        end_array(&mut body, props);
        end_array(&mut body, interfaces);
        end_array(&mut body, objects);
        let mut message = returned();
        message.sig = c"a{oa{sa{sv}}}".as_ptr();
        message.body = body.as_ptr();
        message.body_len = body.len() as u32;
        unsafe {
            got_managed(&message, ptr::null_mut());
        }
        assert_eq!(bt_model(), model);
        let current = unsafe { axia_bt_model_device(model, path.as_ptr(), 0) };
        assert!(!current.is_null());
        assert_eq!(unsafe { (*current).busy }, 1);
        unsafe {
            on_owner(c"org.bluez".as_ptr(), c"".as_ptr());
        }
        assert_eq!(bt_model(), model);
        assert!(unsafe { axia_bt_model_device(model, path.as_ptr(), 0) }.is_null());
    }
    #[test]
    fn event_json_quotes_values_and_registration_failure_does_not_request_default() {
        reset();
        mock::STATE.with(|s| s.borrow_mut().up = true);
        unsafe {
            bt_start(Some(event));
        }
        owner(c":1.1");
        reply(1, None);
        mock::STATE.with(|s| assert_eq!(s.borrow().sent.len(), 2));
        unsafe {
            axia_bt_result(
                c"pair".as_ptr(),
                c"/dev\"x".as_ptr(),
                0,
                c"line\nfailed".as_ptr(),
            );
        }
        mock::STATE.with(|s| {
            let s = s.borrow();
            let result: serde_json::Value = serde_json::from_str(&s.events[0].1).unwrap();
            assert_eq!(result["path"], "/dev\"x");
            assert_eq!(result["error"], "line\nfailed");
            assert_eq!(result["ok"], false);
        });
    }
}
