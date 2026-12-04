//! Native modal frame around the Files chooser; the Files view owns its contents.
use super::NativeApp;
use serde_json::{json, Value};
use std::rc::Rc;

pub(super) struct ModalFiles {
    inner: Box<dyn NativeApp>,
    tree: Option<Value>,
    size: (f64, f64),
    powerbox: Option<u64>,
}
impl ModalFiles {
    pub fn new(inner: Box<dyn NativeApp>) -> Self {
        Self { inner, tree: None, size: (0., 0.), powerbox: None }
    }
    pub fn with_powerbox(mut self, key: u64) -> Self { self.powerbox = Some(key); self }
    fn deliver(&self, mut reply: Value) -> Value {
        let Some(key) = self.powerbox else { return reply; };
        let answer = |effect: &Value| {
            if !matches!(effect["kind"].as_str(), Some("choose" | "cancel" | "close")) { return false; }
            crate::launcher::powerbox::answer(key, effect);
            true // stale answers are consumed too; they must not reach a later request
        };
        if answer(&reply["effect"]) { reply.as_object_mut().unwrap().remove("effect"); }
        if let Some(effects) = reply["effects"].as_array_mut() { effects.retain(|effect| !answer(effect)); }
        reply
    }
    fn sync(&mut self, input: &Value, preferences: Option<&Value>) -> Value {
        let screen = (
            input["context"]["width"].as_f64().unwrap_or(1000.).max(1.),
            input["context"]["height"].as_f64().unwrap_or(700.).max(1.),
        );
        let size = ((screen.0 - 40.).clamp(1., 920.), (screen.1 - 80.).clamp(1., 620.));
        let mut inner_input = input.clone();
        inner_input["context"]["width"] = json!(size.0);
        inner_input["context"]["height"] = json!(size.1);
        let mut reply = match preferences {
            Some(p) => self.inner.sync_with_preferences(&inner_input, p),
            None => self.inner.request(&inner_input),
        };
        let changed = self.size != size;
        self.size = size;
        if reply["tree"].is_object() {
            self.tree = Some(reply["tree"].take());
        } else if !changed {
            return self.deliver(reply);
        }
        if let Some(tree) = &self.tree {
            if let Some(object) = reply.as_object_mut() { object.remove("same"); }
            reply["tree"] = json!({"kind":"view","key":"file-dialog-backdrop",
                "style":{"flex":1,"alignItems":"center","justifyContent":"center","backgroundColor":"rgba(0,0,0,0.3)"},
                "children":[{"kind":"view","key":"file-dialog-frame","style":{"width":size.0,"height":size.1,"borderRadius":12,
                    "overflow":"hidden","boxShadow":"0 16px 40px rgba(0,0,0,0.45)"},"children":[tree]}]});
        }
        self.deliver(reply)
    }
}
impl NativeApp for ModalFiles {
    fn uses_native_appearance(&self) -> bool { self.inner.uses_native_appearance() }
    fn set_native_appearance(&mut self, theme: Rc<Value>) { self.inner.set_native_appearance(theme); }
    fn resources(&mut self, assets: &str, home: Option<&str>) { self.inner.resources(assets, home); }
    fn invalidated(&self) -> bool { self.inner.invalidated() }
    fn refresh_ms(&self) -> Option<f64> { self.inner.refresh_ms() }
    fn background_refresh_ms(&self) -> Option<f64> { self.inner.background_refresh_ms() }
    fn uses_preferences(&self) -> bool { self.inner.uses_preferences() }
    fn sync_with_preferences(&mut self, input: &Value, preferences: &Value) -> Value {
        self.sync(input, Some(preferences))
    }
    fn request(&mut self, input: &Value) -> Value {
        if input["cmd"] == "sync" { self.sync(input, None) } else { let reply = self.inner.request(input); self.deliver(reply) }
    }
    fn key(&mut self, key: &str, chr: &str, flags: i32) -> Option<Value> {
        let reply = self.inner.key(key, chr, flags)?; Some(self.deliver(reply))
    }
    fn pixels(&self, id: &str) -> Option<(usize, usize, &[u8])> { self.inner.pixels(id) }
    fn take_raster(&mut self, id: &str) -> Option<(usize, usize, Vec<u32>)> { self.inner.take_raster(id) }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fake { first: bool }
    impl NativeApp for Fake {
        fn request(&mut self, input: &Value) -> Value {
            if input["cmd"] != "sync" { return json!({"effect":{"kind":"choose"}}); }
            if std::mem::replace(&mut self.first, false) {
                json!({"tree":{"kind":"view","key":"chooser","width":input["context"]["width"],"height":input["context"]["height"]}})
            } else { json!({"same":true}) }
        }
    }
    #[test]
    fn native_frame_sizes_and_reconciles_without_losing_effects() {
        let mut app = ModalFiles::new(Box::new(Fake { first:true }));
        let mut input = json!({"cmd":"sync","context":{"width":1000,"height":700}});
        let tree = app.request(&input)["tree"].clone();
        let frame = &tree["children"][0];
        assert_eq!(frame["style"]["width"], 920.);
        assert_eq!(frame["style"]["height"], 620.);
        assert_eq!(frame["children"][0]["width"], 920.);
        assert_eq!(app.request(&input)["same"], true);
        input["context"]["width"] = json!(640);
        let resized = app.request(&input);
        assert_eq!(resized["tree"]["children"][0]["style"]["width"], 600.);
        assert_eq!(app.request(&json!({"cmd":"choose"}))["effect"]["kind"], "choose");
    }
    #[test]
    fn session_dialog_delivers_answers_directly_and_preserves_other_effects() {
        use crate::launcher::powerbox;
        struct Replies;
        impl NativeApp for Replies {
            fn request(&mut self, input: &Value) -> Value {
                if input["cmd"] == "sync" { json!({"same":true,"effects":[{"kind":"cancel"},{"kind":"diskMount","device":"disk"}]}) }
                else { json!({"effect":{"kind":"choose","paths":["/first"]}}) }
            }
            fn key(&mut self, _: &str, _: &str, _: i32) -> Option<Value> { Some(json!({"effect":{"kind":"close"}})) }
        }
        powerbox::reset();
        unsafe {
            assert_eq!(powerbox::axia_powerbox_broker_open(41, c"demo".as_ptr(), 0, c"".as_ptr()), 1);
            assert_eq!(powerbox::axia_powerbox_broker_open(42, c"demo".as_ptr(), 0, c"".as_ptr()), 1);
        }
        let head = powerbox::request(&json!({"cmd":"drain"})).unwrap()["head"].clone();
        let key = head["key"].as_u64().unwrap();
        let mut view = ModalFiles::new(Box::new(Replies)).with_powerbox(key);
        let reply = view.request(&json!({"cmd":"sync","context":{"width":1000,"height":700}}));
        assert_eq!(reply["effects"], json!([{"kind":"diskMount","device":"disk"}]));
        let next = powerbox::request(&json!({"cmd":"drain"})).unwrap()["head"].clone();
        assert_eq!(next["reqid"], 42);
        assert!(view.request(&json!({"cmd":"choose"}))["effect"].is_null());
        assert!(view.key("Escape", "", 0).unwrap()["effect"].is_null());
        assert_eq!(powerbox::native_key(), next["key"].as_u64(), "stale answers cannot finish the next request");
        assert!(!powerbox::pending(), "stale answers do not publish a spurious update");
        powerbox::reset();
    }
}
