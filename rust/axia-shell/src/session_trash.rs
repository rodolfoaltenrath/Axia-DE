//! Resident Trash watcher: whether the Dock's Trash icon shows full or empty.
//! It replaces the JavaScript interval the Dock ran every 2 s while it was mounted.
//! A stat of the home Trash decides if anything changed; the other Trashes
//! (removable disks) are scanned when it did and, at most, every 30 s otherwise.
use serde_json::{json, Value};
use std::time::{Duration, Instant, SystemTime};

const INTERVAL: Duration = Duration::from_secs(2);
/// With nothing changed, every 15th check (30 s) scans anyway: a disk's Trash has its own directory.
const SCAN_EVERY: u32 = 15;

pub(crate) struct Watcher {
    next: Instant,
    stamp: fn() -> Option<SystemTime>,
    any: fn() -> bool,
    seen: Option<Option<SystemTime>>,
    quiet: u32,
    full: Option<bool>,
}
impl Default for Watcher {
    fn default() -> Self {
        Self::with(home_stamp, crate::files::trash::any)
    }
}
fn home_stamp() -> Option<SystemTime> {
    let home = crate::files::policy::current().home;
    std::fs::metadata(home.join(".local/share/Trash/files")).and_then(|m| m.modified()).ok()
}
impl Watcher {
    fn with(stamp: fn() -> Option<SystemTime>, any: fn() -> bool) -> Self {
        Self { next: Instant::now(), stamp, any, seen: None, quiet: 0, full: None }
    }
    /// The effect to publish when the state changed (the first check always publishes).
    pub(crate) fn tick(&mut self, now: Instant) -> Vec<Value> {
        self.next = now + INTERVAL;
        let stamp = (self.stamp)();
        if self.seen == Some(stamp) {
            self.quiet += 1;
            if (self.quiet - 1) % SCAN_EVERY != 0 {
                return Vec::new();
            }
        }
        self.seen = Some(stamp);
        let full = (self.any)();
        if self.full == Some(full) {
            return Vec::new();
        }
        self.full = Some(full);
        vec![json!({"kind":"trashState","full":full})]
    }
    pub(crate) fn wait_ms(&self, now: Instant) -> Option<f64> {
        Some(self.next.saturating_duration_since(now).as_secs_f64() * 1000.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    thread_local! { static STAMP: Cell<u64> = const { Cell::new(1) }; static FULL: Cell<bool> = const { Cell::new(false) }; static SCANS: Cell<u32> = const { Cell::new(0) }; }
    fn stamp() -> Option<SystemTime> { Some(SystemTime::UNIX_EPOCH + Duration::from_secs(STAMP.get())) }
    fn any() -> bool { SCANS.set(SCANS.get() + 1); FULL.get() }
    fn watcher() -> Watcher { STAMP.set(1); FULL.set(false); SCANS.set(0); Watcher::with(stamp, any) }
    #[test]
    fn the_first_check_publishes_and_a_quiet_trash_publishes_nothing() {
        let mut w = watcher();
        let t = Instant::now();
        assert_eq!(w.tick(t), vec![json!({"kind":"trashState","full":false})]);
        assert!(w.tick(t + INTERVAL).is_empty());
        assert!(w.wait_ms(t + INTERVAL).is_some_and(|ms| (ms - 2000.).abs() < 1.), "the next check is 2 s after the last");
    }
    #[test]
    fn a_change_of_the_home_trash_is_scanned_at_once_and_published_when_the_state_flips() {
        let mut w = watcher();
        let t = Instant::now();
        w.tick(t);
        FULL.set(true);
        STAMP.set(2);
        assert_eq!(w.tick(t), vec![json!({"kind":"trashState","full":true})]);
        STAMP.set(3);
        assert!(w.tick(t).is_empty(), "scanned, but still full");
    }
    #[test]
    fn without_a_change_the_other_trashes_are_scanned_every_thirty_seconds() {
        let mut w = watcher();
        let t = Instant::now();
        w.tick(t);
        assert!(w.tick(t).is_empty(), "the first quiet check scans once, and finds nothing new");
        let scans = SCANS.get();
        FULL.set(true);
        let mut published = None;
        for n in 1..=SCAN_EVERY + 1 {
            if !w.tick(t).is_empty() {
                published = Some(n);
                break;
            }
        }
        assert_eq!(published, Some(SCAN_EVERY), "the scan comes on the 15th quiet check");
        assert_eq!(SCANS.get(), scans + 1);
    }
}
