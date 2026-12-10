use super::*;
use std::cell::RefCell;

#[derive(Default)]
struct Log {
    effects: RefCell<Vec<Value>>,
    settings: RefCell<Vec<Value>>,
}
struct Shared(Rc<Log>);
impl Backend for Shared {
    fn effect(&self, effect: Value) {
        self.0.effects.borrow_mut().push(effect);
    }
    fn set_settings(&self, patch: Value) {
        self.0.settings.borrow_mut().push(patch);
    }
}

fn theme() -> Rc<Value> {
    Rc::new(json!({"mode":"dark","text":"#fff","textDim":"#999","accent":"#0a84ff","windowBg":"#202020","separator":"#444444"}))
}
fn fixture(caret: Option<[f64; 3]>) -> (View, Rc<Log>, Rc<Cell<bool>>) {
    let log = Rc::new(Log::default());
    let open = Rc::new(Cell::new(true));
    let mut view = View::new(Box::new(Shared(log.clone())), (1000., 700.), caret, open.clone());
    view.set_native_appearance(theme());
    view.sync_with_preferences(&json!({"cmd":"sync","lang":"en"}), &json!({}));
    (view, log, open)
}
fn find<'a>(node: &'a Value, key: &str) -> Option<&'a Value> {
    if node["key"] == key {
        return Some(node);
    }
    node["children"].as_array()?.iter().find_map(|child| find(child, key))
}
fn sync(view: &mut View) -> Value {
    view.request(&json!({"cmd":"sync"}));
    view.tree.clone()
}
fn ask(view: &mut View, cmd: &str, key: Value) -> Value {
    view.request(&json!({"cmd":cmd,"key":key}))
}

#[test]
fn it_opens_on_the_smileys_with_nothing_recent_and_on_the_recents_when_there_are() {
    let (mut view, _, _) = fixture(None);
    let tree = sync(&mut view);
    assert_eq!(find(&tree, "heading").unwrap()["label"]["key"], "emoji.group.smileys");
    assert_eq!(find(&tree, "cell:0").unwrap()["children"][0]["label"], "😀");
    let (mut view, _, _) = fixture(None);
    view.sync_with_preferences(&json!({"cmd":"sync"}), &json!({"emojiRecent":["🐻"],"emojiTone":2}));
    let tree = sync(&mut view);
    assert_eq!(find(&tree, "heading").unwrap()["label"]["key"], "emoji.group.smileys", "the group was chosen at the start");
    let mut recents = View::new(Box::new(Shared(Rc::default())), (1000., 700.), None, Rc::new(Cell::new(true)));
    recents.set_native_appearance(theme());
    recents.sync_with_preferences(&json!({"cmd":"sync"}), &json!({"emojiRecent":["🐻"]}));
    let tree = sync(&mut recents);
    assert_eq!(find(&tree, "heading").unwrap()["label"]["key"], "emoji.group.recent");
    assert_eq!(find(&tree, "cell:0").unwrap()["children"][0]["label"], "🐻");
}

#[test]
fn the_panel_hangs_from_the_cursor_below_it_or_above_when_it_does_not_fit_and_stays_on_the_display() {
    let (mut view, _, _) = fixture(Some([100., 200., 18.]));
    let panel = find(&sync(&mut view), "panel").unwrap().clone();
    assert_eq!(panel["style"]["left"], 80.);
    assert_eq!(panel["style"]["top"], 224.);
    let (mut view, _, _) = fixture(Some([100., 600., 18.]));
    assert_eq!(find(&sync(&mut view), "panel").unwrap()["style"]["top"], 190.);
    let (mut view, _, _) = fixture(Some([990., 100., 18.]));
    assert_eq!(find(&sync(&mut view), "panel").unwrap()["style"]["left"], 1000. - WIDTH - MARGIN);
    let (mut view, _, _) = fixture(None);
    let panel = find(&sync(&mut view), "panel").unwrap().clone();
    assert_eq!(panel["style"]["left"], 500. - WIDTH / 2.);
    assert_eq!(panel["style"]["top"], 350. - HEIGHT / 2.);
}

#[test]
fn the_arrows_move_the_selection_and_tab_walks_the_groups() {
    let (mut view, _, _) = fixture(None);
    let reply = view.request(&json!({"cmd":"key","key":"ArrowRight"}));
    assert_eq!(reply["effects"][0]["target"], "cell:1");
    view.request(&json!({"cmd":"key","key":"ArrowDown"}));
    assert_eq!(view.sel, 1 + COLS);
    view.request(&json!({"cmd":"key","key":"ArrowUp"}));
    view.request(&json!({"cmd":"key","key":"ArrowLeft"}));
    view.request(&json!({"cmd":"key","key":"ArrowLeft"}));
    assert_eq!(view.sel, 0, "it stops at the first");
    view.request(&json!({"cmd":"key","key":"Tab"}));
    assert_eq!(view.app.group, "people", "from the smileys, the next");
    view.request(&json!({"cmd":"key","key":"Tab","shift":true}));
    assert_eq!(view.app.group, "smileys");
    view.request(&json!({"cmd":"key","key":"Tab","shift":true}));
    assert_eq!(view.app.group, "recent");
    view.request(&json!({"cmd":"key","key":"Tab","shift":true}));
    assert_eq!(view.app.group, "flags", "round the end");
}

#[test]
fn a_choice_is_remembered_handed_to_js_and_closes_the_panel() {
    let (mut view, log, open) = fixture(None);
    ask(&mut view, "pick", json!("😀"));
    assert!(!open.get());
    assert_eq!(*log.effects.borrow(), vec![json!({"kind":"emojiPanel","action":"pick","text":"😀"})]);
    assert_eq!(*log.settings.borrow(), vec![json!({"emojiRecent":["😀"]})]);
}

#[test]
fn only_a_cell_on_show_can_be_picked() {
    let (mut view, log, open) = fixture(None);
    ask(&mut view, "pick", json!("🐻"));
    assert!(open.get());
    assert!(log.effects.borrow().is_empty());
}

#[test]
fn enter_picks_the_selected_cell_with_the_skin_tone_and_remembers_it_without() {
    let (mut view, log, _) = fixture(None);
    ask(&mut view, "group", json!("people"));
    ask(&mut view, "tone", json!("3"));
    assert_eq!(*log.settings.borrow(), vec![json!({"emojiTone":3})]);
    assert_eq!(view.app.list()[0], "👋🏽");
    ask(&mut view, "submit", Value::Null);
    assert_eq!(log.effects.borrow()[0]["text"], "👋🏽");
    assert_eq!(log.settings.borrow()[1], json!({"emojiRecent":["👋"]}));
}

#[test]
fn a_group_or_a_search_starts_at_the_top_and_a_group_clears_the_search() {
    let (mut view, _, _) = fixture(None);
    view.request(&json!({"cmd":"key","key":"ArrowDown"}));
    ask(&mut view, "group", json!("food"));
    assert_eq!(view.sel, 0);
    view.request(&json!({"cmd":"query","key":"","value":"zzzzzz"}));
    let tree = sync(&mut view);
    assert!(find(&tree, "groups").is_none(), "the groups hide while searching");
    assert_eq!(find(&tree, "heading").unwrap()["label"]["params"]["count"], 0);
    assert!(find(&tree, "empty").is_some());
    ask(&mut view, "group", json!("food"));
    assert!(view.app.query.is_empty());
    assert!(find(&sync(&mut view), "groups").is_some());
}

#[test]
fn more_and_a_click_outside_close_without_a_choice() {
    let (mut view, log, open) = fixture(None);
    ask(&mut view, "close", Value::Null);
    assert!(!open.get());
    assert!(log.effects.borrow().is_empty());
    let (mut view, log, open) = fixture(None);
    ask(&mut view, "more", Value::Null);
    assert!(!open.get());
    assert_eq!(*log.effects.borrow(), vec![json!({"kind":"emojiPanel","action":"more"})]);
}

#[test]
fn the_pointer_changes_the_label_and_the_keys_change_the_selection() {
    let (mut view, _, _) = fixture(None);
    ask(&mut view, "hover", json!(1));
    let tree = sync(&mut view);
    assert_eq!(find(&tree, "shown").unwrap()["label"], "😃");
    assert_eq!(find(&find(&tree, "cell:0").unwrap().clone(), "cell:0").unwrap()["style"]["backgroundColor"], "#0a84ff55", "the selection stays on the first");
}

#[test]
fn settings_from_outside_replace_what_the_picker_holds() {
    let (mut view, _, _) = fixture(None);
    view.sync_with_preferences(&json!({"cmd":"sync"}), &json!({"emojiTone":4,"emojiRecent":["🐻","🍔"]}));
    assert_eq!(view.app.tone, 4);
    assert_eq!(view.app.recent, vec!["🐻", "🍔"]);
    let tree = sync(&mut view);
    assert_eq!(find(&tree, "tone:4").unwrap()["style"]["border"], "2px solid #0a84ff");
}
