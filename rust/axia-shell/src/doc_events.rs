//! Document-helper results owned by Rust until a compatibility client drains them.
use serde_json::{json, Value};
use std::{
    collections::HashMap,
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
    events: Mutex<Events>,
    wake: Option<Wake>,
}
#[derive(Default)]
struct Events {
    compat: Vec<Value>,
    native: HashMap<(i32,i32), Ticket>,
}
#[derive(Default)]
struct Ticket { events: Vec<Value>, abandoned: bool }
fn terminal(event: &Value) -> bool { matches!(event["type"].as_str(),Some("done" | "err" | "img" | "blob")) }
impl Queue {
    fn new() -> Self {
        Self {
            events: Mutex::new(Events::default()),
            wake: Wake::new(),
        }
    }
    fn fd(&self) -> i32 {
        self.wake.as_ref().map_or(-1, Wake::fd)
    }
    fn push(&self, event: Value) {
        let mut events = self.events.lock().unwrap_or_else(|e| e.into_inner());
        let key=(event["sid"].as_i64().unwrap_or(0) as i32,event["req"].as_i64().unwrap_or(0) as i32);
        if let Some(ticket)=events.native.get_mut(&key) {ticket.events.push(event);} else {events.compat.push(event);}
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
        if events.compat.is_empty() {
            return None;
        }
        let result = serde_json::to_string(&events.compat).expect("document events are valid JSON");
        events.compat.clear();
        Some(result)
    }
    /// Called on the compositor thread before JS can poll. Move an unusually
    /// fast completion that arrived between doc_request and registration.
    fn register(&self, key:(i32,i32)) {
        let mut events=self.events.lock().unwrap_or_else(|e|e.into_inner());
        let mut ticket=Ticket::default();
        let mut i=0;
        while i<events.compat.len() {
            let e=&events.compat[i];
            if e["sid"].as_i64()==Some(key.0 as i64) && e["req"].as_i64()==Some(key.1 as i64) {
                ticket.events.push(events.compat.remove(i));
            } else {i+=1;}
        }
        events.native.insert(key,ticket);
    }
    fn ready(&self,key:(i32,i32))->bool {
        self.events.lock().unwrap_or_else(|e|e.into_inner()).native.get(&key).is_some_and(|t|t.events.iter().any(terminal))
    }
    fn take(&self,key:(i32,i32))->Option<Vec<Value>> {
        let mut events=self.events.lock().unwrap_or_else(|e|e.into_inner());
        if !events.native.get(&key).is_some_and(|t|t.events.iter().any(terminal)) {return None;}
        events.native.remove(&key).map(|t|t.events)
    }
    fn abandon(&self,key:(i32,i32),cancelled:bool) {
        let mut events=self.events.lock().unwrap_or_else(|e|e.into_inner());
        if cancelled {events.native.remove(&key);}
        else if let Some(ticket)=events.native.get_mut(&key) {ticket.abandoned=true;}
    }
    fn abandoned_sessions(&self)->Vec<i32> {
        let events=self.events.lock().unwrap_or_else(|e|e.into_inner());
        events.native.iter().filter_map(|((sid,_),ticket)|ticket.abandoned.then_some(*sid)).collect()
    }
    fn collect_abandoned(&self,dead:&[i32])->Vec<Value> {
        let mut events=self.events.lock().unwrap_or_else(|e|e.into_inner());
        let keys:Vec<_>=events.native.iter().filter_map(|(key,ticket)|
            (ticket.abandoned && (dead.contains(&key.0) || ticket.events.iter().any(terminal))).then_some(*key)).collect();
        keys.into_iter().flat_map(|key|events.native.remove(&key).unwrap().events).collect()
    }
    fn native_pending(&self)->bool { !self.events.lock().unwrap_or_else(|e|e.into_inner()).native.is_empty() }
}
static QUEUE: OnceLock<Queue> = OnceLock::new();
fn queue() -> &'static Queue {
    QUEUE.get_or_init(Queue::new)
}

/// Render in an already-open PDF session without diverting its other requests.
pub(crate) fn render(sid:i32,page:usize)->Option<(i32,i32)> {
    request(sid,11,json!({"page":page,"width":520,"rot":0,"invert":false}),8,30000)
}
/// Open in a session shared with the SDK without diverting unrelated events.
#[cfg(not(test))]
pub(crate) fn open_pdf(sid:i32)->Option<(i32,i32)> {
    request(sid,10,json!({"slot":0,"quick":false,"password":""}),9,60000)
}
fn request(sid:i32,op:u32,args:Value,prio:i32,timeout:i32)->Option<(i32,i32)> {
    request_with_file(sid,op,args,prio,timeout,None)
}
pub(crate) fn request_with_file(sid:i32,op:u32,args:Value,prio:i32,timeout:i32,file:Option<std::fs::File>)->Option<(i32,i32)> {
    #[cfg(not(test))]
    {
        use std::os::fd::IntoRawFd;
        extern "C" { fn doc_request(sid:i32,op:u32,json:*const c_char,len:usize,fds:*mut i32,nfds:i32,prio:i32,timeout:i32)->i32; }
        let payload=std::ffi::CString::new(args.to_string()).ok()?;
        let mut fd=file.map(IntoRawFd::into_raw_fd);
        let (ptr,nfds)=fd.as_mut().map_or((std::ptr::null_mut(),0),|f|(f as *mut i32,1));
        let req=unsafe {doc_request(sid,op,payload.as_ptr(),payload.as_bytes().len(),ptr,nfds,prio,timeout)};
        if req<=0 {return None;}
        let key=(sid,req);queue().register(key);Some(key)
    }
    #[cfg(test)] {let _=(sid,op,args,prio,timeout,file);None}
}
pub(crate) fn ready(key:(i32,i32))->bool {queue().ready(key)}
pub(crate) fn take(key:(i32,i32))->Option<Vec<Value>> {queue().take(key)}
pub(crate) fn abandon(key:(i32,i32)) {
    #[cfg(not(test))]
    let cancelled={extern "C" {fn doc_cancel(sid:i32,req:i32)->i32;} unsafe {doc_cancel(key.0,key.1)!=0}};
    #[cfg(test)] let cancelled=false;
    queue().abandon(key,cancelled);
    if !cancelled {reap();}
}
/// Release orphaned buffers outside the queue lock: the producer holds the
/// document mutex while it calls into this module.
pub(crate) fn reap() {
    let sessions=queue().abandoned_sessions();
    #[cfg(not(test))]
    let dead:Vec<_>={extern "C" {fn doc_alive(sid:i32)->i32;} sessions.into_iter().filter(|sid|unsafe {doc_alive(*sid)==0}).collect()};
    #[cfg(test)] let dead:Vec<i32>={let _=sessions;Vec::new()};
    for event in queue().collect_abandoned(&dead) {release_resources(&event);}
}
pub(crate) fn release_resources(event:&Value) {
    #[cfg(not(test))] unsafe {
        extern "C" {fn doc_image_release(id:i32);fn doc_blob_release(id:i32);}
        if let Some(id)=event["image"].as_i64().and_then(|n|i32::try_from(n).ok()).filter(|n|*n>0) {doc_image_release(id);}
        if let Some(id)=event["blob"].as_i64().and_then(|n|i32::try_from(n).ok()).filter(|n|*n>0) {doc_blob_release(id);}
    }
    #[cfg(test)] let _=event;
}
pub(crate) fn fallback()->Option<f64> { (queue().fd()<0 && queue().native_pending()).then_some(80.) }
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
    fn native_requests_share_a_session_without_stealing_compat_events() {
        let q=Queue::new();
        // Completion can race registration; JS cannot drain while the compositor registers.
        q.push(json!({"sid":7,"req":10,"type":"img","image":41}));
        q.push(json!({"sid":7,"req":11,"type":"done","data":{"value":1}}));
        q.register((7,10));
        assert!(q.ready((7,10)));
        let compat:Value=serde_json::from_str(&q.drain().unwrap()).unwrap();
        assert_eq!(compat,json!([{"sid":7,"req":11,"type":"done","data":{"value":1}}]));
        assert_eq!(q.take((7,10)).unwrap()[0]["image"],41);
        q.register((7,12));
        q.push(json!({"sid":7,"req":12,"type":"prog"}));
        assert!(!q.ready((7,12)));
        q.abandon((7,12),false);
        q.push(json!({"sid":7,"req":12,"type":"img","image":42}));
        assert_eq!(q.collect_abandoned(&[])[1]["image"],42);
        assert!(!q.native_pending());
        q.register((8,13));q.abandon((8,13),false);
        assert!(q.collect_abandoned(&[]).is_empty());
        assert!(q.native_pending());
        assert!(q.collect_abandoned(&[8]).is_empty());
        assert!(!q.native_pending());
        q.register((8,14));q.abandon((8,14),true);
        assert!(!q.native_pending());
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
