//! Resident context services. The compositor drives them even with no scene hosts.
use crate::winmodel::{Session, WeakSession};
use std::{cell::RefCell, time::Instant};

#[path = "session_clock.rs"]
pub(crate) mod clock;

#[path = "session_displays.rs"]
pub(crate) mod displays;

#[path = "session_preferences.rs"]
pub(crate) mod preferences;

#[path = "night_light.rs"]
pub(crate) mod night;

#[path = "session_disk_policy.rs"]
pub(crate) mod disk_policy;

#[path = "session_disk_watch.rs"]
pub(crate) mod disk_watch;

#[path = "session_trash.rs"]
pub(crate) mod trash;

thread_local! {
    static CONTEXTS: RefCell<Vec<WeakSession>> = const { RefCell::new(Vec::new()) };
    // A display transaction must survive the JS controller and native views.
    // The hold ends only after rollback has also woken the compositor once.
    static DISPLAY_OWNERS: RefCell<Vec<Session>> = const { RefCell::new(Vec::new()) };
}
pub(crate) fn display_available(owner: &Session) -> bool {
    let weak = owner.downgrade();
    DISPLAY_OWNERS.with(|owners| owners.borrow().iter().all(|other|other.downgrade().ptr_eq(&weak)))
}
pub(crate) fn retain_display(owner: &Session) {
    let weak = owner.downgrade();
    DISPLAY_OWNERS.with(|owners| {
        let mut owners = owners.borrow_mut();
        if !owners.iter().any(|other|other.downgrade().ptr_eq(&weak)) { owners.push(owner.clone()); }
    });
}
pub(crate) fn release_display(owner: &Session) {
    let weak = owner.downgrade();
    DISPLAY_OWNERS.with(|owners| owners.borrow_mut().retain(|other|!other.downgrade().ptr_eq(&weak)));
}

pub(crate) fn register(owner: WeakSession) {
    CONTEXTS.with(|contexts| {
        let mut contexts = contexts.borrow_mut();
        contexts.retain(|context| context.upgrade().is_some());
        if !contexts.iter().any(|context| context.ptr_eq(&owner)) { contexts.push(owner); }
    });
}
fn each(mut visit: impl FnMut(Session)) {
    CONTEXTS.with(|contexts| {
        contexts.borrow_mut().retain(|context| context.upgrade().is_some());
        let count = contexts.borrow().len();
        for index in 0..count {
            let session = contexts.borrow().get(index).and_then(WeakSession::upgrade);
            // Never lend the registry across a model tick, and allocate no snapshot per frame.
            if let Some(session) = session { visit(session); }
        }
    });
}
pub(crate) fn tick(now: Instant) {
    night::tick(now);
    each(|mut session| session.service_tick(now));
}
pub(crate) fn key(code: i32, value: i32, key: &str, flags: i32) -> i32 {
    let mut used = 0;
    let enabled = crate::keygrab::enabled();
    each(|mut session| {
        if used == 0 {
            used = session.physical_key(code,value,key,flags,enabled);
            if enabled { session.sync_key_grabs(); }
        }
    });
    used
}
pub(crate) fn timeout(now: Instant) -> Option<f64> {
    let mut wait: Option<f64> = night::wait(now);
    each(|session| {
        if let Some(next) = session.service_wait(now) { wait = Some(wait.map_or(next, |wait|wait.min(next))); }
    });
    wait
}
pub(crate) fn swipe(phase: i32, fingers: i32, dx: f64, dy: f64) -> bool {
    let mut used = false;
    each(|mut session| { if !used { used = session.physical_swipe(phase,fingers,dx,dy); } });
    used
}
/// Stop new transactions and request rollback while the compositor still owns DRM.
pub(crate) fn prepare_display_shutdown() -> i32 {
    let mut pending = 0;
    each(|session| { if session.shutdown_display() { pending += 1; } });
    pending
}
pub(crate) fn pending() -> bool {
    let mut pending = false;
    each(|session| pending |= session.service_pending());
    pending
}

#[cfg(test)]
#[path = "session_runtime_tests.rs"]
mod tests;
