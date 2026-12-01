//! Queue ownership for file chooser requests from isolated apps and the portal.
use serde_json::{json, Value};
use std::collections::VecDeque;

#[derive(Debug, PartialEq)]
enum Delivery {
    Broker(u32, String),
    Portal(u32, Vec<String>),
}

fn delivery(item: &Value, path: &Value) -> Option<Delivery> {
    if item["external"] == true {
        let id = u32::try_from(item["request"]["id"].as_u64()?).ok()?;
        let paths = match path {
            Value::Array(paths) => paths.clone(),
            Value::String(path) if !path.is_empty() => vec![json!(path)],
            _ => Vec::new(),
        };
        let args = json!({"paths":paths,"save":item["request"]["mode"] == "save","files":item["native"]["files"]});
        let uris = crate::files::external_dialog_uris(&args).ok()
            .and_then(|v| v["uris"].as_array().cloned()).unwrap_or_default()
            .into_iter().filter_map(|v| v.as_str().map(str::to_owned)).collect();
        Some(Delivery::Portal(id, uris))
    } else {
        let id = u32::try_from(item["reqid"].as_u64()?).ok()?;
        Some(Delivery::Broker(id, path.as_str().unwrap_or("").to_owned()))
    }
}

#[cfg(not(test))]
fn send(result: Delivery) {
    use std::ffi::{c_char, CString};
    extern "C" {
        fn brokersrv_pick_result(id: u32, path: *const c_char);
        fn portal_pick_result(id: u32, uris: *const *const c_char, count: u32);
    }
    match result {
        Delivery::Broker(id, path) => {
            let path = CString::new(path).unwrap_or_default();
            unsafe { brokersrv_pick_result(id, path.as_ptr()); }
        }
        Delivery::Portal(id, uris) => {
            let strings: Vec<_> = uris.into_iter().filter_map(|uri| CString::new(uri).ok()).collect();
            let pointers: Vec<_> = strings.iter().map(|uri| uri.as_ptr()).collect();
            unsafe { portal_pick_result(id, pointers.as_ptr(), pointers.len() as u32); }
        }
    }
}
#[cfg(test)]
thread_local! { static SENT: std::cell::RefCell<Vec<Delivery>> = const { std::cell::RefCell::new(Vec::new()) }; }
#[cfg(test)]
fn send(result: Delivery) { SENT.with(|sent| sent.borrow_mut().push(result)); }

#[derive(Default)]
pub(super) struct Queue {
    items: VecDeque<Value>,
    next: u64,
}

impl Queue {
    fn head(&self) -> Value {
        self.items.front().cloned().unwrap_or(Value::Null)
    }

    pub(super) fn request(&mut self, args: &Value) -> Result<Value, &'static str> {
        match args["cmd"].as_str().unwrap_or("") {
            "enqueue" => {
                let mut item = args["item"].as_object().cloned().ok_or("invalid chooser")?;
                if item.get("external") == Some(&Value::Bool(true)) {
                    let request = item.get("request").filter(|v| v.is_object()).ok_or("invalid chooser")?;
                    request["id"].as_u64().and_then(|v| u32::try_from(v).ok()).ok_or("invalid portal id")?;
                    let native = crate::files::prepare_external_dialog(request).map_err(|_| "invalid portal request")?;
                    item.insert("native".into(), native);
                }
                // Stay within JavaScript's exact integer range; never reuse a live key.
                loop {
                    self.next = self.next % 9_007_199_254_740_991 + 1;
                    if !self.items.iter().any(|v| v["key"].as_u64() == Some(self.next)) {
                        break;
                    }
                }
                item.insert("key".into(), json!(self.next));
                self.items.push_back(Value::Object(item));
                Ok(json!({"head":self.head()}))
            }
            "finish" => {
                let key = args["key"].as_u64().ok_or("invalid chooser key")?;
                // Only the visible dialog may answer; stale callbacks cannot answer twice.
                let item = if self.items.front().is_some_and(|v| v["key"] == key) {
                    self.items.pop_front()
                } else {
                    None
                };
                if let Some(result) = item.as_ref().and_then(|item| delivery(item, &args["path"])) {
                    send(result);
                }
                Ok(json!({"item":item,"head":self.head()}))
            }
            "closePortal" => {
                let id = args["id"].as_u64().ok_or("invalid portal id")?;
                self.items.retain(|v| v["external"] != true || v["request"]["id"] != id);
                Ok(json!({"head":self.head()}))
            }
            _ => Err("unknown chooser operation"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fifo_cancellation_and_stale_callbacks() {
        let mut queue = Queue::default();
        let first = queue.request(&json!({"cmd":"enqueue","item":{"reqid":7}})).unwrap()["head"].clone();
        queue.request(&json!({"cmd":"enqueue","item":{"external":true,"request":{"id":9}}})).unwrap();
        queue.request(&json!({"cmd":"enqueue","item":{"reqid":8}})).unwrap();
        queue.request(&json!({"cmd":"closePortal","id":9})).unwrap();
        let done = queue.request(&json!({"cmd":"finish","key":first["key"]})).unwrap();
        assert_eq!(done["item"]["reqid"], 7);
        assert_eq!(done["head"]["reqid"], 8);
        let stale = queue.request(&json!({"cmd":"finish","key":first["key"]})).unwrap();
        assert!(stale["item"].is_null());
        assert_eq!(stale["head"]["reqid"], 8);
        let done = queue.request(&json!({"cmd":"finish","key":done["head"]["key"]})).unwrap();
        assert_eq!(done["item"]["reqid"], 8);
        assert!(done["head"].is_null());
    }
    #[test]
    fn closing_active_portal_advances_and_preserves_broker_requests() {
        let mut queue = Queue::default();
        queue.request(&json!({"cmd":"enqueue","item":{"external":true,"request":{"id":1}}})).unwrap();
        queue.request(&json!({"cmd":"enqueue","item":{"reqid":1}})).unwrap();
        let result = queue.request(&json!({"cmd":"closePortal","id":1})).unwrap();
        assert_eq!(result["head"]["reqid"], 1);
        assert!(queue.request(&json!({"cmd":"finish","key":null})).is_err());
    }
    #[test]
    fn rust_prepares_portal_and_delivers_validated_uri_once() {
        SENT.with(|sent| sent.borrow_mut().clear());
        let mut queue = Queue::default();
        let reply = queue.request(&json!({"cmd":"enqueue","item":{"external":true,"request":{"id":77,"mode":"open","patterns":"g:*.png"}}})).unwrap();
        let head = &reply["head"];
        assert_eq!(head["native"]["mode"], "open");
        assert!(head["native"]["filter"].as_str().unwrap().contains("png"));
        let path = std::env::temp_dir().join(format!("axia chooser {}.png", std::process::id()));
        std::fs::write(&path, b"fixture").unwrap();
        let result = queue.request(&json!({"cmd":"finish","key":head["key"],"path":path})).unwrap();
        assert!(result["head"].is_null());
        queue.request(&json!({"cmd":"finish","key":head["key"],"path":path})).unwrap();
        SENT.with(|sent| {
            let sent = sent.borrow();
            assert_eq!(sent.len(), 1);
            let Delivery::Portal(id, uris) = &sent[0] else { panic!("expected portal response") };
            assert_eq!(*id, 77);
            assert_eq!(uris.len(), 1);
            assert!(uris[0].starts_with("file:///"));
            assert!(uris[0].contains("axia%20chooser%20"));
        });
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn invalid_selection_cancels_portal_and_broker_cancellation_is_delivered() {
        SENT.with(|sent| sent.borrow_mut().clear());
        let mut queue = Queue::default();
        let portal = queue.request(&json!({"cmd":"enqueue","item":{"external":true,"request":{"id":1,"mode":"open"}}})).unwrap();
        queue.request(&json!({"cmd":"finish","key":portal["head"]["key"],"path":"/definitely/not/a/real/file"})).unwrap();
        let broker = queue.request(&json!({"cmd":"enqueue","item":{"reqid":2}})).unwrap();
        queue.request(&json!({"cmd":"finish","key":broker["head"]["key"]})).unwrap();
        SENT.with(|sent| assert_eq!(*sent.borrow(), vec![Delivery::Portal(1, vec![]), Delivery::Broker(2, String::new())]));
    }
}
