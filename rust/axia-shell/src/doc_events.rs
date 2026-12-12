//! Document-helper results owned by Rust until a compatibility client drains them.
use serde_json::{json, Value};
use std::{
    ffi::{c_char, CStr},
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
    sync::{Mutex, OnceLock},
};

struct Wake(OwnedFd);
impl Wake {
    fn new() -> Option<Self> {
        let fd = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
        (fd >= 0).then(|| Self(unsafe { OwnedFd::from_raw_fd(fd) }))
    }
    fn fd(&self) -> i32 {
        self.0.as_raw_fd()
    }
    fn signal(&self) {
        let value = 1u64;
        loop {
            let rc = unsafe { libc::write(self.fd(), (&value as *const u64).cast(), 8) };
            if rc >= 0 || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted
            {
                break;
            }
        }
    }
    fn clear(&self) {
        let mut value = 0u64;
        loop {
            let rc = unsafe { libc::read(self.fd(), (&mut value as *mut u64).cast(), 8) };
            if rc >= 0 || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted
            {
                break;
            }
        }
    }
}
struct Queue {
    events: Mutex<Vec<Value>>,
    wake: Option<Wake>,
}
impl Queue {
    fn new() -> Self {
        Self {
            events: Mutex::new(Vec::new()),
            wake: Wake::new(),
        }
    }
    fn fd(&self) -> i32 {
        self.wake.as_ref().map_or(-1, Wake::fd)
    }
    fn push(&self, event: Value) {
        let mut events = self.events.lock().unwrap_or_else(|e| e.into_inner());
        events.push(event);
        if let Some(wake) = &self.wake {
            wake.signal();
        }
    }
    fn clear(&self) {
        let _events = self.events.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(wake) = &self.wake {
            wake.clear();
        }
    }
    fn drain(&self) -> Option<String> {
        let mut events = self.events.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(wake) = &self.wake {
            wake.clear();
        }
        if events.is_empty() {
            return None;
        }
        let result = serde_json::to_string(&*events).expect("document events are valid JSON");
        events.clear();
        Some(result)
    }
}
static QUEUE: OnceLock<Queue> = OnceLock::new();
fn queue() -> &'static Queue {
    QUEUE.get_or_init(Queue::new)
}
unsafe fn data(ptr: *const c_char) -> Option<Value> {
    if ptr.is_null() {
        return None;
    }
    serde_json::from_slice(CStr::from_ptr(ptr).to_bytes()).ok()
}
#[no_mangle]
pub extern "C" fn axia_doc_event_fd() -> i32 {
    queue().fd()
}
#[no_mangle]
pub extern "C" fn axia_doc_event_clear() {
    queue().clear();
}
#[no_mangle]
pub unsafe extern "C" fn axia_doc_event_simple(
    sid: i32,
    req: i32,
    kind: *const c_char,
    raw: *const c_char,
) {
    if kind.is_null() {
        return;
    }
    let kind = match CStr::from_ptr(kind).to_bytes() {
        b"ready" => "ready",
        b"done" => "done",
        b"err" => "err",
        b"prog" => "prog",
        b"part" => "part",
        b"crash" => "crash",
        _ => return,
    };
    let mut event = json!({"sid":sid,"req":req,"type":kind});
    if let Some(value) = data(raw) {
        event["data"] = value;
    }
    queue().push(event);
}
#[no_mangle]
pub unsafe extern "C" fn axia_doc_event_image(
    sid: i32,
    req: i32,
    image: i32,
    w: i32,
    h: i32,
    raw: *const c_char,
) {
    queue().push(json!({"sid":sid,"req":req,"type":"img","image":image,"w":w,"h":h,"data":data(raw).unwrap_or_else(|| json!({}))}));
}
#[no_mangle]
pub extern "C" fn axia_doc_event_blob(sid: i32, req: i32, blob: i32, size: usize) {
    queue().push(json!({"sid":sid,"req":req,"type":"blob","blob":blob,"size":size}));
}
/// The returned allocation is owned by C and must be freed with `free`.
#[no_mangle]
pub extern "C" fn axia_doc_event_poll() -> *mut c_char {
    let Some(text) = queue().drain() else {
        return std::ptr::null_mut();
    };
    unsafe {
        let ptr = libc::malloc(text.len() + 1).cast::<u8>();
        if ptr.is_null() {
            return std::ptr::null_mut();
        }
        std::ptr::copy_nonoverlapping(text.as_ptr(), ptr, text.len());
        *ptr.add(text.len()) = 0;
        ptr.cast()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::Arc, thread};
    fn readable(q: &Queue) -> bool {
        let mut fd = libc::pollfd {
            fd: q.fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        assert!(fd.fd >= 0);
        unsafe { libc::poll(&mut fd, 1, 0) == 1 }
    }
    #[test]
    fn producers_coalesce_without_losing_results_and_rearm() {
        let q = Arc::new(Queue::new());
        assert!(!readable(&q));
        let threads: Vec<_> = (0..8)
            .map(|i| {
                let q = q.clone();
                thread::spawn(move || {
                    for j in 0..200 {
                        q.push(json!({"sid":i,"req":j,"type":"part"}));
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        assert!(readable(&q));
        let rows: Vec<Value> = serde_json::from_str(&q.drain().unwrap()).unwrap();
        assert_eq!(rows.len(), 1600);
        assert!(!readable(&q));
        q.push(json!({"type":"done"}));
        assert!(readable(&q));
        q.clear();
        q.push(json!({"type":"crash"}));
        assert!(readable(&q));
        let rows: Vec<Value> = serde_json::from_str(&q.drain().unwrap()).unwrap();
        assert_eq!(
            rows.iter()
                .map(|e| e["type"].as_str().unwrap())
                .collect::<Vec<_>>(),
            vec!["done", "crash"]
        );
        assert!(!readable(&q));
        assert!(q.drain().is_none());
    }
    #[test]
    fn marshals_all_event_kinds_through_the_c_abi() {
        use std::ffi::CString;
        let _ = queue().drain();
        let typ = CString::new("part").unwrap();
        let data = CString::new(r#"{"index":2}"#).unwrap();
        unsafe {
            axia_doc_event_simple(4, 7, typ.as_ptr(), data.as_ptr());
            axia_doc_event_image(4, 7, 11, 12, 13, data.as_ptr());
        }
        axia_doc_event_blob(4, 7, 14, 15);
        for name in ["ready", "done", "err", "prog", "crash"] {
            let name = CString::new(name).unwrap();
            unsafe { axia_doc_event_simple(4, 7, name.as_ptr(), std::ptr::null()); }
        }
        let invalid = CString::new("unknown").unwrap();
        unsafe { axia_doc_event_simple(4, 7, invalid.as_ptr(), std::ptr::null()); }
        let ptr = axia_doc_event_poll();
        assert!(!ptr.is_null());
        let rows: Vec<Value> =
            serde_json::from_slice(unsafe { CStr::from_ptr(ptr) }.to_bytes()).unwrap();
        unsafe {
            libc::free(ptr.cast());
        }
        assert_eq!(
            rows[0],
            json!({"sid":4,"req":7,"type":"part","data":{"index":2}})
        );
        assert_eq!(
            rows[1],
            json!({"sid":4,"req":7,"type":"img","image":11,"w":12,"h":13,"data":{"index":2}})
        );
        assert_eq!(
            rows[2],
            json!({"sid":4,"req":7,"type":"blob","blob":14,"size":15})
        );
        assert_eq!(rows.len(), 8);
        for (row, name) in rows[3..].iter().zip(["ready", "done", "err", "prog", "crash"]) {
            assert_eq!(row, &json!({"sid":4,"req":7,"type":name}));
        }
        assert!(axia_doc_event_poll().is_null());
    }
}
