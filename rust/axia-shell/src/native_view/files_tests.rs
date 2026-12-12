use axia_app_files::FilesView;
use crate::{native_view::Host, runtime::native as scene};
use serde_json::{json, Value};
use std::time::Duration;

#[test]
fn late_preview_results_release_resources_without_a_live_window() {
    super::install_services();
    super::RELEASED_PREVIEWS.with(|r| r.borrow_mut().clear());
    for value in [json!({"kind":"mediaPreview","result":78}),
                  json!({"kind":"documentPreview","result":{"id":90}})] {
        let reply = std::ffi::CString::new(value.to_string()).unwrap();
        unsafe { super::axia_view_result(u32::MAX, reply.as_ptr()); }
    }
    super::RELEASED_PREVIEWS.with(|r| assert_eq!(&*r.borrow(), &[(true, 78), (false, 90)]));
}
#[test]
fn powerbox_mount_delivers_cancel_from_real_files_view_only_in_the_shell_session() {
    use crate::launcher::powerbox;
    let home = Home::new();
    super::install_services();
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    super::with(|registry| { registry.assets = assets.to_string_lossy().into_owned(); registry.home = Some(home.root.to_string_lossy().into_owned()); });
    powerbox::reset();
    unsafe { assert_eq!(powerbox::axia_powerbox_broker_open(51, c"demo".as_ptr(), 0, c"".as_ptr()), 1); }
    let key = powerbox::request(&json!({"cmd":"drain"})).unwrap()["head"]["key"].as_u64().unwrap();
    let session = crate::winmodel::Session::default();
    let facts = std::ffi::CString::new(json!({"focused":true,"args":{"mode":"open","dialog":{
        "nativeFrame":true,"powerboxKey":key,"start":home.path("")}}}).to_string()).unwrap();
    let node = scene::create(scene::VIEW);
    // An isolated/legacy mount cannot acquire the session chooser even if it supplies the key.
    let isolated = unsafe { super::axia_view_mount_windows(node, c"files".as_ptr(), facts.as_ptr(), &session) };
    assert_ne!(isolated, 0);
    super::with_host(isolated, |host| host.action(&json!({"action":["cancel"]})));
    let effects = super::with_host(isolated, |host| host.take()).flatten().unwrap();
    assert!(effects.as_array().unwrap().iter().any(|effect| effect["kind"] == "cancel"));
    assert!(!powerbox::pending());
    super::axia_view_unmount(isolated);
    let handle = unsafe { super::axia_view_mount_session(node, c"files".as_ptr(), facts.as_ptr(), &session) };
    assert_ne!(handle, 0);
    super::with_host(handle, |host| host.action(&json!({"action":["cancel"]})));
    let effects = super::with_host(handle, |host| host.take()).flatten().unwrap_or(json!([]));
    assert!(effects.as_array().unwrap().iter().all(|effect| effect["kind"] != "cancel"));
    assert!(powerbox::pending());
    assert!(powerbox::request(&json!({"cmd":"drain"})).unwrap()["head"].is_null());
    super::axia_view_unmount(handle);
    scene::destroy(node);
    powerbox::reset();
}
#[test]
fn native_files_views_mount_a_simulated_volume_without_a_javascript_effect() {
    use super::files_effects::{Backend, FilesEffects};
    struct Volume { path: std::path::PathBuf, action: String, calls: std::rc::Rc<std::cell::RefCell<Vec<String>>> }
    impl Backend for Volume {
        fn start(&mut self, action: &str, device: &str) -> Value {
            self.action = action.into(); self.calls.borrow_mut().push(format!("{action}:{device}")); json!({"job":1})
        }
        fn poll(&mut self, _: u64) -> Value { json!({"done":true,"result":self.path}) }
        fn ready(&self, _: u64) -> bool { true }
        fn wake_available(&self) -> bool { true }
        fn disks(&mut self) -> Value { if self.action == "release" { json!([]) } else { json!([{"name":"sdb","removable":true,"partitions":[{"name":"sdb1","fstype":"exfat","label":"USB fixture","mountpoint":self.path}]}]) } }
        fn abandon(&mut self, _: u64) { panic!("finished jobs are not abandoned"); }
    }
    let home = Home::new();
    std::fs::create_dir(home.path("usb")).unwrap();
    home.file("usb/note.txt", "fixture");
    let calls = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    for dialog in [false, true] {
        let volume = Volume { path:home.path("usb"), action:String::new(), calls:calls.clone() };
        let files = FilesEffects::with_backend(Box::new(FilesView::default()), Box::new(volume));
        let app: Box<dyn super::NativeApp> = if dialog { Box::new(super::modal_files::ModalFiles::new(Box::new(files))) } else { Box::new(files) };
        let node = scene::create(scene::VIEW);
        let mut host = Host::new(node, app, "", None);
        let args = if dialog { json!({"mode":"open","dialog":{"start":home.path("")}}) } else { json!({"mode":"browser","path":home.path("")}) };
        host.facts(json!({"focused":true,"lang":"en","args":args,"context":{"width":1000,"height":700}}));
        host.action(&json!({"action":["disks"],"extra":{"disks":[{"name":"sdb","removable":true,"partitions":[{"name":"sdb1","fstype":"exfat","label":"USB fixture","mountpoint":""}]}]}}));
        host.action(&json!({"action":["volumeOpen","sdb1"]}));
        wait_for(&mut host, "note.txt");
        host.action(&json!({"action":["volumeRelease","sdb1"]}));
        for _ in 0..10 { host.tick(1e18); }
        assert!(host.take().unwrap_or(json!([])).as_array().unwrap().iter().all(|effect|effect["kind"] != "diskMount" && effect["kind"] != "diskRelease"));
        drop(host);
        scene::destroy(node);
    }
    assert_eq!(*calls.borrow(), vec!["mount:sdb1", "release:sdb", "mount:sdb1", "release:sdb"]);
}
#[test]
fn browser_volume_effect_is_owned_by_the_session_but_remains_available_to_legacy_mounts() {
    let home = Home::new();
    super::install_services();
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    super::with(|registry| { registry.assets = assets.to_string_lossy().into_owned(); registry.home = Some(home.root.to_string_lossy().into_owned()); });
    let session = crate::winmodel::Session::default();
    let facts = std::ffi::CString::new(json!({"focused":true,"args":{"mode":"browser","path":home.path("")},"context":{"width":1000,"height":700}}).to_string()).unwrap();
    let disks = json!({"action":["disks"],"extra":{"disks":[{"name":"axia_test_disk_missing","removable":true,"partitions":[{"name":"axia_test_partition_missing","fstype":"exfat","label":"USB fixture","mountpoint":""}]}]}});
    for native in [false, true] {
        let node = scene::create(scene::VIEW);
        let handle = unsafe {
            if native { super::axia_view_mount_session(node, c"files".as_ptr(), facts.as_ptr(), &session) }
            else { super::axia_view_mount_windows(node, c"files".as_ptr(), facts.as_ptr(), &session) }
        };
        assert_ne!(handle, 0);
        super::with_host(handle, |host| { host.action(&disks); host.take(); host.action(&json!({"action":["volumeOpen","axia_test_partition_missing"]})); });
        let effects = super::with_host(handle, |host| host.take()).flatten().unwrap_or(json!([]));
        super::axia_view_unmount(handle);
        scene::destroy(node);
        assert_eq!(effects.as_array().unwrap().iter().any(|effect| effect["kind"] == "diskMount"), !native, "native={native}, effects={effects}");
    }
}
#[test]
fn browser_copies_selected_path_directly_to_the_session_clipboard() {
    let home = Home::new();
    home.file("selected.txt", "fixture");
    super::install_services();
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    super::with(|registry| { registry.assets = assets.to_string_lossy().into_owned(); registry.home = Some(home.root.to_string_lossy().into_owned()); });
    let session = crate::winmodel::Session::default();
    let facts = std::ffi::CString::new(json!({"focused":true,"args":{"mode":"browser","path":home.path("")},"context":{"width":1000,"height":700}}).to_string()).unwrap();
    for native in [false, true] {
        crate::clipboard::axia_native_reset();
        let node = scene::create(scene::VIEW);
        let handle = unsafe {
            if native { super::axia_view_mount_session(node, c"files".as_ptr(), facts.as_ptr(), &session) }
            else { super::axia_view_mount_windows(node, c"files".as_ptr(), facts.as_ptr(), &session) }
        };
        assert_ne!(handle, 0);
        super::with_host(handle, |host| { wait_for(host, "selected.txt"); host.take(); host.action(&json!({"action":["select",0]})); host.action(&json!({"action":["copyPath"]})); });
        let effects = super::with_host(handle, |host| host.take()).flatten().unwrap_or(json!([]));
        let clipboard = unsafe { std::ffi::CStr::from_ptr(crate::clipboard::axia_native_text()) }.to_string_lossy().into_owned();
        let origin = unsafe { std::ffi::CStr::from_ptr(crate::clipboard::axia_native_origin()) }.to_string_lossy().into_owned();
        let generation = crate::clipboard::axia_native_text_gen();
        let sensitive = crate::clipboard::axia_native_sensitive();
        super::axia_view_unmount(handle);
        scene::destroy(node);
        let legacy = effects.as_array().unwrap().iter().find(|effect| effect["kind"] == "clipboardText");
        if native {
            assert!(legacy.is_none());
            assert_eq!(clipboard, home.path("selected.txt").to_string_lossy());
            assert_eq!(origin, "lordos");
            assert_eq!(generation, 1);
            assert!(!sensitive);
        } else {
            assert_eq!(legacy.unwrap()["text"], json!(home.path("selected.txt")));
            assert_eq!(generation, 0);
        }
    }
    crate::clipboard::axia_native_reset();
}
#[test]
fn files_network_results_reach_the_native_browser_without_javascript_polling() {
    struct Lan(std::rc::Rc<std::cell::Cell<bool>>);
    impl super::files_network::Backend for Lan {
        fn start(&mut self) {}
        fn snapshot(&mut self) -> Value { json!({"running":!self.0.get(),"hosts":[{"addr":"192.0.2.7","name":"fixture-server","smb":true}]}) }
        fn revision(&self) -> u64 { u64::from(self.0.get()) }
        fn wake_available(&self) -> bool { true }
    }
    let home = Home::new();
    let completed = std::rc::Rc::new(std::cell::Cell::new(false));
    let app = super::files_effects::FilesEffects::new(Box::new(FilesView::default()))
        .with_network_backend(Box::new(Lan(completed.clone())));
    let node = scene::create(scene::VIEW);
    let mut host = Host::new(node, Box::new(app), "", None);
    host.facts(facts(&home.path("")));
    host.action(&json!({"action":["place","network"]}));
    let effects = host.take().unwrap_or(json!([]));
    assert!(effects.as_array().unwrap().iter().all(|effect| effect["kind"] != "networkScan"));
    completed.set(true);
    wait_for(&mut host, "fixture-server");
    assert!(host.take().unwrap_or(json!([])).as_array().unwrap().iter().all(|effect| effect["kind"] != "networkScan"));
    drop(host);
    scene::destroy(node);
}
#[test]
fn files_browser_receives_disk_changes_without_a_javascript_action() {
    struct State { revision:u64, present:bool, dropped:bool }
    struct Disks(std::rc::Rc<std::cell::RefCell<State>>);
    impl Drop for Disks { fn drop(&mut self) { self.0.borrow_mut().dropped = true; } }
    impl super::files_disks::Backend for Disks {
        fn start(&mut self) -> bool { true }
        fn revision(&self) -> u64 { self.0.borrow().revision }
        fn snapshot(&mut self) -> Value {
            if self.0.borrow().present { json!([{"name":"fixtureDisk","removable":true,"partitions":[{"name":"fixturePart","fstype":"exfat","label":"Native USB","mountpoint":""}]}]) } else { json!([]) }
        }
    }
    let home = Home::new();
    let state = std::rc::Rc::new(std::cell::RefCell::new(State { revision:0, present:false, dropped:false }));
    let app = super::files_effects::FilesEffects::new(Box::new(FilesView::default()))
        .with_disk_backend(Box::new(Disks(state.clone())));
    let node = scene::create(scene::VIEW);
    let mut host = Host::new(node, Box::new(app), "", None);
    host.facts(facts(&home.path("")));
    host.tick(1e18);
    assert!(!host.text().contains("Native USB"));
    { let mut state = state.borrow_mut(); state.present = true; state.revision += 1; }
    wait_for(&mut host, "Native USB");
    { let mut state = state.borrow_mut(); state.present = false; state.revision += 1; }
    for _ in 0..10 { host.tick(1e18); }
    assert!(!host.text().contains("Native USB"));
    drop(host);
    scene::destroy(node);
    assert!(state.borrow().dropped);
}
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
struct Home {
    root: std::path::PathBuf,
    _guard: std::sync::MutexGuard<'static, ()>,
}
impl Home {
    fn new() -> Self {
        let guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let root = std::env::temp_dir().join(format!("axia-files-host-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&root).unwrap();
        axia_app_files::policy::init(&root, "axia-tests");
        Self { root, _guard: guard }
    }
    fn path(&self, path: &str) -> std::path::PathBuf { self.root.join(path) }
    fn file(&self, path: &str, content: &str) { std::fs::write(self.path(path), content).unwrap(); }
}
impl Drop for Home { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.root); } }
    fn facts(path: &std::path::Path) -> Value {
        json!({"args":{"path":path},"settings":{"files":{}},"catalog":[],"registry":[],"lang":"en","focused":true,
            "context":{"theme":{"mode":"dark","text":"#ffffff","textDim":"#aaaaaa","accent":"#0a84ff","control":"#333333","separator":"#444444"}}})
    }
    /// The listing comes from a worker: tick the host until `text` is on screen.
    fn wait_for(host: &mut Host, text: &str) {
        for _ in 0..300 {
            host.tick(1e18);
            if host.text().contains(text) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("{text:?} never showed: {}", host.text());
    }


#[test]
    fn a_files_window_lists_a_folder_and_acts_on_clicks_with_no_react() {
        let home = Home::new();
        home.file("report.txt", "x");
        std::fs::create_dir_all(home.path("Folder")).unwrap();
        home.file("Folder/inner.txt", "y");
        let mount = scene::create(scene::VIEW);
        let mut host = Host::new(mount, Box::new(FilesView::default()), "", None);
        host.facts(facts(&home.path("")));
        wait_for(&mut host, "report.txt");
        assert!(host.text().contains("Folder"), "{}", host.text());
        // double-clicking a folder opens it: its own file is listed and the old ones are gone
        let folder = host.find_text("Folder");
        assert_ne!(folder, 0, "the folder's name is on screen");
        for kind in ["move", "down", "up", "down", "up"] {
            host.pointer(kind, folder, 5., 5., 0);
        }
        wait_for(&mut host, "inner.txt");
        assert!(!host.text().contains("report.txt"), "the listing changed: {}", host.text());
        drop(host);
        scene::destroy(mount);
    }
#[test]
    fn native_folder_receives_external_copies_and_explicit_internal_moves() {
        let home=Home::new();
        home.file("source.txt","copied bytes");home.file("move.txt","moved bytes");
        std::fs::create_dir_all(home.path("Destination")).unwrap();
        let mount=scene::create(scene::VIEW);
        let mut host=Host::new(mount,Box::new(FilesView::default()),"",None);
        host.facts(facts(&home.path("Destination")));
        wait_for(&mut host,"Destination");
        // The destination is only a drop target once the worker has verified it, and again after every
        // reload (a job's result), under a new token: ask for it each time, as the compositor does.
        let token_of=|host:&mut Host|{
            for _ in 0..300 {
                host.tick(1e18);
                let title=host.find_text("Destination");
                let token=unsafe {crate::runtime::node_file_drop(crate::runtime::node_get(title))};
                if token!=0 {return token;}
                std::thread::sleep(Duration::from_millis(20));
            }
            0
        };
        let token=token_of(&mut host);
        assert_ne!(token,0);
        assert!(host.file_drop(token,&json!([home.path("source.txt")]),false));
        wait_for(&mut host,"source.txt");
        assert_eq!(std::fs::read_to_string(home.path("Destination/source.txt")).unwrap(),"copied bytes");
        assert!(home.path("source.txt").exists());
        let token=token_of(&mut host);
        assert_ne!(token,0,"the destination is a drop target again after the reload");
        assert!(host.file_drop(token,&json!([home.path("move.txt")]),true));
        wait_for(&mut host,"move.txt");
        assert_eq!(std::fs::read_to_string(home.path("Destination/move.txt")).unwrap(),"moved bytes");
        assert!(!home.path("move.txt").exists());
        drop(host);scene::destroy(mount);
    }
