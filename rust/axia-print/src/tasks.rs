//! The requests of `lord.print`, each in its own thread: the compositor never waits. `task()`
//! returns an id at once and the result reaches JS with `poll()` as `[{id, kind, ok, data}]`.
use crate::{cups, discover, escl, jnum, jstr, Fail, Reply};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

const MAX_RUNNING: i32 = 8;

struct State {
    /// Results stay typed until a compatibility client requests JSON.
    events: Vec<Value>,
    native: HashMap<i32, NativeResult>,
    next_id: i32,
    running: i32,
}

enum NativeResult { Waiting, Abandoned, Done(Value) }
static STATE: std::sync::LazyLock<Mutex<State>> = std::sync::LazyLock::new(|| Mutex::new(State { events: Vec::new(), native: HashMap::new(), next_id: 1, running: 0 }));

struct Wake(OwnedFd);
impl Wake {
    fn new() -> Option<Self> {
        let fd = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
        (fd >= 0).then(|| Self(unsafe { OwnedFd::from_raw_fd(fd) }))
    }
    fn fd(&self) -> i32 { self.0.as_raw_fd() }
    fn signal(&self) {
        let value = 1u64;
        loop {
            let rc = unsafe { libc::write(self.fd(), (&value as *const u64).cast(), 8) };
            if rc >= 0 || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted { break; }
        }
    }
    fn clear(&self) {
        let mut value = 0u64;
        loop {
            let rc = unsafe { libc::read(self.fd(), (&mut value as *mut u64).cast(), 8) };
            if rc >= 0 || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted { break; }
        }
    }
}
static WAKE: OnceLock<Option<Wake>> = OnceLock::new();
static RECONCILED: OnceLock<()> = OnceLock::new();

/// The descriptor is initialized lazily. A completion that predates initialization is
/// reconciled under the same lock used by the producer and the drain.
pub fn ready_fd() -> i32 {
    let Some(wake) = WAKE.get_or_init(Wake::new).as_ref() else { return -1 };
    RECONCILED.get_or_init(|| { let s=state(); if !s.events.is_empty() || s.native.values().any(|v|matches!(v,NativeResult::Done(_))) { wake.signal(); } });
    wake.fd()
}
/// Acknowledge before invoking the session; `poll` clears again while draining.
pub fn ready_clear() {
    let _guard = state();
    if let Some(Some(wake)) = WAKE.get() { wake.clear(); }
}

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The PDF to print: its descriptor (the task closes it) and its length.
pub struct DocFd {
    pub fd: OwnedFd,
    pub len: usize,
}

/// Starts a request: kind = printers | jobs | cancel | submit | add | remove | default | discover |
/// scancaps | scan; `json` = its arguments. The id (> 0), or `None` if there are too many running
/// or the thread did not start.
pub fn task(kind: &str, json: Option<Vec<u8>>, doc: Option<DocFd>) -> Option<i32> {
    start(kind,json,doc,false)
}

/// Start a request whose completion belongs to a native view, never `poll()`.
pub fn native_task(kind: &str, json: Option<Vec<u8>>, doc: Option<DocFd>) -> Option<i32> {
    ready_fd();
    start(kind,json,doc,true)
}

fn start(kind: &str, json: Option<Vec<u8>>, doc: Option<DocFd>, native:bool) -> Option<i32> {
    let work_kind=kind.to_string();
    start_work(kind,native,move || run(&work_kind,json.as_deref(),doc.as_ref(),&cups::socket_path()))
}

/// Run native dialog I/O on the bounded print worker and deliver only to its owner.
pub fn native_work<F>(kind:&str,work:F)->Option<i32> where F:FnOnce()->Reply+Send+'static {
    ready_fd();
    start_work(kind,true,work)
}

fn start_work<F>(kind:&str,native:bool,work:F)->Option<i32> where F:FnOnce()->Reply+Send+'static {
    if kind.len() >= 16 {
        return None;
    }
    let id = {
        let mut s = state();
        if s.running >= MAX_RUNNING {
            return None;
        }
        s.running += 1;
        let id = s.next_id;
        s.next_id += 1;
        if native { s.native.insert(id,NativeResult::Waiting); }
        id
    };
    let kind = kind.to_string();
    // the thread takes no signals: they are for the compositor's own threads
    let (mut all, mut old): (libc::sigset_t, libc::sigset_t) = unsafe { (std::mem::zeroed(), std::mem::zeroed()) };
    // SAFETY: plain libc calls on local sigsets.
    unsafe {
        libc::sigfillset(&mut all);
        libc::pthread_sigmask(libc::SIG_BLOCK, &all, &mut old);
    }
    let spawned = std::thread::Builder::new().name("print".into()).stack_size(1 << 20).spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
        let (ok, data) = match result {
            Ok(Ok(v)) => (true, v),
            Ok(Err(f)) => (false, f.0),
            Err(_) => (false, Fail::new("internal", "").0),
        };
        finish(id, &kind, ok, &data);
    });
    // SAFETY: restores the mask saved above.
    unsafe { libc::pthread_sigmask(libc::SIG_SETMASK, &old, std::ptr::null_mut()) };
    if spawned.is_err() {
        let mut s=state(); s.running -= 1; s.native.remove(&id);
        return None;
    }
    Some(id)
}

fn finish(id: i32, kind: &str, ok: bool, data: &Value) {
    let ev = json!({ "id": id, "kind": kind, "ok": ok, "data": data });
    let mut s = state();
    match s.native.get(&id) {
        Some(NativeResult::Waiting) => { s.native.insert(id,NativeResult::Done(ev)); }
        Some(NativeResult::Abandoned) => { s.native.remove(&id); }
        Some(NativeResult::Done(_)) => unreachable!("print task finishes once"),
        None => s.events.push(ev),
    }
    s.running -= 1;
    if let Some(Some(wake)) = WAKE.get() { wake.signal(); }
}

pub fn native_ready(id:i32)->bool { matches!(state().native.get(&id),Some(NativeResult::Done(_))) }
pub fn native_take(id:i32)->Option<Value> {
    let mut s=state();
    if !matches!(s.native.get(&id),Some(NativeResult::Done(_))) {return None;}
    match s.native.remove(&id) {Some(NativeResult::Done(value))=>Some(value),_=>None}
}
pub fn native_abandon(id:i32) {
    let mut s=state();
    match s.native.get(&id) {
        Some(NativeResult::Waiting) => {s.native.insert(id,NativeResult::Abandoned);}
        Some(NativeResult::Done(_)) => {s.native.remove(&id);}
        _=>{}
    }
}
/// Poll only if eventfd could not be created, so native completions cannot stall.
pub fn native_fallback()->Option<f64> {
    (ready_fd()<0 && state().native.values().any(|v|matches!(v,NativeResult::Waiting))).then_some(80.)
}

/// `[{id, kind, ok, data}]` with what finished since the last call, or `None`.
pub fn poll() -> Option<String> {
    let mut s = state();
    if let Some(Some(wake)) = WAKE.get() { wake.clear(); }
    if s.events.is_empty() {
        return None;
    }
    let out = serde_json::to_string(&s.events).expect("print results are JSON values");
    s.events.clear();
    Some(out)
}

/// How many are running.
pub fn pending() -> i32 {
    state().running
}

/// ~/.cache/axia/scan: where scans stay until they're saved.
fn scan_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    let home = PathBuf::from(home);
    if !home.is_absolute() {
        return None;
    }
    let mut p = home;
    for part in [".cache", "axia", "scan"] {
        p.push(part);
        match std::fs::DirBuilder::new().mode_0700().create(&p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return None,
        }
    }
    Some(p)
}

trait Mode0700 {
    fn mode_0700(&mut self) -> &mut Self;
}
impl Mode0700 for std::fs::DirBuilder {
    fn mode_0700(&mut self) -> &mut Self {
        std::os::unix::fs::DirBuilderExt::mode(self, 0o700)
    }
}

fn run(kind: &str, json: Option<&[u8]>, doc: Option<&DocFd>, socket: &str) -> Reply {
    let a: Value = match json.filter(|j| !j.is_empty()) {
        Some(j) => serde_json::from_slice(j).map_err(|_| Fail(json!({ "error": "bad-request" })))?,
        None => Value::Null,
    };
    let addr = jstr(&a, "addr").unwrap_or("");
    let port = jnum(&a, "port", 80.0) as i32;
    let rs = jstr(&a, "rs").unwrap_or("eSCL");
    match kind {
        "printers" => cups::printers(socket),
        "jobs" => cups::jobs(socket),
        "cancel" => cups::cancel(socket, jnum(&a, "job", 0.0) as i32),
        "submit" => {
            let doc = doc.map(|d| cups::Doc { fd: &d.fd, len: d.len });
            cups::submit(socket, jstr(&a, "printer"), doc.as_ref(), a.get("options").unwrap_or(&Value::Null))
        }
        "add" => cups::add(socket, jstr(&a, "name"), jstr(&a, "uri"), jstr(&a, "info"), jstr(&a, "location")),
        "remove" => cups::remove(socket, jstr(&a, "name")),
        "default" => cups::set_default(socket, jstr(&a, "name")),
        "discover" => Ok(discover::discover()),
        "scancaps" => escl::caps(addr, port, rs),
        "scan" => {
            let Some(dir) = scan_dir() else { return Err(Fail(json!({ "error": "write" }))) };
            escl::scan(addr, port, rs, a.get("settings").unwrap_or(&Value::Null), &dir)
        }
        _ => Err(Fail(json!({ "error": "unknown" }))),
    }
}

/// Runs one request in the calling thread (the tests of the operations use it too).
pub fn run_now(kind: &str, json: Option<&[u8]>, doc: Option<&DocFd>) -> Reply {
    run(kind, json, doc, &cups::socket_path())
}
