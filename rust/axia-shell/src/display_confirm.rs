//! Session-owned display mode transaction. The legacy dialog observes snapshots;
//! the deadline and hardware rollback do not depend on JavaScript or a view.
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const CONFIRM: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, PartialEq, Eq)]
struct Mode {
    conn: u32,
    w: i32,
    h: i32,
    refresh: i32,
    rotation: i32,
    scale: i32,
}
impl Mode {
    fn parse(value: &Value, fallback_conn: Option<u32>, old: bool) -> Option<Self> {
        let number = |key: &str, default: i32| -> Option<i32> {
            match value.get(key) {
                None | Some(Value::Null) if old => Some(default),
                None | Some(Value::Null) if matches!(key, "refresh" | "rotation" | "scale") => {
                    Some(default)
                }
                Some(v) => i32::try_from(v.as_i64()?).ok(),
                _ => None,
            }
        };
        let conn = match value.get("conn") {
            None | Some(Value::Null) => fallback_conn?,
            Some(v) => u32::try_from(v.as_u64()?).ok()?,
        };
        let mut scale = number("scale", 100)?;
        if scale == 1 || scale == 2 {
            scale *= 100;
        }
        let mode = Self {
            conn,
            w: number("w", 0)?,
            h: number("h", 0)?,
            refresh: number("refresh", 0)?,
            rotation: number("rotation", 0)?,
            scale,
        };
        (mode.conn > 0
            && mode.conn <= i32::MAX as u32
            && (0..=16384).contains(&mode.w)
            && (0..=16384).contains(&mode.h)
            && (0..=1_000_000).contains(&mode.refresh)
            && (0..=3).contains(&mode.rotation)
            && (100..=200).contains(&mode.scale)
            && (mode.scale - 100) % 25 == 0)
            .then_some(mode)
    }
    fn value(&self) -> Value {
        json!({"conn":self.conn,"w":self.w,"h":self.h,"refresh":self.refresh,"rotation":self.rotation,"scale":self.scale})
    }
}
trait Hardware {
    fn current(&mut self, _conn: u32, supplied: &Value) -> Option<Value> {
        Some(supplied.clone())
    }
    fn apply(&mut self, mode: &Mode) -> bool;
    fn save(&mut self, conn: u32) -> bool;
}
struct Platform;
#[cfg(not(any(test, feature = "display-confirm-test")))]
impl Hardware for Platform {
    fn current(&mut self, conn: u32, _supplied: &Value) -> Option<Value> {
        unsafe extern "C" {
            fn display_list_json() -> *mut std::ffi::c_char;
        }
        let raw = unsafe { display_list_json() };
        if raw.is_null() {
            return None;
        }
        let parsed =
            unsafe { serde_json::from_slice::<Value>(std::ffi::CStr::from_ptr(raw).to_bytes()) };
        unsafe {
            libc::free(raw.cast());
        }
        parsed
            .ok()?
            .get("outputs")?
            .as_array()?
            .iter()
            .find(|out| out["id"].as_u64() == Some(u64::from(conn)))
            .cloned()
    }
    fn apply(&mut self, m: &Mode) -> bool {
        unsafe extern "C" {
            fn display_request(
                conn: u32,
                w: i32,
                h: i32,
                refresh: i32,
                rotation: i32,
                scale: i32,
            ) -> i32;
        }
        unsafe { display_request(m.conn, m.w, m.h, m.refresh, m.rotation, m.scale) == 0 }
    }
    fn save(&mut self, conn: u32) -> bool {
        unsafe extern "C" {
            fn display_save(conn: u32) -> i32;
        }
        unsafe { display_save(conn) == 0 }
    }
}
#[cfg(any(test, feature = "display-confirm-test"))]
thread_local! { static TEST_PLATFORM: std::cell::RefCell<Option<(Vec<Mode>, Vec<u32>)>> = const { std::cell::RefCell::new(None) }; }
#[cfg(any(test, feature = "display-confirm-test"))]
impl Hardware for Platform {
    fn apply(&mut self, mode: &Mode) -> bool {
        TEST_PLATFORM.with(|state| match state.borrow_mut().as_mut() {
            Some((applied, _)) => {
                #[cfg(all(feature = "display-confirm-test", not(test)))]
                eprintln!("display-confirm-test: {} {}x{}", mode.conn, mode.w, mode.h);
                applied.push(mode.clone());
                true
            }
            None => false,
        })
    }
    fn save(&mut self, conn: u32) -> bool {
        TEST_PLATFORM.with(|state| match state.borrow_mut().as_mut() {
            Some((_, saved)) => {
                saved.push(conn);
                true
            }
            None => false,
        })
    }
}
#[cfg(any(test, feature = "display-confirm-test"))]
pub(crate) fn test_platform(enable: bool) {
    TEST_PLATFORM.with(|state| *state.borrow_mut() = enable.then(|| (Vec::new(), Vec::new())));
}
#[cfg(test)]
pub(crate) fn test_calls() -> (usize, Vec<u32>) {
    TEST_PLATFORM.with(|state| {
        state
            .borrow()
            .as_ref()
            .map_or((0, Vec::new()), |(applied, saved)| {
                (applied.len(), saved.clone())
            })
    })
}
struct Pending {
    old: BTreeMap<u32, Mode>,
    first: u32,
    conn: u32,
    deadline: Instant,
    deadline_wall: u128,
    left: u64,
}
#[derive(Default)]
pub(crate) struct Service {
    pending: Option<Pending>,
    // main.c applies pending modes before ticking native services. Force one
    // more loop after a request made from a service tick.
    resync_wake: bool,
}
impl Service {
    pub(crate) fn active(&self) -> bool {
        self.pending.is_some()
    }
    pub(crate) fn needs_owner(&self) -> bool {
        self.active() || self.resync_wake
    }
    pub(crate) fn state(&self) -> Value {
        self.pending.as_ref().map_or(Value::Null, |p| json!({"conn":p.conn,"old":p.old[&p.first].value(),"deadline":p.deadline_wall,"left":p.left}))
    }
    fn apply(
        &mut self,
        current: &Value,
        requested: &Value,
        now: Instant,
        wall: u128,
        hw: &mut impl Hardware,
    ) -> bool {
        let Some(id) = current["id"].as_u64().and_then(|id| u32::try_from(id).ok()) else {
            return false;
        };
        let Some(mode) = Mode::parse(requested, Some(id), false) else {
            return false;
        };
        if id != mode.conn {
            return false;
        }
        let Some(current) = hw.current(id, current) else {
            return false;
        };
        // There is no mode request that restores an inactive output.
        if current["active"] == false {
            return false;
        }
        let old = json!({"conn":id,"w":current["mode"]["w"],"h":current["mode"]["h"],"refresh":current["mode"]["refresh"],"rotation":current["rotation"],"scale":current["scale"]});
        let Some(old) = Mode::parse(&old, None, true) else {
            return false;
        };
        if !hw.apply(&mode) {
            return false;
        }
        let pending = self.pending.get_or_insert_with(|| Pending {
            old: BTreeMap::new(),
            first: id,
            conn: id,
            deadline: now + CONFIRM,
            deadline_wall: wall + 15_000,
            left: 15,
        });
        pending.old.entry(id).or_insert(old);
        pending.conn = id;
        pending.deadline = now + CONFIRM;
        pending.deadline_wall = wall + 15_000;
        pending.left = 15;
        self.resync_wake = true;
        true
    }
    fn finish(&mut self, keep: bool, hw: &mut impl Hardware) -> bool {
        let Some(pending) = self.pending.take() else {
            return false;
        };
        if keep {
            hw.save(pending.conn)
        } else {
            self.resync_wake = true;
            let mut ok = true;
            for old in pending.old.values() {
                ok &= hw.apply(old);
            }
            ok
        }
    }
    fn tick(&mut self, now: Instant, hw: &mut impl Hardware) -> bool {
        self.resync_wake = false;
        let Some(pending) = self.pending.as_mut() else {
            return false;
        };
        if now >= pending.deadline {
            self.finish(false, hw);
            return true;
        }
        let remaining = pending.deadline.duration_since(now);
        let left = remaining.as_secs() + u64::from(remaining.subsec_nanos() != 0);
        if left == pending.left {
            return false;
        }
        pending.left = left;
        true
    }
    pub(crate) fn wait_ms(&self, now: Instant) -> Option<f64> {
        if self.resync_wake {
            return Some(0.);
        }
        let p = self.pending.as_ref()?;
        if now >= p.deadline {
            return Some(0.);
        }
        let next = p.deadline - Duration::from_secs(p.left.saturating_sub(1));
        Some(next.saturating_duration_since(now).as_secs_f64() * 1000.)
    }
    pub(crate) fn tick_platform(&mut self, now: Instant) -> Option<Value> {
        self.tick(now, &mut Platform).then(|| self.state())
    }
    pub(crate) fn command(&mut self, input: &Value, now: Instant) -> Value {
        let ok = match input["action"].as_str() {
            Some("apply") => {
                let wall = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis();
                self.apply(&input["current"], &input["mode"], now, wall, &mut Platform)
            }
            Some("keep") => self.finish(true, &mut Platform),
            Some("revert") => self.finish(false, &mut Platform),
            Some("status") => return json!({"state":self.state()}),
            _ => return json!({"error":"app.invalidRequest"}),
        };
        json!({"ok":ok,"state":self.state()})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Fake {
        applied: Vec<Mode>,
        saved: Vec<u32>,
        fail: bool,
        actual: Option<Value>,
    }
    impl Hardware for Fake {
        fn current(&mut self, _: u32, supplied: &Value) -> Option<Value> {
            Some(self.actual.clone().unwrap_or_else(|| supplied.clone()))
        }
        fn apply(&mut self, mode: &Mode) -> bool {
            if self.fail {
                return false;
            }
            self.applied.push(mode.clone());
            true
        }
        fn save(&mut self, conn: u32) -> bool {
            self.saved.push(conn);
            true
        }
    }
    fn output(id: u32, w: i32, h: i32) -> Value {
        json!({"id":id,"mode":{"w":w,"h":h,"refresh":60000},"rotation":0,"scale":100})
    }
    fn mode(w: i32, h: i32) -> Value {
        json!({"w":w,"h":h,"refresh":60000,"rotation":0,"scale":125})
    }
    #[test]
    fn nonresident_session_cannot_start_an_unserviced_transaction() {
        TEST_PLATFORM.with(|state| *state.borrow_mut() = Some((Vec::new(), Vec::new())));
        let session = crate::winmodel::Session::default();
        let reply = session.display_confirm_command(
            &json!({"action":"apply","current":output(4,1920,1080),"mode":mode(1280,720)}),
        );
        assert_eq!(reply["error"], "app.invalidRequest");
        TEST_PLATFORM.with(|state| {
            assert!(state.borrow().as_ref().unwrap().0.is_empty());
            *state.borrow_mut() = None;
        });
    }
    #[test]
    fn resident_scheduler_rolls_back_and_coalesces_snapshots_without_a_host() {
        TEST_PLATFORM.with(|state| *state.borrow_mut() = Some((Vec::new(), Vec::new())));
        let session = crate::winmodel::Session::default();
        session.activate_services();
        let now = Instant::now();
        let reply = session.display_confirm_command(
            &json!({"action":"apply","current":output(4,1920,1080),"mode":mode(1280,720)}),
        );
        assert_eq!(reply["ok"], true);
        assert!(crate::native_view::services::timeout(now).is_some());
        crate::native_view::services::tick(now + Duration::from_secs(2));
        let effects = session.take_service_effects().unwrap();
        let states: Vec<_> = effects
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["kind"] == "displayConfirmState")
            .collect();
        assert_eq!(states.len(), 1);
        assert!(states[0]["state"]["left"].as_u64().unwrap() < 15);
        crate::native_view::services::tick(now + Duration::from_secs(16));
        let effects = session.take_service_effects().unwrap();
        assert!(effects
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["kind"] == "displayConfirmState" && e["state"].is_null()));
        TEST_PLATFORM.with(|state| {
            let state = state.borrow();
            let (applied, saved) = state.as_ref().unwrap();
            assert_eq!(applied.len(), 2);
            assert_eq!(applied[1].w, 1920);
            assert!(saved.is_empty());
        });
        assert_eq!(
            session.service_wait(now + Duration::from_secs(16)),
            Some(0.)
        );
        crate::native_view::services::tick(now + Duration::from_secs(16));
        assert!(session
            .service_wait(now + Duration::from_secs(16))
            .is_none());
        TEST_PLATFORM.with(|state| *state.borrow_mut() = None);
    }
    #[test]
    fn countdown_and_timeout_restore_without_a_view() {
        let mut service = Service::default();
        let mut hw = Fake::default();
        let now = Instant::now();
        assert!(service.apply(
            &output(4, 1920, 1080),
            &mode(1280, 720),
            now,
            1_000,
            &mut hw
        ));
        assert_eq!(service.state()["deadline"], 16_000);
        assert_eq!(service.wait_ms(now), Some(0.));
        assert!(!service.tick(now, &mut hw));
        assert_eq!(service.wait_ms(now), Some(1000.));
        assert!(!service.tick(now + Duration::from_millis(999), &mut hw));
        assert!(service.tick(now + Duration::from_secs(1), &mut hw));
        assert_eq!(service.state()["left"], 14);
        assert!(service.tick(now + Duration::from_secs(15), &mut hw));
        assert!(service.state().is_null());
        assert_eq!(service.wait_ms(now + Duration::from_secs(15)), Some(0.));
        assert!(!service.tick(now + Duration::from_secs(15), &mut hw));
        assert!(service.wait_ms(now + Duration::from_secs(15)).is_none());
        assert_eq!(hw.applied.len(), 2);
        assert_eq!(
            (
                hw.applied[1].conn,
                hw.applied[1].w,
                hw.applied[1].h,
                hw.applied[1].scale
            ),
            (4, 1920, 1080, 100)
        );
        assert!(!service.tick(now + Duration::from_secs(30), &mut hw));
    }
    #[test]
    fn repeated_changes_preserve_each_original_and_restart_deadline() {
        let mut s = Service::default();
        let mut hw = Fake::default();
        let now = Instant::now();
        assert!(s.apply(&output(4, 1920, 1080), &mode(1280, 720), now, 0, &mut hw));
        assert!(s.apply(
            &output(4, 1280, 720),
            &mode(1024, 768),
            now + Duration::from_secs(10),
            10_000,
            &mut hw
        ));
        assert!(s.apply(
            &output(8, 2560, 1440),
            &mode(1920, 1080),
            now + Duration::from_secs(11),
            11_000,
            &mut hw
        ));
        assert_eq!(s.state()["old"]["w"], 1920);
        assert!(s.tick(now + Duration::from_secs(15), &mut hw));
        assert_eq!(s.state()["left"], 11);
        assert_eq!(hw.applied.len(), 3);
        assert!(s.tick(now + Duration::from_secs(26), &mut hw));
        assert_eq!(hw.applied.len(), 5);
        assert_eq!((hw.applied[3].conn, hw.applied[3].w), (4, 1920));
        assert_eq!((hw.applied[4].conn, hw.applied[4].w), (8, 2560));
    }
    #[test]
    fn rollback_uses_hardware_snapshot_instead_of_stale_ui_facts() {
        let mut s = Service::default();
        let mut hw = Fake {
            actual: Some(output(4, 2560, 1440)),
            ..Default::default()
        };
        let now = Instant::now();
        assert!(s.apply(&output(4, 1920, 1080), &mode(1280, 720), now, 0, &mut hw));
        assert!(s.finish(false, &mut hw));
        assert_eq!((hw.applied[1].w, hw.applied[1].h), (2560, 1440));
    }
    #[test]
    fn keep_saves_once_and_revert_does_not_save() {
        let mut s = Service::default();
        let mut hw = Fake::default();
        let now = Instant::now();
        assert!(s.apply(&output(4, 1920, 1080), &mode(1280, 720), now, 0, &mut hw));
        assert!(s.finish(true, &mut hw));
        assert_eq!(hw.saved, vec![4]);
        assert!(!s.finish(true, &mut hw));
        assert!(!s.tick(now + CONFIRM, &mut hw));
        assert_eq!(hw.applied.len(), 1);
        assert!(s.apply(&output(4, 1920, 1080), &mode(1280, 720), now, 0, &mut hw));
        assert!(s.finish(false, &mut hw));
        assert_eq!(hw.saved, vec![4]);
        assert_eq!(hw.applied.last().unwrap().w, 1920);
    }
    #[test]
    fn invalid_or_failed_requests_leave_existing_deadline_unchanged() {
        let mut s = Service::default();
        let mut hw = Fake::default();
        let now = Instant::now();
        assert!(s.apply(&output(4, 1920, 1080), &mode(1280, 720), now, 0, &mut hw));
        let before = s.state();
        assert!(!s.apply(
            &output(4, 1920, 1080),
            &json!({"conn":8,"w":1280,"h":720}),
            now,
            1000,
            &mut hw
        ));
        assert!(!s.apply(
            &output(4, 1920, 1080),
            &json!({"w":1280,"h":720,"scale":123}),
            now,
            1000,
            &mut hw
        ));
        hw.actual = Some(json!({"id":4,"active":false}));
        assert!(!s.apply(&output(4, 1920, 1080), &mode(1024, 768), now, 1000, &mut hw));
        hw.actual = None;
        hw.fail = true;
        assert!(!s.apply(&output(4, 1920, 1080), &mode(1024, 768), now, 1000, &mut hw));
        assert_eq!(s.state(), before);
        assert_eq!(hw.applied.len(), 1);
    }
}
