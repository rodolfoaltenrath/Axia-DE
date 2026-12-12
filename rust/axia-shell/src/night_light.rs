//! Session-wide Night Light policy, driven by native preferences and the compositor clock.
use axia_state::{Reader, Subscription};
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    time::{Duration, Instant},
};

const NEUTRAL: i32 = 6500;
const DEFAULT_TEMP: f64 = 3400.;
const DEFAULT_FROM: f64 = 1320.;
const DEFAULT_TO: f64 = 420.;
const DAY: f64 = 1440.;
const SLOW: Duration = Duration::from_secs(300);
const FADE: Duration = Duration::from_secs(30);
const PREVIEW: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug)]
struct Time {
    wall: i64,
    minute: f64,
    sun: Option<(f64, f64)>,
}
#[derive(Debug)]
struct Target {
    kelvin: i32,
    amount: f64,
    fading: bool,
    manual_until: Option<i64>,
    scheduled: bool,
}
fn number(value: &Value, default: f64) -> f64 {
    value.as_f64().filter(|v| v.is_finite()).unwrap_or(default)
}
fn window(prefs: &Value, time: Time) -> Option<(f64, f64)> {
    match prefs["schedule"].as_str().unwrap_or("off") {
        "custom" => Some((
            number(&prefs["from"], DEFAULT_FROM),
            number(&prefs["to"], DEFAULT_TO),
        )),
        "sun" => Some(time.sun.unwrap_or((DEFAULT_FROM, DEFAULT_TO))),
        _ => None,
    }
}
fn amount(now: f64, from: f64, to: f64, fade: f64) -> f64 {
    let length = (to - from).rem_euclid(DAY);
    if length == 0. {
        return 0.;
    }
    let elapsed = (now - from).rem_euclid(DAY);
    if elapsed >= length {
        return 0.;
    }
    if fade <= 0. {
        return 1.;
    }
    (elapsed / fade)
        .min((length - elapsed) / fade)
        .clamp(0., 1.)
}
fn target(prefs: &Value, time: Time) -> Target {
    let range = window(prefs, time);
    let scheduled = range.is_some_and(|(from, to)| amount(time.minute, from, to, 0.) > 0.);
    let mut level = range.map_or(0., |(from, to)| amount(time.minute, from, to, 30.));
    let manual_until = prefs["manual"]["until"]
        .as_f64()
        .filter(|until| until.is_finite() && *until > time.wall as f64 && *until <= i64::MAX as f64)
        .map(|until| until.ceil() as i64);
    if manual_until.is_some() {
        level = if prefs["manual"]["on"] == true {
            1.
        } else {
            0.
        };
    }
    let temp = number(&prefs["temp"], DEFAULT_TEMP).clamp(1000., NEUTRAL as f64);
    Target {
        kelvin: (NEUTRAL as f64 - (NEUTRAL as f64 - temp) * level).round() as i32,
        amount: level,
        fading: level > 0. && level < 1.,
        manual_until,
        scheduled,
    }
}
fn local_zone() -> String {
    std::fs::read_link("/etc/localtime")
        .ok()
        .and_then(|p| {
            p.to_str()
                .and_then(|s| s.split_once("zoneinfo/").map(|(_, z)| z.to_owned()))
        })
        .unwrap_or_else(|| "UTC".into())
}
fn wall_time(wall: i64, sun: bool) -> Time {
    unsafe extern "C" {
        fn tzset();
    }
    unsafe {
        tzset();
    }
    let local = axia_native::clock::local(wall);
    let minute = local.tm_hour as f64 * 60. + local.tm_min as f64 + local.tm_sec as f64 / 60.;
    let sun = if sun {
        let zone = local_zone();
        axia_codecs::night::sun_for_zone(
            zone.as_bytes(),
            local.tm_year + 1900,
            local.tm_mon + 1,
            local.tm_mday,
        )
        .map(|(rise, set)| {
            let mut utc = local;
            utc.tm_hour = 0;
            utc.tm_min = 0;
            utc.tm_sec = 0;
            let midnight = unsafe { libc::timegm(&mut utc) } as i64 * 1000;
            let at = |m: f64| {
                let t = axia_native::clock::local(midnight + (m * 60_000.) as i64);
                (t.tm_hour * 60 + t.tm_min) as f64
            };
            (at(set), at(rise))
        })
    } else {
        None
    };
    Time { wall, minute, sun }
}
trait Hardware {
    fn temperature(&mut self) -> i32;
    fn set(&mut self, kelvin: i32);
}
struct Platform;
#[cfg(not(any(test, feature = "night-test")))]
impl Hardware for Platform {
    fn temperature(&mut self) -> i32 {
        unsafe extern "C" {
            fn display_temperature() -> i32;
        }
        unsafe { display_temperature() }
    }
    fn set(&mut self, kelvin: i32) {
        unsafe extern "C" {
            fn display_set_temperature(k: i32);
        }
        unsafe { display_set_temperature(kelvin) }
    }
}
#[cfg(any(test, feature = "night-test"))]
thread_local! { static TEST_TEMP: RefCell<(i32,Vec<i32>)> = const { RefCell::new((NEUTRAL,Vec::new())) }; }
#[cfg(test)]
thread_local! { static TEST_HOOK: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) }; }
#[cfg(any(test, feature = "night-test"))]
impl Hardware for Platform {
    fn temperature(&mut self) -> i32 {
        TEST_TEMP.with(|state| state.borrow().0)
    }
    fn set(&mut self, kelvin: i32) {
        TEST_TEMP.with(|state| {
            let mut state = state.borrow_mut();
            state.0 = kelvin.clamp(1000, NEUTRAL);
            let current = state.0;
            state.1.push(current);
        });
        #[cfg(test)]
        if let Some(hook) = TEST_HOOK.with(|hook| hook.borrow_mut().take()) {
            hook();
        }
    }
}
struct Service {
    home: String,
    prefs: Reader<Value>,
    changes: Subscription,
    last: Option<Value>,
    until: Option<Instant>,
    force: bool,
    pending_preview: Option<i32>,
    preview_until: Option<Instant>,
}
impl Service {
    fn new(home: &str) -> Self {
        let home = crate::settings::profile(home);
        let prefs = crate::settings::with(&home, |settings| settings.reader());
        let changes = prefs.subscribe();
        Self {
            home,
            prefs,
            changes,
            last: None,
            until: None,
            force: true,
            pending_preview: None,
            preview_until: None,
        }
    }
    fn night(&self) -> Value {
        self.prefs.read()["night"].clone()
    }
    fn wait(&self, now: Instant) -> Option<f64> {
        if self.force || self.changes.pending() || self.pending_preview.is_some() {
            return Some(0.);
        }
        [self.until, self.preview_until]
            .into_iter()
            .flatten()
            .map(|until| until.saturating_duration_since(now).as_secs_f64() * 1000.)
            .reduce(f64::min)
    }
    fn plan(&mut self, now: Instant, time: Time) -> Option<i32> {
        let changed = self.changes.take();
        let prefs = self.night();
        let due = self.until.is_some_and(|until| now >= until);
        if !self.force && !due && (changed.is_none() || self.last.as_ref() == Some(&prefs)) {
            return None;
        }
        self.force = false;
        self.last = Some(prefs.clone());
        let target = target(&prefs, time);
        let enabled = window(&prefs, time).is_some() || target.manual_until.is_some();
        self.until = enabled.then(|| {
            let mut delay = if target.fading { FADE } else { SLOW };
            if let Some(until) = target.manual_until {
                delay = delay.min(Duration::from_millis(
                    until.saturating_sub(time.wall).max(1) as u64,
                ));
            }
            now + delay
        });
        Some(target.kelvin)
    }
    fn tick(&mut self, now: Instant) -> Option<i32> {
        let prefs = self.night();
        if !self.force
            && !self.until.is_some_and(|until| now >= until)
            && self.last.as_ref() == Some(&prefs)
        {
            self.changes.take();
            return None;
        }
        let wall = axia_native::clock::now();
        self.plan(now, wall_time(wall, prefs["schedule"] == "sun"))
    }
    fn manual(&mut self, on: bool, time: Time) -> bool {
        let current = self.night();
        let mut prefs = json!({"schedule":"off","from":DEFAULT_FROM,"to":DEFAULT_TO,"temp":DEFAULT_TEMP,"manual":null});
        if let Some(current) = current.as_object() {
            prefs.as_object_mut().unwrap().extend(current.clone());
        }
        let scheduled = target(&prefs, time).scheduled;
        let value = if on == scheduled {
            Value::Null
        } else {
            let end = window(&prefs, time).map_or(DEFAULT_TO, |(_, to)| to);
            let mut delta = (end - time.minute).rem_euclid(DAY);
            if delta == 0. {
                delta = DAY;
            }
            json!({"on":on,"until":time.wall.saturating_add((delta*60_000.) as i64)})
        };
        prefs["manual"] = value;
        let ready = crate::settings::with(&self.home, |settings| {
            if !settings.initialized() {
                return false;
            }
            settings.set("night", &prefs);
            true
        });
        if ready {
            self.force = true;
        }
        ready
    }
    fn command(&mut self, input: &Value) -> Value {
        match input["action"].as_str() {
            #[cfg(feature = "night-test")]
            Some("testStatus") => TEST_TEMP.with(|state| {
                let state = state.borrow();
                json!({"temperature":state.0,"writes":&state.1})
            }),
            Some("status") => {
                let prefs = self.night();
                let time = wall_time(axia_native::clock::now(), prefs["schedule"] == "sun");
                let target = target(&prefs, time);
                json!({"available":true,"active":target.amount>0.,"kelvin":target.kelvin})
            }
            Some("tick") => {
                self.force = true;
                json!({"ok":true})
            }
            Some("manual") => {
                let Some(on) = input["on"].as_bool() else {
                    return json!({"ok":false});
                };
                let prefs = self.night();
                let time = wall_time(axia_native::clock::now(), prefs["schedule"] == "sun");
                json!({"ok":self.manual(on,time)})
            }
            _ => json!({"error":"app.invalidRequest"}),
        }
    }
}
thread_local! { static NIGHT:RefCell<Option<Service>> = const {RefCell::new(None)}; }
pub(crate) fn bind(home: &str) {
    let profile = crate::settings::profile(home);
    NIGHT.with(|service| {
        let mut service = service.borrow_mut();
        if service.as_ref().is_none_or(|s| s.home != profile) {
            *service = Some(Service::new(&profile));
        }
    });
}
fn apply(hw: &mut impl Hardware, kelvin: i32) {
    if hw.temperature() != kelvin {
        hw.set(kelvin);
    }
}
pub(crate) fn tick(now: Instant) {
    let next = NIGHT.with(|service| {
        let mut service = service.borrow_mut();
        service.as_mut().and_then(|service| {
            if !service.wait(now).is_some_and(|wait| wait <= 0.) {
                return None;
            }
            if service.preview_until.is_some_and(|until| now >= until) {
                service.preview_until = None;
                service.pending_preview = None;
                service.force = true;
            }
            let scheduled = service.tick(now);
            if let Some(preview) = service.pending_preview.take() {
                return Some(preview);
            }
            if service.preview_until.is_some() {
                None
            } else {
                scheduled
            }
        })
    });
    // The hardware callback can synchronously publish display events into JS.
    // No borrow of NIGHT may be held while those observers run.
    if let Some(kelvin) = next {
        apply(&mut Platform, kelvin);
    }
}
pub(crate) fn wait(now: Instant) -> Option<f64> {
    NIGHT.with(|service| {
        service
            .borrow()
            .as_ref()
            .and_then(|service| service.wait(now))
    })
}
pub(crate) fn command(profile: &str, input: &Value) -> Value {
    if input["action"] == "preview" {
        let Some(k) = input["kelvin"].as_f64().filter(|n| n.is_finite()) else {
            return json!({"ok":false});
        };
        return NIGHT.with(|service| {
            let mut service = service.borrow_mut();
            let Some(service) = service.as_mut().filter(|service| service.home == profile) else {
                return json!({"available":false});
            };
            service.pending_preview = Some(k.clamp(1000., NEUTRAL as f64) as i32);
            service.preview_until = Some(Instant::now() + PREVIEW);
            json!({"ok":true})
        });
    }
    NIGHT.with(|service| {
        service
            .borrow_mut()
            .as_mut()
            .filter(|service| service.home == profile)
            .map_or_else(
                || json!({"available":false}),
                |service| service.command(input),
            )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    struct Profile(PathBuf);
    impl Drop for Profile {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn fixture(name: &str, night: Value) -> (Profile, Service) {
        let path = std::env::temp_dir().join(format!("axia-night-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        let home = path.to_str().unwrap();
        crate::settings::with(home, |settings| {
            settings.command(
                &json!({"cmd":"initialize","text":json!({"schema":3,"night":night}).to_string()}),
            )
        });
        (Profile(path.clone()), Service::new(home))
    }
    #[derive(Default)]
    struct Fake {
        temp: i32,
        writes: Vec<i32>,
    }
    impl Hardware for Fake {
        fn temperature(&mut self) -> i32 {
            self.temp
        }
        fn set(&mut self, k: i32) {
            self.temp = k;
            self.writes.push(k);
        }
    }
    fn run(service: &mut Service, now: Instant, time: Time, hw: &mut impl Hardware) {
        if let Some(kelvin) = service.plan(now, time) {
            apply(hw, kelvin);
        }
    }
    fn at(wall: i64, minute: f64, sun: Option<(f64, f64)>) -> Time {
        Time { wall, minute, sun }
    }
    #[test]
    fn target_handles_cross_midnight_sun_fade_and_manual_expiry() {
        let p = json!({"schedule":"custom","from":1320,"to":420,"temp":3400});
        assert_eq!(target(&p, at(0, 720., None)).kelvin, 6500);
        assert_eq!(target(&p, at(0, 1320., None)).kelvin, 6500);
        assert_eq!(target(&p, at(0, 1335., None)).kelvin, 4950);
        assert!(target(&p, at(0, 1335., None)).fading);
        assert_eq!(target(&p, at(0, 180., None)).kelvin, 3400);
        assert_eq!(target(&p, at(0, 405., None)).kelvin, 4950);
        assert_eq!(target(&p, at(0, 420., None)).kelvin, 6500);
        let sun = json!({"schedule":"sun","temp":3000});
        assert_eq!(target(&sun, at(0, 1200., Some((1080., 360.)))).kelvin, 3000);
        assert_eq!(target(&sun, at(0, 1200., None)).kelvin, 6500);
        let manual = json!({"schedule":"off","temp":3000,"manual":{"on":true,"until":5000}});
        assert_eq!(target(&manual, at(4999, 720., None)).kelvin, 3000);
        assert_eq!(target(&manual, at(5000, 720., None)).kelvin, 6500);
        let fractional = json!({"schedule":"off","temp":3000,"manual":{"on":true,"until":5000.5}});
        assert_eq!(target(&fractional, at(5000, 720., None)).kelvin, 3000);
        assert_eq!(target(&fractional, at(5001, 720., None)).kelvin, 6500);
        assert_eq!(amount(-60., 1320., 420., 0.), 1.);
        assert_eq!(amount(180., 600., 600., 30.), 0.);
        assert!((amount(1335.5, 1320., 420., 30.) - 15.5 / 30.).abs() < 1e-9);
    }
    #[test]
    fn scheduler_reacts_to_night_changes_but_preserves_phase_for_other_settings() {
        let (profile, mut service) = fixture(
            "phase",
            json!({"schedule":"custom","from":1320,"to":420,"temp":3400}),
        );
        let home = profile.0.to_str().unwrap();
        let now = Instant::now();
        let mut hw = Fake {
            temp: 6500,
            ..Default::default()
        };
        run(&mut service, now, at(1_000, 1335., None), &mut hw);
        assert_eq!(hw.writes, vec![4950]);
        assert_eq!(service.wait(now), Some(30_000.));
        crate::settings::with(home, |settings| settings.set("unrelated", &json!(true)));
        assert_eq!(service.wait(now + Duration::from_secs(2)), Some(0.));
        run(
            &mut service,
            now + Duration::from_secs(2),
            at(3_000, 1335., None),
            &mut hw,
        );
        assert_eq!(service.wait(now + Duration::from_secs(2)), Some(28_000.));
        assert_eq!(hw.writes, vec![4950]);
        crate::settings::with(home, |settings| {
            settings.set(
                "night",
                &json!({"schedule":"off","temp":3400,"manual":{"on":true,"until":8000}}),
            )
        });
        run(
            &mut service,
            now + Duration::from_secs(3),
            at(3_000, 720., None),
            &mut hw,
        );
        assert_eq!(hw.writes, vec![4950, 3400]);
        assert_eq!(service.wait(now + Duration::from_secs(3)), Some(5000.));
        run(
            &mut service,
            now + Duration::from_secs(8),
            at(8000, 720., None),
            &mut hw,
        );
        assert_eq!(hw.writes, vec![4950, 3400, 6500]);
        assert!(service.wait(now + Duration::from_secs(8)).is_none());
    }
    #[test]
    fn manual_override_preserves_preferences_and_expires_at_next_window_end() {
        let (profile, mut service) = fixture(
            "manual",
            json!({"schedule":"custom","from":1320,"to":420,"temp":3100,"extra":true}),
        );
        let home = profile.0.to_str().unwrap();
        assert!(service.manual(true, at(1_000_000, 720., None)));
        let p = crate::settings::with(home, |settings| settings.reader().read()["night"].clone());
        assert_eq!(p["extra"], true);
        assert_eq!(
            p["manual"],
            json!({"on":true,"until":1_000_000+(1140*60_000)})
        );
        assert!(service.manual(true, at(2_000_000, 1380., None)));
        let p = crate::settings::with(home, |settings| settings.reader().read()["night"].clone());
        assert!(p["manual"].is_null());
        assert!(service.manual(false, at(3_000_000, 1380., None)));
        let p = crate::settings::with(home, |settings| settings.reader().read()["night"].clone());
        assert_eq!(
            p["manual"],
            json!({"on":false,"until":3_000_000+(480*60_000)})
        );
    }
    #[test]
    fn global_service_runs_without_hosts_and_rebinds_by_profile() {
        let (one, _) = fixture(
            "resident-one",
            json!({"schedule":"off","temp":3200,"manual":{"on":true,"until":axia_native::clock::now()+60_000}}),
        );
        let (two, _) = fixture("resident-two", json!({"schedule":"off","temp":3000}));
        let home1 = one.0.to_str().unwrap();
        let home2 = two.0.to_str().unwrap();
        TEST_TEMP.with(|state| *state.borrow_mut() = (6500, vec![]));
        bind(home1);
        let now = Instant::now();
        assert_eq!(wait(now), Some(0.));
        tick(now);
        TEST_TEMP.with(|state| assert_eq!(state.borrow().1, vec![3200]));
        bind(home1);
        assert!(wait(now).unwrap() > 0.);
        assert_eq!(
            command(home2, &json!({"action":"preview","kelvin":2700}))["available"],
            false
        );
        bind(home2);
        assert_eq!(wait(now), Some(0.));
        tick(now);
        TEST_TEMP.with(|state| assert_eq!(state.borrow().1, vec![3200, 6500]));
        assert!(wait(now).is_none());
        NIGHT.with(|service| *service.borrow_mut() = None);
    }
    #[test]
    fn synchronous_display_observers_can_reenter_scheduler_and_preview() {
        let (profile, _) = fixture(
            "reentrant",
            json!({"schedule":"off","temp":3200,"manual":{"on":true,"until":axia_native::clock::now()+60_000}}),
        );
        let home = profile.0.to_str().unwrap().to_owned();
        TEST_TEMP.with(|state| *state.borrow_mut() = (6500, vec![]));
        bind(&home);
        for preview in [false, true] {
            let observed = std::rc::Rc::new(std::cell::Cell::new(false));
            let mark = observed.clone();
            let profile = home.clone();
            TEST_HOOK.with(|hook| {
                *hook.borrow_mut() = Some(Box::new(move || {
                    assert_eq!(
                        command(&profile, &json!({"action":"status"}))["available"],
                        true
                    );
                    mark.set(true);
                }))
            });
            if preview {
                assert_eq!(
                    command(&home, &json!({"action":"preview","kelvin":2700}))["ok"],
                    true
                );
                assert!(
                    !observed.get(),
                    "hardware is changed after the host callback returns"
                );
            }
            tick(Instant::now());
            assert!(observed.get());
        }
        NIGHT.with(|service| *service.borrow_mut() = None);
    }
    #[test]
    fn preview_is_deferred_coalesced_and_returns_to_schedule() {
        let (profile, _) = fixture("preview", json!({"schedule":"off","temp":3200}));
        let home = profile.0.to_str().unwrap();
        TEST_TEMP.with(|state| *state.borrow_mut() = (6500, vec![]));
        bind(home);
        let now = Instant::now();
        tick(now);
        assert_eq!(
            command(home, &json!({"action":"preview","kelvin":2800}))["ok"],
            true
        );
        assert_eq!(
            command(home, &json!({"action":"preview","kelvin":2700}))["ok"],
            true
        );
        TEST_TEMP.with(|state| assert!(state.borrow().1.is_empty()));
        tick(Instant::now());
        TEST_TEMP.with(|state| assert_eq!(state.borrow().1, vec![2700]));
        assert!(wait(Instant::now()).unwrap() > 0.);
        tick(Instant::now() + PREVIEW + Duration::from_millis(1));
        TEST_TEMP.with(|state| assert_eq!(state.borrow().1, vec![2700, 6500]));
        assert!(wait(Instant::now() + PREVIEW + Duration::from_millis(1)).is_none());
        NIGHT.with(|service| *service.borrow_mut() = None);
    }
    #[test]
    fn uninitialized_settings_refuse_manual_update() {
        let path =
            std::env::temp_dir().join(format!("axia-night-uninitialized-{}", std::process::id()));
        let mut service = Service::new(path.to_str().unwrap());
        assert!(!service.manual(true, at(0, 720., None)));
    }
}
