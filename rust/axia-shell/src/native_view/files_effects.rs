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
trait ApplicationBackend { fn launch(&mut self,app:&str,uri:&str); fn open_file(&mut self,app:&str,path:&str)->bool; fn file_default(&mut self,path:&str)->Option<String>; fn desktop(&mut self,app:&str)->Result<(),String>; }
struct SystemApplication { catalog:Option<axia_state::Reader<Value>> }
impl ApplicationBackend for SystemApplication {
    fn launch(&mut self,app:&str,uri:&str) { crate::applications::launch_uri(app,uri); }
    fn open_file(&mut self,app:&str,path:&str)->bool { crate::applications::launch_file(app,path) }
    fn file_default(&mut self,path:&str)->Option<String> {
        let catalog=self.catalog.as_ref().map(|reader|reader.read());
        crate::applications::file_opener(path,|id|catalog.as_deref().and_then(|catalog|catalog["registry"].as_array()).map(|apps|apps.iter().any(|app|app["id"]==id)))
    }
    fn desktop(&mut self,app:&str)->Result<(),String> { crate::applications::launch_desktop(app) }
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
    fn drop(&mut self) {
        for job in self.jobs.drain(..) { self.backend.abandon(job.id); }
        for job in self.documents.drain(..) { self.document_backend.abandon(job.id); }
        for job in self.thumbnails.drain(..) { super::files_thumbnails::abandon(job.id); }
    }
}
struct Job { id: u64, kind: String, generation: Value }
pub(super) struct FilesEffects {
    inner: Box<dyn NativeApp>,
    backend: Box<dyn Backend>,
    jobs: Vec<Job>,
    network: super::files_network::Network,
    disks: Option<super::files_disks::Disks>,
    disk_source: bool,
    document_backend: Box<dyn super::files_documents::Backend>,
    playback_backend: Box<dyn super::files_playback::Backend>,
    application_backend: Box<dyn ApplicationBackend>,
    session:Option<crate::winmodel::WeakSession>,
    documents: Vec<Job>,
    thumbnails: Vec<Job>,
    assets: String,
    document_i18n: Option<axia_native::i18n::I18n>,
}
impl FilesEffects {
    pub fn new(inner: Box<dyn NativeApp>) -> Self {
        Self { inner, backend: Box::new(System), jobs: Vec::new(), network:super::files_network::Network::new(), disks:None, disk_source:true, document_backend:Box::new(super::files_documents::System), playback_backend:Box::new(super::files_playback::System), application_backend:Box::new(SystemApplication {catalog:None}), session:None, documents:Vec::new(), thumbnails:Vec::new(), assets:String::new(),document_i18n:None }
    }
    pub(super) fn with_session(mut self,session:&crate::winmodel::Session)->Self { self.application_backend=Box::new(SystemApplication {catalog:Some(session.catalog_reader())}); self.session=Some(session.downgrade()); self }
    #[cfg(test)]
    pub(super) fn with_backend(inner: Box<dyn NativeApp>, backend: Box<dyn Backend>) -> Self {
        Self { inner, backend, jobs: Vec::new(), network:super::files_network::Network::new(), disks:None, disk_source:false, document_backend:Box::new(super::files_documents::System), playback_backend:Box::new(super::files_playback::System), application_backend:Box::new(SystemApplication {catalog:None}), session:None, documents:Vec::new(), thumbnails:Vec::new(), assets:String::new(),document_i18n:None }
    }
    #[cfg(test)]
    pub(super) fn with_network_backend(mut self, backend: Box<dyn super::files_network::Backend>) -> Self {
        self.network = super::files_network::Network::with_backend(backend);
        self
    }
    #[cfg(test)]
    pub(super) fn with_disk_backend(mut self, backend: Box<dyn super::files_disks::Backend>) -> Self {
        self.disks = Some(super::files_disks::Disks::with(backend));
        self.disk_source = false;
        self
    }
    /// Preserve unrelated effects for their existing host, while consuming
    /// volume work and immediately reporting errors to the originating view.
    fn effects(&mut self, mut reply: Value) -> Value {
        let Some(object) = reply.as_object_mut() else { return reply; };
        let mut pending: VecDeque<_> = object.remove("effects").and_then(|v| v.as_array().cloned()).unwrap_or_default().into();
        let mut kept = Vec::new();
        let mut handled = 0;
        while let Some(mut effect) = pending.pop_front() {
            handled += 1;
            if handled > 64 { kept.push(effect); kept.extend(pending); break; }
            let kind = effect["kind"].as_str().unwrap_or("");
            if kind == "clipboardText" {
                if let Some(text) = effect["text"].as_str() { crate::clipboard::copy_session_text(text); }
                continue;
            }
            if kind == "openUri" {
                self.application_backend.launch(effect["app"].as_str().unwrap_or(""),effect["uri"].as_str().unwrap_or(""));
                continue;
            }
            if kind == "launchApp" {
                if let Some(app)=effect["id"].as_str().and_then(|id|id.strip_prefix("desktop:")) {
                    if let Err(error)=self.application_backend.desktop(app) {
                        if !error.is_empty() {
                            if let Some(session)=self.session.as_ref().and_then(|session|session.upgrade()) {
                                let title=self.document_i18n.as_mut().map(|i18n|i18n.error(&error)).unwrap_or(error);
                                let service=session.notification_service();
                                let reply=service.borrow_mut().command(&json!({"action":"push","notice":{"app":"settings","title":title}}),std::time::Instant::now());
                                session.queue_service_effects(reply["effects"].as_array().cloned().unwrap_or_default());
                            }
                        }
                    }
                    continue;
                }
            }
            if kind == "openPath" {
                let path=effect["path"].as_str().unwrap_or("");
                let app=effect["app"].as_str().filter(|app|!app.is_empty()).map(str::to_owned).or_else(||self.application_backend.file_default(path));
                if let Some(app)=app.as_deref().and_then(|app|app.strip_suffix(".desktop")).filter(|app|!app.is_empty() && !app.starts_with("lordos-")) {
                    if !self.application_backend.open_file(app,path) {
                        let next=self.inner.request(&json!({"cmd":"next","result":{"kind":kind,"generation":effect["generation"],"error":"files.openFailed"}}));
                        pending.extend(next["effects"].as_array().into_iter().flatten().cloned());
                    }
                    continue;
                }
                if let Some(app)=app { effect["app"]=json!(app); }
                kept.push(effect);
                continue;
            }
            if kind == "networkScan" {
                if let Some(answer) = self.network.start(effect["generation"].clone(), std::time::Instant::now()) {
                    let next = self.inner.request(&json!({"cmd":"next","result":answer}));
                    pending.extend(next["effects"].as_array().into_iter().flatten().cloned());
                }
                continue;
            }
            if kind == "videoThumbnail" {
                let id=super::files_thumbnails::start(effect["path"].as_str().unwrap_or(""));
                self.thumbnails.push(Job { id,kind:kind.into(),generation:effect["generation"].clone() });
                continue;
            }
            if kind == "mediaPreview" {
                let result=self.playback_backend.play(effect["path"].as_str().unwrap_or(""));
                let answer=match result { Ok(id)=>json!({"kind":kind,"generation":effect["generation"],"result":id}), Err(error)=>json!({"kind":kind,"generation":effect["generation"],"error":error}) };
                let next=self.inner.request(&json!({"cmd":"next","result":answer}));
                pending.extend(next["effects"].as_array().into_iter().flatten().cloned());
                continue;
            }
            if matches!(kind,"pdfThumbnail"|"documentPreview"|"archiveList"|"archiveExtract"|"archiveCreate"|"archivePreview"|"archiveOpen") {
                match self.document_backend.start(kind,effect["format"].as_str().unwrap_or(""),effect["path"].as_str().unwrap_or(""),&effect["paths"],effect["destination"].as_str().unwrap_or(""),effect["entry"].as_str().unwrap_or(""),&self.assets) {
                    Ok(id) => self.documents.push(Job { id,kind:kind.into(),generation:effect["generation"].clone() }),
                    Err(error) => {
                        let next = self.inner.request(&json!({"cmd":"next","result":{"kind":kind,"generation":effect["generation"],"error":error}}));
                        pending.extend(next["effects"].as_array().into_iter().flatten().cloned());
                    },
                }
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
        let mut index=0;
        while index<self.thumbnails.len() {
            if !super::files_thumbnails::ready(self.thumbnails[index].id) { index+=1; continue; }
            let job=self.thumbnails.remove(index);
            let result=super::files_thumbnails::take(job.id);
            let next=self.inner.request(&json!({"cmd":"next","result":{"kind":job.kind,"generation":job.generation,"result":result}}));
            let next=self.effects(next);
            effects.extend(next["effects"].as_array().into_iter().flatten().cloned());
        }
        if let Some(answer) = self.network.complete(std::time::Instant::now()) {
            let next = self.inner.request(&json!({"cmd":"next","result":answer}));
            let next = self.effects(next);
            effects.extend(next["effects"].as_array().into_iter().flatten().cloned());
        }
        let mut document_index=0;
        while document_index < self.documents.len() {
            let id=self.documents[document_index].id;
            if !self.document_backend.ready(id) { document_index+=1; continue; }
            let Some(mut answer)=self.document_backend.take(id) else { document_index+=1; continue; };
            let job=self.documents.remove(document_index);
            if let Some(code)=answer["docError"].as_str().map(str::to_owned) {
                let error=self.document_i18n.as_mut().and_then(|i18n| {
                    i18n.invalidate();
                    i18n.localized(&format!("docs.err.{code}")).and_then(|value|value.as_str().map(str::to_owned))
                }).unwrap_or(code);
                answer.as_object_mut().unwrap().remove("docError");
                answer["error"]=json!(error);
            }
            answer["kind"]=json!(job.kind);
            answer["generation"]=job.generation;
            let next=self.inner.request(&json!({"cmd":"next","result":answer}));
            let next=self.effects(next);
            effects.extend(next["effects"].as_array().into_iter().flatten().cloned());
        }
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
        if let Some(i18n)=&mut self.document_i18n { if let Some(lang)=input["lang"].as_str() { i18n.lang=lang.to_owned(); } }
        if let Some(disks) = &mut self.disks { disks.clear_render(); }
        let completed = self.completed();
        let reply = match preferences {
            Some(preferences) => self.inner.sync_with_preferences(input, preferences),
            None => self.inner.request(input),
        };
        let mut reply = self.effects(reply);
        if self.disk_source && self.disks.is_none() && input["args"]["transferOwner"].is_null() {
            self.disks = Some(super::files_disks::Disks::new());
        }
        let snapshot = self.disks.as_mut().and_then(|disks|disks.snapshot(std::time::Instant::now()));
        let mut all = completed;
        if let Some(disks) = snapshot {
            let next = self.inner.request(&json!({"cmd":"disks","disks":disks}));
            let next = self.effects(next);
            all.extend(next["effects"].as_array().into_iter().flatten().cloned());
        }
        if !all.is_empty() {
            all.extend(reply["effects"].as_array().into_iter().flatten().cloned());
            reply["effects"] = Value::Array(all);
        }
        reply
    }
    fn interval(&self, inner: Option<f64>) -> Option<f64> {
        let volume = if self.jobs.is_empty() || self.backend.wake_available() { None } else { Some(80.) };
        let now = std::time::Instant::now();
        let thumbnail=self.thumbnails.iter().filter_map(|job|super::files_thumbnails::wait(job.id)).reduce(f64::min);
        [inner, volume, thumbnail, self.network.interval(now), self.disks.as_ref().and_then(|disks|disks.interval(now))].into_iter().flatten().reduce(f64::min)
    }
}
impl NativeApp for FilesEffects {
    fn capture_protected(&self) -> bool { self.inner.capture_protected() }
    fn uses_native_appearance(&self) -> bool { self.inner.uses_native_appearance() }
    fn uses_shell_appearance(&self) -> bool { self.inner.uses_shell_appearance() }
    fn set_native_appearance(&mut self, theme: Rc<Value>) { self.inner.set_native_appearance(theme); }
    fn set_native_appearance_catalogs(&mut self, wallpapers: &'static Value, accents: &'static Value) { self.inner.set_native_appearance_catalogs(wallpapers, accents); }
    fn resources(&mut self, assets: &str, home: Option<&str>) { self.assets=assets.to_owned(); self.document_i18n=Some(axia_native::i18n::I18n::new(assets,home)); self.inner.resources(assets, home); }
    fn invalidated(&self) -> bool { let now = std::time::Instant::now(); self.inner.invalidated() || self.jobs.iter().any(|job| self.backend.ready(job.id)) || self.documents.iter().any(|job|self.document_backend.ready(job.id)) || self.thumbnails.iter().any(|job|super::files_thumbnails::ready(job.id)) || self.network.invalidated(now) || self.disks.as_ref().is_some_and(|disks|disks.invalidated(now)) }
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
        let mut view = FilesEffects::with_backend(Box::new(FakeView(state.clone())),Box::new(FakeBackend(state.clone())));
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
        let mut view = FilesEffects::with_backend(Box::new(FakeView(state.clone())),Box::new(Failure));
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
        let mut view = FilesEffects::with_backend(Box::new(FakeView(state)),Box::new(NoWake));
        view.effects(json!({"effects":[{"kind":"diskMount","device":"sdb1"}]}));
        assert_eq!(view.refresh_ms(), Some(80.));
        assert_eq!(view.background_refresh_ms(), Some(80.));
    }
    #[test]
    fn network_effect_waits_in_the_host_and_delivers_the_result_to_its_view() {
        struct LanState { running:bool, revision:u64 }
        struct Lan(Rc<RefCell<LanState>>);
        impl super::super::files_network::Backend for Lan {
            fn start(&mut self) {}
            fn snapshot(&mut self) -> Value { json!({"running":self.0.borrow().running,"hosts":[{"name":"fixture"}]}) }
            fn revision(&self) -> u64 { self.0.borrow().revision }
            fn wake_available(&self) -> bool { true }
        }
        struct NetworkView(Rc<RefCell<State>>);
        impl NativeApp for NetworkView {
            fn request(&mut self, input: &Value) -> Value {
                match input["cmd"].as_str() {
                    Some("start") => json!({"effects":[{"kind":"before"},{"kind":"networkScan","generation":17},{"kind":"after"}]}),
                    Some("next") => { self.0.borrow_mut().replies.push(input["result"].clone()); json!({}) },
                    _ => json!({"same":true}),
                }
            }
        }
        let state = Rc::new(RefCell::new(State::default()));
        let lan = Rc::new(RefCell::new(LanState { running:true, revision:0 }));
        let mut view = FilesEffects::with_backend(Box::new(NetworkView(state.clone())), Box::new(FakeBackend(state.clone())));
        view.network = super::super::files_network::Network::with_backend(Box::new(Lan(lan.clone())));
        assert_eq!(view.request(&json!({"cmd":"start"}))["effects"], json!([{"kind":"before"},{"kind":"after"}]));
        assert!(!view.invalidated());
        { let mut s = lan.borrow_mut(); s.running = false; s.revision += 1; }
        assert!(view.invalidated());
        view.request(&json!({"cmd":"sync"}));
        assert_eq!(state.borrow().replies, vec![json!({"kind":"networkScan","generation":17,"result":{"running":false,"hosts":[{"name":"fixture"}]}})]);
        assert!(!view.invalidated());
    }
    #[test]
    fn document_jobs_return_to_their_view_and_abandon_when_closed() {
        #[derive(Default)] struct Docs { next:u64,ready:bool,abandoned:Vec<u64>, calls:Vec<String> }
        struct BackendDocs(Rc<RefCell<Docs>>);
        impl super::super::files_documents::Backend for BackendDocs {
            fn start(&mut self,kind:&str,_:&str,path:&str,_:&Value,_:&str,_:&str,_:&str)->Result<u64,&'static str> {
                let mut state=self.0.borrow_mut(); state.next+=1;state.calls.push(format!("{kind}:{path}"));Ok(state.next)
            }
            fn ready(&self,_:u64)->bool { self.0.borrow().ready }
            fn take(&mut self,token:u64)->Option<Value> { Some(if token==1 { json!({"result":{"id":9,"w":10,"h":20}}) } else { json!({"docError":"corrupt"}) }) }
            fn abandon(&mut self,token:u64) { self.0.borrow_mut().abandoned.push(token); }
        }
        let state=Rc::new(RefCell::new(State::default()));
        let docs=Rc::new(RefCell::new(Docs::default()));
        let mut view=FilesEffects::with_backend(Box::new(FakeView(state.clone())),Box::new(FakeBackend(state.clone())));
        view.document_backend=Box::new(BackendDocs(docs.clone()));
        let assets=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        view.resources(assets.to_str().unwrap(),None);
        let kept=view.effects(json!({"effects":[{"kind":"before"},{"kind":"pdfThumbnail","path":"a.pdf","generation":1},
            {"kind":"documentPreview","format":"pdf","path":"b.pdf","generation":2},{"kind":"after"}]}));
        assert_eq!(kept["effects"],json!([{"kind":"before"},{"kind":"after"}]));
        assert!(!view.invalidated());
        docs.borrow_mut().ready=true;
        assert!(view.invalidated());
        view.request(&json!({"cmd":"sync","lang":"en"}));
        assert_eq!(state.borrow().replies,vec![json!({"kind":"pdfThumbnail","generation":1,"result":{"id":9,"w":10,"h":20}}),
            json!({"kind":"documentPreview","generation":2,"error":"it is damaged"})]);
        view.effects(json!({"effects":[{"kind":"pdfThumbnail","path":"c.pdf","generation":3}]}));
        drop(view);
        assert_eq!(docs.borrow().abandoned,vec![3]);
    }
    #[test]
    fn thumbnail_completion_returns_to_the_originating_view() {
        let state=Rc::new(RefCell::new(State::default()));
        let mut view=FilesEffects::with_backend(Box::new(FakeView(state.clone())),Box::new(FakeBackend(state.clone())));
        let reply=view.effects(json!({"effects":[{"kind":"videoThumbnail","path":"/no-such-video.mp4","generation":17}]}));
        assert!(reply["effects"].is_null()); assert!(!view.invalidated());
        unsafe { super::super::files_thumbnails::axia_files_thumbnail_done(c"/no-such-video.mp4".as_ptr(),c"/cache/poster.png".as_ptr()); }
        assert!(view.invalidated()); view.request(&json!({"cmd":"sync"}));
        assert_eq!(state.borrow().replies,vec![json!({"kind":"videoThumbnail","generation":17,"result":"/cache/poster.png"})]);
    }
    #[test]
    fn media_preview_is_returned_directly_to_its_owning_view() {
        struct Playback;
        impl super::super::files_playback::Backend for Playback {
            fn play(&mut self,path:&str)->Result<i32,&'static str> { if path=="ok.mp4" { Ok(42) } else { Err("media.noHelper") } }
        }
        let state=Rc::new(RefCell::new(State::default()));
        let mut view=FilesEffects::with_backend(Box::new(FakeView(state.clone())),Box::new(FakeBackend(state.clone())));
        view.playback_backend=Box::new(Playback);
        let reply=view.effects(json!({"effects":[{"kind":"mediaPreview","path":"ok.mp4","generation":7},{"kind":"mediaPreview","path":"bad.mp4","generation":8}]}));
        assert!(reply["effects"].is_null());
        assert_eq!(state.borrow().replies,vec![json!({"kind":"mediaPreview","generation":7,"result":42}),json!({"kind":"mediaPreview","generation":8,"error":"media.noHelper"})]);
    }
    #[test]
    fn network_address_is_dispatched_to_the_native_application_launcher() {
        struct Uri(Rc<RefCell<Vec<(String,String)>>>);
        impl ApplicationBackend for Uri { fn launch(&mut self,app:&str,uri:&str) { self.0.borrow_mut().push((app.into(),uri.into())); } fn open_file(&mut self,_:&str,_:&str)->bool { true } fn file_default(&mut self,_:&str)->Option<String> { None } fn desktop(&mut self,_:&str)->Result<(),String> { Ok(()) } }
        let state=Rc::new(RefCell::new(State::default()));
        let calls=Rc::new(RefCell::new(Vec::new()));
        let mut view=FilesEffects::with_backend(Box::new(FakeView(state)),Box::new(FakeBackend(Rc::new(RefCell::new(State::default())))));
        view.application_backend=Box::new(Uri(calls.clone()));
        let reply=view.effects(json!({"effects":[{"kind":"before"},{"kind":"openUri","app":"browser","uri":"https://example.test"},{"kind":"after"}]}));
        assert_eq!(reply["effects"],json!([{"kind":"before"},{"kind":"after"}]));
        assert_eq!(*calls.borrow(),vec![("browser".into(),"https://example.test".into())]);
    }
    #[test]
    fn explicit_desktop_file_open_is_native_and_failures_return_to_the_view() {
        struct Open(Rc<RefCell<Vec<(String,String)>>>);
        impl ApplicationBackend for Open {
            fn launch(&mut self,_:&str,_:&str) {}
            fn open_file(&mut self,app:&str,path:&str)->bool { self.0.borrow_mut().push((app.into(),path.into())); false }
            fn file_default(&mut self,path:&str)->Option<String> { match path { "/home/default.txt"=>Some("system-editor.desktop".into()),"/home/native.txt"=>Some("lordos-editor.desktop".into()),_=>None } }
            fn desktop(&mut self,_:&str)->Result<(),String> { Ok(()) }
        }
        let state=Rc::new(RefCell::new(State::default()));
        let calls=Rc::new(RefCell::new(Vec::new()));
        let mut view=FilesEffects::with_backend(Box::new(FakeView(state.clone())),Box::new(FakeBackend(state.clone())));
        view.application_backend=Box::new(Open(calls.clone()));
        let reply=view.effects(json!({"effects":[{"kind":"openPath","app":"editor.desktop","path":"/home/file.txt"},{"kind":"openPath","path":"/home/default.txt"},
            {"kind":"openPath","app":"lordos-editor.desktop","path":"/home/file.txt"},{"kind":"openPath","path":"/home/file.txt"},{"kind":"openPath","path":"/home/native.txt"}]}));
        assert_eq!(*calls.borrow(),vec![("editor".into(),"/home/file.txt".into()),("system-editor".into(),"/home/default.txt".into())]);
        assert_eq!(state.borrow().replies,vec![json!({"kind":"openPath","generation":null,"error":"files.openFailed"}),json!({"kind":"openPath","generation":null,"error":"files.openFailed"})]);
        assert_eq!(reply["effects"].as_array().unwrap().len(),3);
        assert_eq!(reply["effects"][2]["app"],"lordos-editor.desktop");
    }
    #[test]
    fn linux_app_launch_reports_actionable_errors_to_session_notifications() {
        struct Launcher(Rc<RefCell<Vec<String>>>);
        impl ApplicationBackend for Launcher {
            fn launch(&mut self,_:&str,_:&str) {}
            fn open_file(&mut self,_:&str,_:&str)->bool { false }
            fn file_default(&mut self,_:&str)->Option<String> { None }
            fn desktop(&mut self,app:&str)->Result<(),String> { self.0.borrow_mut().push(app.into()); Err("apps.restrictKernel".into()) }
        }
        let state=Rc::new(RefCell::new(State::default()));
        let calls=Rc::new(RefCell::new(Vec::new()));
        let session=crate::winmodel::Session::default();
        let mut view=FilesEffects::with_backend(Box::new(FakeView(state.clone())),Box::new(FakeBackend(state))).with_session(&session);
        view.application_backend=Box::new(Launcher(calls.clone()));
        let reply=view.effects(json!({"effects":[{"kind":"launchApp","id":"desktop:org.example.App"},{"kind":"launchApp","id":"editor"}]}));
        assert_eq!(*calls.borrow(),vec!["org.example.App"]);
        assert_eq!(reply["effects"],json!([{"kind":"launchApp","id":"editor"}]));
        let notifications=session.notification_service();
        let reader=notifications.borrow().reader();
        let state=reader.read();
        assert_eq!(state.history.len(),1);
        assert_eq!(state.history[0]["app"],"settings");
        assert_eq!(state.history[0]["title"],"apps.restrictKernel");
    }
}
