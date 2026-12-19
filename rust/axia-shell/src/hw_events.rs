//! Hardware poll integration. Backends retain their existing ownership and ABI;
//! this module owns registration order and dispatch on the compositor thread.
use libc::{c_int, pollfd, POLLIN, POLLOUT};

trait Backend {
    fn fd(&self, source: Source) -> c_int;
    fn wants_write(&self, source: Source) -> bool;
    fn uevent(&self) -> c_int;
    fn hotplug(&self);
    fn battery_changed(&self);
    fn dispatch(&self, source: Source);
    fn flush_events(&self);
    fn bus_up(&self) -> bool;
    fn flush_bus(&self);
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Source {
    Uevent,
    Notify,
    Bus,
    Guard,
}
const ORDER: [Source; 4] = [Source::Uevent, Source::Notify, Source::Bus, Source::Guard];

fn pollfds(backend: &impl Backend, out: &mut [pollfd]) -> usize {
    let mut n = 0;
    for source in ORDER {
        if n == out.len() {
            break;
        }
        let fd = backend.fd(source);
        if fd < 0 {
            continue;
        }
        let events = POLLIN
            | if source != Source::Uevent && backend.wants_write(source) {
                POLLOUT
            } else {
                0
            };
        out[n] = pollfd {
            fd,
            events,
            revents: 0,
        };
        n += 1;
    }
    n
}
fn dispatch(backend: &impl Backend, ready: &[pollfd]) {
    for event in ready.iter().filter(|p| p.revents != 0) {
        // Preserve the compositor's existing priority if descriptors coincide.
        if event.fd == backend.fd(Source::Uevent) {
            let changed = backend.uevent();
            if changed & 1 != 0 {
                backend.hotplug();
            }
            if changed & 2 != 0 {
                backend.battery_changed();
            }
            if changed & 4 != 0 {
                backend.hotplug();
            }
        } else if event.fd == backend.fd(Source::Bus) {
            backend.dispatch(Source::Bus);
        } else if event.fd == backend.fd(Source::Notify) {
            backend.dispatch(Source::Notify);
        } else if event.fd == backend.fd(Source::Guard) {
            backend.dispatch(Source::Guard);
        }
    }
}
fn events(backend: &impl Backend) {
    backend.flush_events();
    if backend.bus_up() && backend.wants_write(Source::Bus) {
        backend.flush_bus();
    }
}

#[cfg(not(test))]
mod system {
    use super::*;
    use std::ffi::c_void;
    extern "C" {
        fn uevent_fd() -> c_int;
        fn uevent_dispatch() -> c_int;
        fn notifyd_fd() -> c_int;
        fn notifyd_wants_write() -> c_int;
        fn notifyd_dispatch();
        fn notifyd_tick();
        fn sysbus_fd() -> c_int;
        fn sysbus_wants_write() -> c_int;
        fn sysbus_up() -> c_int;
        fn sysbus_dispatch();
        fn sysbus_conn() -> *mut c_void;
        fn dbus_flush(conn: *mut c_void) -> c_int;
        fn pwguard_fd() -> c_int;
        fn pwguard_wants_write() -> c_int;
        fn pwguard_dispatch();
        fn pwguard_tick();
        fn display_hotplug();
        fn bt_flush_events();
    }
    pub(super) struct System;
    impl Backend for System {
        fn fd(&self, source: Source) -> c_int {
            unsafe {
                match source {
                    Source::Uevent => uevent_fd(),
                    Source::Notify => notifyd_fd(),
                    Source::Bus => sysbus_fd(),
                    Source::Guard => pwguard_fd(),
                }
            }
        }
        fn wants_write(&self, source: Source) -> bool {
            unsafe {
                match source {
                    Source::Uevent => false,
                    Source::Notify => notifyd_wants_write() != 0,
                    Source::Bus => sysbus_wants_write() != 0,
                    Source::Guard => pwguard_wants_write() != 0,
                }
            }
        }
        fn uevent(&self) -> c_int {
            unsafe { uevent_dispatch() }
        }
        fn hotplug(&self) {
            unsafe { display_hotplug() }
        }
        fn battery_changed(&self) {
            let mut t = libc::timespec {
                tv_sec: 0,
                tv_nsec: 0,
            };
            if unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) } == 0 {
                super::super::hw_battery_event(t.tv_sec as f64 * 1000. + t.tv_nsec as f64 / 1e6);
            }
        }
        fn dispatch(&self, source: Source) {
            unsafe {
                match source {
                    Source::Notify => notifyd_dispatch(),
                    Source::Bus => sysbus_dispatch(),
                    Source::Guard => pwguard_dispatch(),
                    Source::Uevent => {}
                }
            }
        }
        fn flush_events(&self) {
            unsafe {
                bt_flush_events();
                notifyd_tick();
                pwguard_tick();
            }
        }
        fn bus_up(&self) -> bool {
            unsafe { sysbus_up() != 0 }
        }
        fn flush_bus(&self) {
            unsafe {
                dbus_flush(sysbus_conn());
            }
        }
    }
    /// `out` must point to `max` writable pollfd records unless max is nonpositive.
    #[no_mangle]
    pub unsafe extern "C" fn hw_pollfds(out: *mut pollfd, max: c_int) -> c_int {
        if out.is_null() || max <= 0 {
            return 0;
        }
        // Only four backends exist; never construct a slice beyond what is used.
        let out = std::slice::from_raw_parts_mut(out, (max as usize).min(ORDER.len()));
        pollfds(&System, out) as c_int
    }
    /// `ready` must point to `count` initialized pollfd records unless count is nonpositive.
    #[no_mangle]
    pub unsafe extern "C" fn hw_dispatch(ready: *const pollfd, count: c_int) {
        if ready.is_null() || count <= 0 {
            return;
        }
        dispatch(&System, std::slice::from_raw_parts(ready, count as usize));
    }
    #[no_mangle]
    pub extern "C" fn hw_events() {
        events(&System);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    struct Fake {
        fds: [i32; 4],
        writable: [bool; 4],
        changes: i32,
        up: bool,
        calls: RefCell<Vec<String>>,
    }
    impl Fake {
        fn record(&self, s: &str) {
            self.calls.borrow_mut().push(s.into());
        }
    }
    fn index(s: Source) -> usize {
        ORDER.iter().position(|x| *x == s).unwrap()
    }
    impl Backend for Fake {
        fn fd(&self, s: Source) -> i32 {
            self.fds[index(s)]
        }
        fn wants_write(&self, s: Source) -> bool {
            self.writable[index(s)]
        }
        fn uevent(&self) -> i32 {
            self.record("uevent");
            self.changes
        }
        fn hotplug(&self) {
            self.record("hotplug");
        }
        fn battery_changed(&self) {
            self.record("battery");
        }
        fn dispatch(&self, s: Source) {
            self.record(&format!("{s:?}"));
        }
        fn flush_events(&self) {
            self.record("events");
        }
        fn bus_up(&self) -> bool {
            self.up
        }
        fn flush_bus(&self) {
            self.record("flush");
        }
    }
    fn fake() -> Fake {
        Fake {
            fds: [4, -1, 6, 7],
            writable: [true, true, true, false],
            changes: 7,
            up: true,
            calls: RefCell::new(vec![]),
        }
    }
    #[test]
    fn registration_skips_missing_sources_respects_capacity_and_write_interest() {
        let f = fake();
        let mut out = [pollfd {
            fd: -99,
            events: 0,
            revents: 12,
        }; 4];
        assert_eq!(pollfds(&f, &mut out[..0]), 0);
        assert_eq!(pollfds(&f, &mut out[..2]), 2);
        assert_eq!((out[0].fd, out[0].events, out[0].revents), (4, POLLIN, 0));
        assert_eq!(
            (out[1].fd, out[1].events, out[1].revents),
            (6, POLLIN | POLLOUT, 0)
        );
        assert_eq!(out[2].fd, -99);
        assert_eq!(pollfds(&f, &mut out), 3);
        assert_eq!((out[2].fd, out[2].events), (7, POLLIN));
    }
    #[test]
    fn ready_events_preserve_order_handle_combined_uevents_and_flush_conditionally() {
        let mut f = fake();
        let ready = [
            pollfd {
                fd: 4,
                events: 0,
                revents: libc::POLLERR,
            },
            pollfd {
                fd: 6,
                events: 0,
                revents: POLLIN,
            },
            pollfd {
                fd: 7,
                events: 0,
                revents: POLLIN,
            },
            pollfd {
                fd: 42,
                events: 0,
                revents: POLLIN,
            },
            pollfd {
                fd: 4,
                events: 0,
                revents: 0,
            },
        ];
        dispatch(&f, &ready);
        events(&f);
        assert_eq!(
            &*f.calls.borrow(),
            &["uevent", "hotplug", "battery", "hotplug", "Bus", "Guard", "events", "flush"]
        );
        f.calls.borrow_mut().clear();
        f.up = false;
        events(&f);
        assert_eq!(&*f.calls.borrow(), &["events"]);
        f.calls.borrow_mut().clear();
        f.up = true;
        f.writable[2] = false;
        events(&f);
        assert_eq!(&*f.calls.borrow(), &["events"]);
    }
    #[test]
    fn overlapping_descriptors_keep_uevent_priority() {
        let mut f = fake();
        f.fds = [4, 4, 4, 4];
        f.changes = 0;
        dispatch(
            &f,
            &[pollfd {
                fd: 4,
                events: POLLIN,
                revents: POLLIN,
            }],
        );
        assert_eq!(&*f.calls.borrow(), &["uevent"]);
    }
}
