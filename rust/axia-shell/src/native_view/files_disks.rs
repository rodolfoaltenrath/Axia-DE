//! Disk snapshots and hotplug subscriptions for session-owned Files views.
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub(super) trait Backend {
    fn start(&mut self) -> bool;
    fn revision(&self) -> u64;
    fn snapshot(&mut self) -> Value;
}
#[derive(Default)]
struct System { lease: Option<axia_codecs::DiskWatchLease> }
impl Backend for System {
    fn start(&mut self) -> bool {
        if self.lease.is_none() { self.lease = axia_codecs::DiskWatchLease::acquire(); }
        self.lease.is_some()
    }
    fn revision(&self) -> u64 { self.lease.as_ref().map_or(0, |lease| lease.revision()) }
    fn snapshot(&mut self) -> Value {
        axia_codecs::disk_list_snapshot_json().and_then(|bytes|serde_json::from_slice(&bytes).ok())
            .filter(Value::is_array).unwrap_or_else(||json!([]))
    }
}
pub(super) struct Disks {
    backend: Box<dyn Backend>,
    started: bool,
    subscribed: bool,
    seen: u64,
    retry: Instant,
    render: bool,
}
impl Disks {
    pub fn new() -> Self { Self::with(Box::new(System::default())) }
    pub(super) fn with(backend: Box<dyn Backend>) -> Self {
        Self { backend, started:false, subscribed:false, seen:0, retry:Instant::now(), render:false }
    }
    pub fn invalidated(&self, now: Instant) -> bool {
        self.render || (self.started && if self.subscribed { self.seen != self.backend.revision() } else { now >= self.retry })
    }
    pub fn interval(&self, now: Instant) -> Option<f64> {
        (self.started && !self.subscribed).then(||self.retry.saturating_duration_since(now).as_secs_f64() * 1000.)
    }
    pub fn clear_render(&mut self) { self.render = false; }
    /// Called after the Files session exists. A revision is consumed only after
    /// obtaining the snapshot, so a change during enumeration is not lost.
    pub fn snapshot(&mut self, now: Instant) -> Option<Value> {
        if self.started && if self.subscribed { self.seen == self.backend.revision() } else { now < self.retry } { return None; }
        self.render = false;
        if !self.started || (!self.subscribed && now >= self.retry) {
            self.started = true;
            self.subscribed = self.backend.start();
            self.retry = now + Duration::from_secs(2);
        }
        let before = self.backend.revision();
        let disks = self.backend.snapshot();
        self.seen = before;
        self.render = true;
        Some(disks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};
    struct State { available:bool, revision:u64, snapshots:usize, during_snapshot:bool }
    struct Fake(Rc<RefCell<State>>);
    impl Backend for Fake {
        fn start(&mut self) -> bool { self.0.borrow().available }
        fn revision(&self) -> u64 { self.0.borrow().revision }
        fn snapshot(&mut self) -> Value {
            let mut state = self.0.borrow_mut(); state.snapshots += 1;
            if state.during_snapshot { state.during_snapshot = false; state.revision += 1; }
            json!([{"name":format!("disk{}",state.snapshots)}])
        }
    }
    #[test]
    fn revisions_are_consumed_independently_and_changes_during_a_read_are_not_lost() {
        let state = Rc::new(RefCell::new(State { available:true, revision:0, snapshots:0, during_snapshot:false }));
        let now = Instant::now();
        let mut first = Disks::with(Box::new(Fake(state.clone())));
        let mut second = Disks::with(Box::new(Fake(state.clone())));
        assert!(first.snapshot(now).is_some()); first.clear_render();
        assert!(second.snapshot(now).is_some()); second.clear_render();
        assert!(!first.invalidated(now)); assert!(!second.invalidated(now));
        state.borrow_mut().revision += 1;
        assert!(first.invalidated(now)); assert!(second.invalidated(now));
        state.borrow_mut().during_snapshot = true;
        assert!(first.snapshot(now).is_some()); first.clear_render();
        assert!(first.invalidated(now));
        assert!(second.snapshot(now).is_some()); second.clear_render();
        assert!(first.snapshot(now).is_some()); first.clear_render();
        assert!(!first.invalidated(now)); assert!(!second.invalidated(now));
    }
    #[test]
    fn failed_watch_retries_and_recovers_without_idle_polling_after_recovery() {
        let state = Rc::new(RefCell::new(State { available:false, revision:0, snapshots:0, during_snapshot:false }));
        let now = Instant::now();
        let mut disks = Disks::with(Box::new(Fake(state.clone())));
        disks.snapshot(now); disks.clear_render();
        assert_eq!(disks.interval(now), Some(2000.));
        assert!(!disks.invalidated(now + Duration::from_millis(1999)));
        state.borrow_mut().available = true;
        assert!(disks.snapshot(now + Duration::from_secs(2)).is_some()); disks.clear_render();
        assert_eq!(disks.interval(now + Duration::from_secs(2)), None);
        assert!(!disks.invalidated(now + Duration::from_secs(10)));
    }
}
