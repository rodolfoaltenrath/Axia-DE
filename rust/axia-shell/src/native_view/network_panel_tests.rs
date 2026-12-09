use super::*;
use std::cell::RefCell;

/// A stand-in for `network.rs`: it hands out one panel, answers with what it was given to show, and
/// writes down what it was asked.
#[derive(Default)]
struct Fake {
    tree: RefCell<Value>,
    log: RefCell<Vec<Value>>,
}
struct Shared(Rc<Fake>);
impl Backend for Shared {
    fn request(&self, input: Value) -> Value {
        self.0.log.borrow_mut().push(input.clone());
        match input["op"].as_str() {
            Some("create") => json!({"id":7}),
            Some("poll") | Some("action") => std::mem::take(&mut *self.0.tree.borrow_mut()),
            _ => Value::Null,
        }
    }
    fn shell(&self, action: &str) {
        self.0.log.borrow_mut().push(json!({"shell":action}));
    }
}

fn theme() -> Rc<Value> {
    Rc::new(json!({"mode":"dark","text":"#fff","textDim":"#999","accent":"#0a84ff","hover":"#111","selection":"#222",
        "panelBg":"#101010","windowBorder":"#202020","dockBg":"#101010","dockBorder":"#202020","blur":24,"control":"#333"}))
}
fn panel() -> Value {
    json!({"type":"view","style":{"gap":10},"children":[
        {"type":"text","text":{"key":"network.quick.wired"},"style":{"fontSize":13}},
        {"type":"button","label":{"key":"network.quick.scan"},"action":["scan"]}]})
}
fn fixture() -> (View, Rc<Fake>, Rc<Cell<bool>>) {
    let fake = Rc::new(Fake::default());
    *fake.tree.borrow_mut() = panel();
    let open = Rc::new(Cell::new(true));
    let mut view = View::new(Box::new(Shared(fake.clone())), 1000., 960., 800., open.clone());
    view.set_native_appearance(theme());
    (view, fake, open)
}
fn tree(view: &mut View) -> Value {
    view.request(&json!({"cmd":"sync"}));
    view.tree.clone()
}
fn find<'a>(node: &'a Value, key: &str) -> Option<&'a Value> {
    if node["key"] == key {
        return Some(node);
    }
    node["children"].as_array()?.iter().find_map(|child| find(child, key))
}
fn log(fake: &Fake) -> Vec<Value> {
    fake.log.borrow().clone()
}

#[test]
fn the_view_asks_for_its_own_compact_panel_and_gives_it_back_when_it_goes() {
    let (view, fake, _) = fixture();
    assert_eq!(log(&fake)[0], json!({"op":"create","compact":true}));
    drop(view);
    assert_eq!(log(&fake).last().unwrap(), &json!({"op":"close","id":7}));
}

#[test]
fn the_panel_hangs_under_the_icon_inside_a_scrolling_glass_box() {
    let (mut view, _, _) = fixture();
    let t = tree(&mut view);
    let panel = find(&t, "panel").unwrap();
    assert_eq!(panel["style"]["width"], 320.);
    assert_eq!(panel["style"]["left"], 960. - 320., "its right edge is the icon's");
    assert_eq!(panel["style"]["backgroundColor"].is_null(), false, "the glass of the dock");
    let scroll = find(&t, "network-scroll").unwrap();
    assert_eq!(scroll["kind"], "scroll");
    assert_eq!(scroll["children"][0]["children"][0]["kind"], "text", "the panel's own tree, in native nodes");
    assert_eq!(scroll["children"][0]["children"][1]["small"], true);
}

#[test]
fn the_panel_stays_inside_the_display() {
    let fake = Rc::new(Fake::default());
    let narrow = View::new(Box::new(Shared(fake.clone())), 400., 50., 800., Rc::new(Cell::new(true)));
    let left = |view: &View| find(&view.render(&theme()), "panel").unwrap()["style"]["left"].as_f64().unwrap();
    assert_eq!(left(&narrow), 8., "an icon near the left edge");
    let wide = View::new(Box::new(Shared(fake)), 1000., 2000., 800., Rc::new(Cell::new(true)));
    assert_eq!(left(&wide), 1000. - 320. - 8., "an icon past the right edge");
}

#[test]
fn it_polls_with_the_themes_colors_and_keeps_the_tree_when_nothing_changed() {
    let (mut view, fake, _) = fixture();
    let first = tree(&mut view);
    let poll = log(&fake).into_iter().find(|r| r["op"] == "poll").unwrap();
    assert_eq!(poll["id"], 7);
    assert_eq!(poll["theme"]["accent"], "#0a84ff");
    assert!(poll["theme"].get("dockBg").is_none(), "only what network.rs reads");
    // the panel answers null while it is unchanged
    assert_eq!(view.request(&json!({"cmd":"sync"}))["same"], true);
    assert_eq!(view.tree, first);
}

#[test]
fn what_the_user_does_goes_to_the_panel_and_its_answer_is_drawn() {
    let (mut view, fake, _) = fixture();
    tree(&mut view);
    *fake.tree.borrow_mut() = json!({"type":"view","children":[{"type":"text","text":"scanning"}]});
    view.request(&json!({"cmd":"scan"}));
    let sent = log(&fake).into_iter().rev().find(|r| r["op"] == "action").unwrap();
    assert_eq!((sent["action"].clone(), sent["id"].clone()), (json!(["scan"]), json!(7)));
    let t = tree(&mut view);
    assert_eq!(find(&t, "network-scroll").unwrap()["children"][0]["children"][0]["label"], "scanning");

    view.request(&json!({"cmd":"select","key":"ap-1"}));
    assert_eq!(log(&fake).into_iter().rev().find(|r| r["op"] == "action").unwrap()["action"], json!(["select", "ap-1"]));
    view.request(&json!({"cmd":"password","key":null,"value":"s3cret"}));
    let typed = log(&fake).into_iter().rev().find(|r| r["op"] == "action").unwrap();
    assert_eq!((typed["action"].clone(), typed["value"].clone()), (json!(["password"]), json!("s3cret")));
}

#[test]
fn a_failed_answer_leaves_what_was_drawn() {
    let (mut view, fake, _) = fixture();
    let before = tree(&mut view);
    *fake.tree.borrow_mut() = json!({"error":"unavailable"});
    assert_eq!(view.request(&json!({"cmd":"sync"}))["same"], true);
    assert_eq!(view.tree, before);
}

#[test]
fn closing_and_going_to_settings_close_the_panel() {
    let (mut view, fake, open) = fixture();
    view.request(&json!({"cmd":"keep"}));
    assert!(open.get(), "a click inside the panel keeps it");
    view.request(&json!({"cmd":"close"}));
    assert!(!open.get());
    open.set(true);
    view.request(&json!({"cmd":"settings"}));
    assert!(!open.get());
    assert!(log(&fake).contains(&json!({"shell":"settings"})));
}
