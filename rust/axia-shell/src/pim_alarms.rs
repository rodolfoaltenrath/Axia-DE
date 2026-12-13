//! Session PIM alarm state. JavaScript performs helper I/O and presents the
//! resulting notifications, while this engine owns scheduling and snoozes.
use serde_json::{json, Value};
use std::{
    ffi::{c_char, c_int, CStr, CString},
    os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd},
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

const MINUTE: i64 = 60_000;
const LATE: i64 = 10 * MINUTE;
const AHEAD: i64 = 36 * 60 * MINUTE;
const RETAIN: i64 = 3 * 24 * 60 * MINUTE;
const FETCH_INTERVAL: i64 = 30 * MINUTE;

#[derive(Default)]
struct Engine {
    alarms: Vec<Value>,
    snoozed: Vec<Value>,
    fetching: bool,
    force_refresh: bool,
    last_fetch: i64,
}
fn number(value: &Value) -> Option<i64> {
    value.as_i64().or_else(|| {
        value
            .as_f64()
            .filter(|n| n.is_finite() && *n >= i64::MIN as f64 && *n <= i64::MAX as f64)
            .map(|n| n as i64)
    })
}
fn js_field(value: &Value, field: &str) -> String {
    match value.get(field) {
        None => "undefined".into(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) => "null".into(),
        Some(v) => v.to_string(),
    }
}
fn key(alarm: &Value) -> String {
    format!(
        "{}|{}|{}",
        js_field(alarm, "cal"),
        js_field(alarm, "uid"),
        js_field(alarm, "at")
    )
}
impl Engine {
    fn begin(&mut self, now: i64) -> Value {
        if self.fetching {
            return Value::Null;
        }
        self.fetching = true;
        self.force_refresh = false;
        json!({"from":now.saturating_sub(LATE), "to":now.saturating_add(AHEAD)})
    }
    fn finish(&mut self, result: Option<&Value>, now: i64) {
        if !self.fetching {
            return;
        }
        if let Some(result) = result {
            self.alarms = result
                .get("alarms")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            self.last_fetch = now;
        }
        self.fetching = false;
    }
    fn snooze(&mut self, alarm: &Value, now: i64) {
        if let Some(mut copy) = alarm.as_object().cloned() {
            copy.insert("at".into(), json!(now.saturating_add(10 * MINUTE)));
            copy.insert("snooze".into(), Value::Bool(true));
            self.snoozed.push(Value::Object(copy));
        }
    }
    fn arm(&mut self, fired: &Value, now: i64) -> Value {
        let mut marked = fired.as_object().cloned().unwrap_or_default();
        let mut due = Vec::new();
        let mut next: Option<i64> = None;
        let mut changes = false;
        let mut retained_snoozes = Vec::new();
        for (is_snooze, alarm) in self
            .alarms
            .iter()
            .map(|a| (false, a))
            .chain(self.snoozed.iter().map(|a| (true, a)))
        {
            let Some(at) = alarm.get("at").and_then(number) else {
                if is_snooze {
                    retained_snoozes.push(alarm.clone());
                }
                continue;
            };
            let already = marked
                .get(&key(alarm))
                .and_then(number)
                .is_some_and(|n| n != 0);
            if !already || is_snooze {
                if at <= now && now.saturating_sub(at) < LATE {
                    if !changes {
                        marked.retain(|_, v| {
                            number(v).is_some_and(|stamp| now.saturating_sub(stamp) < RETAIN)
                        });
                    }
                    changes = true;
                    marked.insert(key(alarm), json!(now));
                    due.push(alarm.clone());
                    continue;
                }
                if at > now {
                    next = Some(next.map_or(at, |current| current.min(at)));
                }
            }
            if is_snooze {
                retained_snoozes.push(alarm.clone());
            }
        }
        self.snoozed = retained_snoozes;
        let wait = next
            .map(|at| {
                let delta = at.saturating_sub(now);
                delta.min(if delta < 60 * MINUTE {
                    MINUTE
                } else {
                    10 * MINUTE
                })
            })
            .unwrap_or(10 * MINUTE)
            .max(500);
        json!({"due":due,"fired":if changes {Value::Object(marked)} else {Value::Null},"wait":wait})
    }
    fn command(&mut self, input: &Value, now: i64) -> Value {
        match input.get("cmd").and_then(Value::as_str) {
            Some("start") => {
                self.fetching = false;
                self.force_refresh = true;
                json!({"wait": 1500})
            }
            Some("begin") => self.begin(now),
            Some("finish") => {
                self.finish(input.get("result").filter(|v| !v.is_null()), now);
                Value::Null
            }
            Some("snooze") => {
                if let Some(alarm) = input.get("alarm") {
                    self.snooze(alarm, now);
                }
                Value::Null
            }
            Some("arm") => self.arm(input.get("fired").unwrap_or(&Value::Null), now),
            Some("wake") => {
                json!({"refresh":self.force_refresh || now.saturating_sub(self.last_fetch) > FETCH_INTERVAL})
            }
            _ => json!({"error":"invalid"}),
        }
    }
}
/// One-shot timer on CLOCK_BOOTTIME, so a suspend counts towards the deadline.
struct Timer(OwnedFd);
impl Timer {
    fn new() -> Option<Self> {
        let fd = unsafe {
            libc::timerfd_create(libc::CLOCK_BOOTTIME, libc::TFD_CLOEXEC | libc::TFD_NONBLOCK)
        };
        (fd >= 0).then(|| Self(unsafe { OwnedFd::from_raw_fd(fd) }))
    }
    fn fd(&self) -> RawFd {
        self.0.as_raw_fd()
    }
    fn arm(&self, ms: u64) -> bool {
        let ms = ms.max(1).min(i64::MAX as u64);
        let spec = libc::itimerspec {
            it_interval: libc::timespec {
                tv_sec: 0,
                tv_nsec: 0,
            },
            it_value: libc::timespec {
                tv_sec: (ms / 1000) as libc::time_t,
                tv_nsec: ((ms % 1000) * 1_000_000) as libc::c_long,
            },
        };
        unsafe { libc::timerfd_settime(self.fd(), 0, &spec, std::ptr::null_mut()) == 0 }
    }
    fn clear(&self) {
        let mut expirations = 0u64;
        loop {
            let n = unsafe {
                libc::read(
                    self.fd(),
                    (&mut expirations as *mut u64).cast(),
                    std::mem::size_of::<u64>(),
                )
            };
            if n >= 0 || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
                break;
            }
        }
    }
}
static TIMER: OnceLock<Option<Timer>> = OnceLock::new();
fn timer() -> Option<&'static Timer> {
    TIMER.get_or_init(Timer::new).as_ref()
}
#[no_mangle]
pub extern "C" fn axia_pim_alarm_fd() -> c_int {
    timer().map_or(-1, Timer::fd)
}
#[no_mangle]
pub extern "C" fn axia_pim_alarm_clear() {
    if let Some(timer) = timer() {
        timer.clear();
    }
}

/// Bind the alarm transition to the authoritative settings profile on the
/// compositor thread. No caller-provided settings snapshot can overwrite it.
fn command_for_profile(engine: &mut Engine, home: &str, input: &Value, wall: i64) -> Value {
    if input.get("cmd").and_then(Value::as_str) != Some("arm") {
        return engine.command(input, wall);
    }
    crate::settings::with(home, |settings| {
        if !settings.initialized() {
            return json!({"error":"settings.notInitialized"});
        }
        let reader = settings.reader();
        let state = reader.read();
        let mut config = state
            .get("pimAlarms")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let fired = config.get("fired").cloned().unwrap_or_else(|| json!({}));
        drop(state);
        let mut result = engine.arm(&fired, wall);
        if let Some(marked) = result.get("fired").filter(|value| !value.is_null()) {
            config.insert("fired".into(), marked.clone());
            settings.set("pimAlarms", &Value::Object(config));
        }
        if let Some(reply) = result.as_object_mut() {
            reply.remove("fired");
        }
        result
    })
}

static ENGINE: OnceLock<Mutex<Engine>> = OnceLock::new();
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|n| n.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}
#[no_mangle]
pub unsafe extern "C" fn axia_pim_alarm_request(
    input: *const c_char,
    home: *const c_char,
) -> *mut c_char {
    if input.is_null() {
        return std::ptr::null_mut();
    }
    let Ok(value) = serde_json::from_slice::<Value>(CStr::from_ptr(input).to_bytes()) else {
        return std::ptr::null_mut();
    };
    let home = if home.is_null() {
        ""
    } else {
        CStr::from_ptr(home).to_str().unwrap_or("")
    };
    let home = crate::settings::profile(home);
    let mut result = command_for_profile(
        &mut ENGINE
            .get_or_init(|| Mutex::new(Engine::default()))
            .lock()
            .unwrap_or_else(|e| e.into_inner()),
        &home,
        &value,
        now(),
    );
    if let Some(wait) = result.get("wait").and_then(Value::as_u64) {
        let armed = timer().is_some_and(|timer| timer.arm(wait));
        result["armed"] = Value::Bool(armed);
    }
    CString::new(result.to_string()).map_or(std::ptr::null_mut(), CString::into_raw)
}
#[no_mangle]
pub unsafe extern "C" fn axia_pim_alarm_free(value: *mut c_char) {
    if !value.is_null() {
        drop(CString::from_raw(value));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn alarm(uid: &str, at: i64) -> Value {
        json!({"uid":uid,"cal":"work","at":at,"start":at,"title":uid})
    }
    #[test]
    fn refresh_is_single_flight_and_uses_a_bounded_window() {
        let mut e = Engine::default();
        let t = 1_000_000_000;
        assert_eq!(e.begin(t), json!({"from":t-LATE,"to":t+AHEAD}));
        assert!(e.begin(t).is_null());
        e.finish(Some(&json!({"alarms":[alarm("a",t)]})), t);
        assert!(!e.fetching);
        assert_eq!(e.alarms.len(), 1);
        assert_eq!(e.last_fetch, t);
        assert!(
            !e.command(&json!({"cmd":"wake"}), t + FETCH_INTERVAL)["refresh"]
                .as_bool()
                .unwrap()
        );
        assert!(
            e.command(&json!({"cmd":"wake"}), t + FETCH_INTERVAL + 1)["refresh"]
                .as_bool()
                .unwrap()
        );
        e.begin(t + 1);
        e.finish(None, t + 1);
        assert_eq!(e.alarms.len(), 1);
        assert_eq!(e.last_fetch, t);
    }
    #[test]
    fn rings_recent_alarms_once_and_prunes_fired_keys() {
        let mut e = Engine::default();
        let now = 2_000_000_000;
        e.alarms = vec![
            alarm("due", now),
            alarm("due", now),
            alarm("late", now - LATE + 1),
            alarm("too-late", now - LATE),
            alarm("future", now + 42_000),
        ];
        let result = e.arm(&json!({"old":now-RETAIN, "recent":now-1}), now);
        assert_eq!(result["due"].as_array().unwrap().len(), 2);
        assert_eq!(result["wait"], 42_000);
        assert!(result["fired"].get("old").is_none());
        assert_eq!(result["fired"]["recent"], now - 1);
        assert_eq!(result["fired"][format!("work|due|{now}")], now);
        assert!(e.arm(&result["fired"], now)["due"]
            .as_array()
            .unwrap()
            .is_empty());
    }
    #[test]
    fn snooze_is_owned_until_due_then_removed() {
        let mut e = Engine::default();
        let now = 1_000_000;
        let a = alarm("x", now);
        e.snooze(&a, now);
        let future = e.arm(&json!({}), now);
        assert_eq!(future["wait"], MINUTE);
        assert_eq!(e.snoozed.len(), 1);
        let due = e.arm(&json!({}), now + 10 * MINUTE);
        assert_eq!(due["due"][0]["snooze"], true);
        assert!(e.snoozed.is_empty());
        assert!(e.arm(&due["fired"], now + 10 * MINUTE)["due"]
            .as_array()
            .unwrap()
            .is_empty());
    }
    #[test]
    fn intervals_follow_the_original_suspend_safe_bounds() {
        let mut e = Engine::default();
        let now = 100_000_000;
        assert_eq!(e.arm(&json!({}), now)["wait"], 10 * MINUTE);
        e.alarms = vec![alarm("far", now + 2 * 60 * MINUTE)];
        assert_eq!(e.arm(&json!({}), now)["wait"], 10 * MINUTE);
        e.alarms = vec![alarm("hour", now + 60 * MINUTE)];
        assert_eq!(e.arm(&json!({}), now)["wait"], 10 * MINUTE);
        e.alarms = vec![alarm("near", now + 59 * MINUTE)];
        assert_eq!(e.arm(&json!({}), now)["wait"], MINUTE);
        e.alarms = vec![alarm("imminent", now + 10)];
        assert_eq!(e.arm(&json!({}), now)["wait"], 500);
    }
    #[test]
    fn malformed_items_and_unexpected_completion_do_not_replace_state() {
        let mut e = Engine::default();
        e.alarms = vec![json!({"at":"bad"}), alarm("valid", 1000)];
        e.finish(Some(&json!({"alarms":[]})), 2000);
        assert_eq!(e.alarms.len(), 2);
        e.snooze(&json!("invalid"), 2000);
        assert!(e.snoozed.is_empty());
        assert_eq!(e.arm(&json!({}), 1000)["due"].as_array().unwrap().len(), 1);
        assert_eq!(
            e.command(&json!({"cmd":"unknown"}), 1000)["error"],
            "invalid"
        );
    }
    #[test]
    fn restarting_cancels_abandoned_fetch_and_requires_a_fresh_query() {
        let mut e = Engine::default();
        let now = 2_000_000_000;
        e.begin(now);
        assert!(e.fetching);
        e.last_fetch = now;
        assert_eq!(e.command(&json!({"cmd":"start"}), now)["wait"], 1500);
        assert!(!e.fetching);
        assert_eq!(
            e.command(&json!({"cmd":"wake"}), now + 1500)["refresh"],
            true
        );
        assert!(!e.begin(now + 1500).is_null());
        assert_eq!(
            e.command(&json!({"cmd":"wake"}), now + 1600)["refresh"],
            false
        );
    }
    #[test]
    fn profile_settings_are_authoritative_and_preserve_unrelated_data() {
        let home = "pim-native-profile-settings";
        let now = 2_000_000_000;
        crate::settings::with(home, |s| {
            s.command(&json!({"cmd":"initialize", "text":json!({"schema":3,"pimAlarms":{"keep":"yes","fired":{}}}).to_string()}));
        });
        let reader = crate::settings::with(home, |s| s.reader());
        let revision = reader.revision();
        let mut engine = Engine::default();
        engine.alarms = vec![alarm("x", now)];
        let result = command_for_profile(
            &mut engine,
            home,
            &json!({"cmd":"arm", "fired":{"work|x|2000000000":1}}),
            now,
        );
        assert_eq!(
            result["due"].as_array().unwrap().len(),
            1,
            "caller data cannot suppress a real alarm"
        );
        assert!(
            result.get("fired").is_none(),
            "the adapter does not own persistence"
        );
        assert_eq!(reader.read()["pimAlarms"]["keep"], "yes");
        assert_eq!(
            reader.read()["pimAlarms"]["fired"]["work|x|2000000000"],
            now
        );
        assert!(reader.revision() > revision);
        let snapshot = crate::settings::with(home, |s| s.snapshot());
        assert_eq!(snapshot["dirty"], true);
        assert_eq!(snapshot["pending"], true);
        let repeat = command_for_profile(&mut engine, home, &json!({"cmd":"arm", "fired":{}}), now);
        assert!(
            repeat["due"].as_array().unwrap().is_empty(),
            "stale mirrors cannot replay an alarm"
        );
        let second = "pim-native-other-profile";
        crate::settings::with(second, |s| {
            s.command(&json!({"cmd":"initialize"}));
        });
        let independent = command_for_profile(&mut engine, second, &json!({"cmd":"arm"}), now);
        assert_eq!(independent["due"].as_array().unwrap().len(), 1);
        assert_eq!(reader.read()["pimAlarms"]["keep"], "yes");
    }
    #[test]
    fn uninitialized_settings_do_not_consume_due_alarms() {
        let mut engine = Engine::default();
        engine.snooze(&alarm("x", 1000), 1000);
        let home = "pim-native-uninitialized";
        let result =
            command_for_profile(&mut engine, home, &json!({"cmd":"arm"}), 1000 + 10 * MINUTE);
        assert_eq!(result["error"], "settings.notInitialized");
        assert_eq!(engine.snoozed.len(), 1);
        crate::settings::with(home, |s| {
            s.command(&json!({"cmd":"initialize"}));
        });
        let result =
            command_for_profile(&mut engine, home, &json!({"cmd":"arm"}), 1000 + 10 * MINUTE);
        assert_eq!(result["due"].as_array().unwrap().len(), 1);
    }
    #[test]
    fn native_timer_is_one_shot_and_can_be_rearmed() {
        let timer = Timer::new().unwrap();
        let mut pollfd = libc::pollfd {
            fd: timer.fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        assert_eq!(unsafe { libc::poll(&mut pollfd, 1, 0) }, 0);
        assert!(timer.arm(30));
        assert_eq!(unsafe { libc::poll(&mut pollfd, 1, 2000) }, 1);
        timer.clear();
        assert_eq!(unsafe { libc::poll(&mut pollfd, 1, 0) }, 0);
        assert!(timer.arm(30));
        assert_eq!(unsafe { libc::poll(&mut pollfd, 1, 2000) }, 1);
        timer.clear();
        assert_eq!(unsafe { libc::poll(&mut pollfd, 1, 0) }, 0);
    }
    #[test]
    fn ffi_rejects_invalid_input_and_uses_real_clock() {
        unsafe {
            assert!(axia_pim_alarm_request(std::ptr::null(), std::ptr::null()).is_null());
            let bad = CString::new("{").unwrap();
            assert!(axia_pim_alarm_request(bad.as_ptr(), std::ptr::null()).is_null());
            let input = CString::new(r#"{"cmd":"begin"}"#).unwrap();
            let output = axia_pim_alarm_request(input.as_ptr(), std::ptr::null());
            assert!(!output.is_null());
            let value: Value = serde_json::from_slice(CStr::from_ptr(output).to_bytes()).unwrap();
            axia_pim_alarm_free(output);
            assert!(value["from"].as_i64().unwrap() > 1_600_000_000_000);
            let finish = CString::new(r#"{"cmd":"finish","result":null}"#).unwrap();
            let result = axia_pim_alarm_request(finish.as_ptr(), std::ptr::null());
            axia_pim_alarm_free(result);
        }
    }
}
