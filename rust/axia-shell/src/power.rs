//! Battery refresh and host power requests, owned by the UI thread.
use std::cell::{Cell, RefCell};
use std::ffi::{c_char, CStr, CString};
use axia_hw::power::{self as battery, PowerState};

#[path = "power_dialog.rs"]
pub(crate) mod dialog;
#[path = "hw_events.rs"]
mod hw_events;
#[path = "hw_start.rs"]
mod hw_start;
#[path = "sysbus.rs"]
mod sysbus;
#[path = "ppd.rs"]
mod ppd;
#[path = "bt_model.rs"]
mod bt_model;
#[path = "bt_agent.rs"]
mod bt_agent;
#[path = "bt_actions.rs"]
mod bt_actions;
#[path = "bt_service.rs"]
mod bt_service;

#[derive(Default)]
struct BatteryRefresh {
    next: f64,
    snapshot: Vec<u8>,
}

impl BatteryRefresh {
    fn due(&mut self, now: f64, force: bool, battery: bool) -> bool {
        if !now.is_finite() || (!force && now < self.next) {
            return false;
        }
        self.next = now + if battery { 10_000.0 } else { 60_000.0 };
        true
    }

    fn changed(&mut self, snapshot: &[u8]) -> bool {
        if self.snapshot == snapshot { return false; }
        self.snapshot.clear();
        self.snapshot.extend_from_slice(snapshot);
        true
    }
}

thread_local! {
    static BATTERY: RefCell<Battery> = RefCell::new(Battery::default());
    static PENDING: Cell<bool> = const { Cell::new(false) };
}

struct Battery {
    refresh: BatteryRefresh,
    state: PowerState,
    root: String,
    started: bool,
}
impl Default for Battery {
    fn default() -> Self {
        Self { refresh: BatteryRefresh::default(), state: PowerState::zeroed(), root: String::new(), started: false }
    }
}
impl Battery {
    fn start(&mut self, root: &str, now: f64) {
        self.root = root.into();
        self.state = battery::read(root);
        self.started = true;
        self.refresh.due(now, true, self.state.has_battery != 0);
        self.refresh.changed(&battery::json(&self.state));
    }
    fn update(&mut self, now: f64, force: bool) -> Option<CString> {
        if !self.started || !self.refresh.due(now, force, self.state.has_battery != 0) { return None; }
        self.state = battery::read(&self.root);
        let json = battery::json(&self.state);
        self.refresh.changed(&json).then(|| CString::new(json).ok()).flatten()
    }
    fn timeout(&self, now: f64) -> f64 {
        if !self.started { -1.0 } else if !now.is_finite() { 0.0 } else { (self.refresh.next - now).max(0.0) }
    }
}

#[cfg(not(test))]
extern "C" { fn hw_emit(kind: *const c_char, json: *const c_char); }

// SAFETY: root is a live NUL-terminated path; initialization occurs on the UI thread.
// Keep the ABI boundary available to simulated hardware startup in release builds.
#[no_mangle]
#[inline(never)]
pub unsafe extern "C" fn hw_battery_start(root: *const c_char, now: f64) {
    if root.is_null() { return; }
    let Ok(root) = CStr::from_ptr(root).to_str() else { return; };
    BATTERY.with(|b| b.borrow_mut().start(root, now));
}

fn refresh_battery(now: f64, force: bool) {
    let event = BATTERY.with(|b| b.borrow_mut().update(now, force));
    if let Some(_json) = event {
        // Release the model borrow before C publishes the callback: listeners may
        // synchronously call hw_power() to read the newly published snapshot.
        #[cfg(not(test))]
        unsafe { hw_emit(c"power".as_ptr(), _json.as_ptr()); }
    }
}
#[no_mangle]
pub extern "C" fn hw_tick(now: f64) { refresh_battery(now, false); }
#[no_mangle]
pub extern "C" fn hw_battery_event(now: f64) { refresh_battery(now, true); }
#[no_mangle]
pub extern "C" fn hw_timeout(now: f64) -> f64 { BATTERY.with(|b| b.borrow().timeout(now)) }
#[no_mangle]
pub extern "C" fn hw_power() -> *const PowerState {
    // The C API borrows this UI-thread snapshot; its address remains stable until
    // thread exit. Like the old C static, its contents can change on refresh.
    BATTERY.with(|b| unsafe { std::ptr::addr_of!((*b.as_ptr()).state) })
}

fn method(action: &[u8]) -> Option<&'static [u8]> {
    match action {
        b"reboot" => Some(b"Reboot\0"),
        b"poweroff" => Some(b"PowerOff\0"),
        _ => None,
    }
}

// SAFETY: action is null or a live C string. The returned method is static.
// Only one outstanding request is allowed, including while polkit asks a password.
#[no_mangle]
pub unsafe extern "C" fn axia_host_power_begin(action: *const c_char) -> *const c_char {
    if action.is_null() { return std::ptr::null(); }
    let Some(member) = method(CStr::from_ptr(action).to_bytes()) else { return std::ptr::null(); };
    PENDING.with(|pending| {
        if pending.replace(true) { std::ptr::null() } else { member.as_ptr().cast() }
    })
}

fn result(error: &[u8]) -> i32 {
    if error.is_empty() { return 1; }
    match error.rsplit(|c| *c == b'.').next().unwrap_or(error) {
        b"AccessDenied" | b"AuthFailed" | b"NotAuthorized" |
        b"InteractiveAuthorizationRequired" => 2,
        b"OperationInProgress" | b"ShutdownInProgress" | b"OperationInhibited" => 3,
        _ => 4,
    }
}

// 1 success, 2 authorization refused/cancelled, 3 busy/inhibited, 4 unavailable.
#[no_mangle]
pub unsafe extern "C" fn axia_host_power_finish(error: *const c_char) -> i32 {
    PENDING.with(|p| p.set(false));
    result(if error.is_null() { b"" } else { CStr::from_ptr(error).to_bytes() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_refreshes_without_uevents_and_avoids_frame_rate_reads() {
        let mut b = BatteryRefresh::default();
        assert!(b.due(100.0, false, true));
        for n in 1..10_000 { assert!(!b.due(100.0 + n as f64, false, true)); }
        assert!(b.due(10_100.0, false, true));
        assert!(b.due(10_101.0, true, true)); // charger event: immediate
        assert!(!b.due(10_102.0, false, true));
        assert!(b.due(100_000.0, false, false)); // desktops check less often
        assert_eq!(b.next, 160_000.0);
        assert!(b.due(500_000.0, false, false)); // late wake: one read, no catch-up loop
        assert!(!b.due(f64::NAN, true, true));
    }

    #[test]
    fn only_changed_battery_snapshots_are_published() {
        let mut b = BatteryRefresh::default();
        assert!(b.changed(br#"{"percent":70}"#));
        assert!(!b.changed(br#"{"percent":70}"#));
        assert!(b.changed(br#"{"percent":69}"#));
    }

    #[test]
    fn power_requests_are_fixed_and_errors_are_distinguished() {
        assert_eq!(method(b"reboot"), Some(b"Reboot\0".as_slice()));
        assert_eq!(method(b"poweroff"), Some(b"PowerOff\0".as_slice()));
        for invalid in [b"suspend".as_slice(), b"reboot --force", b"", b"Reboot"] {
            assert!(method(invalid).is_none());
        }
        assert_eq!(result(b""), 1);
        assert_eq!(result(b"org.freedesktop.DBus.Error.AccessDenied"), 2);
        assert_eq!(result(b"org.freedesktop.login1.OperationInhibited"), 3);
        assert_eq!(result(b"org.freedesktop.DBus.Error.Disconnected"), 4);
    }
}
