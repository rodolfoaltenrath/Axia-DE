//! Resident disk-temperature sampling and alert scheduling.
use super::disk_policy::DiskWatch;
use axia_state::{Reader, Subscription};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const INTERVAL: Duration = Duration::from_secs(30);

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
}
impl Service {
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
        }
    }
    pub(crate) fn matches(&self, home: &str) -> bool {
        self.home == crate::settings::profile(home)
    }
    pub(crate) fn wait(&self, now: Instant) -> Option<f64> {
        if self.enabled.is_none() || self.changes.pending() {
            return Some(0.);
        }
        self.until
            .map(|until| until.saturating_duration_since(now).as_secs_f64() * 1000.)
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
}
