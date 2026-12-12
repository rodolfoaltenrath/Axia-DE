//! Mail client queues and request ownership shared by the compositor and C tools.
//! The caller serializes operations with the mail client's mutex; this mutex also
//! makes the exported boundary safe for independent callers.
use std::{
    collections::{HashMap, VecDeque},
    ffi::{c_char, c_int},
    ptr, slice,
    sync::{Arc, Mutex, OnceLock},
};

const OWNERS: usize = 8;
const MAX_ROUTES: usize = 512;
const MAX_ID: i32 = 1 << 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Done,
    Err,
    Event,
    Crash,
}
impl Kind {
    fn from_ffi(value: i32) -> Option<Self> {
        match value {
            1 => Some(Self::Done),
            2 => Some(Self::Err),
            3 => Some(Self::Event),
            4 => Some(Self::Crash),
            _ => None,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Err => "err",
            Self::Event => "evt",
            Self::Crash => "crash",
        }
    }
    fn is_reply(self) -> bool {
        matches!(self, Self::Done | Self::Err)
    }
}

/// Validated helper data stays structured until the C/JS compatibility boundary.
/// Broadcasts share one allocation across the session and all eligible apps.
#[derive(Debug)]
struct Event {
    id: i32,
    kind: Kind,
    data: Option<Vec<u8>>,
    pim: bool,
}
impl Event {
    fn new(id: i32, kind: Kind, data: Option<&[u8]>) -> Self {
        let mut pim = kind == Kind::Crash;
        let data = data
            .filter(|d| !d.is_empty())
            .map(|raw| match crate::json::parse(raw) {
                Ok(json) => {
                    if let Some(crate::json::Json::Str(value)) = json.get(b"ev") {
                        pim |= value == b"pim-changed" || value == b"ready";
                    }
                    raw.to_vec()
                }
                Err(_) => br#"{"error":"bad-json"}"#.to_vec(),
            });
        Self {
            id,
            kind,
            data,
            pim,
        }
    }
    fn append_json(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(b"{\"id\":");
        out.extend_from_slice(self.id.to_string().as_bytes());
        out.extend_from_slice(b",\"type\":\"");
        out.extend_from_slice(self.kind.name().as_bytes());
        out.push(b'"');
        if let Some(data) = &self.data {
            out.extend_from_slice(b",\"data\":");
            out.extend_from_slice(data);
        }
        out.push(b'}');
    }
}

#[derive(Default)]
struct Owner {
    mask: i32,
    events: VecDeque<Arc<Event>>,
}
struct State {
    owners: [Option<Owner>; OWNERS],
    session: VecDeque<Arc<Event>>,
    routes: HashMap<i32, i32>,
    next: i32,
    pending: i32,
}
impl Default for State {
    fn default() -> Self {
        Self {
            owners: Default::default(),
            session: VecDeque::new(),
            routes: HashMap::new(),
            next: 1,
            pending: 0,
        }
    }
}
impl State {
    fn open(&mut self, mask: i32) -> i32 {
        match self.owners.iter_mut().position(|o| o.is_none()) {
            Some(i) => {
                self.owners[i] = Some(Owner {
                    mask: if mask == 1 { 1 } else { 2 },
                    ..Default::default()
                });
                (i + 1) as i32
            }
            None => -1,
        }
    }
    fn close(&mut self, owner: i32) {
        if let Some(slot) = owner
            .checked_sub(1)
            .and_then(|i| self.owners.get_mut(i as usize))
        {
            *slot = None;
        }
        for route in self.routes.values_mut() {
            if *route == owner {
                *route = -2;
            }
        }
    }
    fn request(&mut self, owner: i32) -> i32 {
        if owner < 0
            || owner as usize > OWNERS
            || (owner > 0
                && (self.owners[owner as usize - 1].is_none()
                    || self.routes.values().filter(|&&o| o != 0).count() >= MAX_ROUTES))
        {
            return -1;
        }
        // Session requests are also tracked so wrapping cannot reuse an outstanding id.
        let start = self.next;
        while self.routes.contains_key(&self.next) {
            self.next = if self.next == MAX_ID {
                1
            } else {
                self.next + 1
            };
            if self.next == start {
                return -1;
            }
        }
        let id = self.next;
        self.next = if id == MAX_ID { 1 } else { id + 1 };
        self.routes.insert(id, owner);
        self.pending += 1;
        id
    }
    fn take(&mut self, id: i32) -> i32 {
        self.routes.remove(&id).unwrap_or(0)
    }
    fn cancel(&mut self, id: i32) {
        if self.routes.remove(&id).is_some() {
            self.pending = self.pending.saturating_sub(1);
        }
    }
    fn crash(&mut self) {
        self.routes.clear();
        self.pending = 0;
    }
    // Bit 0 wakes the session, bit 1 wakes the isolated-app broker.
    fn push(&mut self, owner: i32, event: Event) -> i32 {
        let mut signals = 0;
        let reply = event.kind.is_reply();
        let event = Arc::new(event);
        if owner == 0 || owner == -1 {
            self.session.push_back(Arc::clone(&event));
            signals |= 1;
        }
        if owner == -1 {
            for o in self.owners.iter_mut().flatten() {
                if o.mask == 1 || event.pim {
                    o.events.push_back(Arc::clone(&event));
                    signals |= 2;
                }
            }
        } else if owner > 0 {
            if let Some(Some(o)) = self.owners.get_mut(owner as usize - 1) {
                o.events.push_back(event);
                signals |= 2;
            }
        }
        if reply {
            self.pending = self.pending.saturating_sub(1);
        }
        signals
    }

    fn poll(&mut self, owner: i32) -> *mut c_char {
        let q = if owner == 0 {
            &mut self.session
        } else if let Some(Some(o)) = owner
            .checked_sub(1)
            .and_then(|i| self.owners.get_mut(i as usize))
        {
            &mut o.events
        } else {
            return ptr::null_mut();
        };
        if q.is_empty() {
            return ptr::null_mut();
        }
        // Encode at the compatibility boundary, retaining the queue on failure.
        let Some(capacity) = q.iter().try_fold(2usize, |n, event| {
            n.checked_add(48)?
                .checked_add(event.data.as_ref().map_or(0, Vec::len))
        }) else {
            return ptr::null_mut();
        };
        let mut json = Vec::new();
        if json.try_reserve_exact(capacity).is_err() {
            return ptr::null_mut();
        }
        json.push(b'[');
        for (i, event) in q.iter().enumerate() {
            if i != 0 {
                json.push(b',');
            }
            event.append_json(&mut json);
        }
        json.push(b']');
        json.push(0);
        let out = unsafe { libc::malloc(json.len()) as *mut u8 };
        if out.is_null() {
            return ptr::null_mut();
        }
        unsafe {
            ptr::copy_nonoverlapping(json.as_ptr(), out, json.len());
        }
        q.clear();
        out.cast()
    }
}
fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(State::default()))
}
fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    f(&mut state().lock().unwrap_or_else(|e| e.into_inner()))
}
#[no_mangle]
extern "C" fn axia_mail_queue_open(mask: c_int) -> c_int {
    with(|s| s.open(mask))
}
#[no_mangle]
extern "C" fn axia_mail_queue_close(owner: c_int) {
    with(|s| s.close(owner));
}
#[no_mangle]
extern "C" fn axia_mail_queue_request(owner: c_int) -> c_int {
    with(|s| s.request(owner))
}
#[no_mangle]
extern "C" fn axia_mail_queue_take(id: c_int) -> c_int {
    with(|s| s.take(id))
}
#[no_mangle]
extern "C" fn axia_mail_queue_cancel(id: c_int) {
    with(|s| s.cancel(id));
}
#[no_mangle]
extern "C" fn axia_mail_queue_crash() {
    with(State::crash);
}
#[no_mangle]
extern "C" fn axia_mail_queue_pending() -> c_int {
    with(|s| s.pending)
}
#[no_mangle]
unsafe extern "C" fn axia_mail_queue_push(
    owner: c_int,
    id: c_int,
    kind: c_int,
    data: *const u8,
    len: usize,
) -> c_int {
    let Some(kind) = Kind::from_ffi(kind) else {
        return 0;
    };
    if len > isize::MAX as usize || (data.is_null() && len != 0) {
        return 0;
    }
    let data = if len == 0 {
        None
    } else {
        Some(slice::from_raw_parts(data, len))
    };
    let event = Event::new(id, kind, data);
    with(|s| s.push(owner, event))
}
#[no_mangle]
extern "C" fn axia_mail_queue_poll(owner: c_int) -> *mut c_char {
    with(|s| s.poll(owner))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn poll(s: &mut State, owner: i32) -> Option<String> {
        let p = s.poll(owner);
        if p.is_null() {
            return None;
        }
        let text = unsafe { std::ffi::CStr::from_ptr(p).to_str().unwrap().to_owned() };
        unsafe {
            libc::free(p.cast());
        }
        Some(text)
    }
    fn event(id: i32, kind: Kind, data: &[u8]) -> Event {
        Event::new(id, kind, Some(data))
    }
    #[test]
    fn private_replies_and_filtered_broadcasts() {
        let mut s = State::default();
        let mail = s.open(1);
        let pim = s.open(2);
        let a = s.request(mail);
        let b = s.request(pim);
        let owner = s.take(a);
        assert_eq!(s.push(owner, event(a, Kind::Done, br#"{"ok":1}"#)), 2);
        let owner = s.take(b);
        s.push(owner, event(b, Kind::Err, br#"{"error":"x"}"#));
        s.push(-1, event(0, Kind::Event, br#"{"ev":"new"}"#));
        s.push(-1, event(0, Kind::Event, br#"{"ev":"ready"}"#));
        assert_eq!(
            poll(&mut s, mail).unwrap(),
            r#"[{"id":1,"type":"done","data":{"ok":1}},{"id":0,"type":"evt","data":{"ev":"new"}},{"id":0,"type":"evt","data":{"ev":"ready"}}]"#
        );
        assert_eq!(
            poll(&mut s, pim).unwrap(),
            r#"[{"id":2,"type":"err","data":{"error":"x"}},{"id":0,"type":"evt","data":{"ev":"ready"}}]"#
        );
        assert_eq!(
            poll(&mut s, 0).unwrap(),
            r#"[{"id":0,"type":"evt","data":{"ev":"new"}},{"id":0,"type":"evt","data":{"ev":"ready"}}]"#
        );
        assert_eq!(s.pending, 0);
    }
    #[test]
    fn strict_validation_and_pim_filter_match_the_shared_parser() {
        let mut s = State::default();
        let mail = s.open(1);
        let pim = s.open(2);
        for data in [
            br#"{"ev":"pim-changed","ev":"new"}"#.as_slice(),
            br#"{"ev":"ready","x":"\u0000"}"#,
            b"{bad",
            br#"{"ev":"new","secret":"hidden"}"#,
        ] {
            s.push(-1, event(0, Kind::Event, data));
        }
        assert!(poll(&mut s, pim).is_none());
        let result = poll(&mut s, mail).unwrap();
        assert_eq!(result.matches("bad-json").count(), 3);
        assert!(result.contains("hidden"));
        s.push(-1, event(0, Kind::Event, br#"{"ev":"pim\u002dchanged"}"#));
        s.push(-1, Event::new(0, Kind::Crash, None));
        assert_eq!(
            poll(&mut s, pim).unwrap(),
            r#"[{"id":0,"type":"evt","data":{"ev":"pim\u002dchanged"}},{"id":0,"type":"crash"}]"#
        );
    }
    #[test]
    fn broadcasts_share_storage_and_are_drained_independently() {
        let mut s = State::default();
        let a = s.open(1);
        let b = s.open(2);
        s.push(-1, event(0, Kind::Event, br#"{"ev":"ready"}"#));
        assert!(Arc::ptr_eq(
            &s.session[0],
            &s.owners[a as usize - 1].as_ref().unwrap().events[0]
        ));
        assert!(Arc::ptr_eq(
            &s.session[0],
            &s.owners[b as usize - 1].as_ref().unwrap().events[0]
        ));
        assert!(poll(&mut s, a).is_some());
        assert!(poll(&mut s, a).is_none());
        assert!(poll(&mut s, b).is_some());
        assert!(poll(&mut s, 0).is_some());
    }
    #[test]
    fn close_discards_events_and_late_replies_after_reuse() {
        let mut s = State::default();
        let owner = s.open(1);
        let id = s.request(owner);
        s.push(owner, event(0, Kind::Event, b"null"));
        s.close(owner);
        assert_eq!(s.open(1), owner);
        let target = s.take(id);
        assert_eq!(target, -2);
        assert_eq!(s.push(target, event(id, Kind::Done, b"{}")), 0);
        assert!(poll(&mut s, owner).is_none());
        assert_eq!(s.pending, 0);
    }
    #[test]
    fn limits_crash_and_wrapping_ids() {
        let mut s = State::default();
        let owner = s.open(1);
        for _ in 0..MAX_ROUTES {
            assert!(s.request(owner) > 0);
        }
        assert_eq!(s.request(owner), -1);
        s.crash();
        assert_eq!(s.pending, 0);
        s.next = MAX_ID;
        assert_eq!(s.request(0), MAX_ID);
        assert_eq!(s.request(0), 1);
        s.next = MAX_ID;
        assert_eq!(s.request(0), 2);
        s.cancel(2);
        assert_eq!(s.pending, 2);
    }
    #[test]
    fn owner_limit_and_invalid_poll() {
        let mut s = State::default();
        for _ in 0..OWNERS {
            assert!(s.open(1) > 0);
        }
        assert_eq!(s.open(1), -1);
        assert!(poll(&mut s, -1).is_none());
        assert_eq!(s.request(9), -1);
    }
    #[test]
    fn session_requests_do_not_consume_owner_route_capacity() {
        let mut s = State::default();
        for _ in 0..MAX_ROUTES {
            assert!(s.request(0) > 0);
        }
        let owner = s.open(1);
        assert!(s.request(owner) > 0);
    }
    #[test]
    fn concurrent_requests_remain_private_and_unique() {
        use std::{collections::HashSet, thread};
        let state = Arc::new(Mutex::new(State::default()));
        let owners: Vec<_> = (0..OWNERS).map(|_| state.lock().unwrap().open(1)).collect();
        let threads: Vec<_> = owners
            .iter()
            .copied()
            .map(|owner| {
                let state = Arc::clone(&state);
                thread::spawn(move || {
                    let mut ids = Vec::new();
                    for _ in 0..60 {
                        let mut s = state.lock().unwrap();
                        let id = s.request(owner);
                        assert!(id > 0);
                        let target = s.take(id);
                        s.push(target, event(id, Kind::Done, b"{}"));
                        ids.push(id);
                    }
                    ids
                })
            })
            .collect();
        let groups: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
        let ids: HashSet<_> = groups.iter().flatten().copied().collect();
        assert_eq!(ids.len(), OWNERS * 60);
        let mut s = state.lock().unwrap();
        for (owner, group) in owners.into_iter().zip(groups) {
            let expected = format!(
                "[{}]",
                group
                    .iter()
                    .map(|id| format!(r#"{{"id":{id},"type":"done","data":{{}}}}"#))
                    .collect::<Vec<_>>()
                    .join(",")
            );
            assert_eq!(poll(&mut s, owner).unwrap(), expected);
        }
        assert_eq!(s.pending, 0);
    }
    #[test]
    fn ffi_rejects_bad_inputs_without_touching_pending() {
        unsafe {
            assert_eq!(axia_mail_queue_push(0, 1, 99, ptr::null(), 0), 0);
            assert_eq!(axia_mail_queue_push(0, 1, 1, ptr::null(), 1), 0);
        }
    }
}
