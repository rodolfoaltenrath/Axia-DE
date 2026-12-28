use super::*;
use std::cell::RefCell;

/// A stand-in for `tray.rs`: it hands out one panel, answers with what it was given to show, and
/// writes down what it was asked.
#[derive(Default)]
struct Fake {
    answer: RefCell<Value>,
    log: RefCell<Vec<Value>>,
}
struct Shared(Rc<Fake>);
impl Backend for Shared {
    fn request(&self, input: Value) -> Value {
        self.0.log.borrow_mut().push(input.clone());
        match input["op"].as_str() {
            Some("create") => json!({"id":9}),
            Some("poll") | Some("action") => std::mem::take(&mut *self.0.answer.borrow_mut()),
            _ => Value::Null,
        }
    }
}

fn theme() -> Rc<Value> {
    Rc::new(json!({"mode":"dark","text":"#fff","textDim":"#999","accent":"#0a84ff","hover":"#111","panelBg":"#101010",
        "windowBorder":"#202020","dockBg":"#101010","dockBorder":"#202020","blur":24,"control":"#333"}))
}
fn answer() -> Value {
    json!({"button":null,"open":true,"context":false,"panel":{"type":"view","style":{"position":"absolute","right":0,"top":28,"width":184,"padding":8,
        "backgroundColor":"#808080","backdropFilter":"blur(24px)","border":"1px solid #555"},"children":[
        {"type":"scroll","style":{"height":40,"flex":0},"children":[
            {"type":"fileTile","tooltip":"Discord","events":{"onClick":["activate","d"],"onContextMenu":["menu","d"]},"children":[]}]}]}})
}
fn fixture() -> (View, Rc<Fake>, Rc<Cell<bool>>) {
    let fake = Rc::new(Fake::default());
    *fake.answer.borrow_mut() = answer();
    let open = Rc::new(Cell::new(true));
    let mut view = View::new(Box::new(Shared(fake.clone())), 1000., 960., (0., 28.), open.clone());
    view.set_native_appearance(theme());
    (view, fake, open)
}
fn tree(view: &mut View) -> Value {
    view.request(&json!({"cmd":"sync"}));
    view.tree.clone()
}
fn log(fake: &Fake) -> Vec<Value> {
    fake.log.borrow().clone()
}
fn last_action(fake: &Fake) -> Value {
    log(fake).into_iter().rev().find(|r| r["op"] == "action").unwrap()
}

#[test]
fn the_view_opens_its_own_panel_and_gives_it_back_when_it_goes() {
    let (view, fake, _) = fixture();
    assert_eq!(log(&fake)[0], json!({"op":"create"}));
    assert_eq!(last_action(&fake)["action"], json!(["toggle"]), "a panel of the service starts closed");
    drop(view);
    assert_eq!(log(&fake).last().unwrap(), &json!({"op":"close","id":9}));
}

#[test]
fn the_panel_hangs_under_the_button_in_the_glass_of_the_others() {
    let (mut view, _, _) = fixture();
    let t = tree(&mut view);
    assert_eq!(t["events"]["onMouseDown"], json!(["close"]), "a click away closes it");
    let panel = &t["children"][0];
    assert_eq!(panel["key"], "panel");
    assert_eq!(panel["events"]["onMouseDown"], json!(["keep"]));
    assert_eq!(panel["style"]["left"], 960. - 184., "its right edge is the button's");
    assert_eq!(panel["style"]["top"], 4);
    assert!(panel["style"].get("right").is_none(), "it is placed from the left now");
    assert_ne!(panel["style"]["backgroundColor"], "#808080", "the dock's glass, not the tray's own");
    let tile = &panel["children"][0]["children"][0];
    assert_eq!((tile["kind"].clone(), tile["tooltip"].clone()), (json!("view"), json!("Discord")));
}

#[test]
fn the_panel_stays_inside_the_display() {
    let fake = Rc::new(Fake::default());
    *fake.answer.borrow_mut() = answer();
    let mut near = View::new(Box::new(Shared(fake)), 400., 60., (0., 28.), Rc::new(Cell::new(true)));
    near.set_native_appearance(theme());
    assert_eq!(tree(&mut near)["children"][0]["style"]["left"], 8.);
}

#[test]
fn it_polls_with_the_themes_colors_and_keeps_the_panel_when_nothing_changed() {
    let (mut view, fake, _) = fixture();
    let first = tree(&mut view);
    let poll = log(&fake).into_iter().find(|r| r["op"] == "poll").unwrap();
    assert_eq!((poll["id"].clone(), poll["theme"]["panelBg"].clone()), (json!(9), json!("#101010")));
    assert!(poll["theme"].get("dockBg").is_none(), "only what tray.rs reads");
    assert_eq!(view.request(&json!({"cmd":"sync"}))["same"], true);
    assert_eq!(view.tree, first);
}

#[test]
fn an_icon_is_activated_where_it_was_clicked_on_the_screen() {
    let (mut view, fake, _) = fixture();
    tree(&mut view);
    view.request(&json!({"cmd":"activate","key":"d","x":900,"y":12}));
    let sent = last_action(&fake);
    assert_eq!((sent["action"].clone(), sent["id"].clone()), (json!(["activate", "d"]), json!(9)));
    assert_eq!((sent["screenX"].clone(), sent["screenY"].clone()), (json!(900.), json!(40.)), "the view starts under the bar");
    view.request(&json!({"cmd":"menu","key":"d","x":10,"y":20}));
    assert_eq!(last_action(&fake)["action"], json!(["menu", "d"]));
}

#[test]
fn a_menu_row_names_its_item_and_its_id() {
    let (mut view, fake, _) = fixture();
    tree(&mut view);
    view.request(&json!({"cmd":"menuEvent","key":"d","rest":[7]}));
    assert_eq!(last_action(&fake)["action"], json!(["menuEvent", "d", 7]));
    view.request(&json!({"cmd":"closeContext"}));
    assert_eq!(last_action(&fake)["action"], json!(["closeContext"]));
}

#[test]
fn closing_dismisses_the_panel_and_a_tray_without_icons_closes_the_view() {
    let (mut view, fake, open) = fixture();
    view.request(&json!({"cmd":"keep"}));
    assert!(open.get(), "a click inside the panel keeps it");
    view.request(&json!({"cmd":"close"}));
    assert_eq!(last_action(&fake)["action"], json!(["dismiss"]));
    assert!(!open.get());
    open.set(true);
    *fake.answer.borrow_mut() = json!({"button":null,"panel":null,"open":false,"context":false});
    view.request(&json!({"cmd":"sync"}));
    assert!(!open.get(), "the last application left");
}

/// The whole path in a real host: a right click on an icon asks for its menu, which shows in the popover
/// layer; a row of it names the item and the id the application gave it; a name shows beside an icon.
#[test]
fn a_right_click_shows_the_applications_menu_and_a_row_names_its_item_and_id() {
    use crate::runtime::native as scene;
    use super::super::{host::Host, tests::node_with_text};
    struct Scripted(Rc<RefCell<Vec<Value>>>);
    impl Backend for Scripted {
        fn request(&self, input: Value) -> Value {
            self.0.borrow_mut().push(input.clone());
            let tile = json!({"type":"fileTile","tooltip":"Discord","style":{"width":40,"height":40},
                "events":{"onClick":["activate","d"],"onContextMenu":["menu","d"]},"children":[{"type":"text","text":"Tile A"}]});
            let menu = json!({"type":"contextMenu","absolute":true,"x":20,"y":50,"items":[{"label":"Quit app","action":["menuEvent","d",7]}]});
            let showing = input["action"][0] == "menu" || input["op"] == "poll" && self.0.borrow().iter().any(|r| r["action"][0] == "menu")
                && !self.0.borrow().iter().any(|r| r["action"][0] == "menuEvent");
            match input["op"].as_str() {
                Some("create") => json!({"id":9}),
                Some("poll") | Some("action") => json!({"open":true,"panel":{"type":"view","style":{"width":184},"children":
                    std::iter::once(tile).chain(showing.then_some(menu)).collect::<Vec<_>>()}}),
                _ => Value::Null,
            }
        }
    }
    let log = Rc::new(RefCell::new(Vec::new()));
    let (mount, popover, tooltip) = (scene::create(scene::VIEW), scene::create(scene::VIEW), scene::create(scene::VIEW));
    let view = View::new(Box::new(Scripted(log.clone())), 1000., 960., (0., 28.), Rc::new(Cell::new(true)));
    let mut host = Host::new(mount, Box::new(view), "", None);
    host.facts(json!({"layers":{"popover":popover,"tooltip":tooltip}}));
    let tile = node_with_text(mount, "Tile A");
    assert_ne!(tile, 0, "the icon is drawn");
    assert_eq!(node_with_text(popover, "Quit app"), 0, "no menu yet");
    host.pointer("down", tile, 850., 106., 2);
    host.pointer("up", tile, 850., 106., 2);
    let sent = |name: &str| log.borrow().iter().filter(|r| r["action"][0] == name).cloned().collect::<Vec<_>>();
    assert_eq!(sent("menu").len(), 1, "a right click asks for the menu");
    assert_eq!(sent("menu")[0]["screenX"], 850., "the screen coordinate reaches the tray service");
    assert_eq!(sent("menu")[0]["screenY"], 134.);
    let quit = node_with_text(popover, "Quit app");
    assert_ne!(quit, 0, "the menu is drawn in the popover layer");
    let row = scene::parent(quit);
    host.pointer("move", row, 1., 1., 0);
    host.pointer("down", row, 1., 1., 0);
    host.pointer("up", row, 1., 1., 0);
    assert_eq!(sent("menuEvent")[0]["action"], json!(["menuEvent", "d", 7]), "the id after the item survives the host");
    drop(host);
    for node in [mount, popover, tooltip] {
        scene::destroy(node);
    }
}
