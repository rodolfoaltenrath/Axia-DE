//! Exercise the production hardware poll ABI with simulated backends.
use std::{
    cell::{Cell, RefCell},
    ffi::{c_char, c_int, c_short, c_void, CStr},
    fs,
    path::PathBuf,
    ptr,
};
#[repr(C)]
#[derive(Clone, Copy)]
struct PollFd {
    fd: c_int,
    events: c_short,
    revents: c_short,
}
#[link(name = "axia_shell", kind = "static")]
extern "C" {
    fn hw_pollfds(p: *mut PollFd, max: c_int) -> c_int;
    fn hw_dispatch(p: *const PollFd, count: c_int);
    fn hw_events();
    fn hw_battery_start(root: *const c_char, now: f64);
    fn bt_start(event: Option<unsafe extern "C" fn(*const c_char, *const c_char)>);
    fn axia_bt_agent_dirty();
}
thread_local! { static CALLS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) }; }
thread_local! { static BUS_UP: Cell<bool> = const { Cell::new(false) }; }
fn call(s: &str) {
    CALLS.with(|c| c.borrow_mut().push(s.into()));
}
#[no_mangle]
extern "C" fn uevent_fd() -> c_int {
    10
}
#[no_mangle]
extern "C" fn uevent_dispatch() -> c_int {
    call("uevent");
    7
}
#[no_mangle]
extern "C" fn notifyd_fd() -> c_int {
    11
}
#[no_mangle]
extern "C" fn notifyd_wants_write() -> c_int {
    1
}
#[no_mangle]
extern "C" fn notifyd_dispatch() {
    call("notify");
}
#[no_mangle]
extern "C" fn notifyd_tick() {
    call("notify tick");
}
#[no_mangle]
extern "C" fn sysbus_fd() -> c_int {
    12
}
#[no_mangle]
extern "C" fn sysbus_wants_write() -> c_int {
    1
}
#[no_mangle]
extern "C" fn sysbus_up() -> c_int {
    BUS_UP.with(|up| up.get() as c_int)
}
#[no_mangle]
extern "C" fn sysbus_dispatch() {
    call("bus");
}
#[no_mangle]
extern "C" fn sysbus_conn() -> *mut c_void {
    ptr::null_mut()
}
#[no_mangle]
extern "C" fn dbus_flush(_: *mut c_void) -> c_int {
    call("flush");
    0
}
#[no_mangle]
extern "C" fn pwguard_fd() -> c_int {
    13
}
#[no_mangle]
extern "C" fn pwguard_wants_write() -> c_int {
    0
}
#[no_mangle]
extern "C" fn pwguard_dispatch() {
    call("guard");
}
#[no_mangle]
extern "C" fn pwguard_tick() {
    call("guard tick");
}
#[no_mangle]
extern "C" fn display_hotplug() {
    call("hotplug");
}
unsafe extern "C" fn bluetooth_event(kind: *const c_char, json: *const c_char) {
    assert_eq!(CStr::from_ptr(kind).to_bytes(), b"bt");
    assert!(!json.is_null());
    call("bluetooth");
}
#[no_mangle]
unsafe extern "C" fn hw_emit(kind: *const c_char, json: *const c_char) {
    assert_eq!(CStr::from_ptr(kind).to_bytes(), b"power");
    assert!(CStr::from_ptr(json)
        .to_bytes()
        .windows(12)
        .any(|s| s == b"\"percent\":69"));
    call("battery");
}
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn main() {
    let temp =
        Scratch(std::env::temp_dir().join(format!("axia-hardware-poll-{}", std::process::id())));
    fs::create_dir(&temp.0).unwrap();
    fs::create_dir(temp.0.join("BAT0")).unwrap();
    for (file, data) in [
        ("type", "Battery\n"),
        ("status", "Discharging\n"),
        ("capacity", "70\n"),
    ] {
        fs::write(temp.0.join("BAT0").join(file), data).unwrap();
    }
    let root = std::ffi::CString::new(temp.0.as_os_str().as_encoded_bytes()).unwrap();
    unsafe {
        // Register the real Rust Bluetooth service while the simulated bus is down.
        // This checks its actual publication instead of interposing a Rust symbol,
        // which release optimization may inline or bind within the static library.
        bt_start(Some(bluetooth_event));
        axia_bt_agent_dirty();
        BUS_UP.with(|up| up.set(true));
        hw_battery_start(root.as_ptr(), 0.);
        fs::write(temp.0.join("BAT0/capacity"), "69\n").unwrap();
        assert_eq!(hw_pollfds(ptr::null_mut(), 4), 0);
        let mut fds = [PollFd {
            fd: -1,
            events: 0,
            revents: 0,
        }; 4];
        assert_eq!(hw_pollfds(fds.as_mut_ptr(), 2), 2);
        assert_eq!((fds[0].fd, fds[0].events), (10, 1));
        assert_eq!((fds[1].fd, fds[1].events), (11, 5));
        assert_eq!(hw_pollfds(fds.as_mut_ptr(), 4), 4);
        assert_eq!((fds[2].fd, fds[2].events), (12, 5));
        assert_eq!((fds[3].fd, fds[3].events), (13, 1));
        for fd in &mut fds {
            fd.revents = 1;
        }
        hw_dispatch(fds.as_ptr(), 4);
        hw_events();
    }
    CALLS.with(|c| {
        assert_eq!(
            &*c.borrow(),
            &[
                "uevent",
                "hotplug",
                "battery",
                "hotplug",
                "notify",
                "bus",
                "guard",
                "bluetooth",
                "notify tick",
                "guard tick",
                "flush"
            ]
        )
    });
    CALLS.with(|c| c.borrow_mut().clear());
    unsafe { hw_events() };
    CALLS.with(|c| assert_eq!(&*c.borrow(), &["notify tick", "guard tick", "flush"]));
    println!("hardware-poll: Rust ABI dispatches combined events and background work");
}
