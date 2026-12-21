//! Asynchronous BlueZ actions and their completion handling.
use super::bt_model::{axia_bt_model_device, bt_path_valid, Device, Model};
use crate::{
    dbus_reader::Reader,
    power_transport::{Buffer, Message},
};
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::ptr;

type Reply = unsafe extern "C" fn(*const Message, *mut c_void);
#[cfg(not(test))]
extern "C" {
    fn bt_model() -> *mut Model;
    fn bt_available() -> c_int;
    fn axia_bt_agent_dirty();
    fn axia_bt_agent_displaying() -> c_int;
    fn axia_bt_agent_drop();
    fn axia_bt_result(op: *const c_char, path: *const c_char, ok: c_int, error: *const c_char);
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
}
#[cfg(test)]
use tests::mock::{
    axia_bt_agent_dirty, axia_bt_agent_displaying, axia_bt_agent_drop, axia_bt_result,
    bt_available, bt_model, sysbus_call,
};

struct Op {
    name: &'static CStr,
    path: CString,
}

/// D-Bus body writer: the encoded body always begins on an eight-byte boundary.
#[derive(Default)]
struct Body(Vec<u8>);
impl Body {
    fn align(&mut self, n: usize) {
        while self.0.len() % n != 0 {
            self.0.push(0);
        }
    }
    fn string(&mut self, value: &CStr) {
        self.align(4);
        self.0
            .extend_from_slice(&(value.to_bytes().len() as u32).to_le_bytes());
        self.0.extend_from_slice(value.to_bytes_with_nul());
    }
    fn boolean_variant(&mut self, value: bool) {
        self.0.extend_from_slice(&[1, b'b', 0]);
        self.align(4);
        self.0.extend_from_slice(&u32::from(value).to_le_bytes());
    }
    fn buffer(&mut self) -> Buffer {
        Buffer {
            data: self.0.as_mut_ptr(),
            len: self.0.len(),
            capacity: self.0.len(),
            oom: 0,
        }
    }
}

unsafe fn call(
    path: &CStr,
    iface: &CStr,
    member: &CStr,
    signature: Option<&CStr>,
    mut body: Option<&mut Body>,
    reply: Option<Reply>,
    context: *mut c_void,
) -> bool {
    let buf = body.as_mut().map(|b| b.buffer());
    sysbus_call(
        c"org.bluez".as_ptr(),
        path.as_ptr(),
        iface.as_ptr(),
        member.as_ptr(),
        signature.map_or(ptr::null(), CStr::as_ptr),
        buf.as_ref().map_or(ptr::null(), |b| b),
        reply,
        context,
    ) != 0
}
unsafe fn start(
    name: &'static CStr,
    path: &CStr,
    iface: &CStr,
    member: &CStr,
    signature: Option<&CStr>,
    body: Option<&mut Body>,
) -> bool {
    let op = Box::new(Op {
        name,
        path: path.to_owned(),
    });
    let context = Box::into_raw(op).cast();
    if call(path, iface, member, signature, body, Some(done), context) {
        true
    } else {
        drop(Box::from_raw(context.cast::<Op>()));
        false
    }
}
unsafe fn device(path: *const c_char) -> *mut Device {
    if bt_available() == 0
        || path.is_null()
        || bt_path_valid(path) == 0
        || !CStr::from_ptr(path)
            .to_bytes()
            .windows(5)
            .any(|s| s == b"/dev_")
    {
        return ptr::null_mut();
    }
    axia_bt_model_device(bt_model(), path, 0)
}
unsafe fn adapter() -> Option<(*const c_char, bool)> {
    if bt_available() == 0 {
        return None;
    }
    let model = bt_model().as_ref()?;
    (model.nadapters > 0).then(|| {
        (
            model.adapters[0].path.as_ptr(),
            model.adapters[0].powered != 0,
        )
    })
}
unsafe fn prop_bool(iface: &CStr, prop: &CStr, value: bool) -> Body {
    let mut body = Body::default();
    body.string(iface);
    body.string(prop);
    body.boolean_variant(value);
    body
}
unsafe fn err_name(message: *const Message) -> Option<CString> {
    let Some(message) = message.as_ref() else {
        return Some(c"org.freedesktop.DBus.Error.Disconnected".to_owned());
    };
    if message.kind != 3 || message.error.is_null() {
        return None;
    }
    let mut name = CStr::from_ptr(message.error).to_bytes().to_vec();
    if !message.sig.is_null() && CStr::from_ptr(message.sig) == c"s" && !message.body.is_null() {
        let bytes = std::slice::from_raw_parts(message.body, message.body_len as usize);
        let mut reader = Reader {
            bytes,
            pos: 0,
            big: message.big_endian != 0,
        };
        if let Some(text) = reader.string().filter(|s| !s.is_empty()) {
            name.extend_from_slice(b": ");
            name.extend_from_slice(text);
            name.truncate(255);
        }
    }
    CString::new(name).ok()
}
unsafe extern "C" fn done(message: *const Message, context: *mut c_void) {
    if context.is_null() {
        return;
    }
    let op = Box::from_raw(context.cast::<Op>());
    let err = err_name(message);
    if op.name == c"pair" && axia_bt_agent_displaying() != 0 {
        axia_bt_agent_drop();
    }
    let d = if op.path.to_bytes().is_empty() {
        ptr::null_mut()
    } else {
        axia_bt_model_device(bt_model(), op.path.as_ptr(), 0)
    };
    if op.name == c"pair" && err.is_none() && !d.is_null() {
        let mut body = prop_bool(c"org.bluez.Device1", c"Trusted", true);
        call(
            &op.path,
            c"org.freedesktop.DBus.Properties",
            c"Set",
            Some(c"ssv"),
            Some(&mut body),
            None,
            ptr::null_mut(),
        );
        if start(
            c"connect",
            &op.path,
            c"org.bluez.Device1",
            c"Connect",
            None,
            None,
        ) {
            axia_bt_result(op.name.as_ptr(), op.path.as_ptr(), 1, ptr::null());
            axia_bt_agent_dirty();
            return;
        }
    }
    if let Some(d) = d.as_mut() {
        d.busy = 0;
    }
    axia_bt_result(
        op.name.as_ptr(),
        op.path.as_ptr(),
        i32::from(err.is_none()),
        err.as_ref().map_or(ptr::null(), |s| s.as_ptr()),
    );
    axia_bt_agent_dirty();
}

#[no_mangle]
pub unsafe extern "C" fn bt_power(on: c_int) -> c_int {
    let Some((path, _)) = adapter() else {
        return -1;
    };
    let path = CStr::from_ptr(path);
    let mut body = prop_bool(c"org.bluez.Adapter1", c"Powered", on != 0);
    // Power events use an empty path, although the D-Bus call addresses the adapter.
    let op = Box::new(Op {
        name: c"power",
        path: c"".to_owned(),
    });
    let context = Box::into_raw(op).cast();
    if call(
        path,
        c"org.freedesktop.DBus.Properties",
        c"Set",
        Some(c"ssv"),
        Some(&mut body),
        Some(done),
        context,
    ) {
        0
    } else {
        drop(Box::from_raw(context.cast::<Op>()));
        -1
    }
}
#[no_mangle]
pub unsafe extern "C" fn bt_discover(on: c_int) -> c_int {
    let Some((path, powered)) = adapter() else {
        return -1;
    };
    if on != 0 && !powered {
        return -1;
    }
    let op = Box::new(Op {
        name: if on != 0 { c"discover" } else { c"stop" },
        path: c"".to_owned(),
    });
    let context = Box::into_raw(op).cast();
    if call(
        CStr::from_ptr(path),
        c"org.bluez.Adapter1",
        if on != 0 {
            c"StartDiscovery"
        } else {
            c"StopDiscovery"
        },
        None,
        None,
        Some(done),
        context,
    ) {
        0
    } else {
        drop(Box::from_raw(context.cast::<Op>()));
        -1
    }
}
unsafe fn device_action(
    path: *const c_char,
    name: &'static CStr,
    member: &CStr,
    busy: bool,
) -> c_int {
    let Some(d) = device(path).as_mut() else {
        return -1;
    };
    if !start(
        name,
        CStr::from_ptr(d.path.as_ptr()),
        c"org.bluez.Device1",
        member,
        None,
        None,
    ) {
        return -1;
    }
    if busy {
        d.busy = 1;
        axia_bt_agent_dirty();
    }
    0
}
#[no_mangle]
pub unsafe extern "C" fn bt_pair(path: *const c_char) -> c_int {
    device_action(path, c"pair", c"Pair", true)
}
#[no_mangle]
pub unsafe extern "C" fn bt_connect(path: *const c_char) -> c_int {
    device_action(path, c"connect", c"Connect", true)
}
#[no_mangle]
pub unsafe extern "C" fn bt_disconnect(path: *const c_char) -> c_int {
    device_action(path, c"disconnect", c"Disconnect", false)
}
#[no_mangle]
pub unsafe extern "C" fn bt_forget(path: *const c_char) -> c_int {
    let Some(d) = device(path).as_ref() else {
        return -1;
    };
    let adapter = CStr::from_ptr(d.adapter.as_ptr());
    if adapter.to_bytes().is_empty() {
        return -1;
    }
    let path = CStr::from_ptr(d.path.as_ptr());
    let mut body = Body::default();
    body.string(path);
    // Result identifies the device, while the method is sent to its adapter.
    let op = Box::new(Op {
        name: c"forget",
        path: path.to_owned(),
    });
    let context = Box::into_raw(op).cast();
    if call(
        adapter,
        c"org.bluez.Adapter1",
        c"RemoveDevice",
        Some(c"o"),
        Some(&mut body),
        Some(done),
        context,
    ) {
        0
    } else {
        drop(Box::from_raw(context.cast::<Op>()));
        -1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    pub(super) mod mock {
        use super::*;
        pub struct Call {
            pub path: String,
            pub iface: String,
            pub method: String,
            pub sig: String,
            pub body: Vec<u8>,
            pub callback: Option<Reply>,
            pub context: *mut c_void,
        }
        pub struct State {
            pub model: Box<Model>,
            pub available: bool,
            pub calls: Vec<Call>,
            pub events: Vec<(String, String, bool, String)>,
            pub fail: bool,
            pub dirty: usize,
            pub display: bool,
            pub dropped: usize,
        }
        impl Default for State {
            fn default() -> Self {
                Self {
                    model: Box::new(unsafe { std::mem::zeroed() }),
                    available: false,
                    calls: vec![],
                    events: vec![],
                    fail: false,
                    dirty: 0,
                    display: false,
                    dropped: 0,
                }
            }
        }
        thread_local! { pub static STATE: RefCell<State> = RefCell::new(State::default()); }
        pub unsafe fn bt_model() -> *mut Model {
            STATE.with(|s| &mut *s.borrow_mut().model as *mut Model)
        }
        pub unsafe fn bt_available() -> c_int {
            STATE.with(|s| i32::from(s.borrow().available))
        }
        pub unsafe fn axia_bt_agent_dirty() {
            STATE.with(|s| s.borrow_mut().dirty += 1);
        }
        pub unsafe fn axia_bt_agent_displaying() -> c_int {
            STATE.with(|s| i32::from(s.borrow().display))
        }
        pub unsafe fn axia_bt_agent_drop() {
            STATE.with(|s| {
                let mut s = s.borrow_mut();
                s.display = false;
                s.dropped += 1;
            });
        }
        pub unsafe fn axia_bt_result(
            op: *const c_char,
            path: *const c_char,
            ok: c_int,
            error: *const c_char,
        ) {
            let read = |s: *const c_char| {
                if s.is_null() {
                    String::new()
                } else {
                    CStr::from_ptr(s).to_string_lossy().into_owned()
                }
            };
            STATE.with(|s| {
                s.borrow_mut()
                    .events
                    .push((read(op), read(path), ok != 0, read(error)))
            });
        }
        pub unsafe fn sysbus_call(
            dest: *const c_char,
            path: *const c_char,
            iface: *const c_char,
            member: *const c_char,
            sig: *const c_char,
            body: *const Buffer,
            reply: Option<Reply>,
            context: *mut c_void,
        ) -> u32 {
            assert_eq!(CStr::from_ptr(dest), c"org.bluez");
            let read = |s: *const c_char| {
                if s.is_null() {
                    String::new()
                } else {
                    CStr::from_ptr(s).to_string_lossy().into_owned()
                }
            };
            STATE.with(|state| {
                let mut state = state.borrow_mut();
                if state.fail {
                    return 0;
                }
                let bytes = if body.is_null() {
                    vec![]
                } else {
                    let b = &*body;
                    std::slice::from_raw_parts(b.data, b.len).to_vec()
                };
                state.calls.push(Call {
                    path: read(path),
                    iface: read(iface),
                    method: read(member),
                    sig: read(sig),
                    body: bytes,
                    callback: reply,
                    context,
                });
                state.calls.len() as u32
            })
        }
    }
    const PATH: &CStr = c"/org/bluez/hci0/dev_00_AA_01_01_00_01";
    fn setup() {
        mock::STATE.with(|s| *s.borrow_mut() = mock::State::default());
        mock::STATE.with(|s| s.borrow_mut().available = true);
        let model = unsafe { mock::bt_model() };
        unsafe {
            let a = super::super::bt_model::axia_bt_model_adapter(
                model,
                c"/org/bluez/hci0".as_ptr(),
                1,
            );
            (*a).powered = 1;
            let d = axia_bt_model_device(model, PATH.as_ptr(), 1);
            for (out, byte) in (*d)
                .adapter
                .iter_mut()
                .zip(c"/org/bluez/hci0".to_bytes_with_nul())
            {
                *out = *byte as c_char;
            }
        }
    }
    fn complete(index: usize, msg: Option<&Message>) {
        let (callback, context) = mock::STATE.with(|s| {
            let mut s = s.borrow_mut();
            let call = &mut s.calls[index];
            (call.callback.take().unwrap(), call.context)
        });
        unsafe {
            callback(msg.map_or(ptr::null(), |m| m), context);
        }
    }
    fn returned() -> Message {
        let mut m: Message = unsafe { std::mem::zeroed() };
        m.kind = 2;
        m
    }
    #[test]
    fn pairing_trusts_then_connects_and_releases_busy_only_on_completion() {
        setup();
        mock::STATE.with(|s| s.borrow_mut().display = true);
        assert_eq!(unsafe { bt_pair(PATH.as_ptr()) }, 0);
        let d = unsafe { device(PATH.as_ptr()) };
        assert_eq!(unsafe { (*d).busy }, 1);
        mock::STATE.with(|s| assert_eq!(s.borrow().calls[0].method, "Pair"));
        complete(0, Some(&returned()));
        mock::STATE.with(|s| {
            let s = s.borrow();
            assert_eq!(s.calls.len(), 3);
            assert_eq!(
                (
                    &s.calls[1].iface[..],
                    &s.calls[1].method[..],
                    &s.calls[1].sig[..]
                ),
                ("org.freedesktop.DBus.Properties", "Set", "ssv")
            );
            assert_eq!(&s.calls[1].body[s.calls[1].body.len() - 4..], &[1, 0, 0, 0]);
            assert_eq!(s.calls[2].method, "Connect");
            assert_eq!(
                s.events[0],
                (
                    "pair".into(),
                    PATH.to_string_lossy().into_owned(),
                    true,
                    "".into()
                )
            );
            assert_eq!(s.dropped, 1);
        });
        assert_eq!(unsafe { (*d).busy }, 1);
        complete(2, Some(&returned()));
        assert_eq!(unsafe { (*d).busy }, 0);
        mock::STATE.with(|s| assert_eq!(s.borrow().events[1].0, "connect"));
    }
    #[test]
    fn errors_disconnects_and_failed_queue_preserve_state() {
        setup();
        mock::STATE.with(|s| s.borrow_mut().fail = true);
        assert_eq!(unsafe { bt_connect(PATH.as_ptr()) }, -1);
        assert_eq!(unsafe { (*device(PATH.as_ptr())).busy }, 0);
        mock::STATE.with(|s| s.borrow_mut().fail = false);
        assert_eq!(unsafe { bt_connect(PATH.as_ptr()) }, 0);
        let text = b"unavailable";
        let mut body = (text.len() as u32).to_be_bytes().to_vec();
        body.extend_from_slice(text);
        body.push(0);
        let mut error: Message = unsafe { std::mem::zeroed() };
        error.kind = 3;
        error.error = c"org.bluez.Error.Failed".as_ptr();
        error.sig = c"s".as_ptr();
        error.big_endian = 1;
        error.body = body.as_ptr();
        error.body_len = body.len() as u32;
        complete(0, Some(&error));
        mock::STATE.with(|s| {
            let s = s.borrow();
            assert_eq!(s.events[0].3, "org.bluez.Error.Failed: unavailable");
            assert!(!s.events[0].2);
        });
        assert_eq!(unsafe { (*device(PATH.as_ptr())).busy }, 0);
        assert_eq!(unsafe { bt_disconnect(PATH.as_ptr()) }, 0);
        complete(1, None);
        mock::STATE.with(|s| {
            assert_eq!(
                s.borrow().events[1].3,
                "org.freedesktop.DBus.Error.Disconnected"
            )
        });
    }
    #[test]
    fn adapter_and_forget_calls_encode_targets_and_require_known_devices() {
        setup();
        assert_eq!(unsafe { bt_power(1) }, 0);
        assert_eq!(unsafe { bt_discover(1) }, 0);
        assert_eq!(unsafe { bt_forget(PATH.as_ptr()) }, 0);
        mock::STATE.with(|s| {
            let s = s.borrow();
            assert_eq!(s.calls[0].path, "/org/bluez/hci0");
            assert_eq!(s.calls[0].sig, "ssv");
            assert_eq!(s.calls[1].method, "StartDiscovery");
            assert_eq!(
                (
                    &s.calls[2].path[..],
                    &s.calls[2].method[..],
                    &s.calls[2].sig[..]
                ),
                ("/org/bluez/hci0", "RemoveDevice", "o")
            );
        });
        for index in 0..3 {
            complete(index, Some(&returned()));
        }
        assert_eq!(
            unsafe { bt_forget(c"/org/bluez/hci0/dev_00_00_00_00_00_00".as_ptr()) },
            -1
        );
        mock::STATE.with(|s| s.borrow_mut().available = false);
        assert_eq!(unsafe { bt_power(1) }, -1);
    }
}
