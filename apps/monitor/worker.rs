//! One sleeping sampler for all Monitor windows and the shell's disk/history subscriptions.
//! Slow procfs/sysfs walks and journal writes never hold the UI snapshot mutex.
use super::{connections, disk_alerts, geo::Database, history::History, metrics, processes, read, sensors};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
    sync::{Arc, Condvar, Mutex, OnceLock},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
/// Interval between metric samples while a Monitor window or the shell needs them.
/// One second keeps the figures readable and the compositor's UI thread idle.
pub const SAMPLE_MS: u64 = 1000;
/// Samples retained for the charts: two minutes at `SAMPLE_MS`.
pub const SAMPLES: usize = 120;
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Want {
    pub processes: bool,
    pub connections: bool,
    pub geo: bool,
    pub voltage: bool,
    pub cooling: bool,
    pub detail: Option<(i32, u64)>,
}

#[cfg(test)]
mod disk_watch_tests {
    use super::*;
    #[test]
    fn published_health_reaches_sampler_and_older_results_are_ignored() {
        let root = std::env::temp_dir().join(format!("axia-monitor-publish-{}", std::process::id()));
        std::fs::create_dir_all(root.join("sys/block/sda/queue")).unwrap();
        std::fs::create_dir_all(root.join("run/udev/data")).unwrap();
        std::fs::create_dir_all(root.join("proc")).unwrap();
        std::fs::write(root.join("sys/block/sda/dev"), "8:0\n").unwrap();
        std::fs::write(root.join("sys/block/sda/size"), "1\n").unwrap();
        std::fs::write(root.join("run/udev/data/b8:0"), "E:ID_SERIAL_SHORT=serial\n").unwrap();
        std::fs::write(root.join("proc/diskstats"), "8 0 sda 0 0 0 0 0 0 0 0 0 0 0\n").unwrap();
        let service = Service::new(root.clone(), PathBuf::new());
        let lease = service.disk_watch();
        let disk = json!({"name":"sda","serial":"serial","size":512});
        service.disk_health(&disk, &json!({"health":"warning","t":200}));
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if lease.disks().is_some_and(|d| d[0]["health"] == "warning") { break; }
            assert!(Instant::now() < deadline, "health did not reach the sampler");
            std::thread::sleep(Duration::from_millis(10));
        }
        let before = service.snapshot().seq;
        service.disk_health(&disk, &json!({"health":"ok","t":100}));
        loop {
            if service.snapshot().seq > before { break; }
            assert!(Instant::now() < deadline, "older result was not processed");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(lease.disks().unwrap()[0]["health"], "warning");
        drop(lease);
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn smart_health_requires_current_device_identity() {
        let root = std::env::temp_dir().join(format!("axia-monitor-health-{}", std::process::id()));
        std::fs::create_dir_all(root.join("sys/block/sda")).unwrap();
        std::fs::create_dir_all(root.join("run/udev/data")).unwrap();
        std::fs::write(root.join("sys/block/sda/dev"), "8:0\n").unwrap();
        let udev = root.join("run/udev/data/b8:0");
        std::fs::write(&udev, "E:ID_SERIAL_SHORT=original\n").unwrap();
        let mut health = BTreeMap::new();
        health.insert("sda".into(), (json!({"serial":"original","size":512}), json!({"health":"warning"})));
        let mut sample = json!({"disk":{"disks":[{"name":"sda","size":512}]}});
        apply_disk_health(&root, &mut sample, &health);
        assert_eq!(sample["disk"]["disks"][0]["health"], "warning");
        assert!(sample.to_string().find("original").is_none());
        std::fs::write(&udev, "E:ID_SERIAL_SHORT=replacement\n").unwrap();
        apply_disk_health(&root, &mut sample, &health);
        assert_eq!(sample["disk"]["disks"][0]["health"], "unknown");
        std::fs::write(&udev, "E:ID_SERIAL_SHORT=original\n").unwrap();
        sample["disk"]["disks"][0]["size"] = json!(1024);
        apply_disk_health(&root, &mut sample, &health);
        assert_eq!(sample["disk"]["disks"][0]["health"], "unknown");
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn leases_do_not_disable_legacy_or_other_watchers() {
        let service = Service::new(
            PathBuf::from("/nonexistent-axia-monitor-test"),
            PathBuf::new(),
        );
        let one = service.disk_watch();
        let two = service.disk_watch();
        assert_eq!(service.state.lock().unwrap().disk_watchers, 2);
        service.watch(true);
        drop(one);
        assert_eq!(service.state.lock().unwrap().disk_watchers, 1);
        service.watch(false);
        assert_eq!(service.state.lock().unwrap().disk_watchers, 1);
        drop(two);
        let state = service.state.lock().unwrap();
        assert_eq!(state.disk_watchers, 0);
        assert!(!state.watch);
    }
}
#[derive(Clone, Default)]
pub struct Snapshot {
    pub seq: u64,
    /// Shared samples: publishing a snapshot clones handles, not every sample's JSON.
    pub samples: VecDeque<Arc<Value>>,
    pub processes: Value,
    pub connections: Value,
    pub sensors: Value,
    pub fan: Value,
    pub info: Value,
    /// Host, filesystems, addresses and battery (`system::collect`).
    pub system: Value,
    pub details: BTreeMap<(i32, u64), Value>,
    pub history: Value,
    pub result: Value,
    pub totals: Value,
    pub maps: BTreeMap<u64, Arc<super::charts::Raster>>,
}
pub enum Job {
    DiskHealth(Value, Value),
    Signal(i32, u64, String),
    FanForce(bool),
    Clear,
    Query(Value),
    Counts(Value),
    Totals,
    Map(u64, super::charts::MapView),
    Preferences,
}
struct State {
    snapshot: Arc<Snapshot>,
    clients: BTreeMap<u64, Want>,
    next: u64,
    watch: bool,
    thermal: bool,
    thermal_generation: u64,
    thermal_policy: disk_alerts::Policy,
    thermal_alerts: VecDeque<Value>,
    disk_watchers: usize,
    history: bool,
    allowed: bool,
    jobs: VecDeque<Job>,
}
pub struct Service {
    state: Mutex<State>,
    wake: Condvar,
    thermal_wake: Option<disk_alerts::Wake>,
}
pub struct Lease {
    pub service: Arc<Service>,
    pub id: u64,
}
/// Keeps the low-frequency disk sampler alive independently of legacy clients.
pub struct DiskWatchLease {
    service: Arc<Service>,
}
impl DiskWatchLease {
    pub fn disks(&self) -> Option<Value> {
        let snapshot = self.service.snapshot();
        snapshot.samples.back().and_then(|sample| {
            sample["disk"]["disks"]
                .as_array()
                .map(|_| sample["disk"]["disks"].clone())
        })
    }
}
impl Drop for DiskWatchLease {
    fn drop(&mut self) {
        let mut state = self.service.state.lock().unwrap_or_else(|e| e.into_inner());
        state.disk_watchers = state.disk_watchers.saturating_sub(1);
        drop(state);
        self.service.wake.notify_one();
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        self.service
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clients
            .remove(&self.id);
        self.service.wake.notify_one();
    }
}
pub fn wall() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(u64::MAX as u128) as u64
}
// Match the current udev identity before attaching a result to a sampled device.
// The serial stays internal and is never added to the public metrics JSON.
fn apply_disk_health(
    root: &std::path::Path,
    sample: &mut Value,
    health: &BTreeMap<String, (Value, Value)>,
) {
    let Some(disks) = sample["disk"]["disks"].as_array_mut() else {
        return;
    };
    for disk in disks {
        disk["health"] = json!("unknown");
        let Some(name) = disk["name"].as_str() else { continue };
        let Some((identity, summary)) = health.get(name) else { continue };
        let serial = identity["serial"].as_str().unwrap_or("");
        if serial.is_empty() || identity["size"] != disk["size"] {
            continue;
        }
        let dev = read(&root.join("sys/block").join(name).join("dev"), 64);
        let dev = dev.trim();
        if dev.is_empty() || !dev.bytes().all(|c| c.is_ascii_digit() || c == b':') {
            continue;
        }
        let udev = read(&root.join("run/udev/data").join(format!("b{dev}")), 65536);
        let current = udev.lines().find_map(|line| line.strip_prefix("E:ID_SERIAL_SHORT="));
        if current != Some(serial) {
            continue;
        }
        disk["health"] = json!(match summary["health"].as_str() {
            Some("ok") => "ok",
            Some("warning") => "warning",
            Some("failing") => "failing",
            _ => "unknown",
        });
    }
}
fn history_path() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .filter(|s| PathBuf::from(s).is_absolute())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|s| PathBuf::from(s).join(".local/state")))
        .map(|p| p.join("axia/net-history.bin"))
        .unwrap_or_default()
}
impl Service {
    pub fn shared() -> Arc<Self> {
        static SERVICE: OnceLock<Arc<Service>> = OnceLock::new();
        SERVICE
            .get_or_init(|| Self::new(PathBuf::from("/"), history_path()))
            .clone()
    }
    pub fn new(root: PathBuf, path: PathBuf) -> Arc<Self> {
        let service = Arc::new(Self {
            state: Mutex::new(State {
                snapshot: Arc::new(Snapshot::default()),
                clients: BTreeMap::new(),
                next: 1,
                watch: false,
                thermal: false,
                thermal_generation: 0,
                thermal_policy: disk_alerts::Policy::default(),
                thermal_alerts: VecDeque::new(),
                disk_watchers: 0,
                history: false,
                allowed: false,
                jobs: VecDeque::new(),
            }),
            wake: Condvar::new(),
            thermal_wake: disk_alerts::Wake::new(),
        });
        let copy = service.clone();
        thread::Builder::new()
            .name("axia-monitor".into())
            .spawn(move || copy.run(root, path))
            .expect("monitor worker");
        service
    }
    pub fn lease(self: &Arc<Self>) -> Lease {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let id = state.next;
        state.next = state.next.wrapping_add(1).max(1);
        state.clients.insert(id, Want::default());
        drop(state);
        self.wake.notify_one();
        Lease {
            service: self.clone(),
            id,
        }
    }
    pub fn snapshot(&self) -> Arc<Snapshot> {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .snapshot
            .clone()
    }
    pub fn update(&self, lease: &Lease, want: Want) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let changed = state.clients.get_mut(&lease.id).is_some_and(|w| {
            if *w == want {
                return false;
            }
            *w = want;
            true
        });
        drop(state);
        if changed {
            self.wake.notify_one();
        }
    }
    pub fn legacy(&self, on: bool, want: Option<Want>) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if on {
            if let Some(w) = want {
                state.clients.insert(0, w);
            } else {
                state.clients.entry(0).or_default();
            }
        } else {
            state.clients.remove(&0);
        }
        drop(state);
        self.wake.notify_one();
    }
    pub fn watch(&self, on: bool) {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).watch = on;
        self.wake.notify_one();
    }
    pub fn thermal_fd(&self) -> i32 {
        self.thermal_wake.as_ref().map_or(-1, disk_alerts::Wake::fd)
    }
    pub fn thermal_watch(&self, on: bool) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.thermal != on {
            state.thermal = on;
            state.thermal_generation = state.thermal_generation.wrapping_add(1);
            state.thermal_policy.restart_checks();
            if !on {
                state.thermal_alerts.clear();
                if let Some(wake) = &self.thermal_wake { wake.clear(); }
            }
            self.wake.notify_one();
        }
    }
    pub fn thermal_take(&self) -> Vec<Value> {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(wake) = &self.thermal_wake { wake.clear(); }
        state.thermal_alerts.drain(..).collect()
    }
    pub fn disk_watch(self: &Arc<Self>) -> DiskWatchLease {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).disk_watchers += 1;
        self.wake.notify_one();
        DiskWatchLease { service: self.clone() }
    }
    pub fn history(&self, on: bool) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let changed = state.history != on;
        state.history = on;
        drop(state);
        if changed {
            self.wake.notify_one();
        }
    }
    pub fn allowed(&self, on: bool) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.allowed = on;
        if on {
            state.jobs.push_back(Job::Preferences);
        }
        drop(state);
        self.wake.notify_one();
    }
    pub fn recording(&self) -> bool {
        let state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.allowed && state.history
    }
    pub fn job(&self, job: Job) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.jobs.len() < 128 {
            state.jobs.push_back(job);
        }
        drop(state);
        self.wake.notify_one();
    }
    pub fn disk_health(&self, disk: &Value, summary: &Value) {
        let Some(name) = disk["name"].as_str() else { return };
        if name.is_empty() || name.len() > 32 || !name.bytes().all(|c| c.is_ascii_alphanumeric()) {
            return;
        }
        self.job(Job::DiskHealth(disk.clone(), summary.clone()));
    }
    fn run(&self, root: PathBuf, path: PathBuf) {
        let start = Instant::now();
        let mut sampler = metrics::Sampler::default();
        let mut disk_health: BTreeMap<String, (Value, Value)> = BTreeMap::new();
        let mut proc = processes::Collector::default();
        let mut snapshot = Snapshot {
            info: metrics::info(&root),
            ..Default::default()
        };
        let mut history = History::new(path);
        let mut previous_net = None;
        let mut previous_counts: BTreeMap<String, (u64, u64)> = BTreeMap::new();
        let mut last_sample = Instant::now() - Duration::from_secs(30);
        let mut last_second = Instant::now() - Duration::from_secs(5);
        let mut last_sensor = Instant::now() - Duration::from_secs(5);
        let mut last_history = Instant::now() - Duration::from_secs(5);
        let mut last_system = Instant::now() - Duration::from_secs(30);
        let mut last_thermal_generation = 0;
        let mut geo = None;
        let mut geo_tried = false;
        loop {
            let (wants, watch, thermal, thermal_generation, enabled, jobs) = {
                let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
                while state.clients.is_empty()
                    && !state.watch
                    && !state.thermal
                    && state.disk_watchers == 0
                    && !(state.allowed && state.history)
                    && state.jobs.is_empty()
                {
                    state = self.wake.wait(state).unwrap_or_else(|e| e.into_inner());
                    previous_net = None;
                    sampler = metrics::Sampler::default();
                    last_sample = Instant::now() - Duration::from_secs(30);
                }
                let jobs = state.jobs.drain(..).collect::<Vec<_>>();
                snapshot.maps.retain(|id, _| state.clients.contains_key(id));
                (
                    state.clients.values().cloned().collect::<Vec<_>>(),
                    state.watch || state.disk_watchers > 0,
                    state.thermal,
                    state.thermal_generation,
                    state.allowed && state.history,
                    jobs,
                )
            };
            if thermal && thermal_generation != last_thermal_generation {
                last_sample = Instant::now() - Duration::from_secs(30);
            }
            last_thermal_generation = thermal_generation;
            let now = wall();
            if history.enabled && !enabled {
                let _ = history.save(now / 1000 + 60);
            }
            history.enabled = enabled;
            let active = !wants.is_empty();
            let collect_procs = wants.iter().any(|w| w.processes);
            let collect_conns = wants.iter().any(|w| w.connections);
            let locate = wants.iter().any(|w| w.connections && w.geo);
            // Readers rebuild their views when `seq` moves: publish only new data.
            let mut changed = !jobs.is_empty();
            for job in jobs {
                match job {
                    Job::DiskHealth(disk, summary) => {
                        let name = disk["name"].as_str().unwrap_or("").to_owned();
                        let newer = disk_health.get(&name).is_none_or(|(_, old)| {
                            summary["t"].as_u64().unwrap_or(0) >= old["t"].as_u64().unwrap_or(0)
                        });
                        if newer && (disk_health.len() < 128 || disk_health.contains_key(&name)) {
                            disk_health.insert(name, (disk, summary));
                            if let Some(sample) = snapshot.samples.back_mut() {
                                apply_disk_health(&root, Arc::make_mut(sample), &disk_health);
                            }
                        }
                    }
                    Job::FanForce(on) => {
                        snapshot.result = json!({"error":super::fan::force(on).err()});
                        snapshot.fan = super::fan::status();
                    }
                    Job::Preferences => {
                        let path = std::env::var_os("XDG_CONFIG_HOME")
                            .map(PathBuf::from)
                            .or_else(|| {
                                std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"))
                            })
                            .map(|p| p.join("axia/settings.json"));
                        let prefs: Value = path
                            .and_then(|p| serde_json::from_str(&read(&p, 1 << 20)).ok())
                            .unwrap_or(Value::Null);
                        self.state.lock().unwrap_or_else(|e| e.into_inner()).history =
                            prefs["monitor"]["history"] != false;
                    }
                    Job::Map(id, q) => {
                        static LAND: OnceLock<Vec<Vec<(f64, f64)>>> = OnceLock::new();
                        let rings = LAND.get_or_init(|| {
                            super::geo::outlines(include_bytes!("../../assets/monitor/land.bin"))
                                .unwrap_or_default()
                        });
                        let raster = super::charts::world(
                            q.width,
                            280,
                            rings,
                            &q.places,
                            q.home,
                            q.lon,
                            q.lat,
                            q.zoom,
                            q.generation,
                        );
                        snapshot.maps.insert(id, Arc::new(raster));
                    }
                    Job::Totals => {
                        let total = metrics::net(&read(&root.join("proc/net/dev"), 65536))
                            .into_iter()
                            .filter(|(n, _)| n != "lo")
                            .fold((0u64, 0u64), |(rx, tx), (_, v)| {
                                (rx.saturating_add(v.0), tx.saturating_add(v.1))
                            });
                        snapshot.totals = json!({"rx":total.0,"tx":total.1,"t":now});
                    }
                    Job::Signal(pid, st, kind) => {
                        snapshot.result =
                            json!({"pid":pid,"error":processes::signal(pid,st,&kind).err()});
                    }
                    Job::Clear => {
                        snapshot.result = json!({"cleared":history.clear()});
                        snapshot.history = Value::Null;
                    }
                    Job::Query(args) => {
                        snapshot.history = history.query(
                            args["from"].as_u64().unwrap_or(now / 1000 - 3600),
                            args["step"].as_u64().unwrap_or(60),
                            args["n"].as_u64().unwrap_or(60).min(1500) as usize,
                            args["app"].as_str().unwrap_or(""),
                            now / 1000,
                        );
                    }
                    Job::Counts(counts) => {
                        if let Some(map) = counts.as_object() {
                            for (app, v) in map.iter().take(1024) {
                                let current =
                                    (v[2].as_u64().unwrap_or(0), v[3].as_u64().unwrap_or(0));
                                if let Some(old) = previous_counts.insert(app.clone(), current) {
                                    history.add(
                                        now / 1000,
                                        app,
                                        if current.0 >= old.0 {
                                            current.0 - old.0
                                        } else {
                                            current.0
                                        },
                                        if current.1 >= old.1 {
                                            current.1 - old.1
                                        } else {
                                            current.1
                                        },
                                    );
                                }
                            }
                        }
                    }
                }
            }
            if last_sensor.elapsed() >= Duration::from_secs(if active { 2 } else { 30 }) {
                snapshot.sensors = sensors::collect(&root);
                if root == std::path::Path::new("/") && wants.iter().any(|w| w.cooling) {
                    snapshot.fan = super::fan::status();
                }
                snapshot.sensors["t"] = json!(now);
                last_sensor = Instant::now();
                changed = true;
            }
            if active && last_system.elapsed() >= Duration::from_secs(5) {
                snapshot.system = super::system::collect(&root);
                last_system = Instant::now();
                changed = true;
            }
            let sample_interval = Duration::from_millis(if active { SAMPLE_MS } else { 30_000 });
            let mut thermal_sample = None;
            if (active || watch || thermal) && last_sample.elapsed() >= sample_interval {
                last_sample = Instant::now();
                let mut sample = sampler.sample(
                    &root,
                    start.elapsed().as_secs_f64() + 0.001,
                    now,
                    &snapshot.sensors,
                );
                apply_disk_health(&root, &mut sample, &disk_health);
                let sample = Arc::new(sample);
                if thermal { thermal_sample = Some(sample.clone()); }
                changed = true;
                if active {
                    snapshot.samples.push_back(sample);
                    while snapshot.samples.len() > SAMPLES {
                        snapshot.samples.pop_front();
                    }
                } else {
                    snapshot.samples.clear();
                    snapshot.samples.push_back(sample);
                }
            }
            if last_second.elapsed() >= Duration::from_secs(1) {
                if collect_procs {
                    snapshot.processes = proc.scan(&root, start.elapsed().as_secs_f64());
                } else {
                    snapshot.processes = Value::Null;
                }
                if locate && !geo_tried {
                    geo_tried = true;
                    geo = Database::parse(
                        include_bytes!("../../assets/monitor/geoip-country.mmdb").to_vec(),
                    );
                }
                if collect_conns {
                    snapshot.connections =
                        connections::collect(&root, if locate { geo.as_ref() } else { None });
                    snapshot.connections["t"] = json!(now);
                } else {
                    snapshot.connections = Value::Null;
                    geo = None;
                    geo_tried = false;
                }
                snapshot.details.clear();
                for (pid, st) in wants.iter().filter_map(|w| w.detail).take(16) {
                    snapshot
                        .details
                        .insert((pid, st), processes::detail(&root, pid, st));
                }
                last_second = Instant::now();
                changed |= collect_procs || collect_conns || !snapshot.details.is_empty();
            }
            if enabled && last_history.elapsed() >= Duration::from_secs(5) {
                let nets = metrics::net(&read(&root.join("proc/net/dev"), 65536));
                let total = nets
                    .iter()
                    .filter(|(n, _)| n.as_str() != "lo")
                    .fold((0u64, 0u64), |(rx, tx), (_, v)| {
                        (rx.saturating_add(v.0), tx.saturating_add(v.1))
                    });
                if let Some(old) = previous_net {
                    let old: (u64, u64) = old;
                    history.add(
                        now / 1000,
                        "",
                        total.0.saturating_sub(old.0),
                        total.1.saturating_sub(old.1),
                    );
                }
                previous_net = Some(total);
                let _ = history.save(now / 1000);
                last_history = Instant::now();
            } else if !enabled {
                previous_net = None;
            }
            let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if state.thermal && state.thermal_generation == thermal_generation {
                if let Some(disks) = thermal_sample.as_ref().and_then(|s| s["disk"]["disks"].as_array()) {
                    let alerts = state.thermal_policy.check(disks, Instant::now());
                    let mut queued = false;
                    for alert in alerts {
                        if state.thermal_alerts.len() >= 128 { break; }
                        state.thermal_alerts.push_back(alert);
                        queued = true;
                    }
                    if queued { if let Some(wake) = &self.thermal_wake { wake.signal(); } }
                }
            }
            if changed {
                snapshot.seq = snapshot.seq.wrapping_add(1);
                state.snapshot = Arc::new(snapshot.clone());
            }
            let delay = if active {
                Duration::from_millis(SAMPLE_MS).saturating_sub(last_sample.elapsed())
            } else if enabled {
                Duration::from_secs(5)
            } else {
                Duration::from_secs(30)
            };
            let _ = self
                .wake
                .wait_timeout(state, delay)
                .unwrap_or_else(|e| e.into_inner());
        }
    }
}
