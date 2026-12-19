//! Power profile service over the compositor's asynchronous system bus.
use crate::{
    dbus_reader::Reader,
    power_transport::{Buffer, Message},
};
use serde_json::json;
use std::{
    cell::RefCell,
    ffi::{c_char, c_int, c_void, CStr, CString},
    io::Read,
    ptr,
};

type Event = unsafe extern "C" fn(*const c_char, *const c_char);
type Signal = unsafe extern "C" fn(*const Message);
type Owner = unsafe extern "C" fn(*const c_char, *const c_char);
type Reply = unsafe extern "C" fn(*const Message, *mut c_void);
const NAMES: [&CStr; 2] = [
    c"org.freedesktop.UPower.PowerProfiles",
    c"net.hadess.PowerProfiles",
];
const PATHS: [&CStr; 2] = [
    c"/org/freedesktop/UPower/PowerProfiles",
    c"/net/hadess/PowerProfiles",
];
extern "C" {
    fn sysbus_up() -> c_int;
    fn sysbus_on_signal(cb: Option<Signal>);
    fn sysbus_add_match(rule: *const c_char);
    fn sysbus_watch_name(name: *const c_char, cb: Option<Owner>);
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
#[derive(Default)]
struct State {
    emit: Option<Event>,
    which: Option<usize>,
    active: String,
    degraded: String,
    profiles: Vec<String>,
    revision: usize,
}
thread_local! { static STATE:RefCell<State>=RefCell::new(State::default()); }
fn valid(p: &[u8]) -> bool {
    matches!(p, b"performance" | b"balanced" | b"power-saver")
}
#[no_mangle]
pub unsafe extern "C" fn ppd_profile_valid(p: *const c_char) -> c_int {
    i32::from(!p.is_null() && valid(CStr::from_ptr(p).to_bytes()))
}
fn cut(bytes: &[u8], max: usize) -> String {
    String::from_utf8_lossy(&bytes[..bytes.len().min(max)]).into_owned()
}
fn governor() -> String {
    let Ok(file) = std::fs::File::open("/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor")
    else {
        return String::new();
    };
    let mut bytes = Vec::new();
    if file.take(31).read_to_end(&mut bytes).is_err() {
        return String::new();
    }
    if let Some(pos) = bytes.iter().position(|b| *b == b'\n') {
        bytes.truncate(pos)
    }
    String::from_utf8_lossy(&bytes).into_owned()
}
fn snapshot() -> String {
    let gov = governor();
    STATE.with(|s| { let s=s.borrow();
        let active=if s.which.is_some(){s.active.as_str()}else{match gov.as_str(){"performance"=>"performance","powersave"=>"power-saver",""=>"",_=>"balanced"}};
        let profiles=if s.which.is_some(){s.profiles.clone()}else if gov.is_empty(){vec![]}else{vec!["power-saver".into(),"balanced".into(),"performance".into()]};
        json!({"daemon":s.which.is_some(),"active":active,"degraded":s.degraded,"governor":gov,"profiles":profiles}).to_string()
    })
}
#[no_mangle]
pub unsafe extern "C" fn ppd_state_json() -> *mut c_char {
    let value = snapshot();
    let n = value.len() + 1;
    let out = libc::malloc(n).cast::<u8>();
    if out.is_null() {
        return ptr::null_mut();
    }
    ptr::copy_nonoverlapping(value.as_ptr(), out, n - 1);
    *out.add(n - 1) = 0;
    out.cast()
}
fn publish(kind: &CStr, value: String) {
    let callback = STATE.with(|s| s.borrow().emit);
    if let (Some(callback), Ok(value)) = (callback, CString::new(value)) {
        unsafe {
            callback(kind.as_ptr(), value.as_ptr());
        }
    }
}
fn changed() {
    publish(c"ppd", snapshot());
}

#[derive(Default)]
struct Props {
    active: Option<String>,
    degraded: Option<String>,
    profiles: Option<Vec<String>>,
}
fn properties(body: &[u8], big: bool) -> Option<Props> {
    let mut r = Reader {
        bytes: body,
        pos: 0,
        big,
    };
    let mut result = Props::default();
    r.each(8, |r| {
        r.align(8)?;
        let key = r.string()?;
        let sig = r.signature()?;
        if key == b"ActiveProfile" && sig == b"s" {
            let value = r.string()?;
            if valid(value) {
                result.active = Some(cut(value, 23));
            }
        } else if key == b"PerformanceDegraded" && sig == b"s" {
            result.degraded = Some(cut(r.string()?, 47));
        } else if key == b"Profiles" && sig == b"aa{sv}" {
            let mut profiles = Vec::new();
            r.each(4, |r| {
                r.each(8, |r| {
                    r.align(8)?;
                    let key = r.string()?;
                    let sig = r.signature()?;
                    if key == b"Profile" && sig == b"s" {
                        let p = r.string()?;
                        if valid(p) && profiles.len() < 3 {
                            profiles.push(cut(p, 23));
                        }
                    } else {
                        r.skip(sig, 0)?;
                    }
                    Some(())
                })
            })?;
            result.profiles = Some(profiles);
        } else {
            r.skip(sig, 0)?;
        }
        Some(())
    })?;
    Some(result)
}
unsafe fn body(m: &Message) -> Option<&[u8]> {
    if m.body.is_null() {
        None
    } else {
        Some(std::slice::from_raw_parts(m.body, m.body_len as usize))
    }
}
unsafe fn is(p: *const c_char, v: &CStr) -> bool {
    !p.is_null() && CStr::from_ptr(p) == v
}
unsafe extern "C" fn got_all(message: *const Message, ctx: *mut c_void) {
    let revision = ctx as usize;
    if revision == 0
        || !STATE.with(|s| {
            let s = s.borrow();
            s.which.is_some() && s.revision == revision
        })
    {
        return;
    }
    if let Some(m) = message
        .as_ref()
        .filter(|m| m.kind == 2 && is(m.sig, c"a{sv}"))
    {
        if let Some(p) = body(m).and_then(|b| properties(b, m.big_endian != 0)) {
            STATE.with(|s| {
                let mut s = s.borrow_mut();
                if let Some(v) = p.active {
                    s.active = v
                }
                if let Some(v) = p.degraded {
                    s.degraded = v
                }
                if let Some(v) = p.profiles {
                    s.profiles = v
                }
            });
        }
    }
    changed();
}
// D-Bus writes little-endian u32 lengths and 4-byte-aligned strings.
#[derive(Default)]
struct Writer(Vec<u8>);
impl Writer {
    fn align4(&mut self) {
        while self.0.len() % 4 != 0 {
            self.0.push(0)
        }
    }
    fn string(&mut self, s: &[u8]) {
        self.align4();
        self.0.extend_from_slice(&(s.len() as u32).to_le_bytes());
        self.0.extend_from_slice(s);
        self.0.push(0)
    }
    fn signature(&mut self, s: &[u8]) {
        self.0.push(s.len() as u8);
        self.0.extend_from_slice(s);
        self.0.push(0)
    }
    fn buf(&mut self) -> Buffer {
        Buffer {
            data: self.0.as_mut_ptr(),
            len: self.0.len(),
            capacity: self.0.len(),
            oom: 0,
        }
    }
}
unsafe fn get_all() {
    let Some((i, revision)) = STATE.with(|s| {
        let mut s = s.borrow_mut();
        let i = s.which?;
        s.revision = s.revision.checked_add(1)?;
        Some((i, s.revision))
    }) else {
        return;
    };
    let mut w = Writer::default();
    w.string(NAMES[i].to_bytes());
    let b = w.buf();
    sysbus_call(
        NAMES[i].as_ptr(),
        PATHS[i].as_ptr(),
        c"org.freedesktop.DBus.Properties".as_ptr(),
        c"GetAll".as_ptr(),
        c"s".as_ptr(),
        &b,
        Some(got_all),
        revision as *mut c_void,
    );
}
unsafe extern "C" fn on_owner(name: *const c_char, owner: *const c_char) {
    if name.is_null() {
        return;
    }
    let i = if CStr::from_ptr(name) == NAMES[0] {
        0
    } else {
        1
    };
    if !owner.is_null() && *owner != 0 {
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            if s.which.is_none_or(|old| i < old) {
                s.which = Some(i)
            }
        });
        get_all();
        return;
    }
    let cleared = STATE.with(|s| {
        let mut s = s.borrow_mut();
        if s.which == Some(i) {
            s.which = None;
            s.revision = s.revision.saturating_add(1);
            s.active.clear();
            s.degraded.clear();
            s.profiles.clear();
            true
        } else {
            false
        }
    });
    if cleared {
        changed()
    }
}
unsafe extern "C" fn on_signal(message: *const Message) {
    let i = STATE.with(|s| s.borrow().which);
    if let (Some(i), Some(m)) = (i, message.as_ref()) {
        if is(m.member, c"PropertiesChanged") && is(m.path, PATHS[i]) {
            get_all()
        }
    }
}
// The hardware startup integration can replace this ABI boundary in release tests.
#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn ppd_start(emit: Option<Event>) {
    STATE.with(|s| s.borrow_mut().emit = emit);
    if sysbus_up() == 0 {
        return;
    }
    sysbus_on_signal(Some(on_signal));
    for i in 0..2 {
        let rule=CString::new(format!("type='signal',interface='org.freedesktop.DBus.Properties',member='PropertiesChanged',path='{}'",PATHS[i].to_string_lossy())).unwrap();
        sysbus_add_match(rule.as_ptr());
        sysbus_watch_name(NAMES[i].as_ptr(), Some(on_owner));
    }
}
unsafe extern "C" fn set_done(message: *const Message, _: *mut c_void) {
    let ok = message.as_ref().is_some_and(|m| m.kind == 2);
    let error = if ok {
        String::new()
    } else if let Some(m) = message.as_ref() {
        if m.error.is_null() {
            "error".into()
        } else {
            CStr::from_ptr(m.error).to_string_lossy().into_owned()
        }
    } else {
        "disconnected".into()
    };
    publish(c"ppd-result", json!({"ok":ok,"error":error}).to_string());
    if ok {
        get_all()
    }
}
#[no_mangle]
pub unsafe extern "C" fn ppd_set(profile: *const c_char) -> c_int {
    if profile.is_null() {
        return -1;
    }
    let profile = CStr::from_ptr(profile);
    if !valid(profile.to_bytes()) {
        return -1;
    }
    let Some(i) = STATE.with(|s| s.borrow().which) else {
        return -1;
    };
    let mut w = Writer::default();
    w.string(NAMES[i].to_bytes());
    w.string(b"ActiveProfile");
    w.signature(b"s");
    w.string(profile.to_bytes());
    let b = w.buf();
    if sysbus_call(
        NAMES[i].as_ptr(),
        PATHS[i].as_ptr(),
        c"org.freedesktop.DBus.Properties".as_ptr(),
        c"Set".as_ptr(),
        c"ssv".as_ptr(),
        &b,
        Some(set_done),
        ptr::null_mut(),
    ) != 0
    {
        0
    } else {
        -1
    }
}
