//! Disk temperature alert policy and an event-driven session delivery queue.
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
    time::{Duration, Instant},
};

const RENOTIFY: Duration = Duration::from_secs(30 * 60);
const EVERY: Duration = Duration::from_secs(30);
#[derive(Default)]
struct Disk {
    last: Option<Instant>,
    armed: bool,
}
#[derive(Default)]
pub struct Policy {
    disks: BTreeMap<String, Disk>,
    last_check: Option<Instant>,
}
impl Policy {
    pub fn check(&mut self, disks: &[Value], now: Instant) -> Vec<Value> {
        if self
            .last_check
            .is_some_and(|last| now.saturating_duration_since(last) < EVERY)
        {
            return Vec::new();
        }
        self.last_check = Some(now);
        let mut alerts = Vec::new();
        for d in disks.iter().take(128) {
            let Some(name) = d["name"].as_str().filter(|s| !s.is_empty()) else {
                continue;
            };
            if d["sensor"].as_str().is_none_or(str::is_empty) {
                continue;
            }
            let Some(temp) = d["temp"].as_f64().filter(|x| x.is_finite()) else {
                continue;
            };
            let max = d["tempMax"]
                .as_f64()
                .filter(|x| x.is_finite())
                .unwrap_or_else(|| {
                    if d["sensor"] == "nvme" {
                        75.
                    } else if d["rota"] == true {
                        55.
                    } else {
                        70.
                    }
                });
            let disk = self.disks.entry(name.to_owned()).or_insert(Disk {
                last: None,
                armed: true,
            });
            if temp < max - 3. {
                disk.armed = true;
            }
            if temp >= max
                && disk.armed
                && disk
                    .last
                    .is_none_or(|last| now.saturating_duration_since(last) > RENOTIFY)
            {
                disk.last = Some(now);
                disk.armed = false;
                let critical = d["tempCrit"].as_f64().is_some_and(|crit| temp >= crit);
                alerts.push(json!({"name":name,"model":d["model"].as_str().unwrap_or(""),"temp":temp,"max":max,"critical":critical}));
            }
        }
        alerts
    }
    pub fn restart_checks(&mut self) {
        self.last_check = None;
    }
}
pub struct Wake(OwnedFd);
impl Wake {
    pub fn new() -> Option<Self> {
        let fd = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
        (fd >= 0).then(|| Self(unsafe { OwnedFd::from_raw_fd(fd) }))
    }
    pub fn fd(&self) -> i32 {
        self.0.as_raw_fd()
    }
    pub fn signal(&self) {
        let n = 1u64;
        loop {
            let result = unsafe { libc::write(self.fd(), (&n as *const u64).cast(), 8) };
            if result >= 0
                || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted
            {
                break;
            }
        }
    }
    pub fn clear(&self) {
        let mut n = 0u64;
        loop {
            let result = unsafe { libc::read(self.fd(), (&mut n as *mut u64).cast(), 8) };
            if result >= 0
                || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted
            {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hysteresis_and_cooldown_require_both_time_and_cooling() {
        let mut p = Policy::default();
        let t = Instant::now();
        let disk = |temp| json!({"name":"nvme0n1","model":"Disk","sensor":"nvme","temp":temp,"tempMax":70,"tempCrit":80});
        assert_eq!(p.check(&[disk(80)], t)[0]["critical"], true);
        assert!(p.check(&[disk(65)], t + Duration::from_secs(10)).is_empty()); // throttled
        assert!(p.check(&[disk(67)], t + Duration::from_secs(30)).is_empty()); // boundary does not rearm
        assert!(p
            .check(&[disk(75)], t + Duration::from_secs(31 * 60))
            .is_empty());
        assert!(p
            .check(&[disk(66)], t + Duration::from_secs(32 * 60))
            .is_empty());
        let a = p.check(&[disk(75)], t + Duration::from_secs(33 * 60));
        assert_eq!(a.len(), 1);
        assert_eq!(a[0]["critical"], false);
    }
    #[test]
    fn missing_sensor_and_default_limits_are_handled_per_disk() {
        let mut p = Policy::default();
        let now = Instant::now();
        let alerts = p.check(
            &[
                json!({"name":"sda","sensor":"drivetemp","rota":true,"temp":55}),
                json!({"name":"sdb","sensor":null,"temp":100}),
                json!({"name":"ssd","sensor":"drivetemp","temp":70}),
                json!({"name":"nvme","sensor":"nvme","temp":75}),
            ],
            now,
        );
        assert_eq!(alerts.len(), 3);
        assert_eq!(
            alerts
                .iter()
                .map(|a| a["max"].as_f64().unwrap())
                .collect::<Vec<_>>(),
            vec![55., 70., 75.]
        );
    }
    #[test]
    fn clear_and_rearm_the_event_descriptor() {
        let w = Wake::new().unwrap();
        let mut fd = libc::pollfd {
            fd: w.fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        assert_eq!(unsafe { libc::poll(&mut fd, 1, 0) }, 0);
        w.signal();
        w.signal();
        assert_eq!(unsafe { libc::poll(&mut fd, 1, 0) }, 1);
        w.clear();
        assert_eq!(unsafe { libc::poll(&mut fd, 1, 0) }, 0);
        w.signal();
        assert_eq!(unsafe { libc::poll(&mut fd, 1, 0) }, 1);
    }
}
