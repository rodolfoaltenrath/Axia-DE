//! Authenticate asynchronous notification senders and own their pending calls.
use super::Message;
use crate::dbus_reader::Reader;
use std::{
    cell::{Cell, RefCell},
    ffi::{c_char, c_int, CStr},
    ptr,
};

const LIMIT: usize = 32;
const TIMEOUT_MS: f64 = 3000.;
const NO_NOTIFICATIONS: u32 = 1 << 10; // FW_R_NO_NOTIFICATIONS
type Lookup = unsafe extern "C" fn(u32, *mut c_char, usize) -> c_int;
type Finish = unsafe extern "C" fn(*const Message, c_int);
type Free = unsafe extern "C" fn(*mut Message);
struct Pending {
    serial: u32,
    since: f64,
    call: Message,
}
struct Queue {
    entries: [Option<Pending>; LIMIT],
    len: usize,
}
impl Queue {
    const fn new() -> Self {
        Self {
            entries: [const { None }; LIMIT],
            len: 0,
        }
    }
    fn remove(&mut self, index: usize) -> Pending {
        let entry = self.entries[index].take().unwrap();
        self.len -= 1;
        if index != self.len {
            self.entries[index] = self.entries[self.len].take();
        }
        entry
    }
}
thread_local! {
    static QUEUE: RefCell<Queue> = const { RefCell::new(Queue::new()) };
    static LOOKUP: Cell<Option<Lookup>> = const { Cell::new(None) };
}

/// The callback follows notifyd.h's PID-to-app contract and is used on this thread.
#[no_mangle]
pub extern "C" fn notifyd_set_app_of_pid(lookup: Option<Lookup>) {
    LOOKUP.with(|slot| slot.set(lookup));
}
unsafe fn blocked(pid: u32) -> bool {
    if pid == 0 {
        return true;
    }
    let mut app = [0 as c_char; 128]; // FW_APP_MAX
    let lookup = LOOKUP.with(Cell::get).unwrap_or(crate::appid::appid_of_pid);
    let result = lookup(pid, app.as_mut_ptr(), app.len());
    if result < 0 {
        return true;
    }
    if result != 0 {
        return false;
    }
    // A misbehaving test/host callback must not cause an out-of-bounds C-string read.
    app[127] = 0;
    crate::restrictions::restrict_blocks(app.as_ptr(), NO_NOTIFICATIONS) != 0
}
#[no_mangle]
pub extern "C" fn axia_notifyd_pending_full() -> c_int {
    QUEUE.with(|q| i32::from(q.borrow().len >= LIMIT))
}
#[no_mangle]
pub extern "C" fn axia_notifyd_pending_count() -> c_int {
    QUEUE.with(|q| q.borrow().len as c_int)
}

/// Takes ownership of `message.raw` only on success. Call on the D-Bus thread.
#[no_mangle]
pub unsafe extern "C" fn axia_notifyd_pending_push(
    serial: u32,
    message: *mut Message,
    since: f64,
) -> c_int {
    let Some(message) = message.as_mut() else {
        return 0;
    };
    if serial == 0 {
        return 0;
    }
    QUEUE.with(|q| {
        let mut q = q.borrow_mut();
        if q.len >= LIMIT {
            return 0;
        }
        let call = ptr::read(message);
        message.raw = ptr::null_mut();
        let index = q.len;
        q.entries[index] = Some(Pending {
            serial,
            since,
            call,
        });
        q.len += 1;
        1
    })
}

/// Ignores untrusted senders and unknown serials. Other failures are denied.
#[no_mangle]
pub unsafe extern "C" fn axia_notifyd_pending_reply(
    message: *const Message,
    finish: Option<Finish>,
    free: Option<Free>,
) {
    let (Some(message), Some(finish), Some(free)) = (message.as_ref(), finish, free) else {
        return;
    };
    if !matches!(message.kind, 2 | 3)
        || message.sender.is_null()
        || CStr::from_ptr(message.sender) != c"org.freedesktop.DBus"
    {
        return;
    }
    let Some(mut pending) = QUEUE.with(|q| {
        let mut q = q.borrow_mut();
        let index = q.entries[..q.len]
            .iter()
            .position(|p| p.as_ref().is_some_and(|p| p.serial == message.reply_serial));
        index.map(|i| q.remove(i))
    }) else {
        return;
    };
    let pid = if message.kind == 2
        && !message.signature.is_null()
        && CStr::from_ptr(message.signature) == c"u"
        && !message.body.is_null()
    {
        let bytes = std::slice::from_raw_parts(message.body, message.body_len as usize);
        Reader {
            bytes,
            pos: 0,
            big: message.big != 0,
        }
        .u32()
        .unwrap_or(0)
    } else {
        0
    };
    finish(&pending.call, i32::from(blocked(pid)));
    free(&mut pending.call);
}

/// Expired or unreadable senders fail closed. No queue borrow crosses a callback.
#[no_mangle]
pub unsafe extern "C" fn axia_notifyd_pending_expire(
    now: f64,
    finish: Option<Finish>,
    free: Option<Free>,
) -> c_int {
    let (Some(finish), Some(free)) = (finish, free) else {
        return 0;
    };
    let mut dropped = 0;
    loop {
        let next = QUEUE.with(|q| {
            let mut q = q.borrow_mut();
            let index = q.entries[..q.len]
                .iter()
                .position(|p| p.as_ref().is_some_and(|p| !(now - p.since < TIMEOUT_MS)));
            index.map(|i| q.remove(i))
        });
        let Some(mut pending) = next else { break };
        finish(&pending.call, 1);
        free(&mut pending.call);
        dropped += 1;
    }
    dropped
}
#[no_mangle]
pub unsafe extern "C" fn axia_notifyd_pending_clear(free: Option<Free>) {
    let Some(free) = free else { return };
    loop {
        let entry = QUEUE.with(|q| {
            let mut q = q.borrow_mut();
            if q.len == 0 {
                None
            } else {
                Some(q.remove(0))
            }
        });
        let Some(mut entry) = entry else { break };
        free(&mut entry.call);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    thread_local! { static FINISHED: RefCell<Vec<(u32, bool)>> = const { RefCell::new(Vec::new()) }; static FREES: Cell<usize> = const { Cell::new(0) }; }
    unsafe extern "C" fn finish(call: *const Message, blocked: c_int) {
        // Reentrant reads must not borrow the queue while it is mutably borrowed.
        let _ = axia_notifyd_pending_count();
        assert!(!(*call).raw.is_null());
        FINISHED.with(|v| v.borrow_mut().push(((*call).serial, blocked != 0)));
    }
    unsafe extern "C" fn free(call: *mut Message) {
        assert!(!(*call).raw.is_null());
        (*call).raw = ptr::null_mut();
        FREES.with(|n| n.set(n.get() + 1));
    }
    unsafe extern "C" fn lookup(pid: u32, _: *mut c_char, _: usize) -> c_int {
        if pid == 200 {
            1
        } else {
            -1
        } // outside any sandbox, or unreadable
    }
    fn reset() {
        unsafe {
            axia_notifyd_pending_clear(Some(free));
        }
        notifyd_set_app_of_pid(Some(lookup));
        FINISHED.with(|v| v.borrow_mut().clear());
        FREES.with(|n| n.set(0));
    }
    fn call(serial: u32) -> Message {
        let mut m: Message = unsafe { std::mem::zeroed() };
        m.serial = serial;
        m.raw = 1usize as *mut u8;
        m
    }
    fn reply(serial: u32, sender: &CStr, pid: u32, big: bool, body: &mut [u8; 4]) -> Message {
        *body = if big {
            pid.to_be_bytes()
        } else {
            pid.to_le_bytes()
        };
        let mut m: Message = unsafe { std::mem::zeroed() };
        m.kind = 2;
        m.sender = sender.as_ptr();
        m.signature = c"u".as_ptr();
        m.reply_serial = serial;
        m.big = u8::from(big);
        m.body = body.as_ptr();
        m.body_len = body.len() as u32;
        m
    }
    #[test]
    fn only_bus_replies_can_finish_the_right_request() {
        reset();
        let mut pending = call(7);
        assert_eq!(
            unsafe { axia_notifyd_pending_push(42, &mut pending, 100.) },
            1
        );
        assert!(pending.raw.is_null());
        let mut bytes = [0; 4];
        let forged = reply(42, c":1.5", 200, false, &mut bytes);
        unsafe {
            axia_notifyd_pending_reply(&forged, Some(finish), Some(free));
        }
        assert_eq!(axia_notifyd_pending_count(), 1);
        let unknown = reply(43, c"org.freedesktop.DBus", 200, false, &mut bytes);
        unsafe {
            axia_notifyd_pending_reply(&unknown, Some(finish), Some(free));
        }
        assert_eq!(axia_notifyd_pending_count(), 1);
        let real = reply(42, c"org.freedesktop.DBus", 200, true, &mut bytes);
        unsafe {
            axia_notifyd_pending_reply(&real, Some(finish), Some(free));
        }
        assert_eq!(axia_notifyd_pending_count(), 0);
        FINISHED.with(|v| assert_eq!(&*v.borrow(), &[(7, false)]));
        FREES.with(|n| assert_eq!(n.get(), 1));
    }
    #[test]
    fn unreadable_wrong_signature_error_and_short_body_fail_closed() {
        reset();
        for i in 0..4 {
            let mut pending = call(10 + i);
            assert_eq!(
                unsafe { axia_notifyd_pending_push(20 + i, &mut pending, 0.) },
                1
            );
            let mut bytes = [0; 4];
            let mut msg = reply(
                20 + i,
                c"org.freedesktop.DBus",
                if i == 0 { 100 } else { 200 },
                false,
                &mut bytes,
            );
            match i {
                1 => msg.signature = c"s".as_ptr(),
                2 => msg.kind = 3,
                3 => msg.body_len = 3,
                _ => {}
            }
            unsafe {
                axia_notifyd_pending_reply(&msg, Some(finish), Some(free));
            }
        }
        FINISHED.with(|v| {
            assert_eq!(
                &*v.borrow(),
                &[(10, true), (11, true), (12, true), (13, true)]
            )
        });
        FREES.with(|n| assert_eq!(n.get(), 4));
    }
    #[test]
    fn limit_timeout_and_disconnect_release_messages_once() {
        reset();
        for i in 0..LIMIT {
            let mut msg = call(i as u32);
            assert_eq!(
                unsafe { axia_notifyd_pending_push(i as u32 + 1, &mut msg, 100.) },
                1
            );
            assert!(msg.raw.is_null());
        }
        assert_eq!(axia_notifyd_pending_full(), 1);
        let mut extra = call(100);
        assert_eq!(
            unsafe { axia_notifyd_pending_push(50, &mut extra, 100.) },
            0
        );
        assert!(!extra.raw.is_null());
        assert_eq!(
            unsafe { axia_notifyd_pending_expire(3099., Some(finish), Some(free)) },
            0
        );
        assert_eq!(
            unsafe { axia_notifyd_pending_expire(3100., Some(finish), Some(free)) },
            32
        );
        assert_eq!(axia_notifyd_pending_count(), 0);
        FINISHED.with(|v| assert!(v.borrow().iter().all(|(_, denied)| *denied)));
        FREES.with(|n| assert_eq!(n.get(), 32));
        let mut msg = call(200);
        assert_eq!(unsafe { axia_notifyd_pending_push(1, &mut msg, 0.) }, 1);
        unsafe {
            axia_notifyd_pending_clear(Some(free));
            axia_notifyd_pending_clear(Some(free));
        }
        FREES.with(|n| assert_eq!(n.get(), 33));
    }
}
