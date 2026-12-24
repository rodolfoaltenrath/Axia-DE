//! State and deadlines for display idle stages; hardware actions stay in the host.
use std::ffi::{c_int, c_void};

const OFF: c_int = 1;
const LOCK: c_int = 2;
const SLEEP: c_int = 4;
const WAKE: c_int = 8;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct DisplayIdle {
    off_s: c_int,
    lock_s: c_int,
    sleep_s: c_int,
    done: c_int,
    off: c_int,
    last: f64,
}
impl DisplayIdle {
    fn reset(&mut self, now: f64) {
        self.last = now;
        self.done = 0;
    }
    fn deadlines(&self) -> [(c_int, f64); 3] {
        [
            (OFF, self.off_s),
            (LOCK, self.lock_s),
            (SLEEP, self.sleep_s),
        ]
        .map(|(stage, secs)| {
            let deadline = if secs != 0 && self.done & stage == 0 {
                self.last + secs as f64 * 1000.0
            } else {
                -1.0
            };
            (stage, deadline)
        })
    }
}
#[no_mangle]
pub(crate) unsafe extern "C" fn axia_display_idle_configure(
    s: *mut DisplayIdle,
    off: c_int,
    lock: c_int,
    sleep: c_int,
    now: f64,
) {
    if let Some(s) = s.as_mut() {
        s.off_s = off.max(0);
        s.lock_s = lock.max(0);
        s.sleep_s = sleep.max(0);
        s.reset(now);
    }
}
#[no_mangle]
unsafe extern "C" fn axia_display_idle_attached(s: *mut DisplayIdle, now: f64) {
    if let Some(s) = s.as_mut() {
        s.off = 0;
        s.reset(now);
    }
}
#[no_mangle]
unsafe extern "C" fn axia_display_idle_detached(s: *mut DisplayIdle) {
    if let Some(s) = s.as_mut() {
        s.off = 0;
    }
}
#[no_mangle]
pub(crate) unsafe extern "C" fn axia_display_idle_activity(s: *mut DisplayIdle, now: f64) -> c_int {
    if let Some(s) = s.as_mut() {
        s.reset(now);
        i32::from(s.off != 0)
    } else {
        0
    }
}
#[no_mangle]
unsafe extern "C" fn axia_display_idle_wake(s: *mut DisplayIdle) -> c_int {
    if let Some(s) = s.as_mut() {
        let was_off = s.off != 0;
        s.off = 0;
        i32::from(was_off)
    } else {
        0
    }
}
#[no_mangle]
pub(crate) unsafe extern "C" fn axia_display_idle_is_off(s: *const DisplayIdle) -> c_int {
    s.as_ref().map_or(0, |s| i32::from(s.off != 0))
}
#[no_mangle]
pub(crate) unsafe extern "C" fn axia_display_idle_timeout(
    s: *const DisplayIdle,
    now: f64,
    connected: c_int,
) -> f64 {
    let Some(s) = s.as_ref().filter(|_| connected != 0) else {
        return -1.0;
    };
    let mut best = -1.0;
    for (_, deadline) in s.deadlines() {
        if deadline < 0.0 {
            continue;
        }
        let mut left = deadline - now;
        if left < 0.0 {
            left = 0.0;
        }
        if best < 0.0 || left < best {
            best = left;
        }
    }
    best
}
#[no_mangle]
unsafe extern "C" fn axia_display_idle_due(
    s: *const DisplayIdle,
    now: f64,
    connected: c_int,
) -> c_int {
    let Some(s) = s.as_ref().filter(|_| connected != 0) else {
        return 0;
    };
    s.deadlines()
        .iter()
        .filter(|(_, deadline)| *deadline >= 0.0 && now >= *deadline)
        .fold(0, |mask, (stage, _)| mask | stage)
}
#[no_mangle]
unsafe extern "C" fn axia_display_idle_mark(s: *mut DisplayIdle, stage: c_int) {
    if let Some(s) = s.as_mut() {
        s.done |= stage & (OFF | LOCK | SLEEP);
    }
}
#[no_mangle]
unsafe extern "C" fn axia_display_idle_off_result(s: *mut DisplayIdle, succeeded: c_int) {
    if let Some(s) = s.as_mut() {
        if succeeded != 0 {
            s.off = 1;
        }
    }
}

// Backend callbacks are invoked only after each short-lived state access ends. This allows
// an event handler to synchronously report activity or wake the display.
type Dpms = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;
type Redraw = unsafe extern "C" fn(*mut c_void);
type Event = unsafe extern "C" fn(*mut c_void, c_int);
#[no_mangle]
pub(crate) unsafe extern "C" fn axia_display_dpms_all(
    heads: *const *mut c_void,
    n: c_int,
    on: c_int,
    set: Option<Dpms>,
) -> c_int {
    if !(0..=4).contains(&n) || (n > 0 && heads.is_null()) {
        return 0;
    }
    let Some(set) = set else {
        return 0;
    };
    let mut copied = [std::ptr::null_mut(); 4];
    if n > 0 {
        std::ptr::copy_nonoverlapping(heads, copied.as_mut_ptr(), n as usize);
    }
    let mut ok = 0;
    for head in copied.into_iter().take(n as usize) {
        ok |= c_int::from(set(head, on) == 0);
    }
    ok
}
#[no_mangle]
pub(crate) unsafe extern "C" fn axia_display_idle_wake_host(
    s: *mut DisplayIdle,
    connected: c_int,
    ctx: *mut c_void,
    dpms: Option<Dpms>,
    redraw: Option<Redraw>,
    event: Option<Event>,
) {
    let (Some(dpms), Some(redraw), Some(event)) = (dpms, redraw, event) else {
        return;
    };
    if axia_display_idle_wake(s) == 0 {
        return;
    }
    if connected != 0 {
        dpms(ctx, 1);
    }
    redraw(ctx);
    event(ctx, WAKE);
}
#[no_mangle]
pub(crate) unsafe extern "C" fn axia_display_idle_tick_host(
    s: *mut DisplayIdle,
    now: f64,
    connected: c_int,
    ctx: *mut c_void,
    dpms: Option<Dpms>,
    event: Option<Event>,
) {
    let (Some(dpms), Some(event)) = (dpms, event) else {
        return;
    };
    let due = axia_display_idle_due(s, now, connected);
    if due & OFF != 0 {
        axia_display_idle_mark(s, OFF);
        let ok = dpms(ctx, 0);
        axia_display_idle_off_result(s, ok);
        event(ctx, OFF);
    }
    if due & LOCK != 0 {
        axia_display_idle_mark(s, LOCK);
        event(ctx, LOCK);
    }
    if due & SLEEP != 0 {
        axia_display_idle_mark(s, SLEEP);
        event(ctx, SLEEP);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deadlines_fire_once_and_activity_rearms() {
        unsafe {
            let mut s = DisplayIdle::default();
            axia_display_idle_configure(&mut s, 10, 20, 30, 500.0);
            assert_eq!(axia_display_idle_timeout(&s, 1000.0, 1), 9500.0);
            assert_eq!(axia_display_idle_timeout(&s, 1000.0, 0), -1.0);
            assert_eq!(axia_display_idle_due(&s, 20500.0, 1), OFF | LOCK);
            axia_display_idle_mark(&mut s, OFF);
            axia_display_idle_off_result(&mut s, 1);
            axia_display_idle_mark(&mut s, LOCK);
            assert_eq!(axia_display_idle_due(&s, 20500.0, 1), 0);
            assert_eq!(axia_display_idle_timeout(&s, 20500.0, 1), 10000.0);
            assert_eq!(axia_display_idle_activity(&mut s, 22000.0), 1);
            assert_eq!(axia_display_idle_wake(&mut s), 1);
            assert_eq!(axia_display_idle_wake(&mut s), 0);
            assert_eq!(axia_display_idle_timeout(&s, 22000.0, 1), 10000.0);
        }
    }
    #[test]
    fn disabled_failed_dpms_and_attach_detach() {
        unsafe {
            let mut s = DisplayIdle::default();
            axia_display_idle_configure(&mut s, -1, 0, 2, 0.0);
            assert_eq!(axia_display_idle_due(&s, 3000.0, 1), SLEEP);
            assert_eq!(axia_display_idle_due(&s, 3000.0, 0), 0);
            axia_display_idle_mark(&mut s, SLEEP);
            axia_display_idle_off_result(&mut s, 0);
            assert_eq!(axia_display_idle_is_off(&s), 0);
            assert_eq!(axia_display_idle_timeout(&s, 3000.0, 1), -1.0);
            axia_display_idle_off_result(&mut s, 1);
            axia_display_idle_detached(&mut s);
            assert_eq!(axia_display_idle_is_off(&s), 0);
            axia_display_idle_attached(&mut s, 5000.0);
            assert_eq!(axia_display_idle_timeout(&s, 5000.0, 1), 2000.0);
        }
    }
}
