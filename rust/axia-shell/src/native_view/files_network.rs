//! Await the shared LAN discovery service without a JavaScript polling timer.
//! The discovery backend is still C; its completion wakes the Rust-owned views.
use serde_json::{json, Value};
use std::{sync::{atomic::{AtomicU64, Ordering}, OnceLock}, time::{Duration, Instant}};

struct Wake(i32);
impl Wake {
    fn new() -> Self { Self(unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) }) }
    fn signal(&self) {
        if self.0 < 0 { return; }
        let value = 1u64;
        loop {
            if unsafe { libc::write(self.0, (&value as *const u64).cast(), 8) } >= 0 || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted { break; }
        }
    }
    fn ack(&self) {
        if self.0 < 0 { return; }
        let mut value = 0u64;
        loop {
            if unsafe { libc::read(self.0, (&mut value as *mut u64).cast(), 8) } >= 0 || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted { break; }
        }
    }
}
impl Drop for Wake { fn drop(&mut self) { if self.0 >= 0 { unsafe { libc::close(self.0); } } } }
static WAKE: OnceLock<Wake> = OnceLock::new();
static REVISION: AtomicU64 = AtomicU64::new(0);
pub(super) fn fd() -> i32 { WAKE.get().map_or(-1, |wake| wake.0) }
pub(super) fn ack() { if let Some(wake) = WAKE.get() { wake.ack(); } }
/// Called by the discovery worker only after publishing its final state.
#[no_mangle]
pub extern "C" fn axia_files_network_notify() {
    REVISION.fetch_add(1, Ordering::Release);
    if let Some(wake) = WAKE.get() { wake.signal(); }
}

pub(super) trait Backend {
    fn start(&mut self);
    fn snapshot(&mut self) -> Value;
    fn revision(&self) -> u64;
    fn wake_available(&self) -> bool;
}
struct System;
impl Backend for System {
    fn start(&mut self) {
        WAKE.get_or_init(Wake::new);
        #[cfg(not(test))]
        unsafe { lan_start(0); }
    }
    fn snapshot(&mut self) -> Value {
        #[cfg(not(test))]
        unsafe {
            let raw = lan_poll();
            if !raw.is_null() {
                let parsed = serde_json::from_slice(std::ffi::CStr::from_ptr(raw).to_bytes());
                libc::free(raw.cast());
                if let Ok(value) = parsed { return value; }
            }
        }
        json!({"state":"idle","running":false,"probed":0,"total":0,"hosts":[]})
    }
    fn revision(&self) -> u64 { REVISION.load(Ordering::Acquire) }
    fn wake_available(&self) -> bool { fd() >= 0 }
}
#[cfg(not(test))]
extern "C" { fn lan_start(asked: libc::c_int) -> libc::c_int; fn lan_poll() -> *mut libc::c_char; }

struct Pending { generation: Value, revision: u64, deadline: Instant, retry: Instant }
pub(super) struct Network { backend: Box<dyn Backend>, pending: Option<Pending> }
impl Network {
    pub fn new() -> Self { Self { backend:Box::new(System), pending:None } }
    #[cfg(test)]
    pub fn with_backend(backend: Box<dyn Backend>) -> Self { Self { backend, pending:None } }
    pub fn start(&mut self, generation: Value, now: Instant) -> Option<Value> {
        let revision = self.backend.revision();
        self.backend.start();
        let state = self.backend.snapshot();
        if state["running"] != true {
            self.pending = None;
            return Some(json!({"kind":"networkScan","generation":generation,"result":state}));
        }
        self.pending = Some(Pending { generation, revision, deadline:now + Duration::from_secs(30), retry:now + Duration::from_millis(500) });
        None
    }
    pub fn invalidated(&self, now: Instant) -> bool {
        self.pending.as_ref().is_some_and(|p| p.revision != self.backend.revision() || now >= p.deadline || (!self.backend.wake_available() && now >= p.retry))
    }
    pub fn complete(&mut self, now: Instant) -> Option<Value> {
        if !self.invalidated(now) { return None; }
        let revision = self.backend.revision();
        let state = self.backend.snapshot();
        let pending = self.pending.as_mut()?;
        if state["running"] == true && now < pending.deadline {
            pending.revision = revision;
            pending.retry = now + Duration::from_millis(500);
            return None;
        }
        let pending = self.pending.take()?;
        Some(json!({"kind":"networkScan","generation":pending.generation,"result":state}))
    }
    pub fn interval(&self, now: Instant) -> Option<f64> {
        self.pending.as_ref().map(|p| {
            let due = if self.backend.wake_available() { p.deadline } else { p.deadline.min(p.retry) };
            due.saturating_duration_since(now).as_secs_f64() * 1000.
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};
    struct State { running:bool, revision:u64, wake:bool, starts:usize, polls:usize }
    struct Fake(Rc<RefCell<State>>);
    impl Backend for Fake {
        fn start(&mut self) { self.0.borrow_mut().starts += 1; }
        fn snapshot(&mut self) -> Value {
            let mut state = self.0.borrow_mut(); state.polls += 1;
            json!({"running":state.running,"state":if state.running { "scan" } else { "done" },"hosts":[{"name":"server"}]})
        }
        fn revision(&self) -> u64 { self.0.borrow().revision }
        fn wake_available(&self) -> bool { self.0.borrow().wake }
    }
    fn state(wake: bool) -> Rc<RefCell<State>> { Rc::new(RefCell::new(State { running:true, revision:0, wake, starts:0, polls:0 })) }
    #[test]
    fn completion_wakes_multiple_views_and_the_latest_generation_wins() {
        let state = state(true);
        let now = Instant::now();
        let mut a = Network::with_backend(Box::new(Fake(state.clone())));
        let mut b = Network::with_backend(Box::new(Fake(state.clone())));
        assert!(a.start(json!(1), now).is_none());
        assert!(b.start(json!(2), now).is_none());
        assert!(a.start(json!(3), now).is_none());
        assert!(!a.invalidated(now));
        assert!(a.complete(now + Duration::from_secs(1)).is_none());
        assert_eq!(state.borrow().polls, 3, "no periodic snapshot when notifications work");
        { let mut s = state.borrow_mut(); s.running = false; s.revision += 1; }
        assert!(a.invalidated(now)); assert!(b.invalidated(now));
        assert_eq!(a.complete(now).unwrap()["generation"], 3);
        assert_eq!(b.complete(now).unwrap()["generation"], 2);
        assert!(a.complete(now).is_none());
        assert!(a.interval(now).is_none());
    }
    #[test]
    fn stale_completion_does_not_finish_a_new_running_scan_and_deadline_is_bounded() {
        let state = state(true);
        let now = Instant::now();
        let mut network = Network::with_backend(Box::new(Fake(state.clone())));
        network.start(json!(7), now);
        state.borrow_mut().revision += 1;
        assert!(network.invalidated(now));
        assert!(network.complete(now).is_none());
        assert!(!network.invalidated(now));
        assert_eq!(network.interval(now), Some(30000.));
        let reply = network.complete(now + Duration::from_secs(30)).unwrap();
        assert_eq!(reply["generation"], 7);
        assert_eq!(reply["result"]["running"], true);
        assert!(!network.invalidated(now + Duration::from_secs(31)));
    }
    #[test]
    fn fallback_polls_only_when_needed_and_cached_result_is_immediate() {
        let state = state(false);
        let now = Instant::now();
        let mut network = Network::with_backend(Box::new(Fake(state.clone())));
        network.start(json!(1), now);
        assert_eq!(network.interval(now), Some(500.));
        assert!(network.complete(now + Duration::from_millis(499)).is_none());
        assert!(network.complete(now + Duration::from_millis(500)).is_none());
        assert_eq!(network.interval(now + Duration::from_millis(500)), Some(500.));
        state.borrow_mut().running = false;
        assert_eq!(network.complete(now + Duration::from_secs(1)).unwrap()["result"]["state"], "done");
        assert_eq!(network.start(json!(2), now).unwrap()["generation"], 2);
        assert!(network.interval(now).is_none());
    }
    #[test]
    fn eventfd_wakes_a_blocked_poller_and_acknowledges_coalesced_notifications() {
        let wake = Wake::new();
        assert!(wake.0 >= 0);
        let fd = wake.0;
        let thread = std::thread::spawn(move || { let mut pollfd = libc::pollfd { fd, events:libc::POLLIN, revents:0 }; unsafe { libc::poll(&mut pollfd, 1, 1000) } });
        wake.signal(); wake.signal();
        assert_eq!(thread.join().unwrap(), 1);
        wake.ack();
        let mut pollfd = libc::pollfd { fd:wake.0, events:libc::POLLIN, revents:0 };
        assert_eq!(unsafe { libc::poll(&mut pollfd, 1, 0) }, 0);
    }
}
