use super::{
    host::Host,
    i18n::I18n,
    style::{diff, normalize},
    NativeApp,
};
use crate::css_style::color;
use crate::runtime::native::{self as scene, Prop};
use serde_json::{json, Map, Value};
use std::{cell::RefCell, rc::Rc};

#[test]
fn session_file_drag_starts_natively_and_ends_the_model_drag() {
    struct Drag(Rc<RefCell<Vec<String>>>);
    impl NativeApp for Drag {
        fn request(&mut self,input:&Value)->Value {
            let cmd=input["cmd"].as_str().unwrap_or("");
            self.0.borrow_mut().push(cmd.into());
            match cmd {
                "begin"=>json!({"capture":true,"effects":[{"kind":"dragFiles","paths":["/tmp/file.txt"],"copy":false}]}),
                "dragEnd"=>json!({"capture":false}),
                _=>json!({}),
            }
        }
    }
    let calls=Rc::new(RefCell::new(Vec::new()));
    let mount=scene::create(scene::VIEW);
    let mut host=Host::new(mount,Box::new(Drag(calls.clone())),"",None);
    host.bind_session_clipboard();
    super::host::test_file_drag(Some(true));
    host.action(&json!({"action":["begin"]}));
    assert!(!host.pending());
    host.flush_session_ops();
    assert_eq!(calls.borrow().iter().filter(|cmd|*cmd=="dragEnd").count(),1);
    super::host::test_file_drag(Some(false));
    host.action(&json!({"action":["begin"]})); host.flush_session_ops();
    assert_eq!(calls.borrow().iter().filter(|cmd|*cmd=="dragEnd").count(),1);
    super::host::test_file_drag(None);
    drop(host);scene::destroy(mount);
    let mount=scene::create(scene::VIEW);
    let mut isolated=Host::new(mount,Box::new(Drag(calls.clone())),"",None);
    isolated.action(&json!({"action":["begin"]}));
    assert_eq!(isolated.take().unwrap()[0]["kind"],"dragFiles");
    drop(isolated);scene::destroy(mount);
}

#[path = "../../../../apps/pdf/native_tests.rs"]
mod pdf_sidebar;

#[test]
fn measured_popovers_flip_clamp_and_follow_the_interface_direction() {
    struct Popup;
    impl NativeApp for Popup {
        fn request(&mut self,input:&Value)->Value {
            if input["cmd"]!="sync" {return json!({});}
            json!({"tree":{"kind":"view","children":[
                {"kind":"view","key":"anchor","children":[{"kind":"text","label":"anchor"}]},
                {"kind":"view","key":"popup","anchorKey":"anchor","fitPopover":true,"style":{"position":"absolute","width":340,"top":0,"left":0},"children":[{"kind":"text","label":"popup"}]}
            ]}})
        }
    }
    let mount=scene::create(scene::VIEW);
    unsafe{let n=crate::runtime::node_get(mount);(*n).w=640.;(*n).h=400.;}
    let mut host=Host::new(mount,Box::new(Popup),"",None);
    host.facts(json!({"context":{"direction":"ltr"}}));
    let anchor=scene::parent(host.find_text("anchor"));
    let popup=scene::parent(host.find_text("popup"));
    unsafe {
        let a=crate::runtime::node_get(anchor);(*a).ax=600.;(*a).ay=330.;(*a).w=20.;(*a).h=20.;
        (*crate::runtime::node_get(popup)).h=100.;
    }
    host.tick(1000.);
    unsafe{let s=(*crate::runtime::node_get(popup)).s;assert_eq!(s.pos[0].v,292.);assert_eq!(s.pos[1].v,226.);}
    host.facts(json!({"context":{"direction":"rtl"}}));
    unsafe{let a=crate::runtime::node_get(anchor);(*a).ax=400.;(*a).ay=10.;}
    host.tick(2000.);
    unsafe{let s=(*crate::runtime::node_get(popup)).s;assert_eq!(s.pos[0].v,80.);assert_eq!(s.pos[1].v,34.);}
    unsafe{(*crate::runtime::node_get(mount)).w=300.;}
    host.tick(3000.);
    unsafe{let s=(*crate::runtime::node_get(popup)).s;assert_eq!(s.width.v,284.);assert_eq!(s.pos[0].v,8.);}
    drop(host);scene::destroy(mount);
}

#[test]
fn idle_native_views_receive_height_only_resizes_without_a_polling_timer(){
    struct Size(Rc<RefCell<Vec<f64>>>);
    impl NativeApp for Size {
        fn request(&mut self,input:&Value)->Value{
            if input["cmd"]!="sync" {return json!({});}
            self.0.borrow_mut().push(input["context"]["height"].as_f64().unwrap());
            json!({"tree":{"kind":"view","style":{"flex":1}}})
        }
    }
    let sizes=Rc::new(RefCell::new(vec![]));let mount=scene::create(scene::VIEW);
    unsafe{let n=crate::runtime::node_get(mount);(*n).w=640.;(*n).h=480.;}
    let mut host=Host::new(mount,Box::new(Size(sizes.clone())),"",None);host.facts(json!({}));
    assert!(host.deadline().is_none());
    unsafe{(*crate::runtime::node_get(mount)).h=720.;}
    host.tick(1000.);host.tick(2000.);
    assert_eq!(*sizes.borrow(),vec![480.,720.]);
    drop(host);scene::destroy(mount);
}

#[test]
fn styles_expand_shorthands_and_colors_like_style_js() {
    assert_eq!(color(&json!("#0a84ff")), 0xff0a84ff);
    assert_eq!(color(&json!("#0000001f")), 0x1f000000);
    assert_eq!(color(&json!("#fff")), 0xffffffff);
    assert_eq!(color(&json!("rgba(255, 0, 0, 0.5)")), 0x80ff0000);
    assert_eq!(color(&json!("transparent")), 0);
    let p = normalize(&json!([
        {"padding":"4 8","flex":1,"border":"1px solid #ff0000","boxShadow":"0 2px 6px rgba(0,0,0,0.5)"},
        {"paddingHorizontal":10,"fontWeight":"bold","width":"50%","height":"auto","opacity":"0.5"}
    ]));
    let n = |k: &str| p.get(k).cloned();
    assert_eq!(n("paddingTop"), Some(Prop::Num(4.)));
    assert_eq!(n("paddingLeft"), Some(Prop::Num(10.)), "later objects win");
    assert_eq!(n("paddingRight"), Some(Prop::Num(10.)));
    assert_eq!(n("flexGrow"), Some(Prop::Num(1.)));
    assert_eq!(n("flexBasis"), Some(Prop::Num(0.)));
    assert_eq!(n("borderWidth"), Some(Prop::Num(1.)));
    assert_eq!(n("borderColor"), Some(Prop::Num(f64::from(0xffff0000u32))));
    assert_eq!(n("shadowBlur"), Some(Prop::Num(6.)));
    assert_eq!(n("shadowOffsetY"), Some(Prop::Num(2.)));
    assert_eq!(n("shadowColor"), Some(Prop::Num(f64::from(0x80000000u32))));
    assert_eq!(n("fontWeight"), Some(Prop::Num(700.)));
    assert_eq!(n("width"), Some(Prop::Str("50%".into())));
    assert_eq!(n("height"), Some(Prop::Str("auto".into())));
    assert_eq!(n("opacity"), Some(Prop::Num(0.5)));
    assert!(matches!(
        normalize(&json!({"background":"linear-gradient(to right, #000, #fff)"})).get("gradient"),
        Some(Prop::Gradient(a, from, to)) if *a == 90. && *from == f64::from(0xff000000u32) && *to == f64::from(0xffffffffu32)
    ));
    // Only removed and changed properties are sent.
    let before = normalize(&json!({"opacity":1,"gap":4}));
    let after = normalize(&json!({"opacity":0.5}));
    let d = diff(&before, &after);
    assert!(d.contains(&("gap", None)));
    assert!(d.contains(&("opacity", Some(&Prop::Num(0.5)))));
    assert_eq!(d.len(), 2);
}

#[test]
fn media_control_can_keep_its_cadence_in_an_unfocused_window() {
    struct Timed(bool);
    impl NativeApp for Timed {
        fn refresh_ms(&self) -> Option<f64> { Some(50.) }
        fn background_refresh_ms(&self) -> Option<f64> { self.0.then_some(100.) }
        fn request(&mut self, _: &Value) -> Value { json!({"tree":{"kind":"view"}}) }
    }
    for active in [false,true] {
        let mount=scene::create(scene::VIEW);
        let mut host=Host::new(mount,Box::new(Timed(active)),"",None);
        host.facts(json!({"focused":false}));
        let remaining=host.deadline().unwrap()-super::host::now_ms();
        if active { assert!(remaining<=100. && remaining>0.,"{remaining}"); }
        else { assert!(remaining>1900.,"{remaining}"); }
        drop(host);scene::destroy(mount);
    }
}

struct Locales(std::path::PathBuf);
impl Drop for Locales {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn locales() -> Locales {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
        "axia-native-view-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    for (path, text) in [
        ("locales/en/meta.json", r#"{"plural":"one-other"}"#),
        ("locales/pt/meta.json", r#"{"plural":"zero-one-other"}"#),
        (
            "locales/en/demo.json",
            r#"{"hello":"Hello {name}","items":{"one":"{count} item","other":"{count} items"},"only":"English"}"#,
        ),
        (
            "locales/pt/demo.json",
            r#"{"hello":"Olá {name}","items":{"one":"{count} item","other":"{count} itens"}}"#,
        ),
        (
            "locales/pt/errors.json",
            r#"{"demo.failed":"Falhou: {reason}","io.lost":"perdido"}"#,
        ),
    ] {
        let p = root.join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    Locales(root)
}

#[test]
fn captions_translate_with_plurals_fallback_parameters_and_errors() {
    let dir = locales();
    let mut i = I18n::new(dir.0.to_str().unwrap(), None);
    i.lang = "pt".into();
    assert_eq!(
        i.caption(&json!({"key":"demo.hello","params":{"name":"Ana"}})),
        "Olá Ana"
    );
    // Portuguese counts zero as singular.
    assert_eq!(
        i.caption(&json!({"key":"demo.items","params":{"count":0}})),
        "0 item"
    );
    assert_eq!(
        i.caption(&json!({"key":"demo.items","params":{"count":3}})),
        "3 itens"
    );
    assert_eq!(
        i.caption(&json!({"key":"demo.only"})),
        "English",
        "English fallback"
    );
    assert_eq!(i.caption(&json!({"key":"demo.missing"})), "demo.missing");
    assert_eq!(
        i.caption(&json!({"key":"demo.hello","params":{"name":{"key":"demo.only"}}})),
        "Olá English",
        "nested captions"
    );
    assert_eq!(
        i.caption(&json!({"error":"demo.failed reason=io.lost"})),
        "Falhou: perdido"
    );
    assert_eq!(i.caption(&json!({"error":"not a code"})), "not a code");
    assert_eq!(i.caption(&json!(42)), "42");
    i.lang = "en".into();
    assert_eq!(
        i.caption(&json!({"key":"demo.items","params":{"count":0}})),
        "0 items"
    );
    // Ids cannot leave the catalogs.
    i.lang = "../x".into();
    assert_eq!(i.caption(&json!({"key":"demo.only"})), "English");
}

/// A compiled app that shows a counter, a button, a field and a scroll view.
#[derive(Default)]
struct Demo {
    log: Rc<RefCell<Vec<Value>>>,
    count: i32,
    query: String,
}
impl NativeApp for Demo {
    fn request(&mut self, input: &Value) -> Value {
        self.log.borrow_mut().push(input.clone());
        match input["cmd"].as_str().unwrap_or("") {
            "sync" => json!({"title":"Demo","tree":{"kind":"view","style":{"flex":1},"children":[
                {"kind":"text","label":format!("count {}", self.count)},
                {"kind":"button","label":"More","action":["more",""]},
                {"kind":"input","value":self.query,"placeholder":"Search"},
                {"kind":"scroll","children":[{"kind":"view","key":"row","events":{"onClick":["open","row"]},
                    "children":[{"kind":"text","label":"Row"}]}]},
                {"kind":"appIcon","app":"x"}
            ]}}),
            "more" => {
                self.count += 1;
                json!({"effect":{"kind":"openApp","app":"files"}})
            }
            "query" => {
                self.query = input["key"].as_str().unwrap_or("").into();
                json!({})
            }
            _ => json!({}),
        }
    }
    fn pixels(&self, _: &str) -> Option<(usize, usize, &[u8])> {
        None
    }
}
fn texts(host: &Host) -> String {
    host.text()
}
/// The deepest node under `ancestor` whose own text is `label`.
pub(super) fn node_with_text(root: i32, label: &str) -> i32 {
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        if scene::gather_text(n) == label && n != root {
            let mut c = n;
            // descend to the text node itself
            loop {
                let kids = children(c);
                match kids.iter().find(|k| scene::gather_text(**k) == label) {
                    Some(k) => c = *k,
                    None => return c,
                }
            }
        }
        stack.extend(children(n));
    }
    0
}
fn children(node: i32) -> Vec<i32> {
    // Read the same borrowed sibling links as the renderer. Avoid scanning
    // thousands of unused IDs for every text lookup (especially under Miri).
    let mut out = Vec::new();
    unsafe {
        let parent = crate::runtime::node_get(node);
        if parent.is_null() {
            return out;
        }
        let mut child = (*parent).first;
        while !child.is_null() {
            out.push((*child).id);
            child = (*child).next;
        }
    }
    out
}

#[test]
fn a_mounted_view_reconciles_in_place_handles_clicks_keys_and_unmounts() {
    let mount = scene::create(scene::VIEW);
    let log = Rc::new(RefCell::new(Vec::new()));
    let app = Demo {
        log: log.clone(),
        ..Default::default()
    };
    let mut host = Host::new(mount, Box::new(app), "", None);
    host.facts(
        json!({"args":{},"context":{"theme":{"mode":"dark","accent":"#0a84ff"}},"refreshMs":1000}),
    );
    assert!(texts(&host).contains("count 0"), "{}", texts(&host));
    assert!(texts(&host).contains("More"));
    assert!(texts(&host).contains("Search"), "placeholder");
    assert!(texts(&host).contains("Row"));
    let effects = host.take().unwrap();
    assert_eq!(
        effects[0]["kind"], "title",
        "the window title is the shell's"
    );
    let counter = node_with_text(mount, "count 0");
    assert_ne!(counter, 0);

    // Press and release on the button: the app runs the command and the tree updates in place.
    let button = node_with_text(mount, "More");
    assert_eq!(host.pointer("down", button, 0., 0., 0), Some(mount));
    assert_eq!(host.pointer("up", button, 0., 0., 0), Some(mount));
    assert!(log.borrow().iter().any(|v| v["cmd"] == "more"));
    assert!(texts(&host).contains("count 1"));
    assert_eq!(
        node_with_text(mount, "count 1"),
        counter,
        "nodes are reused, not recreated"
    );
    let effects = host.take().unwrap();
    assert!(
        effects
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["kind"] == "openApp"),
        "{effects}"
    );
    assert!(!host.pending());

    // A press that ends elsewhere is not a click; events outside go to JS unchanged.
    let outside = scene::create(scene::VIEW);
    host.pointer("down", button, 0., 0., 0);
    assert_eq!(host.pointer("up", outside, 0., 0., 0), None);
    assert!(texts(&host).contains("count 1"));
    // A clickable view (the row) runs its onClick action.
    let row = node_with_text(mount, "Row");
    host.pointer("down", row, 0., 0., 0);
    host.pointer("up", row, 0., 0., 0);
    assert!(log
        .borrow()
        .iter()
        .any(|v| v["cmd"] == "open" && v["key"] == "row"));

    // Keys reach the app only while its field has focus and the window is focused.
    assert!(!host.key("a", "a", 0));
    let field = node_with_text(mount, "Search");
    host.pointer("down", field, 0., 0., 0);
    assert!(host.key("a", "a", 0));
    assert!(host.key("b", "b", 0));
    assert!(texts(&host).contains("ab"));
    assert!(host.key("Backspace", "", 0));
    assert!(texts(&host).contains('a') && !texts(&host).contains("ab"));
    assert!(!host.key("t", "t", 2), "Ctrl shortcuts pass to the shell");
    assert!(host.key("v", "", 2), "paste is asked of the shell");
    assert_eq!(host.take().unwrap()[0]["kind"], "paste");
    host.paste("x\ny");
    assert!(texts(&host).contains("ax y"));
    host.window_focus(false);
    assert!(
        !host.key("c", "c", 0),
        "an unfocused window keeps no keyboard"
    );
    host.window_focus(true);
    host.pointer("down", field, 0., 0., 0);
    host.pointer("down", outside, 0., 0., 0);
    assert!(!host.key("c", "c", 0), "a press elsewhere blurs the field");

    // Unmounting closes the app and removes its nodes, not the mount node.
    drop(host);
    assert!(log.borrow().last().unwrap()["cmd"] == "close");
    assert!(children(mount).is_empty());
    assert!(scene::exists(mount));
    scene::destroy(outside);
    scene::destroy(mount);
}

#[test]
fn shutdown_closes_hosts_once_outside_registry_and_keeps_handles_unique() {
    struct Closing(Rc<RefCell<usize>>);
    impl NativeApp for Closing {
        fn request(&mut self, input: &Value) -> Value {
            if input["cmd"] == "close" {
                assert!(super::handles().is_empty(), "close runs after draining the registry");
                *self.0.borrow_mut() += 1;
            }
            json!({})
        }
    }
    super::axia_view_shutdown();
    let closed = Rc::new(RefCell::new(0));
    let mount = scene::create(scene::VIEW);
    let handle = super::with(|r| {
        r.next += 1;
        let handle = r.next;
        r.hosts.insert(handle, Host::new(mount, Box::new(Closing(closed.clone())), "", None));
        handle
    });
    super::axia_view_shutdown();
    assert_eq!(*closed.borrow(), 1);
    assert!(super::handles().is_empty());
    super::axia_view_shutdown();
    super::axia_view_unmount(handle);
    assert_eq!(*closed.borrow(), 1, "repeated shutdown and stale unmount are harmless");
    assert_eq!(super::with(|r| r.next), handle, "shutdown must not recycle handles");
    scene::destroy(mount);
}

#[test]
fn icons_render_once_without_timers_or_input() {
    let mount = scene::create(scene::VIEW);
    struct Icon;
    impl NativeApp for Icon {
        fn request(&mut self, input: &Value) -> Value {
            if input["cmd"] == "close" {
                return Value::Null;
            }
            assert_eq!(input["cmd"], "icon");
            json!({"kind":"view","style":{"width":input["size"],"height":input["size"],"backgroundColor":"#30a448"}})
        }
        fn pixels(&self, _: &str) -> Option<(usize, usize, &[u8])> {
            None
        }
    }
    let mut host = Host::new(mount, Box::new(Icon), "", None);
    host.facts(json!({"icon":32}));
    assert_eq!(children(mount).len(), 1);
    assert!(host.deadline().is_none(), "an icon never wakes the loop");
    assert_eq!(
        host.pointer("down", children(mount)[0], 0., 0., 0),
        Some(mount)
    );
    drop(host);
    scene::destroy(mount);
    let _ = Map::<String, Value>::new();
}

#[test]
fn calculator_mounts_keys_and_pointer_feedback_directly_and_releases_its_nodes() {
    let dir = locales();
    std::fs::write(
        dir.0.join("locales/en/calculator.json"),
        r#"{"error":"Error"}"#,
    )
    .unwrap();
    let mount = scene::create(scene::VIEW);
    let mut host = Host::new(
        mount,
        super::app("calculator").unwrap(),
        dir.0.to_str().unwrap(),
        None,
    );
    host.facts(json!({"lang":"en","context":{"decimal":".","theme":{"mode":"dark","text":"#fff","textDim":"#aaa","accent":"#3584e4"}}}));
    let key = node_with_text(mount, "7");
    assert_ne!(key, 0);
    let button = scene::parent(key);
    let opacity = || unsafe { (*crate::runtime::node_get(button)).s.opacity };
    assert_eq!(opacity(), 1.);
    host.pointer("move", key, 0., 0., 0);
    assert_eq!(opacity(), 0.88);
    host.pointer("down", key, 0., 0., 0);
    assert_eq!(opacity(), 0.7);
    host.pointer("up", key, 0., 0., 0);
    assert_eq!(opacity(), 0.88);
    assert!(texts(&host).lines().any(|t| t == "7"));
    // The key's nodes survive updates, hover and result changes.
    assert!(scene::exists(key));
    assert_eq!(scene::parent(key), button);
    for (name, chr) in [("+", "+"), ("3", "3"), ("Enter", "")] {
        assert!(host.key(name, chr, 0));
    }
    assert!(texts(&host).lines().any(|t| t == "10"));
    assert!(!host.key("1", "1", 2), "Ctrl shortcuts pass through");
    assert!(!host.key("1", "1", 16), "Super shortcuts pass through");
    assert!(!host.key("x", "x", 0));
    host.pointer("down", key, 0., 0., 0);
    host.window_focus(false);
    assert_eq!(opacity(), 1., "losing focus clears hover and pressure");
    assert!(!host.key("Escape", "", 0));
    host.pointer("up", key, 0., 0., 0);
    assert!(
        texts(&host).lines().any(|t| t == "10"),
        "focus loss cancels the pending click"
    );
    host.window_focus(true);
    host.key("Escape", "", 0);
    let outside = scene::create(scene::VIEW);
    host.pointer("down", key, 0., 0., 0);
    host.pointer("move", outside, 0., 0., 0);
    host.pointer("up", outside, 0., 0., 0);
    assert_eq!(opacity(), 1.);
    host.key("Enter", "", 0);
    assert!(
        texts(&host).contains("Error"),
        "cancelled click left the expression empty"
    );
    host.key("Escape", "", 0);
    for (name, chr) in [
        ("1", "1"),
        (",", ","),
        ("5", "5"),
        ("*", "*"),
        ("2", "2"),
        ("Enter", ""),
    ] {
        assert!(host.key(name, chr, 0));
    }
    assert!(texts(&host).lines().any(|t| t == "3"));
    assert!(
        host.deadline().is_none(),
        "calculator does not poll or blink at idle"
    );
    drop(host);
    assert!(children(mount).is_empty());
    scene::destroy(outside);
    scene::destroy(mount);
}

#[test]
fn calculator_icons_and_unfocused_windows_never_take_arithmetic_keys() {
    let a = scene::create(scene::VIEW);
    let b = scene::create(scene::VIEW);
    let icon = scene::create(scene::VIEW);
    let mut first = Host::new(a, super::app("calculator").unwrap(), "", None);
    let mut second = Host::new(b, super::app("calculator").unwrap(), "", None);
    let mut picture = Host::new(icon, super::app("calculator").unwrap(), "", None);
    first.facts(json!({"focused":true,"context":{"decimal":","}}));
    second.facts(json!({"focused":false,"context":{"decimal":"."}}));
    picture.facts(json!({"icon":32}));
    assert!(!picture.key("1", "1", 0));
    assert!(!second.key("1", "1", 0));
    for key in ["1", ".", "5", "Enter"] {
        assert!(first.key(key, key, 0));
    }
    assert!(texts(&first).contains("1,5"));
    assert!(!texts(&second).contains("1.5"));
    first.facts(json!({"focused":false,"context":{"decimal":","}}));
    second.window_focus(true);
    assert!(!first.key("Escape", "", 0));
    assert!(second.key("9", "9", 0));
    assert!(second.key("Enter", "", 0));
    assert!(texts(&second).lines().any(|t| t == "9"));
    assert!(texts(&first).contains("1,5"));
    assert!(!children(icon).is_empty());
    assert!(picture.deadline().is_none());
    drop((first, second, picture));
    for mount in [a, b, icon] {
        assert!(children(mount).is_empty());
        scene::destroy(mount);
    }
}

struct CountedApp {
    app: Box<dyn NativeApp>,
    syncs: Rc<std::cell::Cell<usize>>,
}

#[test]
fn native_keyboard_uses_model_focus_before_a_tick_and_respects_input_gates() {
    let mut session = crate::winmodel::Session::default();
    let mut other = crate::winmodel::Session::default();
    for state in [&mut session, &mut other] {
        for app in ["a", "b"] {
            state.call("open", &[json!({}), json!({"app":app})]).unwrap();
        }
    }
    let (mut a, node_a, syncs) = counted_calculator();
    let (mut b, node_b, _) = counted_calculator();
    a.bind_window(session.reader());
    b.bind_window(session.reader());
    a.facts(json!({"windowId":"a","focused":true,"inputAllowed":true}));
    b.facts(json!({"windowId":"b","focused":false,"inputAllowed":true}));
    assert!(!a.key("1", "1", 0), "stale JS focus cannot grant ownership");
    assert!(b.key("2", "2", 0));
    session.call("focus", &[json!({}), json!("a")]).unwrap();
    assert!(!b.key("3", "3", 0), "old owner stops before the compositor ticks");
    assert!(a.key("4", "4", 0));
    a.window_focus(false);
    assert!(!a.key("5", "5", 0), "JS text fields and shell overlays gate input");
    b.window_focus(true);
    assert!(!b.key("6", "6", 0), "a gate cannot focus a background window");
    a.window_focus(true);
    assert!(a.key("7", "7", 0));
    assert!(texts(&a).lines().any(|s| s == "47"));
    assert!(texts(&b).lines().any(|s| s == "2"));
    a.tick(0.);
    assert!(a.deadline().is_none());
    let before = syncs.get();
    other.call("focus", &[json!({}), json!("a")]).unwrap();
    assert!(a.deadline().is_none(), "other context is isolated");
    session.call("patch", &[json!({}), json!("a"), json!({"title":"Renamed"})]).unwrap();
    assert!(a.deadline().is_some());
    a.tick(0.);
    assert_eq!(syncs.get(), before, "unrelated title changes do not rebuild content");
    assert!(a.deadline().is_none(), "no polling timer after consuming revision");
    session.call("close", &[json!({}), json!("a")]).unwrap();
    assert!(!a.key("8", "8", 0), "removed windows cannot retain ownership");
    assert!(b.key("9", "9", 0));
    drop(session);
    assert!(b.key("0", "0", 0), "the reader owns its model lifetime");
    drop((a, b));
    scene::destroy(node_a);
    scene::destroy(node_b);
}
impl NativeApp for CountedApp {
    fn request(&mut self, input: &Value) -> Value {
        if input["cmd"] == "sync" || input["cmd"] == "icon" {
            self.syncs.set(self.syncs.get() + 1);
        }
        self.app.request(input)
    }
    fn pixels(&self, id: &str) -> Option<(usize, usize, &[u8])> {
        self.app.pixels(id)
    }
    fn key(&mut self, key: &str, chr: &str, flags: i32) -> Option<Value> {
        self.app.key(key, chr, flags)
    }
}
fn counted_calculator() -> (Host, i32, Rc<std::cell::Cell<usize>>) {
    let mount = scene::create(scene::VIEW);
    let syncs = Rc::new(std::cell::Cell::new(0));
    let app = CountedApp {
        app: super::app("calculator").unwrap(),
        syncs: syncs.clone(),
    };
    let mut host = Host::new(mount, Box::new(app), "", None);
    host.facts(json!({"focused":true,"context":{"theme":{"mode":"dark"}}}));
    (host, mount, syncs)
}

#[test]
fn calculator_keeps_the_primary_press_when_another_mouse_button_is_used() {
    let (mut host, mount, syncs) = counted_calculator();
    let seven = node_with_text(mount, "7");
    let button = scene::parent(seven);
    let opacity = || unsafe { (*crate::runtime::node_get(button)).s.opacity };
    host.pointer("move", seven, 0., 0., 0);
    host.pointer("down", seven, 0., 0., 0);
    assert_eq!(opacity(), 0.7);
    let before = syncs.get();
    // A second button's release (or press) cannot end the held left click.
    host.pointer("up", seven, 0., 0., 2);
    host.pointer("down", seven, 0., 0., 2);
    host.pointer("up", seven, 0., 0., 2);
    assert_eq!(opacity(), 0.7);
    assert_eq!(syncs.get(), before);
    host.pointer("up", seven, 0., 0., 0);
    host.key("Enter", "", 0);
    assert_eq!(
        texts(&host).lines().filter(|text| *text == "7").count(),
        3,
        "expression, result and key label all show 7"
    );
    assert!(!texts(&host).lines().any(|text| text == "77"));
    drop(host);
    assert!(children(mount).is_empty());
    scene::destroy(mount);
}

#[test]
fn calculator_reconciles_once_per_pointer_event_and_focus_fact_update() {
    let (mut host, mount, syncs) = counted_calculator();
    let seven = node_with_text(mount, "7");
    let eight = node_with_text(mount, "8");
    assert_eq!(syncs.get(), 1);
    for (kind, node) in [
        ("move", seven),
        ("move", eight),
        ("down", eight),
        ("up", eight),
    ] {
        let before = syncs.get();
        host.pointer(kind, node, 0., 0., 0);
        assert_eq!(syncs.get(), before + 1, "one tree for {kind}");
    }
    host.pointer("move", seven, 0., 0., 0);
    host.pointer("down", seven, 0., 0., 0);
    let before = syncs.get();
    host.facts(json!({"focused":false,"context":{"theme":{"mode":"dark"}}}));
    assert_eq!(
        syncs.get(),
        before + 1,
        "focus cleanup and new facts share a tree"
    );
    let button = scene::parent(seven);
    assert_eq!(unsafe { (*crate::runtime::node_get(button)).s.opacity }, 1.);
    host.pointer("up", seven, 0., 0., 0);
    assert_eq!(syncs.get(), before + 1, "cancelled click does not rebuild");
    host.window_focus(true);
    host.key("Enter", "", 0);
    assert_eq!(
        texts(&host).lines().filter(|text| *text == "8").count(),
        3,
        "expression, result and key label all show 8"
    );
    assert!(!texts(&host).lines().any(|text| text == "87"));
    drop(host);
    scene::destroy(mount);
}

#[test]
fn calculator_icon_is_not_rebuilt_on_each_frame_after_layout() {
    let mount = scene::create(scene::VIEW);
    let calls = Rc::new(std::cell::Cell::new(0));
    let app = CountedApp {
        app: super::app("calculator").unwrap(),
        syncs: calls.clone(),
    };
    let mut host = Host::new(mount, Box::new(app), "", None);
    host.facts(json!({"icon":32,"refreshMs":250}));
    assert_eq!(calls.get(), 1);
    unsafe {
        // The compositor lays out the shell's mount after the initial tree.
        let node = crate::runtime::node_get(mount);
        (*node).w = 32.;
        (*node).h = 32.;
    }
    for now in [0., 16., 32., 1000.] {
        host.tick(now);
    }
    assert_eq!(
        calls.get(),
        1,
        "an unchanged icon does not rebuild per frame"
    );
    assert!(host.deadline().is_none());
    host.facts(json!({"icon":48}));
    assert_eq!(calls.get(), 2, "a new explicit icon size is rendered");
    drop(host);
    assert!(children(mount).is_empty());
    scene::destroy(mount);
}

#[test]
fn about_report_button_uses_native_input_and_small_control_metrics() {
    let dir = locales();
    std::fs::write(
        dir.0.join("locales/en/about.json"),
        r#"{"systemReport":"System Report…"}"#,
    )
    .unwrap();
    let mount = scene::create(scene::VIEW);
    let mut host = Host::new(
        mount,
        super::app("about").unwrap(),
        dir.0.to_str().unwrap(),
        None,
    );
    host.facts(json!({"context":{"theme":{"text":"#fff","control":"#333","controlRadiusSmall":4,"buttonBorder":true,"separator":"#555"}}}));
    let label = node_with_text(mount, "System Report…");
    assert_ne!(label, 0);
    let button = scene::parent(label);
    assert_eq!(
        unsafe { (*crate::runtime::node_get(button)).s.height.v },
        22.
    );
    host.take();
    host.pointer("down", button, 0., 0., 0);
    host.pointer("up", button, 0., 0., 0);
    assert!(host
        .take()
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .any(|effect| effect == &json!({"kind":"openApp","app":"sysinfo"})));
    drop(host);
    assert!(children(mount).is_empty());
    scene::destroy(mount);
}

#[test]
fn characters_selects_previews_and_copies_through_native_pointer_input() {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mount = scene::create(scene::VIEW);
    let mut host = Host::new(
        mount,
        super::app("characters").unwrap(),
        &assets.to_string_lossy(),
        None,
    );
    host.facts(json!({"lang":"en","settings":{"emojiRecent":["😺"],"emojiTone":0},"context":{"theme":{"mode":"dark","text":"#fff","textDim":"#aaa","accent":"#0a84ff","controlRadius":7,"controlRadiusSmall":6}}}));
    let cat = node_with_text(mount, "😺");
    assert_ne!(cat, 0);
    host.pointer("down", cat, 0., 0., 0);
    host.pointer("up", cat, 0., 0., 0);
    assert!(host.text().contains("U+1F63A"));
    assert!(host
        .take()
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["kind"] == "settings"));
    let copy = node_with_text(mount, "Copy");
    assert_ne!(copy, 0);
    host.pointer("down", copy, 0., 0., 0);
    host.pointer("up", copy, 0., 0., 0);
    assert!(host
        .take()
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e == &json!({"host":true,"kind":"copy","text":"😺"})));
    let search = node_with_text(mount, "Search emoji");
    assert_ne!(search, 0);
    host.pointer("down", search, 0., 0., 0);
    host.pointer("up", search, 0., 0., 0);
    assert!(host.key("x", "x", 0));
    assert_ne!(node_with_text(mount, "x"), 0);
    assert!(host.key("Escape", "", 0));
    assert_eq!(node_with_text(mount, "x"), 0);
    drop(host);
    assert!(children(mount).is_empty());
    scene::destroy(mount);
}

#[test]
fn clock_native_input_starts_pauses_and_saves_alarm_with_enter() {
    crate::clock::with(|s| *s = Default::default());
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mount = scene::create(scene::VIEW);
    let mut host = Host::new(
        mount,
        super::app("clock").unwrap(),
        &assets.to_string_lossy(),
        None,
    );
    let mut facts = json!({"lang":"en","args":{"tab":"timer"},"settings":{"clock":{"hour24":"24"}},"context":{"theme":{"mode":"dark","text":"#fff","textDim":"#aaa","accent":"#0a84ff","control":"#333","controlRadius":7,"controlRadiusSmall":6}}});
    host.facts(facts.clone());
    let preset = node_with_text(mount, "3 min");
    assert_ne!(preset, 0);
    host.pointer("down", preset, 0., 0., 0);
    host.pointer("up", preset, 0., 0., 0);
    assert_eq!(crate::clock::with(|s| s.timer["duration"].clone()), 180000);
    assert!(host.text().contains("Pause"));
    assert!(host.deadline().is_some());
    let pause = node_with_text(mount, "Pause");
    host.pointer("down", pause, 0., 0., 0);
    host.pointer("up", pause, 0., 0., 0);
    assert_eq!(crate::clock::with(|s| s.timer["state"].clone()), "paused");
    assert!(host.deadline().is_none());
    facts["args"] = json!({"tab":"alarms"});
    host.facts(facts);
    let add = node_with_text(mount, "+");
    assert_ne!(add, 0);
    host.pointer("down", add, 0., 0., 0);
    host.pointer("up", add, 0., 0., 0);
    let label = node_with_text(mount, "Label (optional)");
    assert_ne!(label, 0);
    host.pointer("down", label, 0., 0., 0);
    host.pointer("up", label, 0., 0., 0);
    assert!(host.key("N", "Native alarm", 0));
    assert!(host.key("Enter", "", 0));
    assert_eq!(
        crate::clock::with(|s| s.config["alarms"][0]["label"].clone()),
        "Native alarm"
    );
    drop(host);
    assert!(children(mount).is_empty());
    scene::destroy(mount);
}

#[test]
fn hover_only_parent_keeps_hover_above_a_clickable_child() {
    struct Hover {
        log: Rc<RefCell<Vec<String>>>,
    }
    impl NativeApp for Hover {
        fn request(&mut self, input: &Value) -> Value {
            let cmd = input["cmd"].as_str().unwrap_or("");
            if cmd == "sync" {
                return json!({"tree":{"kind":"view","events":{"onMouseEnter":["enter",""],"onMouseLeave":["leave",""]},"children":[{"kind":"text","label":"Row"},{"kind":"view","events":{"onClick":["remove",""]},"children":[{"kind":"text","label":"Remove"}]}]}});
            }
            self.log.borrow_mut().push(cmd.into());
            Value::Null
        }
        fn pixels(&self, _: &str) -> Option<(usize, usize, &[u8])> {
            None
        }
    }
    let mount = scene::create(scene::VIEW);
    let log = Rc::new(RefCell::new(vec![]));
    let mut host = Host::new(mount, Box::new(Hover { log: log.clone() }), "", None);
    host.facts(json!({"context":{}}));
    host.pointer("move", node_with_text(mount, "Row"), 0., 0., 0);
    host.pointer("move", node_with_text(mount, "Remove"), 0., 0., 0);
    assert_eq!(*log.borrow(), vec!["enter"]);
    let remove = node_with_text(mount, "Remove");
    host.pointer("down", remove, 0., 0., 0);
    host.pointer("up", remove, 0., 0., 0);
    assert!(log.borrow().contains(&"remove".into()));
    drop(host);
    scene::destroy(mount);
}

#[test]
fn help_native_search_enter_escape_tour_and_open_app_use_scene_input() {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mount = scene::create(scene::VIEW);
    let mut host = Host::new(mount, super::app("help").unwrap(), assets.to_str().unwrap(), None);
    let mut facts = json!({"lang":"en","focused":true,"args":{"article":"welcome"},"width":860,
        "registry":[{"id":"help","name":"Help","icon":true},{"id":"clock","name":"Clock","icon":true}],
        "context":{"theme":{"text":"#fff","textDim":"#aaa","accent":"#3584e4","control":"#333","sidebarBg":"#222","separator":"#444","controlRadius":6,"controlRadiusSmall":4}}});
    host.facts(facts.clone());
    let click = |host: &mut Host, label: &str| {
        let node = node_with_text(mount, label);
        assert_ne!(node, 0, "missing {label}");
        host.pointer("down", node, 0., 0., 0);
        host.pointer("up", node, 0., 0., 0);
    };
    let field = scene::parent(node_with_text(mount,"Search help"));
    click(&mut host,"Search help");
    assert!(host.key("c","clock",0));
    assert!(host.key("Enter","",0));
    assert!(host.text().contains("Open Clock"));
    host.take();click(&mut host,"Open Clock");
    assert!(host.take().unwrap().as_array().unwrap().iter().any(|e| e["kind"]=="openApp"&&e["app"]=="clock"));
    host.pointer("down",field,0.,0.,0);host.pointer("up",field,0.,0.,0);assert!(host.key("Escape","",0));
    assert!(host.text().contains("Getting started"));
    facts["args"]=json!({"tour":true,"nonce":1});host.facts(facts);
    for _ in 0..5 { click(&mut host,"Next"); }
    assert!(host.text().contains("Always at hand"));
    host.take();click(&mut host,"Get started");
    assert!(host.take().unwrap().as_array().unwrap().iter().any(|e|e["kind"]=="settings"&&e["patch"]["welcomeShown"]==true));
    assert!(!host.text().contains("Get started"));
    drop(host);assert!(children(mount).is_empty());scene::destroy(mount);
}

#[test]
fn force_quit_native_rows_disabled_button_and_error_result_use_scene_input() {
    let assets=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mount=scene::create(scene::VIEW);
    let mut host=Host::new(mount,super::app("forcequit").unwrap(),assets.to_str().unwrap(),None);
    let mut facts=json!({"lang":"en","focused":true,"windows":[
        {"id":"notes#1","key":"notes","name":"Notes","iconData":{"kind":"app","id":"notes"}},
        {"id":"notes#2","key":"notes","name":"Notes","iconData":{"kind":"app","id":"notes"}}],
        "context":{"theme":{"text":"#fff","textDim":"#aaa","accent":"#3584e4","control":"#333","separator":"#444","controlRadius":6}}});
    host.facts(facts.clone());
    let click=|host:&mut Host,label:&str| {
        let node=host.find_text(label);assert_ne!(node,0,"missing {label}");
        host.pointer("down",node,0.,0.,0);host.pointer("up",node,0.,0.,0);
    };
    click(&mut host,"Force Quit");assert!(host.take().is_none());
    assert!(host.text().contains("2 windows"));
    click(&mut host,"Notes");click(&mut host,"Force Quit");
    assert_eq!(host.take(),Some(json!([{"kind":"forceQuit","key":"notes"}])));
    host.result(json!("app.forceQuitX11"));assert!(host.text().contains("X11"));
    facts["windows"]=json!([]);host.facts(facts);
    assert_eq!(host.find_text("Notes"),0);click(&mut host,"Force Quit");assert!(host.take().is_none());
    assert_eq!(host.find_text(""),0);
    drop(host);assert!(children(mount).is_empty());scene::destroy(mount);
}

#[test]
fn app_about_native_metadata_title_and_target_changes_do_not_retain_old_content() {
    let assets=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mount=scene::create(scene::VIEW);
    let mut host=Host::new(mount,super::app("appabout").unwrap(),assets.to_str().unwrap(),None);
    let mut facts=json!({"lang":"en","args":{"key":"calculator"},
        "catalog":[{"id":"calculator","name":"Calculator","icon":true}],
        "registry":[{"id":"calculator","version":"0.9.0","system":true}],
        "context":{"theme":{"text":"#fff","textDim":"#aaa"}}});
    host.facts(facts.clone());
    assert_ne!(host.find_text("Calculator"),0);assert_ne!(host.find_text("Version 0.9.0"),0);
    assert!(host.take().unwrap().as_array().unwrap().iter().any(|e|e["title"]=="About Calculator"));
    facts["args"]=json!({"key":"missing"});host.facts(facts);
    assert_eq!(host.find_text("Calculator"),0);assert_eq!(host.find_text("Version 0.9.0"),0);
    assert!(host.take().unwrap().as_array().unwrap().iter().any(|e|e["title"]=="About missing"));
    drop(host);assert!(children(mount).is_empty());scene::destroy(mount);
}

#[test]
fn a_layered_view_mounts_in_the_shell_layer_and_receives_pointer_events() {
    struct Pop(Rc<RefCell<Vec<Value>>>);
    impl NativeApp for Pop {
        fn request(&mut self, input: &Value) -> Value {
            if input["cmd"] == "sync" {
                return json!({"tree":{"kind":"view","children":[
                    {"kind":"text","label":"Window"},
                    {"kind":"view","layer":"popover","style":{"position":"absolute"},"children":[
                        {"kind":"view","events":{"onClick":["pick"]},"children":[{"kind":"text","label":"Item"}]}]}]}});
            }
            self.0.borrow_mut().push(input.clone());
            json!({})
        }
        fn pixels(&self, _: &str) -> Option<(usize, usize, &[u8])> {
            None
        }
    }
    let mount = scene::create(scene::VIEW);
    let layer = scene::create(scene::VIEW);
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut host = Host::new(mount, Box::new(Pop(log.clone())), "", None);
    host.facts(json!({"layers":{"popover":layer}}));
    let item = node_with_text(layer, "Item");
    assert_ne!(item, 0, "the view is in the layer");
    assert!(scene::within(item, layer) && !scene::within(item, mount));
    host.pointer("move", item, 1., 1., 0);
    host.pointer("down", item, 1., 1., 0);
    host.pointer("up", item, 1., 1., 0);
    assert!(log.borrow().iter().any(|v| v["cmd"] == "pick"), "a click in the layer reaches the app");
    drop(host);
    assert!(!scene::exists(item), "its layered nodes go with the view");
    // without a layer named, the same view stays in the window
    let mount2 = scene::create(scene::VIEW);
    let mut inline = Host::new(mount2, Box::new(Pop(log.clone())), "", None);
    inline.facts(json!({}));
    let item2 = node_with_text(mount2, "Item");
    assert_ne!(item2, 0);
    assert!(scene::within(item2, mount2));
    drop(inline);
    scene::destroy(layer);
    scene::destroy(mount);
    scene::destroy(mount2);
}

#[test]
fn a_view_takes_its_hover_style_and_a_layer_is_dismissed_by_a_press_outside() {
    struct Menu(Rc<RefCell<Vec<Value>>>);
    impl NativeApp for Menu {
        fn request(&mut self, input: &Value) -> Value {
            if input["cmd"] == "sync" {
                return json!({"tree":{"kind":"view","children":[
                    {"kind":"text","label":"Window"},
                    {"kind":"view","layer":"popover","anchor":"mount","style":{"position":"absolute","left":10,"top":20},
                     "events":{"onDismiss":["close"]},"children":[
                        {"kind":"view","style":{"backgroundColor":"#00ff00"},"hoverStyle":{"backgroundColor":"#ff0000"},
                         "events":{"onClick":["pick"]},"children":[{"kind":"text","label":"Item"}]}]}]}});
            }
            self.0.borrow_mut().push(input.clone());
            json!({})
        }
        fn pixels(&self, _: &str) -> Option<(usize, usize, &[u8])> {
            None
        }
    }
    let bg = |n: i32| unsafe { (*crate::runtime::node_get(n)).s.bg };
    let mount = scene::create(scene::VIEW);
    let layer = scene::create(scene::VIEW);
    let outside = scene::create(scene::VIEW);
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut host = Host::new(mount, Box::new(Menu(log.clone())), "", None);
    host.facts(json!({"layers":{"popover":layer}}));
    let row = scene::parent(node_with_text(layer, "Item"));
    assert_eq!(bg(row), 0xff00_ff00, "at rest");
    host.pointer("move", row, 1., 1., 0);
    assert_eq!(bg(row), 0xffff_0000, "hovered");
    host.pointer("move", outside, 1., 1., 0);
    assert_eq!(bg(row), 0xff00_ff00, "and back");
    host.pointer("down", row, 1., 1., 0);
    assert!(!log.borrow().iter().any(|v| v["cmd"] == "close"), "a press inside the layer keeps it");
    host.pointer("down", outside, 1., 1., 0);
    assert!(log.borrow().iter().any(|v| v["cmd"] == "close"), "a press outside asks the app to close it");
    drop(host);
    scene::destroy(layer);
    scene::destroy(mount);
    scene::destroy(outside);
}

#[test]
fn a_menu_node_is_drawn_in_the_layer_acts_on_its_rows_and_is_dismissed() {
    struct Pop(Rc<RefCell<Vec<Value>>>);
    impl NativeApp for Pop {
        fn request(&mut self, input: &Value) -> Value {
            if input["cmd"] == "sync" {
                return json!({"tree":{"kind":"view","children":[
                    {"kind":"text","label":"Window"},
                    {"kind":"menu","x":10,"y":20,"events":{"onDismiss":["closeContext"]},
                     "items":[{"label":"Open","action":["open"]},"-",{"label":"Trash","action":["trash"],"disabled":true}]}]}});
            }
            self.0.borrow_mut().push(input.clone());
            json!({})
        }
        fn pixels(&self, _: &str) -> Option<(usize, usize, &[u8])> {
            None
        }
    }
    let bg = |n: i32| unsafe { (*crate::runtime::node_get(n)).s.bg };
    let mount = scene::create(scene::VIEW);
    let layer = scene::create(scene::VIEW);
    let outside = scene::create(scene::VIEW);
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut host = Host::new(mount, Box::new(Pop(log.clone())), "", None);
    host.facts(json!({"layers":{"popover":layer}}));
    let open = node_with_text(layer, "Open");
    assert_ne!(open, 0, "the menu's rows are in the layer");
    let row = scene::parent(open);
    host.pointer("move", row, 1., 1., 0);
    assert_eq!(bg(row), 0xff0a_84ff, "an enabled row lights up with the accent");
    host.pointer("down", row, 1., 1., 0);
    host.pointer("up", row, 1., 1., 0);
    assert!(log.borrow().iter().any(|v| v["cmd"] == "open"), "a click on a row runs its action");
    assert!(log.borrow().iter().any(|v| v["cmd"] == "menuHover"), "and the app hears about the hover");
    let trash = scene::parent(node_with_text(layer, "Trash"));
    host.pointer("move", trash, 1., 1., 0);
    host.pointer("down", trash, 1., 1., 0);
    host.pointer("up", trash, 1., 1., 0);
    assert!(!log.borrow().iter().any(|v| v["cmd"] == "trash"), "a disabled row does nothing");
    host.pointer("down", outside, 1., 1., 0);
    assert!(log.borrow().iter().any(|v| v["cmd"] == "closeContext"), "a press outside closes it");
    drop(host);
    scene::destroy(layer);
    scene::destroy(mount);
    scene::destroy(outside);
}

#[test]
fn a_tooltip_shows_after_the_pointer_rests_and_goes_with_a_press_or_leaving() {
    struct Tip;
    impl NativeApp for Tip {
        fn request(&mut self, input: &Value) -> Value {
            if input["cmd"] == "sync" {
                return json!({"tree":{"kind":"view","children":[
                    {"kind":"view","tooltip":"A long file name.txt","children":[{"kind":"text","label":"short"}]},
                    {"kind":"text","label":"plain"}]}});
            }
            json!({})
        }
        fn pixels(&self, _: &str) -> Option<(usize, usize, &[u8])> {
            None
        }
    }
    let mount = scene::create(scene::VIEW);
    let layer = scene::create(scene::VIEW);
    let outside = scene::create(scene::VIEW);
    let mut host = Host::new(mount, Box::new(Tip), "", None);
    host.facts(json!({"layers":{"tooltip":layer}}));
    let short = node_with_text(mount, "short");
    let tile = scene::parent(short);
    host.pointer("move", short, 1., 1., 0);
    assert_eq!(node_with_text(layer, "A long file name.txt"), 0, "not at once");
    assert!(host.deadline().is_some(), "the host asks to be woken for it");
    host.tick(1e18);
    let bubble = node_with_text(layer, "A long file name.txt");
    assert_ne!(bubble, 0, "after the delay it is in the tooltip layer");
    host.pointer("down", tile, 1., 1., 0);
    assert_eq!(node_with_text(layer, "A long file name.txt"), 0, "a press hides it");
    host.pointer("up", tile, 1., 1., 0);
    host.pointer("move", outside, 1., 1., 0);
    host.pointer("move", short, 1., 1., 0);
    host.tick(1e18);
    assert_ne!(node_with_text(layer, "A long file name.txt"), 0);
    host.pointer("move", outside, 1., 1., 0);
    assert_eq!(node_with_text(layer, "A long file name.txt"), 0, "leaving hides it");
    host.pointer("move", short, 1., 1., 0);
    host.tick(1e18);
    drop(host);
    assert_eq!(node_with_text(layer, "A long file name.txt"), 0, "and the host takes it away with itself");
    scene::destroy(layer);
    scene::destroy(mount);
    scene::destroy(outside);
}

#[test]
fn a_native_field_edits_at_the_caret_and_starts_with_the_selection_it_asks_for() {
    struct Form(Rc<RefCell<String>>, Option<Value>);
    impl NativeApp for Form {
        fn request(&mut self, input: &Value) -> Value {
            match input["cmd"].as_str().unwrap_or("") {
                "sync" => {
                    let mut field = json!({"kind":"input","value":self.0.borrow().clone(),"autoFocus":true,"submit":["ok"]});
                    if let Some(sel) = &self.1 {
                        field["select"] = sel.clone();
                    }
                    json!({"tree":{"kind":"view","children":[field]}})
                }
                "query" => {
                    *self.0.borrow_mut() = input["key"].as_str().unwrap_or("").into();
                    json!({})
                }
                _ => json!({}),
            }
        }
        fn pixels(&self, _: &str) -> Option<(usize, usize, &[u8])> {
            None
        }
    }
    let run = |initial: &'static str, select: Option<Value>, keys: &[(&str, &str, i32)]| -> String {
        let value = Rc::new(RefCell::new(initial.to_owned()));
        let mount = scene::create(scene::VIEW);
        let mut host = Host::new(mount, Box::new(Form(value.clone(), select)), "", None);
        host.facts(json!({}));
        for (key, chr, flags) in keys {
            assert!(host.key(key, chr, *flags), "{key} is the field's");
        }
        let out = value.borrow().clone();
        drop(host);
        scene::destroy(mount);
        out
    };
    // the caret starts at the end: type, move left, type in the middle, Delete and Backspace
    assert_eq!(run("abc", None, &[("d", "d", 0), ("ArrowLeft", "", 0), ("ArrowLeft", "", 0), ("x", "x", 0)]), "abxcd");
    assert_eq!(run("abc", None, &[("Home", "", 0), ("Delete", "", 0)]), "bc");
    assert_eq!(run("abc", None, &[("ArrowLeft", "", 0), ("Backspace", "", 0)]), "ac");
    // a rename: the name without its extension selected, typing replaces only that
    assert_eq!(run("report.final.pdf", Some(json!([0, 12])), &[("n", "n", 0), ("e", "e", 0)]), "ne.pdf");
    // Ctrl+A selects it all; Shift+Home selects to the start
    assert_eq!(run("abc", None, &[("a", "a", 2), ("z", "z", 0)]), "z");
    assert_eq!(run("abc", None, &[("Home", "", 1), ("z", "z", 0)]), "z");
    // the app's own shortcuts are not the field's
    let mount = scene::create(scene::VIEW);
    let mut host = Host::new(mount, Box::new(Form(Rc::new(RefCell::new("a".into())), None)), "", None);
    host.facts(json!({}));
    assert!(!host.key("s", "s", 2), "Ctrl+S passes");
    assert!(!host.key("f", "f", 4), "Alt+F passes");
    assert!(!host.key("F5", "", 0), "so does a key it has no use for");
    drop(host);
    scene::destroy(mount);
}

#[test]
fn native_field_composition_is_transient_and_follows_focus_and_selection() {
    struct Form(Rc<RefCell<String>>, bool);
    impl NativeApp for Form {
        fn request(&mut self, input: &Value) -> Value {
            match input["cmd"].as_str().unwrap_or("") {
                "sync" => json!({"tree":{"kind":"input","value":self.0.borrow().clone(),"autoFocus":true,"select":[0,3],"secure":self.1}}),
                "query" => { *self.0.borrow_mut() = input["key"].as_str().unwrap_or("").into(); json!({}) },
                _ => json!({}),
            }
        }
    }
    fn key(c: u8) -> crate::keyboard::KeyInfo {
        let mut key = crate::keyboard::KeyInfo::default();
        key.key[0] = c; key.chr[0] = c; key
    }
    unsafe { crate::input_method::ime_set(c"hangul".as_ptr()); }
    let value = Rc::new(RefCell::new("old.txt".to_owned()));
    let mount = scene::create(scene::VIEW);
    let mut host = Host::new(mount, Box::new(Form(value.clone(), false)), "", None);
    host.facts(json!({}));
    for c in b"gks" { assert_eq!(host.ime_key(&key(*c)), Some(true)); }
    assert!(host.text().contains('한'), "composition is visible in the field");
    assert_eq!(&*value.borrow(), "old.txt", "preedit is never sent to the app");
    let mut enter = crate::keyboard::KeyInfo::default();
    enter.key[..5].copy_from_slice(b"Enter");
    assert_eq!(host.ime_key(&enter), Some(false), "Hangul commits and passes Enter through");
    assert_eq!(&*value.borrow(), "한.txt", "commit replaces the original selection");
    assert_eq!(host.ime_key(&key(b'g')), Some(true));
    *value.borrow_mut() = "new value".into();
    host.facts(json!({"updated":true}));
    assert!(!host.text().contains('ㅎ'), "an external value change discards stale composition");
    assert_eq!(host.ime_key(&key(b'g')), Some(true));
    host.window_focus(false);
    host.window_focus(true);
    assert!(!host.text().contains('ㅎ'), "losing focus discards the uncommitted composition");
    drop(host); scene::destroy(mount);

    let mount = scene::create(scene::VIEW);
    let mut secure = Host::new(mount, Box::new(Form(value, true)), "", None);
    secure.facts(json!({}));
    assert_eq!(secure.ime_key(&key(b'g')), Some(false));
    assert!(!secure.text().contains('ㅎ'), "secure fields never enter the input method");
    drop(secure); scene::destroy(mount);

    struct Editor(Rc<RefCell<(String, axia_native::ImeComposition)>>, bool);
    impl NativeApp for Editor {
        fn request(&mut self, input: &Value) -> Value {
            if input["cmd"] == "sync" { json!({"tree":{"kind":"text","label":self.0.borrow().1.preedit}}) }
            else { json!({}) }
        }
        fn text_input(&self) -> bool { self.1 }
        fn native_ime(&self) -> bool { true }
        fn set_composition(&mut self, value: axia_native::ImeComposition) { self.0.borrow_mut().1 = value; }
        fn paste(&mut self, text: &str) -> Option<Value> { self.0.borrow_mut().0.push_str(text); Some(json!({})) }
        fn blur(&mut self) { self.1 = false; }
    }
    let state = Rc::new(RefCell::new((String::new(), axia_native::ImeComposition::default())));
    let mount = scene::create(scene::VIEW);
    let mut editor = Host::new(mount, Box::new(Editor(state.clone(), true)), "", None);
    editor.facts(json!({}));
    for c in b"gks" { assert_eq!(editor.ime_key(&key(*c)), Some(true)); }
    assert_eq!(state.borrow().1.preedit, "한");
    assert_eq!(state.borrow().0, "", "the editor receives no provisional text");
    assert_eq!(editor.ime_key(&enter), Some(false));
    assert_eq!(state.borrow().0, "한");
    assert!(state.borrow().1.preedit.is_empty());
    assert_eq!(editor.ime_key(&key(b'g')), Some(true));
    editor.pointer("down", mount, 1., 1., 0);
    assert!(state.borrow().1.preedit.is_empty(), "moving the editor caret discards composition");
    assert_eq!(editor.ime_key(&key(b'g')), Some(true));
    editor.window_focus(false);
    assert!(state.borrow().1.preedit.is_empty(), "editor focus loss discards composition");
    drop(editor); scene::destroy(mount);
    unsafe { crate::input_method::ime_set(c"".as_ptr()); }
}

#[test]
fn secure_native_fields_mask_unicode_and_never_copy_secrets() {
    struct Form(Rc<RefCell<String>>);
    impl NativeApp for Form {
        fn request(&mut self,input:&Value)->Value{
            match input["cmd"].as_str().unwrap_or("") {
                "sync"=>json!({"tree":{"kind":"input","value":self.0.borrow().clone(),"autoFocus":true,"secure":true,"placeholder":"Passphrase"}}),
                "query"=>{*self.0.borrow_mut()=input["key"].as_str().unwrap_or("").into();json!({})},
                _=>json!({})
            }
        }
    }
    let value=Rc::new(RefCell::new("sëcret😀".into()));
    let mount=scene::create(scene::VIEW);
    let mut host=Host::new(mount,Box::new(Form(value.clone())),"",None);
    host.facts(json!({}));
    assert!(!host.text().contains("sëcret"));assert!(host.text().contains("•••••••"));
    host.key("a","a",2);host.key("c","c",2);assert!(host.take().is_none());
    host.key("x","x",2);assert!(host.take().is_none());assert_eq!(&*value.borrow(),"sëcret😀");
    host.paste("new😀");assert_eq!(&*value.borrow(),"new😀");assert!(!host.text().contains("new"));
    host.key("Backspace","",0);assert_eq!(&*value.borrow(),"new");
    host.window_focus(false);assert!(!host.text().contains("new"));
    drop(host);scene::destroy(mount);
}

#[test]
fn session_clipboard_handles_native_fields_without_exposing_the_legacy_transport() {
    struct Form(Rc<RefCell<String>>, bool);
    impl NativeApp for Form {
        fn request(&mut self,input:&Value)->Value {
            match input["cmd"].as_str().unwrap_or("") {
                "sync" => json!({"tree":{"kind":"input","value":self.0.borrow().clone(),"autoFocus":true,"secure":self.1}}),
                "query" => { *self.0.borrow_mut()=input["key"].as_str().unwrap_or("").into(); json!({}) },
                _ => json!({}),
            }
        }
    }
    crate::clipboard::axia_native_reset();
    let value=Rc::new(RefCell::new("Olá 😀".to_owned()));
    let mount=scene::create(scene::VIEW);
    let mut host=Host::new(mount,Box::new(Form(value.clone(),false)),"",None);
    host.bind_session_clipboard();
    host.facts(json!({"focused":true}));
    let handle=super::register_host(host,None);
    super::with_host(handle,|host| { assert!(host.key("a","a",2)); assert!(host.key("c","c",2)); });
    assert_eq!(crate::clipboard::session_text(),"Olá 😀");
    assert!(super::with_host(handle,|host|host.take()).flatten().is_none());
    assert!(crate::clipboard::copy_session_text("caminho/novo"));
    super::with_host(handle,|host| { assert!(host.key("a","a",2)); assert!(host.key("v","v",2)); });
    assert_eq!(&*value.borrow(),"caminho/novo");
    assert!(super::with_host(handle,|host|host.take()).flatten().is_none());
    super::axia_view_unmount(handle); scene::destroy(mount);

    let mount=scene::create(scene::VIEW);
    let mut secure=Host::new(mount,Box::new(Form(Rc::new(RefCell::new("segredo".into())),true)),"",None);
    secure.bind_session_clipboard(); secure.facts(json!({"focused":true}));
    let handle=super::register_host(secure,None);
    super::with_host(handle,|host| { host.key("a","a",2); host.key("c","c",2); });
    assert_eq!(crate::clipboard::session_text(),"caminho/novo", "password selections are never copied");
    super::axia_view_unmount(handle); scene::destroy(mount);
    crate::clipboard::axia_native_reset();
}

#[test]
fn native_clipboard_preserves_effect_order_and_leaves_isolated_hosts_on_the_broker() {
    struct App(Rc<RefCell<Vec<String>>>);
    impl NativeApp for App {
        fn request(&mut self,input:&Value)->Value {
            if input["cmd"] == "test" { json!({"effects":[{"host":true,"kind":"paste"},{"host":true,"kind":"copy","text":"new"}]}) }
            else { json!({"same":true}) }
        }
        fn paste(&mut self,text:&str)->Option<Value> { self.0.borrow_mut().push(text.into()); Some(json!({})) }
    }
    crate::clipboard::axia_native_reset();
    crate::clipboard::copy_session_text("old");
    let seen=Rc::new(RefCell::new(Vec::new()));
    let mount=scene::create(scene::VIEW);
    let mut host=Host::new(mount,Box::new(App(seen.clone())),"",None);
    host.bind_session_clipboard(); host.facts(json!({"focused":true}));
    let handle=super::register_host(host,None);
    super::with_host(handle,|host|host.action(&json!({"action":["test"]})));
    assert_eq!(*seen.borrow(),vec!["old"]);
    assert_eq!(crate::clipboard::session_text(),"new");
    assert!(super::with_host(handle,|host|host.take()).flatten().is_none());
    super::axia_view_unmount(handle); scene::destroy(mount);

    let mount=scene::create(scene::VIEW);
    let mut isolated=Host::new(mount,Box::new(App(seen.clone())),"",None);
    isolated.facts(json!({"focused":true})); isolated.action(&json!({"action":["test"]}));
    assert_eq!(isolated.take().unwrap(),json!([{"host":true,"kind":"paste"},{"host":true,"kind":"copy","text":"new"}]));
    assert_eq!(*seen.borrow(),vec!["old"]);
    drop(isolated); scene::destroy(mount);
    crate::clipboard::axia_native_reset();
}

#[test]
fn repeated_paste_effects_are_bounded_per_dispatch() {
    struct Loop(Rc<std::cell::Cell<usize>>);
    impl NativeApp for Loop {
        fn request(&mut self,input:&Value)->Value {
            if input["cmd"] == "test" { json!({"effect":{"host":true,"kind":"paste"}}) } else { json!({"same":true}) }
        }
        fn paste(&mut self,_:&str)->Option<Value> {
            self.0.set(self.0.get()+1);
            Some(json!({"effect":{"host":true,"kind":"paste"}}))
        }
    }
    let count=Rc::new(std::cell::Cell::new(0));
    let mount=scene::create(scene::VIEW);
    let mut host=Host::new(mount,Box::new(Loop(count.clone())),"",None);
    host.bind_session_clipboard(); host.facts(json!({"focused":true}));
    let handle=super::register_host(host,None);
    super::with_host(handle,|host|host.action(&json!({"action":["test"]})));
    assert_eq!(count.get(),64);
    assert!(super::with_host(handle,|host|host.take()).flatten().is_none());
    assert_eq!(count.get(),64);
    super::axia_view_unmount(handle); scene::destroy(mount);
}

#[test]
fn byte_captions_match_sdk_rounding_decimals_and_terabytes(){
    let cases:Value=serde_json::from_str(include_str!("../../tests/fixtures/native_bytes.json")).unwrap();
    let mut i=I18n::new("",None);
    for c in cases.as_array().unwrap(){i.decimal=c["decimal"].as_str().unwrap().into();assert_eq!(i.caption(&json!({"bytes":c["n"]})),c["expected"].as_str().unwrap(),"{c}");}
}

#[test]
fn pointer_actions_carry_position_and_modifiers_and_the_extra_events_reach_the_app() {
    struct Ev(Rc<RefCell<Vec<Value>>>);
    impl NativeApp for Ev {
        fn request(&mut self, input: &Value) -> Value {
            if input["cmd"] == "sync" {
                return json!({"tree":{"kind":"view","children":[{"kind":"view","events":{
                    "onClick":["click"],"onDoubleClick":["dbl"],"onContextMenu":["ctx"],"onWheel":["wheel"],"onMouseMove":["mv"]},
                    "children":[{"kind":"text","label":"Tile"}]}]}});
            }
            self.0.borrow_mut().push(input.clone());
            json!({})
        }
        fn pixels(&self, _: &str) -> Option<(usize, usize, &[u8])> {
            None
        }
    }
    let mount = scene::create(scene::VIEW);
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut host = Host::new(mount, Box::new(Ev(log.clone())), "", None);
    host.facts(json!({}));
    let tile = node_with_text(mount, "Tile");
    let cmds = |name: &str| log.borrow().iter().filter(|v| v["cmd"] == name).cloned().collect::<Vec<_>>();
    super::axia_view_set_modifiers(2 | 1); // Ctrl and Shift held
    host.pointer("move", tile, 5., 6., 0);
    assert_eq!(cmds("mv").len(), 1, "a move reaches onMouseMove");
    host.pointer("down", tile, 5., 6., 0);
    host.pointer("up", tile, 5., 6., 0);
    let click = &cmds("click")[0];
    assert_eq!((click["ctrl"].clone(), click["shift"].clone(), click["alt"].clone()), (json!(true), json!(true), json!(false)));
    assert_eq!((click["button"].clone(), click["x"].is_number(), click["y"].is_number()), (json!(0), true, true));
    assert!(cmds("dbl").is_empty(), "one click is not a double click");
    host.pointer("down", tile, 5., 6., 0);
    host.pointer("up", tile, 5., 6., 0);
    assert_eq!(cmds("click").len(), 2);
    assert_eq!(cmds("dbl").len(), 1, "the second one soon after is");
    host.pointer("down", tile, 5., 6., 0);
    host.pointer("up", tile, 5., 6., 0);
    assert_eq!(cmds("dbl").len(), 1, "a third click starts over");
    host.pointer("down", tile, 5., 6., 2);
    host.pointer("up", tile, 5., 6., 2);
    assert_eq!(cmds("ctx").len(), 1, "a right click is onContextMenu");
    assert_eq!(cmds("ctx")[0]["button"], 2);
    host.pointer("wheel", tile, 5., 6., 1);
    let wheel = &cmds("wheel")[0];
    assert_eq!((wheel["deltaY"].clone(), wheel["notches"].clone(), wheel["ctrl"].clone()), (json!(-48.), json!(1), json!(true)));
    super::axia_view_set_modifiers(0);
    drop(host);
    scene::destroy(mount);
}

#[test]
fn a_press_reaches_the_first_listening_surface_and_stops_at_clickable_nodes() {
    struct Ev(Rc<RefCell<Vec<Value>>>);
    impl NativeApp for Ev {
        fn request(&mut self, input: &Value) -> Value {
            if input["cmd"] == "sync" {
                // a surface without onClick (a text area, a drag handle, a dialog's backdrop) with
                // plain content, a clickable child and an inner surface of its own
                return json!({"tree":{"kind":"view","children":[{"kind":"view","events":{"onMouseDown":["surface"]},"children":[
                    {"kind":"view","children":[{"kind":"text","label":"Plain"}]},
                    {"kind":"view","events":{"onClick":["click"]},"children":[{"kind":"text","label":"Button"}]},
                    {"kind":"view","events":{"onMouseDown":["card"]},"children":[{"kind":"text","label":"Card"}]}]}]}});
            }
            self.0.borrow_mut().push(input["cmd"].clone());
            json!({})
        }
    }
    let mount = scene::create(scene::VIEW);
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut host = Host::new(mount, Box::new(Ev(log.clone())), "", None);
    host.facts(json!({}));
    for (label, expected) in [("Plain", vec!["surface"]), ("Button", vec!["click"]), ("Card", vec!["card"])] {
        log.borrow_mut().clear();
        let node = node_with_text(mount, label);
        host.pointer("down", node, 1., 1., 0);
        host.pointer("up", node, 1., 1., 0);
        let seen: Vec<_> = log.borrow().iter().filter(|c| *c != "next").cloned().collect();
        assert_eq!(seen, expected.iter().map(|c| json!(c)).collect::<Vec<_>>(), "{label}");
    }
    drop(host);
    scene::destroy(mount);
}

#[test]
fn fine_wheels_and_touchpads_reach_listening_lists_and_draw_once_a_frame() {
    type Log = Rc<RefCell<Vec<Value>>>;
    struct Ev(Log, Rc<std::cell::Cell<u32>>);
    impl NativeApp for Ev {
        fn request(&mut self, input: &Value) -> Value {
            if input["cmd"] == "sync" {
                self.1.set(self.1.get() + 1);
                // a virtual list that moves itself, with a scroll box inside that has nothing to scroll
                return json!({"tree":{"kind":"view","children":[{"kind":"view","events":{"onWheel":["wheel"]},"children":[
                    {"kind":"scroll","children":[{"kind":"text","label":format!("Row {}", self.1.get())}]}]}]}});
            }
            if input["cmd"] == "wheel" {
                self.0.borrow_mut().push(input.clone());
            }
            json!({})
        }
    }
    let mount = scene::create(scene::VIEW);
    let (log, syncs) = (Log::default(), Rc::new(std::cell::Cell::new(0)));
    let mut host = Host::new(mount, Box::new(Ev(log.clone(), syncs.clone())), "", None);
    host.facts(json!({}));
    let row = node_with_text(mount, &format!("Row {}", syncs.get()));
    let before = syncs.get();
    host.gesture("scroll", "begin", row, 0., 0.);
    for _ in 0..8 {
        host.gesture("scroll", "update", row, 0., 6.);
    }
    host.gesture("scroll", "end", row, 0., 0.);
    let seen = log.borrow().clone();
    assert_eq!(seen.len(), 8, "every piece reaches the list, and the empty end does not");
    assert!(seen.iter().all(|e| e["deltaY"] == 6.0));
    assert_eq!(seen.iter().filter_map(|e| e["notches"].as_i64()).sum::<i64>(), -1, "48 pixels are one notch");
    assert_eq!(syncs.get(), before, "nothing is drawn between events of one frame");
    host.tick(1e18);
    assert_eq!(syncs.get(), before + 1);
    // the wheel of a plain mouse still answers at once
    log.borrow_mut().clear();
    let row = node_with_text(mount, &format!("Row {}", syncs.get()));
    host.pointer("wheel", row, 1., 1., -1);
    assert_eq!(log.borrow()[0]["deltaY"], 48.0);
    assert_eq!(log.borrow()[0]["notches"], -1);
    assert_eq!(syncs.get(), before + 2);
    drop(host);
    scene::destroy(mount);
}

struct SurfaceProbe {
    tree: Rc<RefCell<Value>>,
    log: Rc<RefCell<Vec<Value>>>,
}
impl NativeApp for SurfaceProbe {
    fn request(&mut self, input: &Value) -> Value {
        if input["cmd"] == "sync" { json!({"tree":*self.tree.borrow()}) }
        else { self.log.borrow_mut().push(input.clone()); json!({}) }
    }
}

#[test]
fn native_drop_tokens_follow_destinations_and_reject_stale_or_external_trash_drops() {
    let mount=scene::create(scene::VIEW);
    let tree=Rc::new(RefCell::new(json!({"kind":"view","dropAction":["dropFiles","/first"],"children":[{"kind":"text","label":"target"}]})));
    let log=Rc::new(RefCell::new(Vec::new()));
    let mut host=Host::new(mount,Box::new(SurfaceProbe{tree:tree.clone(),log:log.clone()}),"",None);
    host.facts(json!({}));
    let text=host.find_text("target");
    let token=unsafe {crate::runtime::node_file_drop(crate::runtime::node_get(text))};
    assert_ne!(token & super::DROP_TOKEN_FLAG,0);
    assert!(host.file_drop(token,&json!(["/source"]),false));
    assert_eq!(log.borrow()[0]["cmd"],"dropFiles");
    assert_eq!(log.borrow()[0]["key"],"/first");
    assert_eq!(log.borrow()[0]["internalMove"],false);
    assert_eq!(unsafe {crate::runtime::node_file_drop(crate::runtime::node_get(text))},token,"unchanged target reuses its token");
    let target = children(mount)[0];
    let original = unsafe { (*crate::runtime::node_get(target)).s.bg };
    host.file_drag_hover(token, false);
    assert_ne!(unsafe { (*crate::runtime::node_get(target)).s.bg }, original);
    host.facts(json!({"duringDrag":true}));
    assert_ne!(unsafe { (*crate::runtime::node_get(target)).s.bg }, original, "redraw retains the drop highlight");
    host.file_drag_hover(0, false);
    assert_eq!(unsafe { (*crate::runtime::node_get(target)).s.bg }, original, "leaving restores the original style");
    tree.borrow_mut()["dropAction"]=json!(["dropFiles","trash"]);
    tree.borrow_mut()["nativeMoveOnly"]=json!(true);
    host.facts(json!({"changed":true}));
    let trash=unsafe {crate::runtime::node_file_drop(crate::runtime::node_get(text))};
    assert_ne!(trash & 0x7fff_ffff,token);
    assert!(!host.file_drop(token,&json!(["/source"]),true),"navigation invalidates in-flight data");
    assert!(host.file_drop(trash & 0x7fff_ffff,&json!(["/source"]),false));
    assert_eq!(log.borrow().len(),1,"an external source cannot trigger trash");
    assert!(host.file_drop(trash & 0x7fff_ffff,&json!(["/source"]),true));
    assert_eq!(log.borrow().len(),2);
    assert_eq!(log.borrow()[1]["key"],"trash");
    assert!(host.file_drop(trash & 0x7fff_ffff,&json!([42]),true));
    assert_eq!(log.borrow().len(),2,"invalid paths do not reach the model");
    tree.borrow_mut().as_object_mut().unwrap().remove("dropAction");
    host.facts(json!({"changed":false}));
    assert_eq!(unsafe {crate::runtime::node_file_drop(crate::runtime::node_get(text))},0);
    assert!(!host.file_drop(trash & 0x7fff_ffff,&json!(["/source"]),true));
    drop(host);scene::destroy(mount);
}

#[test]
fn file_drag_shows_a_localized_destination_and_restores_the_tile() {
    let mount = scene::create(scene::VIEW);
    let layer = scene::create(scene::VIEW);
    let tree = Rc::new(RefCell::new(json!({"kind":"view","key":"entry:folder","tooltip":"Teste",
        "dropAction":["dropFiles","/home/Teste"],"children":[{"kind":"text","label":"Teste"}]})));
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mut host = Host::new(mount, Box::new(SurfaceProbe { tree, log:Default::default() }), assets.to_str().unwrap(), None);
    host.facts(json!({"lang":"pt","layers":{"tooltip":layer},"settings":{"reduceMotion":true}}));
    let node = node_with_text(mount, "Teste");
    let token = unsafe { crate::runtime::node_file_drop(crate::runtime::node_get(node)) };
    host.file_drag_hover(token, false);
    assert_ne!(node_with_text(layer, "Mover para Teste"), 0);
    host.file_drag_hover(token, true);
    assert_ne!(node_with_text(layer, "Copiar para Teste"), 0);
    host.file_drag_hover(0, false);
    assert_eq!(node_with_text(layer, "Copiar para Teste"), 0);
    drop(host); scene::destroy(layer); scene::destroy(mount);
}

#[test]
fn compositor_preview_nodes_bind_sources_and_copy_documents_only_when_the_handle_changes() {
    let mount=scene::create(scene::VIEW);
    scene::document_fixture(41,2,1,vec![0xffff0000,0xff00ff00]);
    let tree=Rc::new(RefCell::new(json!({"kind":"view","children":[{"kind":"media","key":"video","media":23},{"kind":"documentImage","key":"pdf","image":41}]})));
    let mut host=Host::new(mount,Box::new(SurfaceProbe{tree:tree.clone(),log:Default::default()}),"",None);
    host.facts(json!({}));
    let nodes=children(children(mount)[0]);
    unsafe {
        let video=crate::runtime::node_get(nodes[0]);let pdf=crate::runtime::node_get(nodes[1]);
        assert_eq!((*video).kind,scene::MEDIA);assert_eq!((*video).term,23);
        assert_eq!((*pdf).kind,scene::IMAGE);assert!(!(*pdf).img.is_null());
        // Replacing the service's fixture cannot change a node with the same handle:
        // a routine sync must not copy the pixels again.
        scene::document_fixture(41,3,1,vec![0xff0000ff;3]);
        let image=(*pdf).img;
        host.facts(json!({"again":true}));
        assert_eq!((*pdf).img,image);
        assert_eq!(scene::image_dimensions(nodes[1]),(2,1));
        scene::document_fixture(42,3,1,vec![0xff0000ff;3]);
        tree.borrow_mut()["children"][1]["image"]=json!(42);
        host.facts(json!({"newHandle":true}));
        assert_eq!(scene::image_dimensions(nodes[1]),(3,1));
        tree.borrow_mut()["children"][0]["media"]=json!(0);
        tree.borrow_mut()["children"][1]["image"]=json!(0);
        host.facts(json!({"again":false}));
        assert_eq!((*video).term,0);assert!((*pdf).img.is_null());
    }
    drop(host);scene::destroy(mount);
}

#[test]
fn terminal_nodes_show_the_session_the_app_names_and_follow_it_when_it_changes() {
    let mount=scene::create(scene::VIEW);
    let tree=Rc::new(RefCell::new(json!({"kind":"view","events":{"onWheel":["wheel"]},"children":[
        {"kind":"terminal","key":"pane-a","session":7,"style":{"flex":1}},
        {"kind":"terminal","key":"pane-b","session":9,"style":{"flex":1}}]})));
    let mut host=Host::new(mount,Box::new(SurfaceProbe{tree:tree.clone(),log:Default::default()}),"",None);
    host.facts(json!({}));
    let nodes=children(children(mount)[0]);
    assert_eq!(nodes.len(),2,"both sessions are on the scene");
    unsafe {
        let (a,b)=(crate::runtime::node_get(nodes[0]),crate::runtime::node_get(nodes[1]));
        assert_eq!(((*a).kind,(*a).term),(scene::TERM,7));
        assert_eq!(((*b).kind,(*b).term),(scene::TERM,9));
        // A routine sync keeps the same nodes and bindings: nothing is created or rebound.
        host.facts(json!({"again":true}));
        assert_eq!(children(children(mount)[0]),nodes);
        // The pane shows another session (a tab switch): the node stays, its session changes.
        tree.borrow_mut()["children"][0]["session"]=json!(12);
        host.facts(json!({"switched":true}));
        assert_eq!(children(children(mount)[0]),nodes);
        assert_eq!((*a).term,12);
        // A closed session is session 0 and a malformed id is ignored like it.
        tree.borrow_mut()["children"][0]["session"]=json!(0);
        tree.borrow_mut()["children"][1]["session"]=json!("seven");
        host.facts(json!({"closed":true}));
        assert_eq!(((*a).term,(*b).term),(0,0));
        // The same node count after the pane tree shrinks: the removed pane's node is gone.
        tree.borrow_mut()["children"].as_array_mut().unwrap().pop();
        host.facts(json!({"shrunk":true}));
        assert_eq!(children(children(mount)[0]).len(),1);
    }
    drop(host);
    assert!(children(mount).is_empty(),"the host releases every terminal node it created");
    scene::destroy(mount);
}

struct KeyProbe {
    seen: Rc<RefCell<Vec<(String, String, i32, i32, String, bool, bool)>>>,
}
impl NativeApp for KeyProbe {
    fn request(&mut self, input: &Value) -> Value {
        if input["cmd"] == "sync" { json!({"tree":{"kind":"view","children":[]}}) } else { json!({}) }
    }
    fn key_event(&mut self, key: &str, chr: &str, flags: i32, facts: &axia_native::KeyFacts) -> Option<Value> {
        self.seen.borrow_mut().push((key.into(), chr.into(), flags, facts.code, facts.base.into(), facts.repeat, facts.shift));
        (key != "ignored").then(|| json!({}))
    }
}
#[test]
fn keyboard_apps_receive_the_physical_code_the_base_key_and_the_repeat_flag() {
    let mount=scene::create(scene::VIEW);
    let seen=Rc::new(RefCell::new(Vec::new()));
    let mut host=Host::new(mount,Box::new(KeyProbe{seen:seen.clone()}),"",None);
    host.facts(json!({}));
    let facts=|code,base,repeat,shift|axia_native::KeyFacts{code,base,repeat,shift};
    assert!(host.key_event("c","c",2,&facts(46,"c",false,false)), "Ctrl+C reaches the app with its physical code");
    assert!(host.key_event("a","a",0,&facts(30,"a",true,false)), "an auto-repeat says so");
    assert!(host.key_event("Tab","",0,&facts(15,"",false,true)), "Shift arrives although the flags leave it out");
    assert!(host.key("b","b",0), "the plain path keeps working for apps that do not care");
    assert!(!host.key_event("ignored","",0,&facts(99,"",false,false)), "a key the app declines goes back to the shell");
    assert_eq!(
        *seen.borrow(),
        vec![
            ("c".to_owned(),"c".to_owned(),2,46,"c".to_owned(),false,false),
            ("a".to_owned(),"a".to_owned(),0,30,"a".to_owned(),true,false),
            ("Tab".to_owned(),String::new(),0,15,String::new(),false,true),
            ("b".to_owned(),"b".to_owned(),0,-1,String::new(),false,false),
            ("ignored".to_owned(),String::new(),0,99,String::new(),false,false),
        ]
    );
    drop(host);scene::destroy(mount);
}

#[test]
fn removing_a_focused_subtree_releases_keyboard_ownership_and_the_blink_timer() {
    for portal in [false,true] {
        let mount=scene::create(scene::VIEW);let layer=scene::create(scene::VIEW);
        let tree=Rc::new(RefCell::new(json!({"kind":"view","children":[{"kind":"view","key":"dialog","children":[{"kind":"view","layer":if portal {json!("modal")}else{Value::Null},"children":[{"kind":"input","value":"name","autoFocus":true}]}]}]})));
        let mut host=Host::new(mount,Box::new(SurfaceProbe{tree:tree.clone(),log:Default::default()}),"",None);
        host.facts(json!({"layers":{"modal":layer}}));
        assert!(host.owns_text_input());assert!(host.deadline().is_some());
        tree.borrow_mut()["children"]=json!([]);
        host.facts(json!({"closed":true,"layers":{"modal":layer}}));
        assert!(!host.owns_text_input());assert!(host.deadline().is_none());
        assert!(!host.key("x","x",0),"the vanished field cannot swallow the next key");
        drop(host);scene::destroy(mount);scene::destroy(layer);
    }
}

#[test]
fn double_click_requires_two_complete_clicks_on_the_same_destination() {
    for with_click in [false,true] {
        let mount=scene::create(scene::VIEW);let outside=scene::create(scene::VIEW);
        let mut spec=json!({"kind":"view","events":{"onDoubleClick":["open"]},"children":[{"kind":"text","label":"File"}]});
        if with_click {spec["events"]["onClick"]=json!(["select"]);}
        let tree=Rc::new(RefCell::new(spec));let log=Rc::new(RefCell::new(Vec::new()));
        let mut host=Host::new(mount,Box::new(SurfaceProbe{tree,log:log.clone()}),"",None);
        host.facts(json!({}));let file=host.find_text("File");
        let opened=||log.borrow().iter().filter(|event|event["cmd"]=="open").count();
        for _ in 0..2 {host.pointer("down",outside,0.,0.,0);host.pointer("up",file,0.,0.,0);}
        assert_eq!(opened(),0,"dragging into a file is not a double click");
        for expected in [0,1] {
            host.pointer("down",file,0.,0.,0);host.pointer("up",file,0.,0.,0);
            assert_eq!(opened(),expected);
        }
        host.pointer("down",file,0.,0.,0);host.pointer("up",file,0.,0.,0);
        host.pointer("up",file,0.,0.,0);
        assert_eq!(opened(),1,"a stray release cannot complete the next double click");
        drop(host);scene::destroy(mount);scene::destroy(outside);
    }
}

/// A search field that passes some keys to its app (a list of results moved with the arrows).
#[derive(Default)]
struct Keys {
    log: Rc<RefCell<Vec<Value>>>,
}
impl NativeApp for Keys {
    fn request(&mut self, input: &Value) -> Value {
        self.log.borrow_mut().push(input.clone());
        match input["cmd"].as_str().unwrap_or("") {
            "sync" => json!({"tree":{"kind":"view","children":[
                {"kind":"input","value":"","autoFocus":true,"keys":["ArrowDown","Enter"],"onKey":["key"]}]}}),
            _ => json!({}),
        }
    }
}

#[test]
fn a_field_passes_its_listed_keys_to_the_app_and_edits_with_the_rest() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let mount = scene::create(scene::VIEW);
    let mut host = Host::new(mount, Box::new(Keys { log: log.clone() }), "/nonexistent", None);
    host.facts(json!({"context":{"theme":{}}}));
    assert!(host.key("ArrowDown", "", 0));
    assert!(host.key("Enter", "", 1 | 16));
    let calls: Vec<Value> = log.borrow().iter().filter(|c| c["cmd"] == "key").cloned().collect();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0]["key"], "ArrowDown");
    assert_eq!(calls[0]["meta"], false);
    assert_eq!(calls[1]["key"], "Enter");
    assert_eq!((calls[1]["shift"].clone(), calls[1]["meta"].clone()), (json!(true), json!(true)));
    assert!(host.key("a", "a", 0), "a letter still edits the field");
    assert_eq!(log.borrow().iter().filter(|c| c["cmd"] == "key").count(), 2, "and is not passed on as a key");
    drop(host);
    scene::destroy(mount);
}

#[test]
fn captions_format_numbers_sizes_parts_and_uppercase_like_the_spotlight() {
    let dir = locales();
    let mut i = I18n::new(dir.0.to_str().unwrap(), None);
    i.decimal = ",".into();
    i.group = ".".into();
    assert_eq!(i.caption(&json!({"number":1234.5,"digits":2})), "1.234,5");
    assert_eq!(i.caption(&json!({"number":4,"digits":3})), "4");
    assert_eq!(i.caption(&json!({"number":-0.25,"digits":2})), "-0,25");
    assert_eq!(i.caption(&json!({"number":-0.001,"digits":2})), "0", "a negative that rounds to zero has no sign");
    assert_eq!(i.caption(&json!({"number":1234567,"digits":0})), "1.234.567");
    assert_eq!(i.caption(&json!({"size":512})), "512 B");
    assert_eq!(i.caption(&json!({"size":1536})), "1,5 KB");
    assert_eq!(i.caption(&json!({"size":3.0*1048576.})), "3 MB");
    assert_eq!(i.caption(&json!({"parts":["a",{"number":2,"digits":0}," b"]})), "a2 b");
    assert_eq!(i.caption(&json!({"upper":"ab"})), "AB");
    i.group = "".into();
    i.decimal = ".".into();
    assert_eq!(i.caption(&json!({"number":1234.5,"digits":1})), "1234.5");
}

#[test]
fn notes_native_host_edits_long_unicode_text_and_flushes_on_focus_loss() {
    let home = locales();
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mount = scene::create(scene::VIEW);
    let mut host = Host::new(mount, super::app("notes").unwrap(), assets.to_str().unwrap(), Some(home.0.to_str().unwrap()));
    host.facts(json!({"lang":"en","args":{"__nativeOwner":7,"__nativeWindow":"notes"},"context":{"theme":{"text":"#222","textDim":"#666","accent":"#06c","windowBg":"#fff","separator":"#ddd"}}}));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while host.find_text("Search notes") == 0 {
        assert!(std::time::Instant::now() < deadline, "Notes did not finish loading");
        std::thread::sleep(std::time::Duration::from_millis(1));
        host.tick(super::host::now_ms() + 1000.);
    }
    let search = host.find_text("Search notes");
    assert_ne!(search, 0);
    host.pointer("down", search, 0., 0., 0);
    host.pointer("up", search, 0., 0., 0);
    assert!(host.key("n", "", 2));
    assert!(host.owns_text_input());
    let body = "Unicode 😀 café 界\n".repeat(180);
    host.paste(&body);
    assert!(host.key("a", "", 2));
    assert!(host.key("b", "", 2));
    host.window_focus(false);
    assert!(!host.owns_text_input());
    let list = crate::notes_app::store::with(home.0.to_str().unwrap(), |s| s.list.clone());
    assert_eq!(list.len(), 1);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while crate::notes_app::store::with(home.0.to_str().unwrap(), |s| {
        s.tick(crate::clock::now()); s.saving()
    }) {
        assert!(std::time::Instant::now() < deadline, "Notes did not finish saving");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let saved = std::fs::read_to_string(home.0.join("Notes").join(&list[0].slug).join("nota.md")).unwrap();
    assert!(saved.contains(&body));
    assert!(list[0].body.starts_with("**"));
    drop(host);
    scene::destroy(mount);
}

#[path = "locale_source_tests.rs"]
mod locale_source_tests;

#[test]
fn text_held_for_a_shell_overlay_survives_it_and_takes_what_it_types() {
    // a field, and an editor that draws its own text and stops editing on blur (Notes, Editor, Mail)
    #[derive(Default)]
    struct State { value: String, editing: bool, pasted: Vec<String> }
    struct Text(Rc<RefCell<State>>);
    impl NativeApp for Text {
        fn request(&mut self, input: &Value) -> Value {
            let mut state = self.0.borrow_mut();
            match input["cmd"].as_str() {
                Some("sync") => return json!({"tree":{"kind":"view","children":[
                    {"kind":"input","value":state.value,"change":["edit"]}]}}),
                Some("edit") => state.value = input["value"].as_str().unwrap_or("").into(),
                _ => {}
            }
            json!({})
        }
        fn text_input(&self) -> bool { self.0.borrow().editing }
        fn blur(&mut self) { self.0.borrow_mut().editing = false; }
        fn paste(&mut self, text: &str) -> Option<Value> {
            let mut state = self.0.borrow_mut();
            if !state.editing { return None; }
            state.pasted.push(text.into());
            Some(json!({}))
        }
        fn pixels(&self, _: &str) -> Option<(usize, usize, &[u8])> { None }
    }
    let state = Rc::new(RefCell::new(State { value: "ab".into(), ..State::default() }));
    let mount = scene::create(scene::VIEW);
    let outside = scene::create(scene::VIEW);
    let mut host = Host::new(mount, Box::new(Text(state.clone())), "", None);
    host.facts(json!({}));
    assert!(!host.hold_text(), "nothing has the text yet");
    let click = |host: &mut Host, node: i32| {
        host.pointer("down", node, 1., 1., 0);
        host.pointer("up", node, 1., 1., 0);
    };
    let field = node_with_text(mount, "ab");
    assert_ne!(field, 0);
    click(&mut host, scene::parent(field));

    // the overlay takes the keyboard and is clicked; what it picks lands in the field
    assert!(host.hold_text());
    host.window_focus(false);
    click(&mut host, outside);
    assert!(!host.key("x", "x", 0), "the keys are the overlay's meanwhile");
    host.window_focus(true);
    assert!(host.insert_held("🔥"));
    assert_eq!(state.borrow().value, "ab🔥");
    assert!(!host.insert_held("again"), "one hold, one insertion");

    // text the field cannot take is reported, so the overlay can fall back to the clipboard
    assert!(host.hold_text());
    host.window_focus(false);
    host.window_focus(true);
    assert!(!host.insert_held(&"x".repeat(4096)));
    assert_eq!(state.borrow().value, "ab🔥");

    // the overlay gives up and the field has the focus again: typing goes on
    assert!(host.hold_text());
    host.window_focus(false);
    assert!(!host.hold_text(), "a second overlay finds no focused text and takes nothing away");
    host.window_focus(false);
    host.window_focus(true);
    host.release_text();
    assert!(host.key("c", "c", 0));
    assert_eq!(state.borrow().value, "ab🔥c");

    // the focus went elsewhere instead: the field lets go as it would have
    assert!(host.hold_text());
    host.window_focus(false);
    host.release_text();
    host.window_focus(true);
    assert!(!host.key("d", "d", 0));
    assert!(!host.insert_held("late"));
    assert_eq!(state.borrow().value, "ab🔥c");

    // an editor of the app's own keeps editing while held
    state.borrow_mut().editing = true;
    assert!(host.hold_text());
    host.window_focus(false);
    click(&mut host, outside);
    assert!(state.borrow().editing);
    host.window_focus(true);
    assert!(host.insert_held("🍕"));
    assert_eq!(state.borrow().pasted, ["🍕"]);
    // and without a hold it stops, as before
    host.window_focus(false);
    assert!(!state.borrow().editing);
}

#[test]
fn notes_host_wakes_for_another_native_view_without_waiting_for_refresh() {
    let home = locales();
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mount = scene::create(scene::VIEW);
    let mut host = Host::new(mount, super::app("notes").unwrap(), assets.to_str().unwrap(), Some(home.0.to_str().unwrap()));
    host.facts(json!({"lang":"en","args":{"__nativeOwner":7,"__nativeWindow":"notes"},"context":{"theme":{"text":"#222","textDim":"#666","accent":"#06c","windowBg":"#fff","separator":"#ddd"}}}));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while host.find_text("Search notes") == 0 {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(1));
        host.tick(super::host::now_ms() + 1000.);
    }
    assert_ne!(host.deadline(), Some(0.));
    crate::notes_app::store::with(home.0.to_str().unwrap(), |s| {
        s.create("# Revision from another window".into(), "yellow", false, crate::clock::now()).unwrap();
    });
    assert_eq!(host.deadline(), Some(0.));
    host.tick(super::host::now_ms());
    assert_ne!(host.find_text("Revision from another window"), 0);
    assert_ne!(host.deadline(), Some(0.));
    drop(host);
    scene::destroy(mount);
}

#[test]
fn an_icon_never_asks_to_be_woken_for_changes_it_will_not_consume() {
    // tick() skips icons; an app that stays invalidated (Notes, Force Quit: a change to their store
    // is only consumed by a sync) kept the compositor polling with a zero timeout.
    struct Stale;
    impl NativeApp for Stale {
        fn request(&mut self, _: &Value) -> Value { json!({"tree":{"kind":"view"}}) }
        fn invalidated(&self) -> bool { true }
        fn pixels(&self, _: &str) -> Option<(usize, usize, &[u8])> { None }
    }
    let mount = scene::create(scene::VIEW);
    let mut host = Host::new(mount, Box::new(Stale), "", None);
    host.facts(json!({"icon":32}));
    assert_eq!(host.deadline(), None);
    host.facts(json!({}));
    assert_eq!(host.deadline(), Some(0.), "a window does consume it, on its next tick");
    drop(host);
    scene::destroy(mount);
}
