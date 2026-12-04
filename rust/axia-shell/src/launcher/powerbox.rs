//! Queue ownership for file chooser requests from isolated apps and the portal.
use serde_json::{json, Value};
use axia_native::i18n::I18n;
use axia_state::Reader;
use std::collections::VecDeque;
use std::{cell::{Cell, RefCell}, ffi::{c_char, CStr}};

thread_local! {
    static QUEUE: RefCell<Queue> = RefCell::new(Queue::default());
    static DIRTY: Cell<bool> = const { Cell::new(false) };
    static NATIVE_MOUNT: Cell<Option<(i32,u64)>> = const { Cell::new(None) };
}

pub(crate) fn pending() -> bool { DIRTY.with(Cell::get) }
pub(crate) fn reset() {
    QUEUE.with(|queue| *queue.borrow_mut() = Queue::default());
    DIRTY.with(|dirty| dirty.set(false));
    NATIVE_MOUNT.with(|mounted| mounted.set(None));
}
/// Session-owned scenes observe the queue independently of the legacy JS drain.
pub(crate) fn native_key() -> Option<u64> {
    QUEUE.with(|queue| queue.borrow().items.front().and_then(|item|item["key"].as_u64()))
}
pub(crate) fn native_head() -> Value { QUEUE.with(|queue|queue.borrow_mut().head()) }
pub(crate) fn native_mount(root: (i32,u64)) {
    if NATIVE_MOUNT.with(|mounted| mounted.replace(Some(root)) != Some(root)) { DIRTY.with(|dirty|dirty.set(true)); }
}
pub(crate) fn native_unmount(root: (i32,u64)) {
    if NATIVE_MOUNT.with(|mounted| if mounted.get() == Some(root) { mounted.set(None); true } else { false }) {
        DIRTY.with(|dirty|dirty.set(true));
    }
}
/// The chooser uses the same profile and application metadata as the session.
pub(crate) fn bind(catalog: Reader<Value>, home: &str, assets: &str) {
    let home = crate::settings::profile(home);
    let locale = crate::locale::reader(&home, assets);
    QUEUE.with(|queue| queue.borrow_mut().presentation = Some(Presentation {
        catalog, locale, i18n: I18n::new(assets, Some(&home)), revision: None,
    }));
}
pub(crate) fn request(args: &Value) -> Result<Value, &'static str> {
    if args["cmd"] == "drain" {
        return Ok(if DIRTY.with(|dirty| dirty.replace(false)) {
            QUEUE.with(|queue| json!({"changed":true,"head":if NATIVE_MOUNT.with(Cell::get).is_some_and(|root|crate::runtime::native::root()==Some(root)) { Value::Null } else { queue.borrow_mut().head() }}))
        } else { json!({"changed":false}) });
    }
    let reply = QUEUE.with(|queue| queue.borrow_mut().request(args))?;
    DIRTY.with(|dirty| dirty.set(false));
    Ok(reply)
}
/// Only a session-owned mount of the current chooser may deliver its effects.
pub(crate) fn is_visible(key: u64) -> bool {
    QUEUE.with(|queue| queue.borrow().items.front().is_some_and(|item| item["key"] == key))
}
pub(crate) fn answer(key: u64, effect: &Value) -> bool {
    let accepted = QUEUE.with(|queue| {
        let mut queue = queue.borrow_mut();
        queue.items.front().is_some_and(|item| item["key"] == key)
            && queue.request(&json!({"cmd":"effect","key":key,"effect":effect})).is_ok()
    });
    if accepted { DIRTY.with(|dirty| dirty.set(true)); }
    accepted
}

/// Queue a picker from the isolated-app broker without a JavaScript event.
#[no_mangle]
pub unsafe extern "C" fn axia_powerbox_broker_open(id: u32, app: *const c_char, save: i32, suggest: *const c_char) -> i32 {
    if id == 0 || app.is_null() || suggest.is_null() { return 0; }
    let (Ok(app), Ok(suggest)) = (CStr::from_ptr(app).to_str(), CStr::from_ptr(suggest).to_str()) else { return 0 };
    if app.is_empty() { return 0; }
    let args = json!({"cmd":"enqueue","item":{"reqid":id,"app":app,"save":save != 0,"suggest":suggest}});
    if QUEUE.with(|queue| queue.borrow_mut().request(&args)).is_err() { return 0; }
    DIRTY.with(|dirty| dirty.set(true));
    1
}

/// Requests from the portal arrive on the compositor thread after its D-Bus reply.
#[no_mangle]
pub unsafe extern "C" fn axia_powerbox_portal_open(id: u32, mode: *const c_char, title: *const c_char,
    start: *const c_char, name: *const c_char, multiple: i32, patterns: *const c_char) -> i32 {
    if id == 0 { return 0; }
    let read = |p: *const c_char| if p.is_null() { None } else { CStr::from_ptr(p).to_str().ok() };
    let (Some(mode), Some(title), Some(start), Some(name), Some(patterns)) =
        (read(mode), read(title), read(start), read(name), read(patterns)) else { return 0 };
    let args = json!({"cmd":"enqueue","item":{"external":true,"request":{
        "id":id,"mode":mode,"title":title,"start":start,"name":name,"multiple":multiple != 0,"patterns":patterns}}});
    if QUEUE.with(|queue| queue.borrow_mut().request(&args)).is_err() { return 0; }
    DIRTY.with(|dirty| dirty.set(true));
    1
}
#[no_mangle]
pub extern "C" fn axia_powerbox_portal_close(id: u32) {
    let result = QUEUE.with(|queue| queue.borrow_mut().request(&json!({"cmd":"closePortal","id":id})));
    if result.is_ok() { DIRTY.with(|dirty| dirty.set(true)); }
}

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
    presentation: Option<Presentation>,
}

struct Presentation {
    catalog: Reader<Value>,
    locale: Reader<crate::locale::State>,
    i18n: I18n,
    revision: Option<u64>,
}
impl Presentation {
    fn title(&mut self, item: &Value) -> String {
        let locale = self.locale.read();
        if self.revision != Some(locale.revision) {
            self.i18n.invalidate();
            self.revision = Some(locale.revision);
        }
        self.i18n.lang = locale.lang.clone();
        drop(locale);
        let app = item["app"].as_str().unwrap_or("");
        let id = app.split('#').next().unwrap_or("");
        let catalog = self.catalog.read();
        let entry = catalog["registry"].as_array().and_then(|apps| apps.iter().find(|a| a["id"] == id));
        let name = if let Some(entry) = entry {
            let lang = self.i18n.lang.clone();
            self.i18n.entry(&lang, "apps", id).or_else(|| self.i18n.entry("en", "apps", id))
                .and_then(|v| v.as_str().map(str::to_owned))
                .or_else(|| entry["name"].as_str().map(str::to_owned))
                .filter(|name| !name.is_empty()).unwrap_or_else(|| app.to_owned())
        } else { app.to_owned() };
        let key = if item["save"] == true { "powerbox.saveTitle" } else { "powerbox.openTitle" };
        self.i18n.t(key, &[("app".into(), Value::String(name))].into_iter().collect())
    }
}

impl Queue {
    fn head(&mut self) -> Value {
        let mut item = self.items.front().cloned().unwrap_or(Value::Null);
        if !item.is_null() && item["external"] != true {
            if let Some(presentation) = &mut self.presentation {
                item["native"]["title"] = json!(presentation.title(&item));
            }
        }
        item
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
                } else {
                    let mode = if item.get("save") == Some(&Value::Bool(true)) { "save" } else { "open" };
                    let name = item.get("suggest").and_then(Value::as_str).unwrap_or("");
                    item.insert("native".into(), json!({"mode":mode,"name":name}));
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
            "effect" => {
                let key = args["key"].as_u64().ok_or("invalid chooser key")?;
                let effect = &args["effect"];
                let path = match effect["kind"].as_str() {
                    Some("choose") => {
                        let paths = effect["paths"].as_array().ok_or("invalid chooser paths")?;
                        if self.items.front().is_some_and(|item| item["key"] == key && item["native"]["multiple"] == true) {
                            Value::Array(paths.clone())
                        } else {
                            paths.first().cloned().unwrap_or(Value::Null)
                        }
                    }
                    Some("cancel" | "close") => Value::Null,
                    _ => return Err("invalid chooser effect"),
                };
                self.request(&json!({"cmd":"finish","key":key,"path":path}))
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
    fn bound_session_prepares_broker_title_on_the_native_entry_point() {
        let home = std::env::temp_dir().join(format!("axia-powerbox-profile-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let home = crate::settings::profile(home.to_str().unwrap());
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        crate::settings::with(&home, |settings| { settings.command(&json!({"cmd":"initialize"})); settings.set("language", &json!("en")); });
        let catalog = axia_state::Store::new(json!({"registry":[{"id":"clock","name":"Wrong"}]}));
        reset();
        bind(catalog.reader(), &home, assets.to_str().unwrap());
        unsafe { assert_eq!(axia_powerbox_broker_open(11, c"clock".as_ptr(), 0, c"".as_ptr()), 1); }
        let head = request(&json!({"cmd":"drain"})).unwrap()["head"].clone();
        assert_eq!(head["native"]["title"], "“Clock” wants to open a file");
        reset();
        std::fs::remove_dir_all(home).unwrap();
    }
    #[test]
    fn broker_titles_use_current_native_locale_and_catalog_without_changing_portal_titles() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let catalog = axia_state::Store::new(json!({"registry":[
            {"id":"clock","name":"Manifest clock"}, {"id":"custom","name":"Custom app"}
        ]}));
        let locale = axia_state::Store::new(crate::locale::State { lang:"en".into(), ..Default::default() });
        let mut queue = Queue { presentation: Some(Presentation {
            catalog: catalog.reader(), locale: locale.reader(),
            i18n: I18n::new(assets.to_str().unwrap(), None), revision: None,
        }), ..Default::default() };
        let first = queue.request(&json!({"cmd":"enqueue","item":{"reqid":1,"app":"clock#1"}})).unwrap();
        assert_eq!(first["head"]["native"]["title"], "“Clock” wants to open a file");
        locale.update(|s| { s.lang = "pt".into(); s.revision += 1; ((), true) });
        assert_eq!(queue.head()["native"]["title"], "“Relógio” quer abrir um arquivo");
        let next = queue.request(&json!({"cmd":"enqueue","item":{"reqid":2,"app":"custom","save":true}})).unwrap();
        let next = queue.request(&json!({"cmd":"finish","key":next["head"]["key"]})).unwrap();
        assert_eq!(next["head"]["native"]["title"], "“Custom app” quer salvar um arquivo");
        let next = queue.request(&json!({"cmd":"enqueue","item":{"reqid":3,"app":"unknown"}})).unwrap();
        let next = queue.request(&json!({"cmd":"finish","key":next["head"]["key"]})).unwrap();
        assert_eq!(next["head"]["native"]["title"], "“unknown” quer abrir um arquivo");
        let next = queue.request(&json!({"cmd":"enqueue","item":{"external":true,"request":{"id":4,"mode":"open","title":"Portal supplied"}}})).unwrap();
        let next = queue.request(&json!({"cmd":"finish","key":next["head"]["key"]})).unwrap();
        assert_eq!(next["head"]["native"]["title"], "Portal supplied");
        SENT.with(|sent| sent.borrow_mut().clear());
    }
    #[test]
    fn native_broker_requests_share_fifo_and_reject_invalid_input() {
        reset();
        let app = c"calculator";
        let name = c"report.txt";
        unsafe {
            assert_eq!(axia_powerbox_broker_open(0, app.as_ptr(), 0, name.as_ptr()), 0);
            assert_eq!(axia_powerbox_broker_open(4, std::ptr::null(), 0, name.as_ptr()), 0);
            assert_eq!(axia_powerbox_broker_open(4, app.as_ptr(), 0, c"\xff".as_ptr()), 0);
            assert!(!pending());
            assert_eq!(axia_powerbox_broker_open(4, app.as_ptr(), 1, name.as_ptr()), 1);
            assert_eq!(axia_powerbox_broker_open(5, app.as_ptr(), 0, c"".as_ptr()), 1);
        }
        let first = request(&json!({"cmd":"drain"})).unwrap();
        assert_eq!(first["head"]["reqid"], 4);
        assert_eq!(first["head"]["app"], "calculator");
        assert_eq!(first["head"]["suggest"], "report.txt");
        assert_eq!(first["head"]["save"], true);
        assert_eq!(first["head"]["native"], json!({"mode":"save","name":"report.txt"}));
        let done = request(&json!({"cmd":"finish","key":first["head"]["key"],"path":null})).unwrap();
        assert_eq!(done["head"]["reqid"], 5);
        assert_eq!(done["head"]["native"], json!({"mode":"open","name":""}));
        SENT.with(|sent| { assert_eq!(sent.borrow().last(), Some(&Delivery::Broker(4, String::new()))); sent.borrow_mut().clear(); });
        reset();
    }
    #[test]
    fn native_portal_arrival_and_close_publish_only_unread_changes() {
        use std::ffi::CString;
        reset();
        let open = CString::new("open").unwrap();
        let invalid = CString::new("invalid").unwrap();
        let empty = CString::new("").unwrap();
        unsafe {
            assert_eq!(axia_powerbox_portal_open(9, invalid.as_ptr(), empty.as_ptr(), empty.as_ptr(), empty.as_ptr(), 0, empty.as_ptr()), 0);
            assert!(!pending());
            assert_eq!(axia_powerbox_portal_open(9, open.as_ptr(), empty.as_ptr(), empty.as_ptr(), empty.as_ptr(), 0, empty.as_ptr()), 1);
        }
        assert!(pending());
        let first = request(&json!({"cmd":"drain"})).unwrap();
        assert_eq!(first["head"]["request"]["id"], 9);
        assert!(!pending());
        assert_eq!(request(&json!({"cmd":"drain"})).unwrap()["changed"], false);
        axia_powerbox_portal_close(9);
        assert!(pending());
        let closed = request(&json!({"cmd":"drain"})).unwrap();
        assert!(closed["head"].is_null());
        assert!(!pending());
        reset();
    }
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
    fn native_answers_reject_stale_keys_without_marking_the_queue_dirty() {
        reset();
        unsafe { assert_eq!(axia_powerbox_broker_open(41,c"test".as_ptr(),0,c"".as_ptr()),1); }
        let key = request(&json!({"cmd":"drain"})).unwrap()["head"]["key"].as_u64().unwrap();
        assert!(!answer(key + 1, &json!({"kind":"cancel"})));
        assert!(!pending());
        assert_eq!(native_key(), Some(key));
        assert!(answer(key, &json!({"kind":"cancel"})));
        assert!(pending());
        assert!(!answer(key, &json!({"kind":"cancel"})));
        reset();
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
    #[test]
    fn native_effects_deliver_single_and_multiple_selections_once() {
        SENT.with(|sent| sent.borrow_mut().clear());
        let mut queue = Queue::default();
        let broker = queue.request(&json!({"cmd":"enqueue","item":{"reqid":5}})).unwrap()["head"].clone();
        queue.request(&json!({"cmd":"enqueue","item":{"external":true,"request":{"id":6,"mode":"open","multiple":true}}})).unwrap();
        assert!(queue.request(&json!({"cmd":"effect","key":broker["key"],"effect":{"kind":"choose"}})).is_err());
        let next = queue.request(&json!({"cmd":"effect","key":broker["key"],"effect":{"kind":"choose","paths":["/first","/second"]}})).unwrap()["head"].clone();
        queue.request(&json!({"cmd":"effect","key":broker["key"],"effect":{"kind":"cancel"}})).unwrap();
        assert_eq!(queue.head()["key"], next["key"]);
        let first = std::env::temp_dir().join(format!("axia chooser multi {} 1", std::process::id()));
        let second = std::env::temp_dir().join(format!("axia chooser multi {} 2", std::process::id()));
        std::fs::write(&first, b"one").unwrap();
        std::fs::write(&second, b"two").unwrap();
        queue.request(&json!({"cmd":"effect","key":next["key"],"effect":{"kind":"choose","paths":[first, second]}})).unwrap();
        SENT.with(|sent| {
            let sent = sent.borrow();
            assert_eq!(sent[0], Delivery::Broker(5, "/first".into()));
            let Delivery::Portal(6, uris) = &sent[1] else { panic!("expected portal response") };
            assert_eq!(uris.len(), 2);
        });
        std::fs::remove_file(first).unwrap();
        std::fs::remove_file(second).unwrap();
    }
}
