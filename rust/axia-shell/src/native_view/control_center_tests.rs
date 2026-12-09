use super::*;
use std::cell::RefCell;

#[derive(Default)]
struct Fake {
    settings: RefCell<Value>,
    sound: RefCell<Value>,
    brightness: RefCell<Value>,
    playing: RefCell<Value>,
    log: RefCell<Vec<String>>,
}
struct Shared(Rc<Fake>);
impl Sources for Shared {
    fn settings(&self) -> Value {
        self.0.settings.borrow().clone()
    }
    fn set_settings(&self, patch: Value) {
        self.0.log.borrow_mut().push(format!("settings {patch}"));
    }
    fn sound(&self) -> Value {
        self.0.sound.borrow().clone()
    }
    fn set_level(&self, index: u64, level: f64) {
        self.0.log.borrow_mut().push(format!("level {index} {level:.3}"));
    }
    fn set_mute(&self, index: u64, mute: bool) {
        self.0.log.borrow_mut().push(format!("mute {index} {mute}"));
    }
    fn brightness(&self) -> Value {
        self.0.brightness.borrow().clone()
    }
    fn set_brightness(&self, name: &str, percent: u32) {
        self.0.log.borrow_mut().push(format!("brightness {name} {percent}"));
    }
    fn now_playing(&self) -> Value {
        self.0.playing.borrow().clone()
    }
    fn shell(&self, action: &str) {
        self.0.log.borrow_mut().push(format!("shell {action}"));
    }
}

fn theme() -> Rc<Value> {
    Rc::new(json!({"mode":"dark","effects":true,"text":"#fff","textDim":"#999","control":"#333","accent":"#0a84ff","hover":"#111",
        "separator":"#222","dockBg":"#101010","dockBorder":"#202020","blur":24,}))
}
fn fixture() -> (View, Rc<Fake>, Rc<Cell<bool>>) {
    let fake = Rc::new(Fake::default());
    *fake.settings.borrow_mut() = json!({"mode":"dark","effects":true,"accent":"azul"});
    *fake.sound.borrow_mut() = json!({"index":7,"level":0.5,"mute":false,"description":"Speakers"});
    *fake.brightness.borrow_mut() = json!({"devices":[{"name":"intel","percent":40}],"busy":false,"error":""});
    let open = Rc::new(Cell::new(true));
    let mut view = View::new(Box::new(Shared(fake.clone())), 1000., 800., open.clone());
    view.set_native_appearance(theme());
    (view, fake, open)
}
/// The tree after a sync (the last one when nothing changed).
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
fn log(fake: &Fake) -> Vec<String> {
    fake.log.borrow().clone()
}

#[test]
fn the_panel_shows_every_tile_it_has_a_source_for() {
    let (mut view, fake, _) = fixture();
    let t = tree(&mut view);
    for key in ["dark", "effects", "brightness", "sound", "accent", "actions"] {
        assert!(find(&t, key).is_some(), "{key}");
    }
    assert!(find(&t, "playing").is_none(), "nothing is playing");
    *fake.sound.borrow_mut() = Value::Null;
    *fake.playing.borrow_mut() = json!({"title":"Song","artist":"Band","playing":true,"pos":30000.,"duration":60000.});
    let t = tree(&mut view);
    assert!(find(&t, "sound").is_none(), "no output, no volume tile");
    let playing = find(&t, "playing").unwrap();
    assert_eq!(find(playing, "toggle").unwrap()["children"][0]["label"], "⏸");
    assert_eq!(find(playing, "playing-bar").unwrap()["children"][0]["style"]["width"], "50%");
    assert_eq!(find(playing, "cover").unwrap()["children"][0]["label"], "♪", "no cover art: a note");
}

#[test]
fn a_cover_is_drawn_when_the_player_has_one() {
    let (mut view, fake, _) = fixture();
    *fake.playing.borrow_mut() = json!({"title":"","cover":"/tmp/c.png","playing":false});
    let t = tree(&mut view);
    let cover = &find(&t, "cover").unwrap()["children"][0];
    assert_eq!((cover["kind"].clone(), cover["src"].clone()), (json!("image"), json!("/tmp/c.png")));
    assert_eq!(find(&t, "playing-text").unwrap()["children"][0]["label"]["key"], "media.nowPlaying.unknown");
    assert_eq!(find(&t, "toggle").unwrap()["children"][0]["label"], "▶");
}

#[test]
fn the_switches_and_the_accent_write_the_settings() {
    let (mut view, fake, open) = fixture();
    view.request(&json!({"cmd":"switch","key":"dark"}));
    view.request(&json!({"cmd":"switch","key":"effects"}));
    view.request(&json!({"cmd":"accent","key":"rosa"}));
    assert_eq!(log(&fake), [r#"settings {"mode":"light"}"#, r#"settings {"effects":false}"#, r#"settings {"accent":"rosa"}"#]);
    assert!(open.get(), "changing a setting keeps the panel open");
    let t = tree(&mut view);
    assert!(find(&t, "accent:rosa").is_some() && find(&t, "accent:azul").is_some());
}

#[test]
fn the_selected_accent_has_a_ring_and_the_others_none() {
    let (mut view, _, _) = fixture();
    let t = tree(&mut view);
    assert_eq!(find(&t, "accent:azul").unwrap()["style"]["border"], "2px solid #fff");
    assert_eq!(find(&t, "accent:rosa").unwrap()["style"]["border"], "0 solid transparent");
    for (name, color) in shell_theme::ACCENTS {
        assert_eq!(find(&t, &format!("accent:{name}")).unwrap()["style"]["backgroundColor"], color, "every accent of the palette has a swatch");
    }
}

#[test]
fn dragging_the_volume_follows_the_pointer_across_the_track() {
    let (mut view, fake, _) = fixture();
    // width 1000: the panel's left is 670, its tracks start at 670 + 12 + 12 + 26 + 8 = 728 and are 196 wide
    let down = view.request(&json!({"cmd":"volume","key":7,"x":728.+98.}));
    assert_eq!(down["capture"], true);
    assert_eq!(view.request(&json!({"cmd":"pointerMove","x":2000.}))["capture"], true);
    view.request(&json!({"cmd":"pointerMove","x":0.}));
    assert_eq!(log(&fake), ["level 7 0.500", "level 7 1.000", "level 7 0.000"], "clamped to the track");
    assert_eq!(view.request(&json!({"cmd":"dragEnd"}))["capture"], false);
    view.request(&json!({"cmd":"pointerMove","x":800.}));
    assert_eq!(log(&fake).len(), 3, "after the button is released nothing follows");
}

#[test]
fn dragging_the_brightness_shows_the_draft_until_the_hardware_answers() {
    let (mut view, fake, _) = fixture();
    view.request(&json!({"cmd":"brightness","key":"intel","x":728.+98.}));
    assert_eq!(log(&fake), ["brightness intel 51"]);
    let t = tree(&mut view);
    assert_eq!(find(&t, "brightness-row").unwrap()["children"][2]["label"], "51 %", "the draft, not the 40 the device still reports");
    view.request(&json!({"cmd":"dragEnd"}));
    *fake.brightness.borrow_mut() = json!({"devices":[{"name":"intel","percent":51}],"busy":false,"error":""});
    let t = tree(&mut view);
    assert_eq!(find(&t, "brightness-row").unwrap()["children"][2]["label"], "51 %");
}

#[test]
fn without_a_backlight_the_slider_is_replaced_by_a_notice_and_a_failure_is_reported() {
    let (mut view, fake, _) = fixture();
    *fake.brightness.borrow_mut() = json!({"devices":[],"busy":false,"error":""});
    let t = tree(&mut view);
    assert_eq!(find(&t, "brightness-none").unwrap()["children"][1]["label"]["key"], "shell.cc.brightnessUnavailable");
    *fake.brightness.borrow_mut() = json!({"devices":[{"name":"intel","percent":40}],"busy":false,"error":"x"});
    let t = tree(&mut view);
    assert!(find(&t, "brightness-body").unwrap()["children"].as_array().unwrap().iter().any(|n| n["label"]["key"] == "shell.cc.brightnessFailed"));
}

#[test]
fn the_speaker_mutes_and_unmutes() {
    let (mut view, fake, _) = fixture();
    view.request(&json!({"cmd":"mute","key":7}));
    fake.sound.borrow_mut()["mute"] = json!(true);
    view.request(&json!({"cmd":"mute","key":7}));
    assert_eq!(log(&fake), ["mute 7 true", "mute 7 false"]);
    let t = tree(&mut view);
    assert_eq!(find(&t, "volume-icon").unwrap()["children"][0]["label"], "🔇");
    assert_eq!(find(&t, "volume-row").unwrap()["children"][2]["label"], "—");
}

#[test]
fn media_keys_go_to_the_shell_and_settings_and_logout_close_the_panel() {
    let (mut view, fake, open) = fixture();
    for cmd in ["prev", "toggle", "next"] {
        view.request(&json!({"cmd":cmd}));
    }
    assert!(open.get());
    view.request(&json!({"cmd":"settings"}));
    assert!(!open.get());
    open.set(true);
    view.request(&json!({"cmd":"logout"}));
    assert_eq!(log(&fake), ["shell prev", "shell toggle", "shell next", "shell settings", "shell logout"]);
    assert!(!open.get());
}

#[test]
fn a_click_outside_the_panel_closes_it_and_a_click_on_it_does_not() {
    let (mut view, _, open) = fixture();
    let t = tree(&mut view);
    assert_eq!(t["events"]["onMouseDown"][0], "close");
    assert_eq!(find(&t, "panel").unwrap()["events"]["onMouseDown"][0], "keep", "the panel keeps the click to itself");
    view.request(&json!({"cmd":"keep"}));
    assert!(open.get());
    view.request(&json!({"cmd":"close"}));
    assert!(!open.get());
}

#[test]
fn an_unchanged_panel_replies_same_and_the_panel_hugs_the_top_right() {
    let (mut view, _, _) = fixture();
    let t = tree(&mut view);
    assert_eq!(view.request(&json!({"cmd":"sync"})), json!({"same":true}));
    assert_eq!((t["style"]["alignItems"].clone(), t["style"]["paddingRight"].clone()), (json!("flex-end"), json!(10.)));
    assert_eq!(find(&t, "panel").unwrap()["style"]["width"], 320.);
    assert_eq!(find(&t, "panel").unwrap()["style"]["maxHeight"], 690., "the area is tall enough");
    let (mut small, _, _) = fixture();
    small.max_height = 400.;
    assert_eq!(find(&tree(&mut small), "panel").unwrap()["style"]["maxHeight"], 376.);
    assert_eq!(view.refresh_ms(), Some(250.));
}
