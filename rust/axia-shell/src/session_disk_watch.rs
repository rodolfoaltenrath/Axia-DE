//! Resident disk-temperature sampling and alert scheduling.
use super::disk_policy::DiskWatch;
use axia_state::{Reader, Subscription};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const INTERVAL: Duration = Duration::from_secs(30);
const HEALTH_FIRST: Duration = Duration::from_secs(3 * 60);
const HEALTH_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

/// Match the whole-disk names accepted by the existing SMART service.
fn smartable(name: &str) -> bool {
    let b = name.as_bytes();
    if b.starts_with(b"sd") || b.starts_with(b"hd") {
        return (3..=5).contains(&b.len()) && b[2..].iter().all(u8::is_ascii_lowercase);
    }
    let Some(rest) = name.strip_prefix("nvme") else {
        return false;
    };
    let Some((controller, namespace)) = rest.split_once('n') else {
        return false;
    };
    let digits = |s: &str| (1..=3).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
    digits(controller) && digits(namespace)
}

fn health_candidates(disks: &Value, samples: Option<&Value>) -> Vec<Value> {
    let awake = samples.and_then(Value::as_array);
    disks
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|disk| {
            let name = disk["name"].as_str()?;
            if disk["transport"] == "loop" || !smartable(name) {
                return None;
            }
            let active = awake.is_some_and(|samples| {
                samples
                    .iter()
                    .any(|sample| sample["name"] == name && sample["awake"] == true)
            });
            Some(json!({"disk":disk,"awake":active}))
        })
        .collect()
}

trait Sampler {
    fn enable(&mut self, enabled: bool);
    fn disks(&self) -> Option<Value>;
}
#[derive(Default)]
struct Monitor(Option<axia_app_monitor::DiskWatchLease>);
impl Sampler for Monitor {
    fn enable(&mut self, enabled: bool) {
        if enabled && self.0.is_none() {
            self.0 = Some(axia_app_monitor::watch_disks());
        } else if !enabled {
            self.0 = None;
        }
    }
    fn disks(&self) -> Option<Value> {
        self.0.as_ref().and_then(|lease| lease.disks())
    }
}
#[cfg(feature = "disk-watch-test")]
struct TestSampler(Value);
#[cfg(feature = "disk-watch-test")]
impl Sampler for TestSampler {
    fn enable(&mut self, _: bool) {}
    fn disks(&self) -> Option<Value> {
        Some(self.0.clone())
    }
}

pub(crate) struct Service {
    home: String,
    prefs: Reader<Value>,
    changes: Subscription,
    sampler: Box<dyn Sampler>,
    policy: DiskWatch,
    enabled: Option<bool>,
    until: Option<Instant>,
    health_until: Instant,
}
impl Service {
    /// Accept one completed health read, update the profile and return worsening health.
    pub(crate) fn health(&mut self, input: &Value) -> Result<Option<Value>, &'static str> {
        let disk = &input["disk"];
        let summary = &input["summary"];
        let name = disk["name"]
            .as_str()
            .filter(|name| {
                !name.is_empty()
                    && name.len() <= 31
                    && name
                        .bytes()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            })
            .ok_or("invalid disk")?;
        let health = summary["health"].as_str().unwrap_or("");
        let rank = |value: &str| match value {
            "ok" => Some(1),
            "warning" => Some(2),
            "failing" => Some(3),
            _ => None,
        };
        let Some(current) = rank(health) else {
            return Ok(None);
        };
        if summary["standby"] == true || self.prefs.read()["monitor"]["diskAlerts"] == false {
            return Ok(None);
        }
        let field = |key: &str| {
            disk[key]
                .as_str()
                .filter(|s| !s.is_empty() && s.len() <= 256)
                .unwrap_or(name)
        };
        let key = format!("{}|{}", field("model"), field("serial"));
        let old = self.prefs.read()["monitor"]["diskHealth"][&key]
            .as_str()
            .unwrap_or("")
            .to_owned();
        if old == health {
            return Ok(None);
        }
        let saved = crate::settings::with(&self.home, |settings| {
            if !settings.initialized() {
                return false;
            }
            let mut monitor = settings.reader().read()["monitor"].clone();
            if !monitor.is_object() {
                monitor = json!({});
            }
            if !monitor["diskHealth"].is_object() {
                monitor["diskHealth"] = json!({});
            }
            monitor["diskHealth"][&key] = json!(health);
            settings.set("monitor", &monitor)
        });
        if !saved {
            return Ok(None);
        }
        Ok((current > rank(&old).unwrap_or(1)).then(|| json!({"disk":disk,"health":health})))
    }
    #[cfg(feature = "disk-watch-test")]
    pub(crate) fn inject(&mut self, disks: Value, now: Instant) -> bool {
        if disks.as_array().is_none_or(|disks| disks.len() > 4096) {
            return false;
        }
        self.sampler = Box::new(TestSampler(disks));
        self.until = Some(now);
        true
    }
    pub(crate) fn new(home: &str) -> Self {
        let home = crate::settings::profile(home);
        let prefs = crate::settings::with(&home, |settings| settings.reader());
        let changes = prefs.subscribe();
        Self {
            home,
            prefs,
            changes,
            sampler: Box::<Monitor>::default(),
            policy: DiskWatch::default(),
            enabled: None,
            until: None,
            health_until: Instant::now() + HEALTH_FIRST,
        }
    }
    pub(crate) fn matches(&self, home: &str) -> bool {
        self.home == crate::settings::profile(home)
    }
    pub(crate) fn wait(&self, now: Instant) -> Option<f64> {
        if self.enabled.is_none() || self.changes.pending() {
            return Some(0.);
        }
        let temp = self
            .until
            .map(|until| until.saturating_duration_since(now).as_secs_f64() * 1000.);
        let health = (self.enabled == Some(true)).then(|| {
            self.health_until
                .saturating_duration_since(now)
                .as_secs_f64()
                * 1000.
        });
        temp.into_iter().chain(health).reduce(f64::min)
    }
    pub(crate) fn health_scan(&self) -> Vec<Value> {
        let disks = axia_codecs::disk_list_snapshot_json()
            .and_then(|data| serde_json::from_slice::<Value>(&data).ok());
        match disks {
            Some(disks) => health_candidates(&disks, self.sampler.disks().as_ref()),
            None => Vec::new(),
        }
    }
    pub(crate) fn health_due(&mut self, now: Instant) -> bool {
        if self.enabled != Some(true) || now < self.health_until {
            return false;
        }
        self.health_until = now + HEALTH_INTERVAL;
        true
    }
    pub(crate) fn tick(&mut self, now: Instant, wall: i64) -> Vec<Value> {
        self.changes.take();
        let enabled = self.prefs.read()["monitor"]["diskAlerts"] != false;
        let changed = self.enabled != Some(enabled);
        if changed {
            self.sampler.enable(enabled);
            self.enabled = Some(enabled);
            self.until = enabled.then_some(now);
        }
        if !enabled || !self.until.is_some_and(|until| now >= until) {
            return Vec::new();
        }
        self.until = Some(now + INTERVAL);
        let Some(disks) = self.sampler.disks() else {
            return Vec::new();
        };
        let Ok(result) = self.policy.request(&json!({"now":wall,"disks":disks})) else {
            return Vec::new();
        };
        result["alerts"].as_array().cloned().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    #[derive(Default)]
    struct FakeState {
        enabled: Vec<bool>,
        samples: Option<Value>,
        reads: usize,
    }
    struct Fake(Rc<RefCell<FakeState>>);
    impl Sampler for Fake {
        fn enable(&mut self, enabled: bool) {
            self.0.borrow_mut().enabled.push(enabled);
        }
        fn disks(&self) -> Option<Value> {
            let mut s = self.0.borrow_mut();
            s.reads += 1;
            s.samples.clone()
        }
    }
    #[test]
    fn health_scan_selects_whole_disks_and_only_marks_sampled_activity() {
        let disks = json!([
            {"name":"sda","rotational":true}, {"name":"hdb"},
            {"name":"nvme0n1"}, {"name":"nvme00n01"},
            {"name":"sda1"}, {"name":"nvme0n1p1"}, {"name":"sdc","transport":"loop"},
            {"name":"nvme١n1"}, {"name":"sdAAAA"}, {"name":"/dev/sda"}, {}
        ]);
        let samples = json!([{"name":"sda","awake":true}, {"name":"hdb","awake":false}]);
        let candidates = health_candidates(&disks, Some(&samples));
        assert_eq!(candidates.len(), 4);
        assert_eq!(candidates[0]["awake"], true);
        assert_eq!(candidates[1]["awake"], false);
        assert_eq!(candidates[2]["awake"], false);
        assert_eq!(health_candidates(&disks, None)[0]["awake"], false);
    }

    #[test]
    fn resident_scheduler_obeys_preferences_and_only_samples_when_due() {
        let path = std::env::temp_dir().join(format!("axia-disk-watch-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        let home = path.to_str().unwrap();
        crate::settings::with(home, |settings| {
            settings
                .command(&json!({"cmd":"initialize","text":r#"{"monitor":{"diskAlerts":true}}"#}))
        });
        let mut service = Service::new(home);
        let state = Rc::new(RefCell::new(FakeState {
            samples: Some(json!([{"name":"sda","sensor":"ata","temp":70}])),
            ..Default::default()
        }));
        service.sampler = Box::new(Fake(state.clone()));
        let now = Instant::now();
        assert_eq!(service.wait(now), Some(0.));
        let effects = service.tick(now, 1_800_001);
        assert_eq!(effects[0]["disk"]["name"], "sda");
        assert_eq!(state.borrow().enabled, [true]);
        assert_eq!(service.wait(now), Some(30_000.));
        assert!(service
            .tick(now + Duration::from_secs(1), 1_801_001)
            .is_empty());
        assert_eq!(state.borrow().reads, 1);
        crate::settings::with(home, |s| {
            s.command(&json!({"cmd":"patch","patch":{"showHiddenFiles":true}}))
        });
        assert_eq!(service.wait(now + Duration::from_secs(1)), Some(0.));
        assert!(service
            .tick(now + Duration::from_secs(1), 1_801_001)
            .is_empty());
        assert_eq!(state.borrow().reads, 1);
        crate::settings::with(home, |s| {
            s.command(&json!({"cmd":"patch","patch":{"monitor":{"diskAlerts":false}}}))
        });
        assert!(service
            .tick(now + Duration::from_secs(2), 1_802_001)
            .is_empty());
        assert_eq!(state.borrow().enabled, [true, false]);
        assert_eq!(service.wait(now + Duration::from_secs(60)), None);
        crate::settings::with(home, |s| {
            s.command(&json!({"cmd":"patch","patch":{"monitor":{"diskAlerts":true}}}))
        });
        assert!(service
            .tick(now + Duration::from_secs(60), 1_860_001)
            .is_empty());
        assert_eq!(state.borrow().enabled, [true, false, true]);
        assert_eq!(state.borrow().reads, 2);
        let _ = std::fs::remove_dir_all(path);
    }

    #[test]
    fn health_changes_persist_and_alert_only_on_worsening() {
        let path = std::env::temp_dir().join(format!("axia-disk-health-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        let home = path.to_str().unwrap();
        crate::settings::with(home, |s| {
            s.command(&json!({"cmd":"initialize","text":r#"{"monitor":{"diskAlerts":true,"custom":42}}"#}))
        });
        let mut service = Service::new(home);
        let disk = json!({"name":"sda","model":"Drive","serial":"ABC"});
        let check = |service: &mut Service, health: &str, standby: bool| {
            service
                .health(&json!({"disk":disk,"summary":{"health":health,"standby":standby}}))
                .unwrap()
        };
        assert!(check(&mut service, "ok", false).is_none());
        assert!(check(&mut service, "warning", true).is_none());
        assert!(check(&mut service, "unknown", false).is_none());
        assert_eq!(
            check(&mut service, "warning", false).unwrap()["health"],
            "warning"
        );
        assert!(check(&mut service, "warning", false).is_none());
        assert!(check(&mut service, "ok", false).is_none());
        assert_eq!(
            check(&mut service, "failing", false).unwrap()["disk"]["name"],
            "sda"
        );
        assert_eq!(
            service.prefs.read()["monitor"]["diskHealth"]["Drive|ABC"],
            "failing"
        );
        assert_eq!(service.prefs.read()["monitor"]["custom"], 42);
        crate::settings::with(home, |s| {
            s.command(&json!({"cmd":"patch","patch":{"monitor":{"diskAlerts":false,"diskHealth":{"Drive|ABC":"failing"}}}}))
        });
        assert!(check(&mut service, "ok", false).is_none());
        assert_eq!(
            service.prefs.read()["monitor"]["diskHealth"]["Drive|ABC"],
            "failing"
        );
        assert!(service
            .health(&json!({"disk":{"name":"../sda"},"summary":{"health":"ok"}}))
            .is_err());
        let _ = std::fs::remove_dir_all(path);
    }

    #[test]
    fn health_schedule_has_no_idle_timer_and_resumes_when_enabled() {
        let path = std::env::temp_dir().join(format!("axia-disk-schedule-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        let home = path.to_str().unwrap();
        crate::settings::with(home, |s| {
            s.command(&json!({"cmd":"initialize","text":r#"{"monitor":{"diskAlerts":true}}"#}))
        });
        let mut service = Service::new(home);
        service.sampler = Box::new(Fake(Rc::new(RefCell::new(FakeState::default()))));
        let now = Instant::now();
        service.health_until = now + HEALTH_FIRST;
        service.tick(now, 1_800_001);
        assert!(!service.health_due(now + HEALTH_FIRST - Duration::from_millis(1)));
        assert!(service.health_due(now + HEALTH_FIRST));
        assert!(!service.health_due(now + HEALTH_FIRST));
        assert!(
            !service.health_due(now + HEALTH_FIRST + HEALTH_INTERVAL - Duration::from_millis(1))
        );
        crate::settings::with(home, |s| {
            s.command(&json!({"cmd":"patch","patch":{"monitor":{"diskAlerts":false}}}))
        });
        service.tick(now + HEALTH_FIRST, 2_000_000);
        assert_eq!(service.wait(now + HEALTH_FIRST + HEALTH_INTERVAL), None);
        assert!(!service.health_due(now + HEALTH_FIRST + HEALTH_INTERVAL));
        crate::settings::with(home, |s| {
            s.command(&json!({"cmd":"patch","patch":{"monitor":{"diskAlerts":true}}}))
        });
        service.tick(now + HEALTH_FIRST + HEALTH_INTERVAL, 24_000_000);
        assert!(service.health_due(now + HEALTH_FIRST + HEALTH_INTERVAL));
        let _ = std::fs::remove_dir_all(path);
    }
}
