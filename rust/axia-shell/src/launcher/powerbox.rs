//! Queue ownership for file chooser requests from isolated apps and the portal.
use serde_json::{json, Value};
use std::collections::VecDeque;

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
}
