//! Real D-Bus client/coordinator integration using a private dbus-daemon.
use std::{
    cell::RefCell,
    ffi::{c_char, c_int, c_void, CStr},
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    ptr,
    time::{Duration, Instant},
};
#[repr(C)]
struct Msg {
    kind: u8,
    flags: u8,
    be: u8,
    serial: u32,
    reply: u32,
    path: *const c_char,
    iface: *const c_char,
    member: *const c_char,
    error: *const c_char,
    dest: *const c_char,
    sender: *const c_char,
    sig: *const c_char,
    body: *const u8,
    len: u32,
    raw: *mut u8,
    raw_len: usize,
}
#[repr(C)]
struct Buf {
    data: *mut u8,
    len: usize,
    cap: usize,
    oom: c_int,
}
type Reply = unsafe extern "C" fn(*const Msg, *mut c_void);
type Owner = unsafe extern "C" fn(*const c_char, *const c_char);
#[link(name = "axia_shell", kind = "static")]
extern "C" {
    fn sysbus_start() -> c_int;
    fn sysbus_up() -> c_int;
    fn sysbus_fd() -> c_int;
    fn sysbus_dispatch();
    fn sysbus_call(
        dest: *const c_char,
        path: *const c_char,
        iface: *const c_char,
        member: *const c_char,
        sig: *const c_char,
        body: *const Buf,
        reply: Option<Reply>,
        ctx: *mut c_void,
    ) -> u32;
    fn sysbus_watch_name(name: *const c_char, owner: Option<Owner>);
}
thread_local! { static OBS:RefCell<Vec<String>>=const { RefCell::new(Vec::new()) }; }
unsafe extern "C" fn owner(name: *const c_char, unique: *const c_char) {
    let n = CStr::from_ptr(name).to_string_lossy();
    let u = CStr::from_ptr(unique).to_string_lossy();
    OBS.with(|o| o.borrow_mut().push(format!("owner:{n}:{u}")));
}
unsafe extern "C" fn reply(m: *const Msg, _: *mut c_void) {
    assert!(!m.is_null());
    assert_eq!((*m).kind, 2);
    assert_eq!(CStr::from_ptr((*m).sig).to_bytes(), b"as");
    OBS.with(|o| o.borrow_mut().push("list".into()));
}
struct Daemon(Child);
impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn main() {
    let child = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address=1"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("private dbus-daemon");
    let mut daemon = Daemon(child);
    let mut address = String::new();
    BufReader::new(daemon.0.stdout.take().unwrap())
        .read_line(&mut address)
        .expect("daemon address");
    let address = address.trim();
    assert!(address.starts_with("unix:"), "{address}");
    std::env::set_var("DBUS_SYSTEM_BUS_ADDRESS", address);
    unsafe {
        assert_eq!(sysbus_start(), 0);
        assert_eq!(sysbus_up(), 1);
        assert!(sysbus_fd() >= 0);
        sysbus_watch_name(c"org.freedesktop.DBus".as_ptr(), Some(owner));
        assert_ne!(
            sysbus_call(
                c"org.freedesktop.DBus".as_ptr(),
                c"/org/freedesktop/DBus".as_ptr(),
                c"org.freedesktop.DBus".as_ptr(),
                c"ListNames".as_ptr(),
                ptr::null(),
                ptr::null(),
                Some(reply),
                ptr::null_mut()
            ),
            0
        );
        let until = Instant::now() + Duration::from_secs(4);
        while Instant::now() < until && OBS.with(|o| o.borrow().len()) < 2 {
            sysbus_dispatch();
            std::thread::sleep(Duration::from_millis(5));
        }
        OBS.with(|o| {
            let o = o.borrow();
            assert!(o.iter().any(|x| x == "list"), "{o:?}");
            assert!(
                o.iter()
                    .any(|x| x.starts_with("owner:org.freedesktop.DBus:") && !x.ends_with(':')),
                "{o:?}"
            );
        });
        daemon.0.kill().unwrap();
        daemon.0.wait().unwrap();
        let until = Instant::now() + Duration::from_secs(4);
        while Instant::now() < until && sysbus_up() != 0 {
            sysbus_dispatch();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(sysbus_up(), 0);
        OBS.with(|o| {
            assert!(o
                .borrow()
                .iter()
                .any(|s| s == "owner:org.freedesktop.DBus:"))
        });
    }
    println!("sysbus-live: private D-Bus replies, name ownership and disconnect passed");
}
