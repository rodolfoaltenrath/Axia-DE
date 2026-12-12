//! Session network indicator: one sleeping sampler and a bounded five-minute model.
//! Procfs I/O and rate calculation never run on the compositor thread.
use serde::Serialize;
use std::{
    collections::VecDeque,
    ffi::{c_char, CString},
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
    sync::{Condvar, Mutex, OnceLock},
    time::{Duration, Instant},
};

#[derive(Default, Serialize)]
struct Model {
    rx: f64,
    tx: f64,
    hist: VecDeque<[f64; 2]>,
    n: u64,
    bar_rx: String,
    bar_tx: String,
    #[serde(skip)]
    previous: Option<(u64, u64, Instant)>,
}
fn compact(v: f64) -> String {
    if v >= 1e9 {
        format!("{:.1}G", (v / 1e8).round() / 10.)
    } else if v >= 1e6 {
        if v >= 1e7 {
            format!("{:.0}M", (v / 1e6).round())
        } else {
            format!("{:.1}M", (v / 1e5).round() / 10.)
        }
    } else if v >= 1e3 {
        format!("{:.0}K", (v / 1e3).round())
    } else {
        "0".into()
    }
}
impl Model {
    fn reset(&mut self) {
        *self = Self {
            bar_rx: "0".into(),
            bar_tx: "0".into(),
            ..Self::default()
        };
    }
    fn sample(&mut self, rx: u64, tx: u64, at: Instant) -> bool {
        let old = self.previous.replace((rx, tx, at));
        let Some((pr, pt, before)) = old else {
            return false;
        };
        let dt = at.saturating_duration_since(before).as_secs_f64().max(0.2);
        self.rx = rx.saturating_sub(pr) as f64 / dt;
        self.tx = tx.saturating_sub(pt) as f64 / dt;
        self.hist.push_back([self.rx, self.tx]);
        if self.hist.len() > 300 {
            self.hist.pop_front();
        }
        self.n += 1;
        if self.n % 2 != 0 {
            return false;
        }
        let mut last = self.hist.iter().rev().take(2);
        let a = last.next().unwrap();
        let b = last.next().unwrap_or(a);
        let r = compact((a[0] + b[0]) / 2.0);
        let t = compact((a[1] + b[1]) / 2.0);
        let changed = self.bar_rx != r || self.bar_tx != t;
        self.bar_rx = r;
        self.bar_tx = t;
        changed
    }
}
fn totals(text: &str) -> (u64, u64) {
    text.lines()
        .filter_map(|line| {
            let (name, data) = line.split_once(':')?;
            if name.trim() == "lo" {
                return None;
            }
            let mut fields = data.split_whitespace();
            let rx = fields.next()?.parse::<u64>().ok()?;
            let tx = fields.nth(7)?.parse::<u64>().ok()?;
            Some((rx, tx))
        })
        .take(256)
        .fold((0u64, 0u64), |(rx, tx), (r, t)| {
            (rx.saturating_add(r), tx.saturating_add(t))
        })
}
struct State {
    enabled: bool,
    panel: bool,
    generation: u64,
    model: Model,
}
struct Service {
    fd: OwnedFd,
    state: Mutex<State>,
    wake: Condvar,
}
impl Service {
    fn new() -> Option<Self> {
        let fd = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
        if fd < 0 {
            return None;
        }
        let mut model = Model::default();
        model.reset();
        Some(Self {
            fd: unsafe { OwnedFd::from_raw_fd(fd) },
            state: Mutex::new(State {
                enabled: false,
                panel: false,
                generation: 0,
                model,
            }),
            wake: Condvar::new(),
        })
    }
    fn signal(&self) {
        let n = 1u64;
        loop {
            let rc = unsafe { libc::write(self.fd.as_raw_fd(), (&n as *const u64).cast(), 8) };
            if rc >= 0 || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted
            {
                break;
            }
        }
    }
    fn clear(&self) {
        let mut n = 0u64;
        loop {
            let rc = unsafe { libc::read(self.fd.as_raw_fd(), (&mut n as *mut u64).cast(), 8) };
            if rc >= 0 || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted
            {
                break;
            }
        }
    }
    fn enabled(&self, on: bool) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.enabled != on {
            state.enabled = on;
            state.generation = state.generation.wrapping_add(1);
            state.model.reset();
            self.wake.notify_one();
        }
    }
    fn run(&'static self) {
        loop {
            let generation = {
                let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
                while !state.enabled {
                    state = self.wake.wait(state).unwrap_or_else(|e| e.into_inner());
                }
                state.generation
            };
            let text = std::fs::read_to_string("/proc/net/dev");
            let at = Instant::now();
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.enabled && state.generation == generation {
                let changed = if let Ok(text) = text {
                    let (rx, tx) = totals(&text);
                    state.model.sample(rx, tx, at)
                } else {
                    false
                };
                if changed || state.panel {
                    self.signal();
                }
                let _guard = self
                    .wake
                    .wait_timeout_while(state, Duration::from_secs(1), |s| {
                        s.enabled && s.generation == generation
                    })
                    .unwrap_or_else(|e| e.into_inner());
            }
        }
    }
}
static SERVICE: OnceLock<Option<Service>> = OnceLock::new();
fn service() -> Option<&'static Service> {
    SERVICE
        .get_or_init(|| {
            let s = Service::new()?;
            Some(s)
        })
        .as_ref()
}
static START: OnceLock<()> = OnceLock::new();
#[no_mangle]
pub extern "C" fn axia_net_status_fd() -> i32 {
    service().map_or(-1, |s| s.fd.as_raw_fd())
}
#[no_mangle]
pub extern "C" fn axia_net_status_enable(on: i32) {
    if let Some(s) = service() {
        if on != 0 {
            START.get_or_init(|| {
                std::thread::Builder::new()
                    .name("axia-net-status".into())
                    .spawn(|| service().unwrap().run())
                    .expect("network indicator worker");
            });
        }
        s.enabled(on != 0);
    }
}
#[no_mangle]
pub extern "C" fn axia_net_status_panel(on: i32) {
    if let Some(s) = service() {
        s.state.lock().unwrap_or_else(|e| e.into_inner()).panel = on != 0;
    }
}
#[no_mangle]
pub extern "C" fn axia_net_status_clear() {
    if let Some(s) = service() {
        s.clear();
    }
}
#[no_mangle]
pub extern "C" fn axia_net_status_snapshot() -> *mut c_char {
    let Some(s) = service() else {
        return std::ptr::null_mut();
    };
    let state = s.state.lock().unwrap_or_else(|e| e.into_inner());
    CString::new(serde_json::to_string(&state.model).unwrap())
        .unwrap()
        .into_raw()
}
#[no_mangle]
pub unsafe extern "C" fn axia_net_status_free(p: *mut c_char) {
    if !p.is_null() {
        drop(CString::from_raw(p));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_non_loopback_totals() {
        assert_eq!(totals("lo: 99 0 0 0 0 0 0 0 99\neth0: 123 0 0 0 0 0 0 0 456\nwlan0: 7 0 0 0 0 0 0 0 9\nbroken: 4"), (130,465));
    }
    #[test]
    fn bounded_history_rates_and_changes() {
        let mut m = Model::default();
        m.reset();
        let start = Instant::now();
        assert!(!m.sample(100, 0, start));
        assert!(!m.sample(2100, 0, start + Duration::from_secs(1)));
        assert!(m.sample(4100, 10000, start + Duration::from_secs(2)));
        assert_eq!((&*m.bar_rx, &*m.bar_tx), ("2K", "5K"));
        for i in 3..310 {
            m.sample(4100, 10000, start + Duration::from_secs(i));
        }
        assert_eq!(m.hist.len(), 300);
        assert_eq!(m.n, 309);
        m.reset();
        assert!(m.hist.is_empty());
        assert_eq!(m.bar_rx, "0");
        assert!(!m.sample(0, 0, start + Duration::from_secs(400)));
    }
    #[test]
    fn counter_reset_does_not_produce_negative_rates() {
        let mut m = Model::default();
        m.reset();
        let t = Instant::now();
        m.sample(100, 200, t);
        m.sample(5, 7, t + Duration::from_secs(1));
        assert_eq!((m.rx, m.tx), (0., 0.));
    }
    #[test]
    fn compact_rates_round_half_up_like_the_presentation_contract() {
        assert_eq!(compact(2_500.), "3K");
        assert_eq!(compact(10_500_000.), "11M");
        assert_eq!(compact(1_250_000.), "1.3M");
        assert_eq!(compact(1_250_000_000.), "1.3G");
    }
}
