//! Run the production notification server on a private bus for firewall tests.
use std::{
    ffi::{c_char, c_int, c_short, c_void, CStr, CString},
    io::{self, Write},
    os::unix::ffi::OsStrExt,
    time::{Duration, Instant},
};

#[repr(C)]
struct PollFd {
    fd: c_int,
    events: c_short,
    revents: c_short,
}

#[link(name = "axia_codecs", kind = "static")]
extern "C" {
    fn fw_store_new() -> *mut c_void;
    fn fw_load(store: *mut c_void, path: *const c_char, err: *mut c_char, len: usize) -> c_int;
    fn restrict_set_store(store: *const c_void);
    fn notifyd_start(event: unsafe extern "C" fn(*const c_char, *const c_char)) -> c_int;
    fn notifyd_fd() -> c_int;
    fn notifyd_wants_write() -> c_int;
    fn notifyd_dispatch();
    fn notifyd_tick();
}
extern "C" {
    fn poll(fds: *mut PollFd, n: usize, timeout: c_int) -> c_int;
}

// The firewall store can request revocation, but this test tool has no app broker.
#[no_mangle]
extern "C" fn brokersrv_revoke(_: *const c_char, _: *const c_char) {}

unsafe extern "C" fn on_event(kind: *const c_char, json: *const c_char) {
    if kind.is_null() || json.is_null() {
        return;
    }
    let mut out = io::stdout().lock();
    let _ = writeln!(
        out,
        "{} {}",
        CStr::from_ptr(kind).to_string_lossy(),
        CStr::from_ptr(json).to_string_lossy()
    );
    let _ = out.flush();
}

fn main() {
    let seconds = std::env::args()
        .nth(1)
        .map_or(10, |s| s.parse::<u64>().unwrap_or(0));
    let home = std::env::var_os("HOME").unwrap_or_else(|| "/nonexistent".into());
    let path = std::path::Path::new(&home).join(".config/axia/firewall.json");
    let path_c = CString::new(path.as_os_str().as_bytes()).expect("firewall path contains NUL");
    let mut error = [0 as c_char; 200];
    unsafe {
        let store = fw_store_new();
        if store.is_null() || fw_load(store, path_c.as_ptr(), error.as_mut_ptr(), error.len()) < 0 {
            eprintln!(
                "notifyd-cli: {}: {} (no restrictions)",
                path.display(),
                CStr::from_ptr(error.as_ptr()).to_string_lossy()
            );
        }
        restrict_set_store(store);
        if notifyd_start(on_event) != 0 {
            eprintln!("notifyd-cli: could not own the name");
            std::process::exit(1);
        }
        println!("ready");
        let _ = io::stdout().flush();
        let started = Instant::now();
        let limit = Duration::from_secs(seconds);
        while started.elapsed() < limit {
            let mut fd = PollFd {
                fd: notifyd_fd(),
                events: 1 | if notifyd_wants_write() != 0 { 4 } else { 0 },
                revents: 0,
            };
            if fd.fd < 0 {
                std::process::exit(1);
            }
            let timeout = limit.saturating_sub(started.elapsed()).as_millis().min(200) as c_int;
            if poll(&mut fd, 1, timeout) > 0 {
                notifyd_dispatch();
            }
            notifyd_tick();
        }
    }
}
