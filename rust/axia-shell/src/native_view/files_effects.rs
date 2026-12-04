//! Native execution of Files' session effects in shell-owned views.
use super::NativeApp;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::rc::Rc;

pub(super) trait Backend {
    fn start(&mut self, action: &str, device: &str) -> Value;
    fn poll(&mut self, job: u64) -> Value;
    fn ready(&self, job: u64) -> bool;
    fn wake_available(&self) -> bool;
    fn disks(&mut self) -> Value;
    fn abandon(&mut self, job: u64);
}
struct System;
impl Backend for System {
    fn start(&mut self, action: &str, device: &str) -> Value { crate::files::start_volume(action, device) }
    fn poll(&mut self, job: u64) -> Value { crate::files::poll_volume(job) }
    fn ready(&self, job: u64) -> bool { crate::files::volume_ready(job) }
    fn wake_available(&self) -> bool { crate::files::volume_wake_fd() >= 0 }
    fn abandon(&mut self, job: u64) { crate::files::abandon_volume(job); }
    fn disks(&mut self) -> Value {
        axia_codecs::disk_list_snapshot_json().and_then(|json| serde_json::from_slice(&json).ok())
            .filter(Value::is_array).unwrap_or_else(|| json!([]))
    }
}
impl Drop for FilesEffects {
    fn drop(&mut self) { for job in self.jobs.drain(..) { self.backend.abandon(job.id); } }
}
struct Job { id: u64, kind: String, generation: Value }
pub(super) struct FilesEffects {
    inner: Box<dyn NativeApp>,
    backend: Box<dyn Backend>,
    jobs: Vec<Job>,
}
impl FilesEffects {
    pub fn new(inner: Box<dyn NativeApp>) -> Self {
        Self { inner, backend: Box::new(System), jobs: Vec::new() }
    }
    #[cfg(test)]
    pub(super) fn with_backend(inner: Box<dyn NativeApp>, backend: Box<dyn Backend>) -> Self {
        Self { inner, backend, jobs: Vec::new() }
    }
    /// Preserve unrelated effects for their existing host, while consuming
    /// volume work and immediately reporting errors to the originating view.
    fn effects(&mut self, mut reply: Value) -> Value {
        let Some(object) = reply.as_object_mut() else { return reply; };
        let mut pending: VecDeque<_> = object.remove("effects").and_then(|v| v.as_array().cloned()).unwrap_or_default().into();
        let mut kept = Vec::new();
        let mut handled = 0;
        while let Some(effect) = pending.pop_front() {
            handled += 1;
            if handled > 64 { kept.push(effect); kept.extend(pending); break; }
            let kind = effect["kind"].as_str().unwrap_or("");
            if kind == "clipboardText" {
                if let Some(text) = effect["text"].as_str() { crate::clipboard::copy_session_text(text); }
                continue;
            }
            let action = match kind { "diskMount" => "mount", "diskRelease" => "release", _ => { kept.push(effect); continue; } };
            let result = self.backend.start(action, effect["device"].as_str().unwrap_or(""));
            if let Some(id) = result["job"].as_u64() {
                self.jobs.push(Job { id, kind:kind.into(), generation:effect["generation"].clone() });
            } else {
                let error = result["error"].as_str().unwrap_or("files.deviceUnavailable");
                let next = self.inner.request(&json!({"cmd":"next","result":{"kind":kind,"generation":effect["generation"],"error":error}}));
                pending.extend(next["effects"].as_array().into_iter().flatten().cloned());
            }
        }
        if !kept.is_empty() { reply["effects"] = Value::Array(kept); }
        reply
    }
    fn completed(&mut self) -> Vec<Value> {
        let mut effects = Vec::new();
        let mut index = 0;
        while index < self.jobs.len() {
            if !self.backend.ready(self.jobs[index].id) { index += 1; continue; }
            let result = self.backend.poll(self.jobs[index].id);
            if result["done"] != true { index += 1; continue; }
            let job = self.jobs.remove(index);
            let mut answer = json!({"kind":job.kind,"generation":job.generation});
            if let Some(error) = result["failure"].as_str() { answer["error"] = json!(error); }
            else { answer["result"] = result["result"].clone(); answer["disks"] = self.backend.disks(); }
            let next = self.inner.request(&json!({"cmd":"next","result":answer}));
            let next = self.effects(next);
            effects.extend(next["effects"].as_array().into_iter().flatten().cloned());
        }
        effects
    }
    fn sync(&mut self, input: &Value, preferences: Option<&Value>) -> Value {
        let completed = self.completed();
        let reply = match preferences {
            Some(preferences) => self.inner.sync_with_preferences(input, preferences),
            None => self.inner.request(input),
        };
        let mut reply = self.effects(reply);
        if !completed.is_empty() {
            let mut all = completed;
            all.extend(reply["effects"].as_array().into_iter().flatten().cloned());
            reply["effects"] = Value::Array(all);
        }
        reply
    }
    fn interval(&self, inner: Option<f64>) -> Option<f64> {
        if self.jobs.is_empty() || self.backend.wake_available() { inner } else { Some(inner.unwrap_or(80.).min(80.)) }
    }
}
impl NativeApp for FilesEffects {
    fn capture_protected(&self) -> bool { self.inner.capture_protected() }
    fn uses_native_appearance(&self) -> bool { self.inner.uses_native_appearance() }
    fn uses_shell_appearance(&self) -> bool { self.inner.uses_shell_appearance() }
    fn set_native_appearance(&mut self, theme: Rc<Value>) { self.inner.set_native_appearance(theme); }
    fn set_native_appearance_catalogs(&mut self, wallpapers: &'static Value, accents: &'static Value) { self.inner.set_native_appearance_catalogs(wallpapers, accents); }
    fn resources(&mut self, assets: &str, home: Option<&str>) { self.inner.resources(assets, home); }
    fn invalidated(&self) -> bool { self.inner.invalidated() || self.jobs.iter().any(|job| self.backend.ready(job.id)) }
    fn retained_tree(&self, key: &str) -> Option<&Value> { self.inner.retained_tree(key) }
    fn text_input(&self) -> bool { self.inner.text_input() }
    fn paste(&mut self, text: &str) -> Option<Value> { let reply = self.inner.paste(text)?; Some(self.effects(reply)) }
    fn blur(&mut self) { self.inner.blur(); }
    fn refresh_ms(&self) -> Option<f64> { self.interval(self.inner.refresh_ms()) }
    fn background_refresh_ms(&self) -> Option<f64> { self.interval(self.inner.background_refresh_ms()) }
    fn uses_preferences(&self) -> bool { self.inner.uses_preferences() }
    fn sync_with_preferences(&mut self, input: &Value, preferences: &Value) -> Value { self.sync(input, Some(preferences)) }
    fn request(&mut self, input: &Value) -> Value {
        if input["cmd"] == "sync" { self.sync(input, None) }
        else { let reply = self.inner.request(input); self.effects(reply) }
    }
    fn key(&mut self, key: &str, chr: &str, flags: i32) -> Option<Value> {
        let reply = self.inner.key(key, chr, flags)?; Some(self.effects(reply))
    }
    fn key_event(&mut self, key: &str, chr: &str, flags: i32, facts: &axia_native::KeyFacts) -> Option<Value> {
        let reply = self.inner.key_event(key, chr, flags, facts)?; Some(self.effects(reply))
    }
    fn pixels(&self, id: &str) -> Option<(usize, usize, &[u8])> { self.inner.pixels(id) }
    fn take_raster(&mut self, id: &str) -> Option<(usize, usize, Vec<u32>)> { self.inner.take_raster(id) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    #[derive(Default)]
    struct State { calls: Vec<Value>, polls: usize, replies: Vec<Value>, abandoned: Vec<u64>, ready: bool }
    struct FakeBackend(Rc<RefCell<State>>);
    impl Backend for FakeBackend {
        fn start(&mut self, action: &str, device: &str) -> Value {
            self.0.borrow_mut().calls.push(json!([action,device]));
            if device == "bad" { json!({"error":"files.deviceUnavailable"}) } else { json!({"job":7}) }
        }
        fn poll(&mut self, _: u64) -> Value {
            let mut state = self.0.borrow_mut(); state.polls += 1;
            if state.polls == 1 { json!({"done":false}) } else { json!({"done":true,"result":"/media/test"}) }
        }
        fn disks(&mut self) -> Value { json!([{"name":"updated"}]) }
        fn abandon(&mut self, job: u64) { self.0.borrow_mut().abandoned.push(job); }
        fn ready(&self, _: u64) -> bool { self.0.borrow().ready }
        fn wake_available(&self) -> bool { true }
    }
    struct FakeView(Rc<RefCell<State>>);
    impl NativeApp for FakeView {
        fn request(&mut self, input: &Value) -> Value {
            match input["cmd"].as_str() {
                Some("start") => json!({"effects":[{"kind":"before"},{"kind":"diskMount","device":"usb","generation":9},
                    {"kind":"diskRelease","device":"bad"},{"kind":"after"}]}),
                Some("next") => { self.0.borrow_mut().replies.push(input["result"].clone()); json!({}) },
                _ => json!({"same":true}),
            }
        }
        fn refresh_ms(&self) -> Option<f64> { Some(100.) }
    }
    #[test]
    fn native_volume_jobs_keep_other_effects_and_return_results_to_the_same_view() {
        let state = Rc::new(RefCell::new(State::default()));
        let mut view = FilesEffects { inner:Box::new(FakeView(state.clone())), backend:Box::new(FakeBackend(state.clone())), jobs:Vec::new() };
        let started = view.request(&json!({"cmd":"start"}));
        assert_eq!(started["effects"], json!([{"kind":"before"},{"kind":"after"}]));
        assert_eq!(state.borrow().calls, vec![json!(["mount","usb"]),json!(["release","bad"])]);
        assert_eq!(state.borrow().replies[0]["error"], "files.deviceUnavailable");
        assert_eq!(view.refresh_ms(), Some(100.));
        assert_eq!(view.background_refresh_ms(), None);
        assert!(!view.invalidated());
        view.request(&json!({"cmd":"sync"}));
        assert_eq!(state.borrow().replies.len(), 1);
        assert_eq!(state.borrow().polls, 0, "an unfinished job is not polled on unrelated syncs");
        state.borrow_mut().ready = true;
        assert!(view.invalidated(), "a completed job wakes even a background view");
        view.request(&json!({"cmd":"sync"}));
        view.request(&json!({"cmd":"sync"}));
        assert_eq!(state.borrow().replies[1], json!({"kind":"diskMount","generation":9,"result":"/media/test","disks":[{"name":"updated"}]}));
        assert_eq!(view.refresh_ms(), Some(100.));
        assert_eq!(view.background_refresh_ms(), None);
        view.request(&json!({"cmd":"sync"}));
        assert_eq!(state.borrow().replies.len(), 2, "a completed job is delivered once");
        view.request(&json!({"cmd":"start"}));
        drop(view);
        assert_eq!(state.borrow().abandoned, vec![7]);
    }
    #[test]
    fn failed_native_job_preserves_the_error_and_does_not_refresh_disks() {
        struct Failure;
        impl Backend for Failure {
            fn start(&mut self, _: &str, _: &str) -> Value { json!({"job":1}) }
            fn poll(&mut self, _: u64) -> Value { json!({"done":true,"failure":"files.deviceBusy"}) }
            fn disks(&mut self) -> Value { panic!("failed operations must not report a new disk snapshot") }
            fn abandon(&mut self, _: u64) { panic!("the failed job has already finished") }
            fn ready(&self, _: u64) -> bool { true }
            fn wake_available(&self) -> bool { true }
        }
        let state = Rc::new(RefCell::new(State::default()));
        let mut view = FilesEffects { inner:Box::new(FakeView(state.clone())), backend:Box::new(Failure), jobs:Vec::new() };
        view.effects(json!({"effects":[{"kind":"diskRelease","device":"sdb","generation":5}]}));
        view.request(&json!({"cmd":"sync"}));
        assert_eq!(state.borrow().replies, vec![json!({"kind":"diskRelease","generation":5,"error":"files.deviceBusy"})]);
    }
    #[test]
    fn failed_eventfd_falls_back_to_timed_checks_while_a_job_is_running() {
        struct NoWake;
        impl Backend for NoWake {
            fn start(&mut self, _: &str, _: &str) -> Value { json!({"job":8}) }
            fn poll(&mut self, _: u64) -> Value { json!({"done":false}) }
            fn disks(&mut self) -> Value { json!([]) }
            fn abandon(&mut self, _: u64) {}
            fn ready(&self, _: u64) -> bool { false }
            fn wake_available(&self) -> bool { false }
        }
        let state = Rc::new(RefCell::new(State::default()));
        let mut view = FilesEffects { inner:Box::new(FakeView(state)), backend:Box::new(NoWake), jobs:Vec::new() };
        view.effects(json!({"effects":[{"kind":"diskMount","device":"sdb1"}]}));
        assert_eq!(view.refresh_ms(), Some(80.));
        assert_eq!(view.background_refresh_ms(), Some(80.));
    }
}
