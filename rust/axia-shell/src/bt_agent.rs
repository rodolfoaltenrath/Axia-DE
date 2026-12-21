//! BlueZ pairing agent. The system-bus transport retains the connection; this module
//! owns the pending call and the policy for answering it on the compositor thread.
use super::bt_model::{axia_bt_agent_request, AgentRequest, Model};
use super::sysbus::Conn;
use crate::power_transport::{Buffer, Message};
use std::cell::RefCell;
use std::ffi::{c_char, c_int, c_void, CStr};
use std::ptr;

#[cfg(not(test))]
extern "C" {
    fn sysbus_conn() -> *mut c_void;
    fn dbus_reply(
        conn: *mut c_void,
        call: *const Message,
        sig: *const c_char,
        body: *const Buffer,
    ) -> u32;
    fn dbus_error(
        conn: *mut Conn,
        call: *const Message,
        name: *const c_char,
        text: *const c_char,
    ) -> u32;
    fn dbus_msg_free(message: *mut Message);
    fn axia_bt_agent_dirty();
    fn axia_bt_agent_release();
    fn axia_bt_agent_publish();
}
#[cfg(test)]
use tests::mock::{
    axia_bt_agent_dirty, axia_bt_agent_publish, axia_bt_agent_release, dbus_error, dbus_msg_free,
    dbus_reply, sysbus_conn,
};

#[repr(C)]
pub struct Snapshot {
    pub(super) id: c_int,
    pub(super) active: c_int,
    pub(super) kind: [c_char; 20],
    pub(super) device: [c_char; 128],
    pub(super) value: [c_char; 20],
}
impl Default for Snapshot {
    fn default() -> Self {
        Self {
            id: 0,
            active: 0,
            kind: [0; 20],
            device: [0; 128],
            value: [0; 20],
        }
    }
}
struct Pending {
    snapshot: Snapshot,
    call: Message,
}
struct Agent {
    pending: Option<Pending>,
    next: c_int,
}
impl Default for Agent {
    fn default() -> Self {
        Self {
            pending: None,
            next: 1,
        }
    }
}
thread_local! { static AGENT: RefCell<Agent> = RefCell::new(Agent::default()); }

unsafe fn empty_reply(call: &Message) {
    dbus_reply(sysbus_conn(), call, ptr::null(), ptr::null());
}
unsafe fn error(call: &Message, name: &CStr, text: &CStr) {
    dbus_error(sysbus_conn().cast(), call, name.as_ptr(), text.as_ptr());
}
unsafe fn free(mut pending: Pending) {
    dbus_msg_free(&mut pending.call);
}
fn display(snapshot: &Snapshot) -> bool {
    // `kind` comes from the fixed NUL-terminated request written by bt_model.
    unsafe {
        CStr::from_ptr(snapshot.kind.as_ptr())
            .to_bytes()
            .starts_with(b"display-")
    }
}

/// The output points to caller-owned storage on the compositor thread.
#[no_mangle]
pub unsafe extern "C" fn axia_bt_agent_snapshot(output: *mut Snapshot) {
    let Some(output) = output.as_mut() else {
        return;
    };
    AGENT.with(|agent| {
        let agent = agent.borrow();
        *output = match &agent.pending {
            Some(p) => Snapshot {
                id: p.snapshot.id,
                active: 1,
                kind: p.snapshot.kind,
                device: p.snapshot.device,
                value: p.snapshot.value,
            },
            None => Snapshot::default(),
        };
    });
}

#[no_mangle]
pub unsafe extern "C" fn axia_bt_agent_drop() {
    let old = AGENT.with(|agent| agent.borrow_mut().pending.take());
    if let Some(old) = old {
        free(old);
    }
    axia_bt_agent_dirty();
}
#[no_mangle]
pub extern "C" fn axia_bt_agent_displaying() -> c_int {
    AGENT.with(|agent| {
        i32::from(
            agent
                .borrow()
                .pending
                .as_ref()
                .is_some_and(|p| display(&p.snapshot)),
        )
    })
}

/// The bus owns the input until raw is transferred to the pending prompt.
#[no_mangle]
pub unsafe extern "C" fn axia_bt_agent_on_call(
    model: *const Model,
    owner: *const c_char,
    message: *mut Message,
) -> c_int {
    let Some(message) = message.as_mut() else {
        return 0;
    };
    let mut request = AgentRequest {
        kind: [0; 20],
        device: [0; 128],
        value: [0; 20],
    };
    match axia_bt_agent_request(model, owner, message, &mut request) {
        0 => return 0,
        1 => error(
            message,
            c"org.freedesktop.DBus.Error.AccessDenied",
            c"not bluetoothd",
        ),
        2 => error(
            message,
            c"org.freedesktop.DBus.Error.UnknownMethod",
            c"unknown method",
        ),
        3 => error(
            message,
            c"org.freedesktop.DBus.Error.InvalidArgs",
            c"device",
        ),
        4 => error(message, c"org.freedesktop.DBus.Error.InvalidArgs", c"args"),
        5 => {
            empty_reply(message);
            axia_bt_agent_release();
        }
        6 => {
            axia_bt_agent_drop();
            empty_reply(message);
        }
        7 => empty_reply(message),
        8 => {
            let old = AGENT.with(|agent| agent.borrow_mut().pending.take());
            if let Some(old) = old {
                error(&old.call, c"org.bluez.Error.Canceled", c"replaced");
                free(old);
            }
            let is_display = CStr::from_ptr(request.kind.as_ptr())
                .to_bytes()
                .starts_with(b"display-");
            if is_display {
                empty_reply(message);
            }
            let mut call = ptr::read(message);
            message.raw = ptr::null_mut();
            if is_display {
                call.flags |= 1;
            } // DBUS_NO_REPLY
            AGENT.with(|agent| {
                let mut agent = agent.borrow_mut();
                let id = agent.next;
                agent.next = agent.next.checked_add(1).unwrap_or(1);
                agent.pending = Some(Pending {
                    snapshot: Snapshot {
                        id,
                        active: 1,
                        kind: request.kind,
                        device: request.device,
                        value: request.value,
                    },
                    call,
                });
            });
            axia_bt_agent_publish();
        }
        _ => return 0,
    }
    1
}

/// Validates the user reply before removing the pending call. Invalid input keeps it open.
#[no_mangle]
pub unsafe extern "C" fn bt_answer(id: c_int, accept: c_int, value: *const c_char) -> c_int {
    enum Answer {
        Display,
        Reject,
        Empty,
        Pin(Vec<u8>),
        Passkey(u32),
    }
    let answer = AGENT.with(|agent| {
        let agent = agent.borrow();
        let p = agent.pending.as_ref().filter(|p| p.snapshot.id == id)?;
        if display(&p.snapshot) {
            return Some(Answer::Display);
        }
        if accept == 0 {
            return Some(Answer::Reject);
        }
        let kind = unsafe { CStr::from_ptr(p.snapshot.kind.as_ptr()).to_bytes() };
        match kind {
            b"pin" => {
                if value.is_null() {
                    return None;
                }
                let pin = unsafe { CStr::from_ptr(value).to_bytes() };
                if pin.is_empty()
                    || pin.len() > 16
                    || !pin
                        .iter()
                        .all(|&c| unsafe { libc::isalnum(c as c_int) != 0 })
                {
                    return None;
                }
                Some(Answer::Pin(pin.to_vec()))
            }
            b"passkey" => {
                if value.is_null() || unsafe { *value } == 0 {
                    return None;
                }
                let mut end = ptr::null_mut();
                let number = unsafe { libc::strtoul(value, &mut end, 10) };
                if end.is_null() || unsafe { *end } != 0 || number > 999999 {
                    return None;
                }
                Some(Answer::Passkey(number as u32))
            }
            _ => Some(Answer::Empty),
        }
    });
    let Some(answer) = answer else { return -1 };
    let Some(pending) = AGENT.with(|agent| agent.borrow_mut().pending.take()) else {
        return -1;
    };
    match answer {
        Answer::Display => {}
        Answer::Reject => error(
            &pending.call,
            c"org.bluez.Error.Rejected",
            c"rejected by the user",
        ),
        Answer::Empty => empty_reply(&pending.call),
        Answer::Pin(pin) => {
            let mut bytes = (pin.len() as u32).to_le_bytes().to_vec();
            bytes.extend_from_slice(&pin);
            bytes.push(0);
            let body = Buffer {
                data: bytes.as_mut_ptr(),
                len: bytes.len(),
                capacity: bytes.len(),
                oom: 0,
            };
            dbus_reply(sysbus_conn(), &pending.call, c"s".as_ptr(), &body);
        }
        Answer::Passkey(key) => {
            let mut bytes = key.to_le_bytes();
            let body = Buffer {
                data: bytes.as_mut_ptr(),
                len: bytes.len(),
                capacity: bytes.len(),
                oom: 0,
            };
            dbus_reply(sysbus_conn(), &pending.call, c"u".as_ptr(), &body);
        }
    }
    free(pending);
    axia_bt_agent_dirty();
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) mod mock {
        use super::*;
        #[derive(Default)]
        pub struct State {
            pub replies: Vec<(String, Vec<u8>, u8)>,
            pub errors: Vec<String>,
            pub frees: usize,
            pub published: usize,
            pub dirty: usize,
            pub released: usize,
        }
        thread_local! { pub static STATE: RefCell<State> = RefCell::new(State::default()); }
        pub unsafe fn sysbus_conn() -> *mut c_void {
            ptr::null_mut()
        }
        pub unsafe fn dbus_reply(
            _: *mut c_void,
            call: *const Message,
            sig: *const c_char,
            body: *const Buffer,
        ) -> u32 {
            let sig = if sig.is_null() {
                String::new()
            } else {
                CStr::from_ptr(sig).to_string_lossy().into_owned()
            };
            let bytes = if body.is_null() {
                vec![]
            } else {
                let b = &*body;
                std::slice::from_raw_parts(b.data, b.len).to_vec()
            };
            STATE.with(|s| s.borrow_mut().replies.push((sig, bytes, (*call).flags)));
            1
        }
        pub unsafe fn dbus_error(
            _: *mut Conn,
            call: *const Message,
            name: *const c_char,
            _: *const c_char,
        ) -> u32 {
            if (*call).flags & 1 == 0 {
                STATE.with(|s| {
                    s.borrow_mut()
                        .errors
                        .push(CStr::from_ptr(name).to_string_lossy().into_owned())
                });
            }
            1
        }
        pub unsafe fn dbus_msg_free(message: *mut Message) {
            assert!(!(*message).raw.is_null());
            (*message).raw = ptr::null_mut();
            STATE.with(|s| s.borrow_mut().frees += 1);
        }
        pub unsafe fn axia_bt_agent_dirty() {
            STATE.with(|s| s.borrow_mut().dirty += 1);
        }
        pub unsafe fn axia_bt_agent_release() {
            STATE.with(|s| s.borrow_mut().released += 1);
        }
        pub unsafe fn axia_bt_agent_publish() {
            // The application may request a snapshot synchronously while publishing.
            let mut snapshot = Snapshot::default();
            axia_bt_agent_snapshot(&mut snapshot);
            assert_eq!(snapshot.active, 1);
            STATE.with(|s| s.borrow_mut().published += 1);
        }
    }
    fn reset() {
        AGENT.with(|a| *a.borrow_mut() = Agent::default());
        mock::STATE.with(|s| *s.borrow_mut() = mock::State::default());
    }
    fn fixture(method: &CStr, signature: &CStr, body: &[u8]) -> Message {
        let mut m: Message = unsafe { std::mem::zeroed() };
        m.path = c"/org/lordos/BluetoothAgent".as_ptr();
        m.iface = c"org.bluez.Agent1".as_ptr();
        m.sender = c":1.7".as_ptr();
        m.member = method.as_ptr();
        m.sig = signature.as_ptr();
        m.body = body.as_ptr();
        m.body_len = body.len() as u32;
        m.raw = 1usize as *mut u8;
        m
    }
    fn path() -> Vec<u8> {
        let path = b"/org/bluez/hci0/dev_00_AA_01_01_00_01";
        let mut body = (path.len() as u32).to_le_bytes().to_vec();
        body.extend_from_slice(path);
        body.push(0);
        body
    }
    fn snapshot() -> Snapshot {
        let mut s = Snapshot::default();
        unsafe { axia_bt_agent_snapshot(&mut s) };
        s
    }
    #[test]
    fn pin_reply_keeps_call_until_valid_and_preserves_wire_encoding() {
        reset();
        let model: Model = unsafe { std::mem::zeroed() };
        let body = path();
        let mut msg = fixture(c"RequestPinCode", c"o", &body);
        assert_eq!(
            unsafe { axia_bt_agent_on_call(&model, c":1.7".as_ptr(), &mut msg) },
            1
        );
        assert!(msg.raw.is_null());
        let id = snapshot().id;
        assert_eq!(unsafe { bt_answer(id + 1, 1, c"1234".as_ptr()) }, -1);
        assert_eq!(unsafe { bt_answer(id, 1, c"12-4".as_ptr()) }, -1);
        assert_eq!(snapshot().active, 1);
        assert_eq!(unsafe { bt_answer(id, 1, c"12AB".as_ptr()) }, 0);
        assert_eq!(snapshot().active, 0);
        mock::STATE.with(|s| {
            let s = s.borrow();
            assert_eq!(
                s.replies,
                [("s".into(), vec![4, 0, 0, 0, b'1', b'2', b'A', b'B', 0], 0)]
            );
            assert_eq!((s.frees, s.published, s.dirty), (1, 1, 1));
        });
    }
    #[test]
    fn replacement_cancel_and_display_release_each_owned_message_once() {
        reset();
        let model: Model = unsafe { std::mem::zeroed() };
        let body = path();
        let mut first = fixture(c"RequestPasskey", c"o", &body);
        let mut second = fixture(c"RequestAuthorization", c"o", &body);
        unsafe {
            axia_bt_agent_on_call(&model, c":1.7".as_ptr(), &mut first);
            axia_bt_agent_on_call(&model, c":1.7".as_ptr(), &mut second);
        }
        let mut cancel = fixture(c"Cancel", c"", &[]);
        unsafe {
            axia_bt_agent_on_call(&model, c":1.7".as_ptr(), &mut cancel);
        }
        assert_eq!(snapshot().active, 0);
        mock::STATE.with(|s| {
            let s = s.borrow();
            assert_eq!(s.errors, ["org.bluez.Error.Canceled"]);
            assert_eq!((s.frees, s.published), (2, 2));
        });
        let mut display_body = path();
        while display_body.len() % 4 != 0 {
            display_body.push(0);
        }
        display_body.extend_from_slice(&123u32.to_le_bytes());
        display_body.extend_from_slice(&0u16.to_le_bytes());
        let mut show = fixture(c"DisplayPasskey", c"ouq", &display_body);
        unsafe {
            axia_bt_agent_on_call(&model, c":1.7".as_ptr(), &mut show);
        }
        assert_eq!(axia_bt_agent_displaying(), 1);
        assert_eq!(unsafe { bt_answer(snapshot().id, 1, ptr::null()) }, 0);
        mock::STATE.with(|s| {
            let s = s.borrow();
            assert_eq!(s.frees, 3);
            assert_eq!(s.replies.len(), 2);
        });
    }
    #[test]
    fn passkey_and_sender_checks_keep_or_finish_the_right_request() {
        reset();
        let model: Model = unsafe { std::mem::zeroed() };
        let body = path();
        let mut bad = fixture(c"RequestPasskey", c"o", &body);
        bad.sender = c":1.8".as_ptr();
        assert_eq!(
            unsafe { axia_bt_agent_on_call(&model, c":1.7".as_ptr(), &mut bad) },
            1
        );
        assert!(!bad.raw.is_null());
        let mut msg = fixture(c"RequestPasskey", c"o", &body);
        unsafe {
            axia_bt_agent_on_call(&model, c":1.7".as_ptr(), &mut msg);
        }
        let id = snapshot().id;
        assert_eq!(unsafe { bt_answer(id, 1, c"1000000".as_ptr()) }, -1);
        assert_eq!(unsafe { bt_answer(id, 1, c"42x".as_ptr()) }, -1);
        assert_eq!(unsafe { bt_answer(id, 1, c"42".as_ptr()) }, 0);
        mock::STATE.with(|s| {
            let s = s.borrow();
            assert_eq!(s.replies[0].0, "u");
            assert_eq!(s.replies[0].1, 42u32.to_le_bytes());
            assert_eq!(s.frees, 1);
        });
    }

    #[test]
    fn rejection_and_release_leave_no_unanswered_owned_call() {
        reset();
        let model: Model = unsafe { std::mem::zeroed() };
        let body = path();
        let mut msg = fixture(c"RequestAuthorization", c"o", &body);
        unsafe {
            axia_bt_agent_on_call(&model, c":1.7".as_ptr(), &mut msg);
        }
        assert_eq!(unsafe { bt_answer(snapshot().id, 0, ptr::null()) }, 0);
        let mut release = fixture(c"Release", c"", &[]);
        unsafe {
            axia_bt_agent_on_call(&model, c":1.7".as_ptr(), &mut release);
        }
        mock::STATE.with(|s| {
            let s = s.borrow();
            assert_eq!(s.errors, ["org.bluez.Error.Rejected"]);
            assert_eq!((s.frees, s.released, s.replies.len()), (1, 1, 1));
        });
        assert_eq!(snapshot().active, 0);
    }
}
