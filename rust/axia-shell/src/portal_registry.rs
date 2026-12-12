//! The portal's outstanding chooser requests; D-Bus delivery stays in the transport.
use std::{cell::RefCell, ffi::{c_char, CStr}};

const SLOTS: usize = 8;
const PER_CALLER: usize = 2;

#[repr(C)]
#[derive(Default)]
pub struct Admission {
    duplicates: [u32; SLOTS],
    duplicate_count: u32,
    caller_cancel: u32,
    capacity_cancel: u32,
}

#[repr(C)]
#[derive(Clone)]
pub struct Pick {
    id: u32,
    owner: [u8; 256],
    path: [u8; 512],
    choices: [u8; 4096],
}

impl Pick {
    fn string(bytes: &[u8]) -> &[u8] {
        &bytes[..bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len())]
    }
}

#[derive(Default)]
struct Registry {
    picks: Vec<Pick>,
    sequence: u32,
}

impl Registry {
    fn admission(&self, owner: &[u8], path: &[u8]) -> Admission {
        let mut plan = Admission::default();
        let mut remaining: Vec<&Pick> = self.picks.iter().filter(|p| {
            if Pick::string(&p.path) == path {
                plan.duplicates[plan.duplicate_count as usize] = p.id;
                plan.duplicate_count += 1;
                false
            } else { true }
        }).collect();
        let mut caller: Vec<_> = remaining.iter().filter(|p| Pick::string(&p.owner) == owner).collect();
        caller.sort_by_key(|p| p.id);
        if caller.len() >= PER_CALLER {
            plan.caller_cancel = caller[0].id;
            remaining.retain(|p| p.id != plan.caller_cancel);
        }
        if remaining.len() >= SLOTS {
            plan.capacity_cancel = remaining.iter().map(|p| p.id).min().unwrap_or(0);
        }
        plan
    }
    fn next(&mut self) -> u32 {
        loop {
            self.sequence = self.sequence.wrapping_add(1).max(1);
            if !self.picks.iter().any(|p| p.id == self.sequence) {
                return self.sequence;
            }
        }
    }
    fn oldest(&self, owner: Option<&[u8]>) -> (u32, u32) {
        let mut matching = self.picks.iter().filter(|p| owner.is_none_or(|s| Pick::string(&p.owner) == s));
        let first = matching.next();
        let mut count = u32::from(first.is_some());
        let mut id = first.map_or(0, |p| p.id);
        for p in matching {
            count += 1;
            id = id.min(p.id);
        }
        (id, count)
    }
    fn find(&self, path: &[u8], owner: Option<&[u8]>) -> u32 {
        self.picks.iter().find(|p| Pick::string(&p.path) == path && owner.is_none_or(|s| Pick::string(&p.owner) == s)).map_or(0, |p| p.id)
    }
    fn insert(&mut self, id: u32, owner: &[u8], path: &[u8], choices: &[u8]) -> bool {
        fn copy<const N: usize>(value: &[u8]) -> Option<[u8; N]> {
            if value.len() >= N || value.contains(&0) { return None; }
            let mut out = [0; N];
            out[..value.len()].copy_from_slice(value);
            Some(out)
        }
        if id == 0 || self.picks.len() >= SLOTS || self.picks.iter().any(|p| p.id == id) { return false; }
        let (Some(owner), Some(path), Some(choices)) = (copy(owner), copy(path), copy(choices)) else { return false };
        self.picks.push(Pick { id, owner, path, choices });
        true
    }
    fn take(&mut self, id: u32) -> Option<Pick> {
        let index = self.picks.iter().position(|p| p.id == id)?;
        Some(self.picks.remove(index))
    }
}
thread_local! { static REGISTRY: RefCell<Registry> = RefCell::new(Registry::default()); }

unsafe fn bytes<'a>(value: *const c_char) -> Option<&'a [u8]> {
    (!value.is_null()).then(|| CStr::from_ptr(value).to_bytes())
}

#[no_mangle]
pub extern "C" fn axia_portal_pick_next() -> u32 {
    REGISTRY.with(|r| r.borrow_mut().next())
}
#[no_mangle]
pub unsafe extern "C" fn axia_portal_pick_admission(owner: *const c_char, path: *const c_char, out: *mut Admission) -> i32 {
    let (Some(owner), Some(path)) = (bytes(owner), bytes(path)) else { return 0 };
    if out.is_null() { return 0; }
    out.write(REGISTRY.with(|r| r.borrow().admission(owner, path)));
    1
}
#[no_mangle]
pub unsafe extern "C" fn axia_portal_pick_oldest(owner: *const c_char, count: *mut u32) -> u32 {
    let (id, n) = REGISTRY.with(|r| r.borrow().oldest(bytes(owner)));
    if !count.is_null() { *count = n; }
    id
}
#[no_mangle]
pub unsafe extern "C" fn axia_portal_pick_find(path: *const c_char, owner: *const c_char) -> u32 {
    let Some(path) = bytes(path) else { return 0 };
    REGISTRY.with(|r| r.borrow().find(path, bytes(owner)))
}
#[no_mangle]
pub unsafe extern "C" fn axia_portal_pick_insert(id: u32, owner: *const c_char, path: *const c_char, choices: *const c_char) -> i32 {
    let (Some(owner), Some(path), Some(choices)) = (bytes(owner), bytes(path), bytes(choices)) else { return 0 };
    i32::from(REGISTRY.with(|r| r.borrow_mut().insert(id, owner, path, choices)))
}
#[no_mangle]
pub unsafe extern "C" fn axia_portal_pick_take(id: u32, out: *mut Pick) -> i32 {
    if out.is_null() { return 0; }
    match REGISTRY.with(|r| r.borrow_mut().take(id)) {
        Some(pick) => { out.write(pick); 1 }
        None => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requests_are_owned_by_sender_and_taken_once() {
        let mut r = Registry::default();
        let a = r.next(); let b = r.next(); let c = r.next();
        assert!(r.insert(a, b":1.1", b"/a", b"choice\tvalue\n"));
        assert!(r.insert(b, b":1.2", b"/b", b""));
        assert!(r.insert(c, b":1.1", b"/c", b""));
        assert_eq!(r.oldest(Some(b":1.1")), (a, 2));
        assert_eq!(r.oldest(None), (a, 3));
        assert_eq!(r.find(b"/a", Some(b":1.2")), 0);
        assert_eq!(r.find(b"/a", None), a);
        assert_eq!(Pick::string(&r.take(a).unwrap().choices), b"choice\tvalue\n");
        assert!(r.take(a).is_none());
        assert_eq!(r.oldest(Some(b":1.1")), (c, 1));
    }
    #[test]
    fn slot_bounds_invalid_data_and_sequence_wrap() {
        let mut r = Registry::default();
        assert!(!r.insert(0, b"a", b"/a", b""));
        assert!(!r.insert(1, &[b'x'; 256], b"/a", b""));
        assert!(!r.insert(1, b"a", b"/a\0b", b""));
        for id in 1..=8 { assert!(r.insert(id, b"a", b"/a", b"")); }
        assert!(!r.insert(9, b"a", b"/b", b""));
        r.sequence = u32::MAX;
        assert_eq!(r.next(), 9);
        assert!(r.take(1).is_some());
        assert!(r.insert(9, b"a", b"/b", b""));
    }
    #[test]
    fn admission_replaces_duplicates_and_limits_each_owner_and_total() {
        let mut r = Registry::default();
        for id in 1..=8 {
            let owner = if id <= 2 { b"owner".as_slice() } else { b"other".as_slice() };
            assert!(r.insert(id, owner, format!("/{id}").as_bytes(), b""));
        }
        let duplicate = r.admission(b"owner", b"/1");
        assert_eq!(&duplicate.duplicates[..duplicate.duplicate_count as usize], &[1]);
        assert_eq!((duplicate.caller_cancel, duplicate.capacity_cancel), (0, 0));
        let caller = r.admission(b"owner", b"/new");
        assert_eq!((caller.caller_cancel, caller.capacity_cancel), (1, 0));
        let full = r.admission(b"new-owner", b"/new");
        assert_eq!((full.caller_cancel, full.capacity_cancel), (0, 1));
    }
    #[test]
    fn c_transport_uses_the_same_registry_and_preserves_record_layout() {
        use std::ffi::CString;
        let owner = CString::new(":1.99").unwrap();
        let path = CString::new("/request/99").unwrap();
        let choices = CString::new("choice\tvalue\n").unwrap();
        unsafe {
            let id = axia_portal_pick_next();
            let mut plan = Admission::default();
            assert_eq!(axia_portal_pick_admission(owner.as_ptr(), path.as_ptr(), &mut plan), 1);
            assert_eq!(axia_portal_pick_insert(id, owner.as_ptr(), path.as_ptr(), choices.as_ptr()), 1);
            assert_eq!(axia_portal_pick_find(path.as_ptr(), owner.as_ptr()), id);
            let mut pick = std::mem::MaybeUninit::<Pick>::uninit();
            assert_eq!(axia_portal_pick_take(id, pick.as_mut_ptr()), 1);
            let pick = pick.assume_init();
            assert_eq!(pick.id, id);
            assert_eq!(Pick::string(&pick.owner), b":1.99");
            assert_eq!(Pick::string(&pick.path), b"/request/99");
            assert_eq!(Pick::string(&pick.choices), b"choice\tvalue\n");
            assert_eq!(axia_portal_pick_take(id, std::ptr::null_mut()), 0);
        }
    }
}
