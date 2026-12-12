//! Reassembles broker chunks for the isolated Mail and PIM apps. The helper's
//! validated JSON remains bytes until the compatibility boundary drains it.
use std::{
    ffi::{c_char, c_int},
    sync::{Mutex, OnceLock},
};
const LIMIT: usize = 64 * 1024 * 1024;

struct Queue {
    part: Vec<u8>,
    ready: Vec<u8>,
    signal: bool,
    limit: usize,
}
impl Queue {
    fn new(limit: usize) -> Self {
        Self {
            part: Vec::new(),
            ready: Vec::new(),
            signal: false,
            limit,
        }
    }
    fn chunk(&mut self, chunk: &[u8]) {
        let Some((&kind, bytes)) = chunk.split_first() else {
            return;
        };
        if kind != b'C' && kind != b'F' {
            return;
        }
        if self
            .part
            .len()
            .checked_add(bytes.len())
            .is_none_or(|n| n >= self.limit)
            || self.part.try_reserve(bytes.len()).is_err()
        {
            self.part.clear();
            return;
        }
        self.part.extend_from_slice(bytes);
        if kind == b'C' {
            return;
        }
        let valid = self.part.len() > 2 && self.part[0] == b'[' && self.part.last() == Some(&b']');
        if valid {
            let body = &self.part[1..self.part.len() - 1];
            let comma = usize::from(!self.ready.is_empty());
            if self
                .ready
                .len()
                .checked_add(comma)
                .and_then(|n| n.checked_add(body.len()))
                .is_some_and(|n| n < self.limit)
                && self.ready.try_reserve(comma + body.len()).is_ok()
            {
                if comma != 0 {
                    self.ready.push(b',');
                }
                self.ready.extend_from_slice(body);
                self.signal = true;
            }
        }
        self.part.clear();
    }
    fn ack(&mut self) -> bool {
        std::mem::take(&mut self.signal)
    }
    fn poll(&mut self) -> Option<*mut c_char> {
        if self.ready.is_empty() {
            self.signal = false;
            return None;
        }
        let len = self.ready.len();
        let ptr = unsafe { libc::malloc(len + 3).cast::<u8>() };
        if ptr.is_null() {
            return None;
        }
        unsafe {
            *ptr = b'[';
            std::ptr::copy_nonoverlapping(self.ready.as_ptr(), ptr.add(1), len);
            *ptr.add(len + 1) = b']';
            *ptr.add(len + 2) = 0;
        }
        self.ready.clear();
        self.signal = false;
        Some(ptr.cast())
    }
}
static QUEUE: OnceLock<Mutex<Queue>> = OnceLock::new();
fn queue() -> std::sync::MutexGuard<'static, Queue> {
    QUEUE
        .get_or_init(|| Mutex::new(Queue::new(LIMIT)))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}
/// The broker gives a readable slice of `len` bytes; no pointer is retained.
#[no_mangle]
pub unsafe extern "C" fn axia_mail_app_chunk(data: *const c_char, len: usize) {
    if data.is_null() || len == 0 || len > LIMIT {
        return;
    }
    queue().chunk(std::slice::from_raw_parts(data.cast::<u8>(), len));
}
#[no_mangle]
pub extern "C" fn axia_mail_app_pending() -> c_int {
    queue().signal as c_int
}
#[no_mangle]
pub extern "C" fn axia_mail_app_ack() {
    queue().ack();
}
/// The returned allocation is owned by C and freed with `free`.
#[no_mangle]
pub extern "C" fn axia_mail_app_poll() -> *mut c_char {
    queue().poll().unwrap_or(std::ptr::null_mut())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;
    fn take(q: &mut Queue) -> Option<String> {
        let ptr = q.poll()?;
        let text = unsafe { CStr::from_ptr(ptr) }.to_str().unwrap().to_owned();
        unsafe {
            libc::free(ptr.cast());
        }
        Some(text)
    }
    #[test]
    fn batches_wait_for_final_chunk_and_keep_order() {
        let mut q = Queue::new(1024);
        q.chunk(b"C[{\"id\":1,");
        assert!(!q.signal);
        assert!(take(&mut q).is_none());
        q.chunk(b"F\"data\":{}}]");
        assert!(q.ack());
        assert!(!q.ack());
        q.chunk("F[{\"id\":2,\"text\":\"ação\"}]".as_bytes());
        assert!(q.signal);
        let v: serde_json::Value = serde_json::from_str(&take(&mut q).unwrap()).unwrap();
        assert_eq!(v[0]["id"], 1);
        assert_eq!(v[1]["id"], 2);
        assert_eq!(v[1]["text"], "ação");
        assert!(!q.signal);
        assert!(take(&mut q).is_none());
    }
    #[test]
    fn invalid_empty_and_oversized_batches_do_not_corrupt_ready_items() {
        let mut q = Queue::new(40);
        q.chunk(b"F[{\"id\":1}]");
        q.chunk(b"F[]");
        q.chunk(b"Fnot-an-array");
        q.chunk(&[b'C'; 40]);
        q.chunk(b"F]");
        q.chunk(b"F[{\"this\":\"would-overflow-the-ready-buffer\"}]");
        let v: serde_json::Value = serde_json::from_str(&take(&mut q).unwrap()).unwrap();
        assert_eq!(v, serde_json::json!([{"id":1}]));
        assert!(!q.signal);
    }
    #[test]
    fn an_ack_does_not_discard_retained_data_or_later_notifications() {
        let mut q = Queue::new(100);
        q.chunk(b"F[{\"a\":1}]");
        assert!(q.ack());
        assert!(!q.signal);
        q.chunk(b"F[{\"a\":2}]");
        assert!(q.signal);
        let v: serde_json::Value = serde_json::from_str(&take(&mut q).unwrap()).unwrap();
        assert_eq!(v, serde_json::json!([{"a":1},{"a":2}]));
        assert!(!q.signal);
    }
    #[test]
    fn split_utf8_is_reassembled_before_json_decoding() {
        let mut q = Queue::new(100);
        let body = "[{\"text\":\"ação\"}]".as_bytes();
        let split = body.iter().position(|b| *b == 0xc3).unwrap() + 1;
        let mut first = vec![b'C'];
        first.extend_from_slice(&body[..split]);
        let mut last = vec![b'F'];
        last.extend_from_slice(&body[split..]);
        q.chunk(&first);
        assert!(!q.signal);
        q.chunk(&last);
        let v: serde_json::Value = serde_json::from_str(&take(&mut q).unwrap()).unwrap();
        assert_eq!(v[0]["text"], "ação");
    }
}
