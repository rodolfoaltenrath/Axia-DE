use super::{
    io_error,
    model::{Session, Shared},
    operations as ops, policy,
};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::collections::{HashMap, HashSet};
use std::ffi::{c_char, CStr, CString};
use std::path::Path;

/// A context owns the appearance; the Files registry only keeps a weak binding.
/// Dropping or replacing a context never keeps its profile or palette publisher alive.
pub struct Appearance(Rc<RefCell<Rc<Value>>>);
impl Appearance {
    pub fn set(&self, colors: Rc<Value>) { *self.0.borrow_mut() = colors; }
}
pub fn bind_native_appearance(colors: Rc<Value>) -> Appearance {
    let source = Rc::new(RefCell::new(colors));
    APP.with(|app| app.borrow_mut().appearance = Rc::downgrade(&source));
    Appearance(source)
}

// What a window's view already has, to skip empty replies.
struct Sent {
    tree: Value,
    state: Value,
    appearance: Rc<Value>,
}
struct TransferSent {
    jobs: Value,
    appearance: Rc<Value>,
    reply: Value,
}
#[derive(Default)]
struct App {
    sessions: HashMap<u64, Session>,
    appearance: Weak<RefCell<Rc<Value>>>,
    sent: HashMap<u64, Sent>,
    shared: Shared,
    sequence: u64,
    delivery: u64,
    transfer_sent: HashMap<u64, TransferSent>,
    // A transfer window keeps its originating session alive after browsing closes.
    orphaned: HashSet<u64>,
}
thread_local! {static APP:RefCell<App>=RefCell::new(App::default());}
impl App {
    fn request(&mut self, args: &Value) -> Value {
        let appearance = self.appearance.upgrade().map(|source| source.borrow().clone());
        self.request_with_appearance(args, appearance)
    }
    fn request_with_appearance(&mut self, args: &Value, appearance: Option<Rc<Value>>) -> Value {
        let op = args["op"].as_str().unwrap_or("");
        if op == "externalPrepare" || op == "externalUris" {
            return match if op == "externalPrepare" {
                super::external::prepare(args)
            } else {
                super::external::uris(args)
            } {
                Ok(value) => value,
                Err(error) => json!({"error":error}),
            };
        }
        if op == "fs" {
            return fs_json(args);
        }
        if op == "create" {
            if self.sessions.len() >= 64 {
                return json!({"error":"fs.tooManyCopies"});
            }
            self.sequence += 1;
            let id = self.sequence;
            return match Session::new_with_appearance(id, args, &mut self.shared, appearance.clone()) {
                Ok(mut session) => {
                    session.poll(args, &self.shared);
                    let reply = self.snapshot(&mut session);
                    self.sessions.insert(id, session);
                    reply
                }
                Err(e) => json!({"error":e}),
            };
        }
        if op == "volumeStart" {
            let device = args["device"].as_str().unwrap_or("");
            let volume = self
                .shared
                .volumes
                .iter()
                .find(|v| v.id == device || v.disk == device);
            let Some(volume) = volume else {
                return json!({"error":"files.deviceUnavailable"});
            };
            let plan = if args["action"] == "mount" {
                if !volume.mountable {
                    return json!({"error":"files.deviceUnsupported"});
                }
                super::udisks::Plan::Mount(volume.id.clone())
            } else if args["action"] == "release" {
                let parts = self
                    .shared
                    .volumes
                    .iter()
                    .filter(|v| {
                        v.path.is_some()
                            && if volume.removable {
                                v.disk == volume.disk
                            } else {
                                v.id == volume.id
                            }
                    })
                    .map(|v| v.id.clone())
                    .collect();
                super::udisks::Plan::Release {
                    disk: volume.disk.clone(),
                    parts,
                    removable: volume.removable,
                }
            } else {
                return json!({"error":"sys.badArgument"});
            };
            return match super::udisks::start(plan) {
                Ok(job) => json!({"job":job}),
                Err(error) => json!({"error":error}),
            };
        }
        if op == "volumePoll" {
            return super::udisks::poll(args["job"].as_u64().unwrap_or(0));
        }
        let id = args["id"].as_u64().unwrap_or(0);
        let Some(mut session) = self.sessions.remove(&id) else {
            return json!({"error":"sys.badArgument"});
        };
        session.bind_appearance(appearance);
        if op == "transferClose" {
            session.transfer_open = false;
            self.transfer_sent.remove(&id);
            if !self.orphaned.remove(&id) {
                self.sessions.insert(id, session);
            }
            return Value::Null;
        }
        if op == "transferAttach" || op == "transferPoll" || op == "transferEvent" {
            session.transfer_open = true;
            session.poll_appearance(args);
            if op == "transferEvent" {
                session.transfer_action(
                    args["action"][0].as_str().unwrap_or(""),
                    args["action"][1].as_i64().unwrap_or(0) as i32,
                );
            }
            session.poll_transfers(&self.shared);
            if session.transfer_auto_close && session.jobs().as_array().is_some_and(|jobs| !jobs.is_empty() && jobs.iter().all(|job| job["done"] == true)) {
                session.transfer_auto_close = false;
                self.sessions.insert(id, session);
                return json!({"closed":true});
            }
            // Polling continues so progress, cancellation and completion are
            // observed promptly, but stable jobs need no new widget tree.
            let unchanged = op != "transferAttach" && self.transfer_sent.get(&id).is_some_and(|sent|
                sent.jobs == *session.jobs() && sent.appearance == session.theme);
            if unchanged {
                self.sessions.insert(id, session);
                return Value::Null;
            }
            let reply = json!({"tree":session.transfers_view(),
                "chrome":crate::native_style::frame(&session.theme),"title":{"key":"files.transfer.title"}});
            let changed = op == "transferAttach" || self.transfer_sent.get(&id).is_none_or(|sent| sent.reply != reply);
            self.transfer_sent.insert(id, TransferSent { jobs: session.jobs().clone(),
                appearance: session.theme.clone(), reply: reply.clone() });
            self.sessions.insert(id, session);
            return if changed { reply } else { Value::Null };
        }
        if op == "close" {
            session.flush_zoom(&self.shared);
            self.sent.remove(&id);
            session.close_browser();
            if session.transfer_open {
                self.orphaned.insert(id);
                self.sessions.insert(id, session);
            }
            return Value::Null;
        }
        if op == "event" {
            session.event(args, &mut self.shared);
            // These only touch their own window; the others need not rebuild.
            let local = [
                "wheel",
                "columnWheel",
                "scroll",
                "pointerMove",
                "noop",
                "select",
                "clear",
                "query",
            ]
            .contains(&args["action"][0].as_str().unwrap_or(""));
            if !local {
                for s in self.sessions.values_mut() {
                    s.dirty = true;
                }
            }
        }
        session.poll(args, &self.shared);
        let reply = if session.dirty || !session.effects.is_empty() {
            self.snapshot(&mut session)
        } else {
            Value::Null
        };
        self.sessions.insert(id, session);
        reply
    }
    /// The window's tree and state; nothing when its view already has them.
    fn snapshot(&mut self, s: &mut Session) -> Value {
        let tree = s.render(&self.shared);
        let state = json!({"menus":s.menus(&self.shared),"title":s.title_value(),"loading":s.visibly_loading(),"capture":s.drag.is_some(),"closed":s.closed});
        s.dirty = false;
        let sent = self.sent.get(&s.id);
        let appearance_changed = sent.is_none_or(|p| !Rc::ptr_eq(&p.appearance, &s.theme) && p.appearance != s.theme);
        if !appearance_changed && s.effects.is_empty() && sent.is_some_and(|p| p.tree == tree && p.state == state) {
            return Value::Null;
        }
        self.delivery += 1;
        let mut reply = state.clone();
        reply["id"] = json!(s.id);
        reply["serial"] = json!(self.delivery);
        reply["effects"] = json!(std::mem::take(&mut s.effects));
        reply["tree"] = tree.clone();
        if appearance_changed {
            reply["chrome"] = crate::native_style::frame(&s.theme);
        }
        // Absent means unchanged; the host keeps the array it already has.
        for key in ["menus"] {
            if sent.is_some_and(|p| p.state[key] == state[key]) {
                reply.as_object_mut().unwrap().remove(key);
            }
        }
        self.sent.insert(s.id, Sent { tree, state, appearance: s.theme.clone() });
        reply
    }
}

fn fs_json(args: &Value) -> Value {
    let p = policy::current();
    let path = Path::new(args["path"].as_str().unwrap_or("."));
    let result = (|| -> super::Result<Value> {
        Ok(match args["method"].as_str().unwrap_or("") {
            "list" => json!(ops::list(&p, path)?),
            "stat" => {
                let real = p.read(path)?;
                let e = ops::entry(&real).map_err(io_error)?;
                let mut value = json!(e);
                value["mode"] = json!(format!("{:04o}", e.mode & 0o7777));
                value
            }
            "free" => {
                let real = p.read(path)?;
                let (total, free) = ops::free(&real).map_err(io_error)?;
                json!({"total":total,"free":free})
            }
            "mkdir" => {
                ops::mkdir(path)?;
                json!(true)
            }
            _ => return Err("sys.badArgument".into()),
        })
    })();
    match result {
        Ok(value) => json!({"value":value}),
        Err(e) => json!({"error":e}),
    }
}

/// A request from the native view (native.rs), in this thread's service, without the C string round trip.
pub(super) fn request(args: &Value) -> Value {
    APP.with(|app| app.borrow_mut().request(args))
}
pub(super) fn request_with_appearance(args: &Value, appearance: Rc<Value>) -> Value {
    APP.with(|app| app.borrow_mut().request_with_appearance(args, Some(appearance)))
}

// SAFETY: input is a NUL-terminated UTF-8 JSON string owned by C for this call.
// All responses use a dedicated free function; QuickJS never owns Rust allocations.
#[no_mangle]
pub unsafe extern "C" fn axia_files_request(input: *const c_char) -> *mut c_char {
    let reply = (|| {
        if input.is_null() {
            return json!({"error":"sys.badArgument"});
        }
        let bytes = CStr::from_ptr(input).to_bytes();
        if bytes.len() > 1024 * 1024 {
            return json!({"error":"sys.badArgument"});
        }
        let args: Value = match serde_json::from_slice(bytes) {
            Ok(v) => v,
            Err(_) => return json!({"error":"sys.badArgument"}),
        };
        APP.with(|app| app.borrow_mut().request(&args))
    })();
    CString::new(serde_json::to_string(&reply).unwrap_or_else(|_| "null".into()))
        .unwrap()
        .into_raw()
}
#[no_mangle]
pub unsafe extern "C" fn axia_files_free(value: *mut c_char) {
    if !value.is_null() {
        drop(CString::from_raw(value));
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn native_palette_is_shared_by_browser_dialogs_and_orphaned_transfers() {
        let _home = crate::files::tests::Home::new();
        let colors = Rc::new(json!({"mode":"light","text":"#123456","windowBg":"#ffffff","accent":"#30d158","nativeStyle":"adwaita"}));
        let lease = Appearance(Rc::new(RefCell::new(colors.clone())));
        let mut app = App { appearance: Rc::downgrade(&lease.0), ..App::default() };
        let mut ids = Vec::new();
        for mode in ["browser","open","save","folder"] {
            let first = app.request(&json!({"op":"create","mode":mode,"theme":{"mode":"dark","text":"#ff0000"}}));
            let id = first["id"].as_u64().unwrap(); ids.push(id);
            assert!(Rc::ptr_eq(&app.sessions[&id].theme, &colors));
            assert!(first.get("appearance").is_none(), "views read the resident palette: {first}");
            app.request(&json!({"op":"poll","id":id,"theme":{"text":"#ff0000"}}));
            assert!(Rc::ptr_eq(&app.sessions[&id].theme, &colors));
        }
        let dark = Rc::new(json!({"mode":"dark","text":"#eeeeec","windowBg":"#2d2d2d","accent":"#bf5af2","nativeStyle":"adwaita"}));
        lease.set(dark.clone());
        for id in &ids {
            app.request(&json!({"op":"poll","id":id}));
            assert!(Rc::ptr_eq(&app.sessions[id].theme, &dark));
            assert!(Rc::ptr_eq(&app.sent[id].appearance, &dark));
        }
        let browser = ids[0];
        app.request(&json!({"op":"transferAttach","id":browser}));
        app.request(&json!({"op":"close","id":browser}));
        assert!(app.orphaned.contains(&browser));
        lease.set(colors.clone());
        let transfers = app.request(&json!({"op":"transferPoll","id":browser,"theme":{"text":"#ff0000"}}));
        assert!(transfers.get("appearance").is_none(), "{transfers}");
        assert_eq!(transfers["tree"]["style"]["backgroundColor"], axia_native::axia_libs::surfaces::palette(&colors).bg);
        assert!(Rc::ptr_eq(&app.sessions[&browser].theme, &colors));
        app.request(&json!({"op":"transferClose","id":browser}));
        assert!(!app.sessions.contains_key(&browser));
        drop(lease);
        assert!(app.appearance.upgrade().is_none());
        let local = app.request(&json!({"op":"poll","id":ids[1],"theme":{"mode":"dark","nativeAppearance":"axia","windowBg":"#123abc"}}));
        assert!(!local.is_null());
        assert_eq!(app.sessions[&ids[1]].theme["windowBg"],"#123abc","an unbound host retains its local theme contract");
        for id in ids.into_iter().skip(1) { app.request(&json!({"op":"close","id":id})); }
    }

    #[test]
    fn appearance_binding_is_weak_and_does_not_restore_an_old_context() {
        let first = bind_native_appearance(Rc::new(json!({"text":"#111111"})));
        let weak = Rc::downgrade(&first.0);
        let second = bind_native_appearance(Rc::new(json!({"text":"#222222"})));
        drop(second);
        APP.with(|app| assert!(app.borrow().appearance.upgrade().is_none()));
        assert!(weak.upgrade().is_some());
        drop(first);
        assert!(weak.upgrade().is_none());
    }
    use super::*;
    #[test]
    fn nothing_is_sent_when_nothing_changed() {
        let home = super::super::tests::Home::new();
        home.file("report.txt", "x");
        let mut app = App::default();
        let first = app.request(&json!({"op":"create","mode":"browser","args":{"path":home.path("")},"width":900,"height":540,"preferences":{},"apps":[]}));
        let id = first["id"].as_u64().unwrap();
        for _ in 0..500 {
            app.request(&json!({"op":"poll","id":id,"width":900,"height":540}));
            if !app.sessions[&id].visibly_loading() && app.sent[&id].tree.to_string().contains("report.txt") {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let wheel = json!({"op":"event","id":id,"action":["wheel"],"deltaY":10});
        assert!(app.request(&wheel).get("chrome").is_none(), "scrolling does not update the shell frame");
        // Selecting the same file twice: the second reply has nothing to say.
        let select = json!({"op":"event","id":id,"action":["select",0]});
        assert!(!app.request(&select).is_null());
        assert!(app.request(&select).is_null());
        assert!(app.request(&json!({"op":"poll","id":id})).is_null());
        let other = app.request(&json!({"op":"poll","id":id,"theme":{"filesAppearance":"axia","mode":"dark","windowBg":"#123456"}}));
        assert!(
            other.get("chrome").is_some() && other["chrome"].is_null(),
            "restoring the old style explicitly clears the custom frame"
        );
        app.request(&json!({"op":"close","id":id}));
        assert!(app.sent.is_empty());
    }
    #[test]
    fn invalid_handles_and_inputs_do_not_create_sessions() {
        let mut app = App::default();
        assert!(app.request(&json!({"op":"event","id":123}))["error"].is_string());
        assert!(app.sessions.is_empty());
    }
    #[test]
    fn transfer_window_survives_its_browser_and_releases_the_session_on_close() {
        let home = super::super::tests::Home::new();
        let source = home.file("clip.mp4", "video data");
        let mut app = App::default();
        let first = app.request(&json!({"op":"create","args":{"path":home.path("")}}));
        let id = first["id"].as_u64().unwrap();
        app.shared.clipboard = vec![source];
        let started = app.request(&json!({"op":"event","id":id,"action":["paste"]}));
        assert!(started["effects"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["kind"] == "transferWindow"));
        // This test covers an explicitly reopened history window.
        app.sessions.get_mut(&id).unwrap().transfer_auto_close = false;
        let window = app.request(&json!({"op":"transferPoll","id":id}));
        assert_eq!(window["title"]["key"], "files.transfer.title");
        let (reply, prompt) = std::sync::mpsc::channel();
        app.sessions.get_mut(&id).unwrap().auth = Some(reply);
        app.request(&json!({"op":"close","id":id}));
        assert_eq!(prompt.recv().unwrap()["cancel"], true);
        assert!(app.sessions.contains_key(&id));
        assert!(app.orphaned.contains(&id));
        let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            app.request(&json!({"op":"transferPoll","id":id}));
            if app.sessions[&id]
                .jobs()
                .as_array()
                .unwrap()
                .iter()
                .any(|j| j["done"] == true)
            {
                break;
            }
            assert!(std::time::Instant::now() < until, "transfer did not finish: {}", app.sessions[&id].jobs());
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(ops::jobs().is_empty());
        app.request(&json!({"op":"transferPoll","id":id}));
        let reattached = app.request(&json!({"op":"transferAttach","id":id}));
        assert!(
            reattached["tree"].is_object(),
            "mounting always receives a full snapshot"
        );
        app.request(&json!({"op":"transferClose","id":id}));
        assert!(app.sessions.is_empty() && app.transfer_sent.is_empty() && app.orphaned.is_empty());
    }
    #[test]
    fn successful_transfer_closes_its_window_after_completion() {
        let home = super::super::tests::Home::new();
        let source = home.file("auto-close.txt", "contents");
        let mut app = App::default();
        let id = app.request(&json!({"op":"create","args":{"path":home.path("")}}))["id"].as_u64().unwrap();
        app.shared.clipboard = vec![source];
        app.request(&json!({"op":"event","id":id,"action":["paste"]}));
        let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            let reply = app.request(&json!({"op":"transferPoll","id":id}));
            if reply["closed"] == true { break; }
            assert!(std::time::Instant::now() < until, "transfer did not close: {}", app.sessions[&id].jobs());
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        app.request(&json!({"op":"transferClose","id":id}));
        assert!(!app.sessions[&id].transfer_open);
    }
    #[test]
    fn failed_transfer_remains_visible() {
        let home = super::super::tests::Home::new();
        let mut app = App::default();
        let id = app.request(&json!({"op":"create","args":{"path":home.path("")}}))["id"].as_u64().unwrap();
        let fifo = home.path("unsupported-fifo");
        use std::os::unix::ffi::OsStrExt;
        let name = std::ffi::CString::new(fifo.as_os_str().as_bytes()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
        app.shared.clipboard = vec![fifo];
        app.request(&json!({"op":"event","id":id,"action":["paste"]}));
        let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            let reply = app.request(&json!({"op":"transferPoll","id":id}));
            assert_ne!(reply["closed"], true);
            if app.sessions[&id].jobs().as_array().is_some_and(|jobs| jobs.iter().any(|job| job["failed"] == true)) { break; }
            assert!(std::time::Instant::now() < until, "transfer did not fail: {}", app.sessions[&id].jobs());
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(app.sessions[&id].transfer_open);
    }
    #[test]
    fn icon_has_vector_geometry_without_emoji() {
        let icon = crate::files::ui::icon("files", 32.);
        assert_eq!(icon["type"], "view");
        assert!(!icon["children"].as_array().unwrap().is_empty());
    }
    #[test]
    #[ignore = "manual timing of idle transfer window polls"]
    fn idle_transfer_benchmark() {
        let home = super::super::tests::Home::new();
        let mut app = App::default();
        let id = app.request(&json!({"op":"create","args":{"path":home.path("")}}))["id"].as_u64().unwrap();
        let poll = json!({"op":"transferPoll","id":id});
        app.request(&poll);
        let started = std::time::Instant::now();
        for _ in 0..500 { std::hint::black_box(app.request(&poll)); }
        eprintln!("idle transfer poll: {:.3} ms/poll", started.elapsed().as_secs_f64() * 1000. / 500.);
    }

    #[test]
    fn idle_transfer_cache_reacts_to_theme_and_reattachment() {
        let home = super::super::tests::Home::new();
        let mut app = App::default();
        let id = app.request(&json!({"op":"create","args":{"path":home.path("")}}))["id"].as_u64().unwrap();
        let poll = json!({"op":"transferPoll","id":id});
        assert!(app.request(&poll)["tree"].is_object());
        assert!(app.request(&poll).is_null());
        let themed = json!({"op":"transferPoll","id":id,"theme":{"mode":"light","effects":false}});
        assert!(app.request(&themed)["tree"].is_object());
        assert!(app.request(&themed).is_null());
        assert!(app.request(&json!({"op":"transferAttach","id":id}))["tree"].is_object());
    }

}
