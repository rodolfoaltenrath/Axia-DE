use super::*;

fn theme() -> Rc<Value> {
    Rc::new(json!({"windowBg":"#202020","separator":"#303030","accent":"#0a84ff","text":"#eeeeee"}))
}
fn icon() -> Value {
    json!({"kind":"app","id":"notes","name":"Notes"})
}
fn args() -> Value {
    json!({
        "windows":[
            {"id":"a","title":"Alpha","icon":icon(),"x":100,"y":200,"w":300,"h":200,"ly":172,"lh":24,"maximized":false},
            {"id":"b","title":"Beta","icon":icon(),"x":500,"y":200,"w":300,"h":200,"ly":172,"lh":24,"maximized":true}],
        "strip":{"cards":[
            {"id":1,"x":10,"y":10,"w":160,"h":90,"name":"Desktop 1","active":true,"windows":[{"x":10,"y":10,"w":40,"h":30,"icon":icon()}]},
            {"id":2,"x":190,"y":10,"w":160,"h":90,"name":"Desktop 2","active":false,"windows":[]}],
            "add":{"x":370,"y":10,"w":50,"h":90},"canRemove":true,"wallpaper":"wall.png"},
        "focus":null})
}
fn view() -> Overview {
    let mut view = Overview::default();
    view.set_native_appearance(theme());
    view.request(&json!({"cmd":"sync","args":args()}));
    view
}
fn find<'a>(tree: &'a Value, key: &str) -> Option<&'a Value> {
    if tree["key"] == key {
        return Some(tree);
    }
    tree["children"].as_array()?.iter().find_map(|c| find(c, key))
}
fn effects(reply: &Value) -> Vec<Value> {
    reply["effects"].as_array().cloned().unwrap_or_default()
}
fn pointer(x: f64, y: f64) -> Value {
    json!({"x":x,"y":y})
}

#[test]
fn resident_requires_complete_native_window_and_thumbnail_facts() {
    let mut state = json!({"nativePlaces":true,"nativeChrome":[{"title":"A","icon":{"kind":"letter","name":"A"}}],
        "strip":{"cards":[{"windows":[{"icon":{"kind":"letter","name":"A"}}]}]}});
    assert!(resident_ready(&state));
    state["nativeChrome"][0]["icon"] = Value::Null;
    assert!(!resident_ready(&state));
    state["nativeChrome"][0]["icon"] = json!({"kind":"letter"});
    state["strip"]["cards"][0]["windows"][0]["icon"] = Value::Null;
    assert!(!resident_ready(&state));
    state["strip"] = Value::Null;
    state["nativePlaces"] = json!(false);
    assert!(!resident_ready(&state));
    state["assistToken"] = json!(42);
    assert!(resident_ready(&state));
}

#[test]
fn session_view_uses_a_weak_owner() {
    let session = crate::winmodel::Session::default();
    let weak = session.downgrade();
    let view = Overview::with_session(session.clone());
    drop(session);
    assert!(weak.upgrade().is_none());
    assert!(view.session_args(&json!({})).is_none());
}
fn call(view: &mut Overview, cmd: &str, key: Value, at: Value) -> Value {
    let mut input = json!({"cmd":cmd,"key":key});
    for (k, v) in at.as_object().into_iter().flatten() {
        input[k] = v.clone();
    }
    view.request(&input)
}

#[test]
fn the_strip_draws_a_card_per_desktop_and_marks_the_active_one() {
    let view = view();
    let one = find(&view.tree, "card:1").unwrap();
    let two = find(&view.tree, "card:2").unwrap();
    assert_eq!(one["style"]["left"], 10);
    assert_eq!(find(one, "thumb").unwrap()["style"]["border"], "2px solid #ffffff");
    assert_eq!(find(two, "thumb").unwrap()["style"]["border"], "2px solid rgba(255,255,255,0.25)");
    assert_eq!(find(one, "name").unwrap()["style"]["fontWeight"], 600);
    assert!(find(one, "wallpaper").is_some());
    assert!(find(one, "mini:0").is_some());
    assert!(find(&view.tree, "add").is_some());
}

#[test]
fn a_window_has_a_title_a_hit_area_and_square_corners_only_when_maximized() {
    let view = view();
    assert_eq!(find(&view.tree, "label:a").unwrap()["children"][1]["label"], "Alpha");
    assert_eq!(find(&view.tree, "cover:a").unwrap()["style"]["borderRadius"], 8);
    assert_eq!(find(&view.tree, "cover:b").unwrap()["style"]["borderRadius"], 0);
    assert_eq!(find(&view.tree, "cover:a").unwrap()["events"]["onMouseDown"], json!(["press", "a"]));
}

#[test]
fn the_pointer_outlines_a_window() {
    let mut view = view();
    assert!(effects(&call(&mut view, "hover", json!("a"), json!({}))).is_empty());
    view.request(&json!({"cmd":"sync"}));
    assert_eq!(find(&view.tree, "outline").unwrap()["style"]["left"], 100);
    call(&mut view, "hover", Value::Null, json!({}));
    view.request(&json!({"cmd":"sync"}));
    assert!(find(&view.tree, "outline").is_none());
}

#[test]
fn the_keys_move_the_outline_and_take_it_back_from_the_pointer() {
    let mut view = view();
    call(&mut view, "hover", json!("a"), json!({}));
    // from the window under the pointer, the next one
    assert_eq!(view.key("ArrowRight", "", 0), Some(json!({})));
    view.request(&json!({"cmd":"sync"}));
    assert_eq!(find(&view.tree, "outline").unwrap()["style"]["left"], 500);
    // and back, round the ends
    view.key("ArrowLeft", "", 0);
    view.key("ArrowLeft", "", 0);
    view.request(&json!({"cmd":"sync"}));
    assert_eq!(find(&view.tree, "outline").unwrap()["style"]["left"], 500);
    view.key("Tab", "", 0);
    view.request(&json!({"cmd":"sync"}));
    assert_eq!(find(&view.tree, "outline").unwrap()["style"]["left"], 100);
    // the pointer takes it back
    call(&mut view, "hover", Value::Null, json!({}));
    view.request(&json!({"cmd":"sync"}));
    assert!(find(&view.tree, "outline").is_none());
}

#[test]
fn enter_picks_the_outlined_window_and_escape_closes() {
    let mut view = view();
    assert_eq!(view.key("Enter", "", 0), None, "nothing is outlined");
    view.key("ArrowRight", "", 0);
    let reply = view.key("Enter", "", 0).unwrap();
    assert_eq!(effects(&reply), vec![json!({"kind":"overview","op":"pick","id":"b"})]);
    let reply = view.key("Escape", "", 0).unwrap();
    assert_eq!(effects(&reply), vec![json!({"kind":"overview","op":"backdrop"})]);
    assert_eq!(view.key("ArrowRight", "", 2), None, "Ctrl is the shell's");
    assert_eq!(view.key("a", "a", 0), None);
}

#[test]
fn a_press_that_does_not_travel_picks_the_window() {
    let mut view = view();
    let reply = call(&mut view, "press", json!("a"), pointer(150., 250.));
    assert_eq!(reply["capture"], true);
    assert_eq!(call(&mut view, "pointerMove", Value::Null, pointer(152., 251.))["capture"], true);
    assert!(view.drag.is_none(), "a few pixels are not a drag");
    let reply = call(&mut view, "dragEnd", Value::Null, pointer(152., 251.));
    assert_eq!(reply["capture"], false);
    assert_eq!(effects(&reply), vec![json!({"kind":"overview","op":"pick","id":"a"})]);
}

#[test]
fn a_dragged_window_shows_its_ghost_and_drops_on_the_desktop_under_the_pointer() {
    let mut view = view();
    call(&mut view, "press", json!("a"), pointer(150., 250.));
    call(&mut view, "pointerMove", Value::Null, pointer(200., 60.));
    view.request(&json!({"cmd":"sync"}));
    let ghost = find(&view.tree, "ghost").unwrap();
    assert_eq!(ghost["style"]["left"], 210.);
    assert_eq!(find(&view.tree, "card:2").and_then(|c| find(c, "thumb")).unwrap()["style"]["border"], "2px solid #0a84ff", "the card under it lights up");
    let reply = call(&mut view, "dragEnd", Value::Null, pointer(200., 60.));
    assert_eq!(effects(&reply), vec![json!({"kind":"overview","op":"drop","id":"a","over":2})]);
    view.request(&json!({"cmd":"sync"}));
    assert!(find(&view.tree, "ghost").is_none());
}

#[test]
fn dropping_on_the_add_button_or_on_nothing() {
    let mut view = view();
    call(&mut view, "press", json!("a"), pointer(150., 250.));
    call(&mut view, "pointerMove", Value::Null, pointer(390., 50.));
    assert_eq!(effects(&call(&mut view, "dragEnd", Value::Null, pointer(390., 50.))), vec![json!({"kind":"overview","op":"drop","id":"a","over":"add"})]);
    call(&mut view, "press", json!("a"), pointer(150., 250.));
    call(&mut view, "pointerMove", Value::Null, pointer(600., 600.));
    assert_eq!(effects(&call(&mut view, "dragEnd", Value::Null, pointer(600., 600.))), vec![json!({"kind":"overview","op":"drop","id":"a","over":null})]);
}

#[test]
fn the_cards_the_button_and_the_backdrop_report_their_clicks() {
    let mut view = view();
    assert_eq!(effects(&call(&mut view, "card", json!(2), json!({}))), vec![json!({"kind":"overview","op":"card","id":2})]);
    assert_eq!(effects(&call(&mut view, "remove", json!(2), json!({}))), vec![json!({"kind":"overview","op":"remove","id":2})]);
    assert_eq!(effects(&call(&mut view, "add", Value::Null, json!({})))[0]["op"], "add");
    assert_eq!(effects(&call(&mut view, "backdrop", Value::Null, json!({})))[0]["op"], "backdrop");
}

#[test]
fn only_the_card_under_the_pointer_shows_its_remove_button_and_only_with_more_than_one_desktop() {
    let mut view = view();
    assert!(find(&view.tree, "remove").is_none());
    call(&mut view, "cardHover", json!(1), json!({}));
    view.request(&json!({"cmd":"sync"}));
    assert!(find(find(&view.tree, "card:1").unwrap(), "remove").is_some());
    assert!(find(find(&view.tree, "card:2").unwrap(), "remove").is_none());
    let mut alone = args();
    alone["strip"]["canRemove"] = json!(false);
    view.request(&json!({"cmd":"sync","args":alone}));
    assert!(find(&view.tree, "remove").is_none());
}

#[test]
fn without_a_strip_only_the_windows_are_drawn() {
    let mut view = Overview::default();
    view.set_native_appearance(theme());
    let mut only = args();
    only["strip"] = Value::Null;
    view.request(&json!({"cmd":"sync","args":only}));
    assert!(find(&view.tree, "card:1").is_none());
    assert!(find(&view.tree, "add").is_none());
    assert!(find(&view.tree, "cover:a").is_some());
}

#[test]
fn a_lit_window_title_row_has_a_close_button_that_asks_to_close_the_window() {
    let mut view = view();
    assert!(find(find(&view.tree, "label:a").unwrap(), "close").is_none());
    call(&mut view, "hover", json!("a"), json!({}));
    view.request(&json!({"cmd":"sync"}));
    let button = find(find(&view.tree, "label:a").unwrap(), "close").unwrap();
    assert_eq!(button["events"]["onClick"], json!(["close", "a"]));
    assert_eq!(effects(&call(&mut view, "close", json!("a"), json!({}))), vec![json!({"kind":"overview","op":"close","id":"a"})]);
}

#[test]
fn session_view_builds_chrome_from_current_native_projection() {
    super::super::services::displays::update(&json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true}]})).unwrap();
    let mut session = crate::winmodel::Session::default();
    for app in ["a","b"] { session.call("open",&[json!({}),json!({"app":app,"frame":{"x":40,"y":50,"w":300,"h":200}})]).unwrap(); }
    let metadata = json!({"registry":[{"id":"a","name":"Alpha"},{"id":"b","name":"Beta"}],"catalog":[]});
    session.catalog_store().set(metadata.clone());
    let facts = json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true,"work":{"x":0,"y":28,"w":1000,"h":600}}],"apps":{},"snap":true});
    let service = session.desktop_service();
    service.borrow_mut().theme_facts(&facts,true);
    session.call("overviewOpen",&[json!({}),Value::Null]).unwrap();
    service.borrow_mut().overview_now(&mut session,&metadata);
    let mut view = Overview::with_session(session.clone());
    let input = json!({"cmd":"sync","args":{"nativeModel":true,"names":["Desktop 1"],"wallpaper":"asset:test","windows":[{"id":"spoof"}]}});
    view.request(&input);
    assert_eq!(view.args["windows"][0]["id"],"a");
    assert_eq!(view.args["windows"][0]["title"],"Alpha");
    assert_eq!(view.args["strip"]["cards"][0]["name"],"Desktop 1");
    assert_eq!(view.args["strip"]["cards"][0]["active"],true);
    assert_eq!(view.args["strip"]["wallpaper"],"asset:test");
    assert!(find(&view.tree,"label:spoof").is_none());
    assert!(!view.invalidated());
    session.call("patch",&[json!({}),json!("a"),json!({"title":"Updated"})]).unwrap();
    service.borrow_mut().effects();
    service.borrow_mut().overview_effects(&mut session,&metadata);
    assert!(view.invalidated(),"the native projection wakes the view without JS facts");
    view.request(&input);
    assert_eq!(view.args["windows"][0]["title"],"Updated");
    assert!(!view.invalidated());
    service.borrow_mut().overview_effects(&mut session,&metadata);
    assert!(!view.invalidated(),"an unchanged projection stays idle");
    session.call("overviewClose",&[json!({})]).unwrap();
    session.call("snap",&[facts.clone(),json!("a"),json!("left")]).unwrap();
    let opened = service.borrow_mut().open_assist(&mut session,&json!({"id":"a","zone":"left","display":1,"facts":facts}));
    assert!(view.invalidated(),"switching to assist publishes its token and projection");
    view.request(&input);
    assert_eq!(view.args["assistToken"],opened["token"]);
    assert!(view.args["strip"].is_null());
    assert_eq!(view.args["windows"][0]["id"],"b");
}

#[test]
fn native_wallpaper_selection_matches_default_theme_and_personal_fallbacks() {
    let default = wallpaper(&json!({}));
    assert_eq!(wallpaper(&json!({"wallpaper":"missing"})),default);
    assert_eq!(wallpaper(&json!({"wallpaper":"aurora"})),"asset:wallpapers/thumbs/gradients/aurora.jpg");
    assert_eq!(wallpaper(&json!({"wallpaper":"aurora","wallpaperUser":[{"id":"aurora","thumb":"personal-thumb","src":"personal"}]})),"personal-thumb");
    assert_eq!(wallpaper(&json!({"wallpaper":"personal","wallpaperUser":[{"id":"personal","thumb":"","src":"personal"}]})),"personal");
    assert_eq!(wallpaper(&json!({"wallpaper":"personal","wallpaperUser":[{"id":"personal"}]})),Value::Null);
}

#[test]
fn native_labels_and_preferences_are_used_without_theme_facts() {
    super::super::services::displays::update(&json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true}]})).unwrap();
    let mut session = crate::winmodel::Session::default();
    session.call("open",&[json!({}),json!({"app":"a"})]).unwrap();
    let metadata = json!({"registry":[{"id":"a","name":"A","iconData":{"kind":"letter","name":"A"}}]});
    let facts = json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true,"work":{"x":0,"y":28,"w":1000,"h":600}}],"apps":{},"snap":true});
    let service = session.desktop_service();
    service.borrow_mut().theme_facts(&facts,true);
    session.call("overviewOpen",&[json!({}),Value::Null]).unwrap();
    service.borrow_mut().overview_now(&mut session,&metadata);
    let mut view = Overview::with_session(session.clone());
    let input = json!({"cmd":"sync","args":{"nativeModel":true,"nativeWallpaper":true}});
    view.sync_with_preferences(&input,&json!({"wallpaper":"aurora"}));
    assert_eq!(view.args["strip"]["cards"][0]["name"],json!({"key":"shell.desktops.name","params":{"n":1}}));
    assert_eq!(view.args["strip"]["wallpaper"],"asset:wallpapers/thumbs/gradients/aurora.jpg");
    view.sync_with_preferences(&input,&json!({"wallpaper":"personal","wallpaperUser":[{"id":"personal","src":"personal"}]}));
    assert_eq!(view.args["strip"]["wallpaper"],"personal");
    view.sync_with_preferences(&json!({"cmd":"sync","args":{"nativeModel":true,"wallpaper":"theme-wallpaper"}}),&json!({}));
    assert_eq!(view.args["strip"]["wallpaper"],"theme-wallpaper");
}

#[test]
fn session_overview_selects_windows_in_one_native_transaction_and_rejects_stale_rows() {
    let mut session = crate::winmodel::Session::default();
    for app in ["a","b"] { session.call("open",&[json!({}),json!({"app":app})]).unwrap(); }
    session.call("overviewOpen",&[json!({}),Value::Null]).unwrap();
    let mut view = Overview::with_session(session.clone());
    view.request(&json!({"cmd":"sync","args":args()}));
    let reader = session.reader(); let before = reader.revision();
    view.key("ArrowRight","",0);
    let reply = view.key("Enter","",0).unwrap();
    assert!(effects(&reply).iter().any(|e|e["kind"]=="windowModel"));
    assert!(effects(&reply).iter().any(|e|e["kind"]=="overviewState" && e["state"].is_null()));
    assert_eq!(reader.revision(),before+1);
    assert_eq!(reader.read().focused_window(),Some("b"));
    assert!(!reader.read().overview());
    session.call("overviewOpen",&[json!({}),Value::Null]).unwrap();
    session.call("setFullscreen",&[json!({}),json!("a"),json!(true)]).unwrap();
    let before = reader.revision();
    call(&mut view,"press",json!("a"),pointer(150.,250.));
    assert!(effects(&call(&mut view,"dragEnd",Value::Null,pointer(150.,250.))).is_empty());
    assert_eq!(reader.revision(),before,"a stale row cannot focus or close the Overview");
}

#[test]
fn session_view_requests_guarded_close_only_for_visible_windows() {
    let mut session = crate::winmodel::Session::default();
    session.call("open",&[json!({}),json!({"app":"a"})]).unwrap();
    session.call("overviewOpen",&[json!({}),Value::Null]).unwrap();
    let mut view = Overview::with_session(session.clone());
    view.request(&json!({"cmd":"sync","args":args()}));
    assert_eq!(effects(&call(&mut view,"close",json!("a"),json!({}))),vec![json!({"kind":"shellCloseWindow","id":"a"})]);
    assert!(effects(&call(&mut view,"close",json!("b"),json!({}))).is_empty());
    session.call("overviewClose",&[json!({})]).unwrap();
    assert!(effects(&call(&mut view,"close",json!("a"),json!({}))).is_empty());
}

#[test]
fn session_overview_handles_desktops_and_preserves_snap_assist_fallback() {
    let mut session = crate::winmodel::Session::default();
    session.call("open",&[json!({}),json!({"app":"a"})]).unwrap();
    session.call("overviewOpen",&[json!({}),Value::Null]).unwrap();
    let mut view = Overview::with_session(session.clone());
    view.request(&json!({"cmd":"sync","args":args()}));
    assert_eq!(effects(&call(&mut view,"add",Value::Null,json!({})))[0]["kind"],"windowModel");
    assert_eq!(session.reader().read().desktops(),&[1,2]);
    call(&mut view,"press",json!("a"),pointer(150.,250.));
    call(&mut view,"pointerMove",Value::Null,pointer(200.,60.));
    assert_eq!(effects(&call(&mut view,"dragEnd",Value::Null,pointer(200.,60.)))[0]["kind"],"windowModel");
    assert_eq!(session.reader().read().window("a").unwrap().desktop(),2);
    call(&mut view,"card",json!(2),json!({}));
    assert_eq!(session.reader().read().active_desktop(),2);
    call(&mut view,"remove",json!(1),json!({}));
    assert_eq!(session.reader().read().desktops(),&[2]);
    assert!(effects(&call(&mut view,"backdrop",Value::Null,json!({}))).iter().any(|e|e["kind"]=="overviewState"));
    assert!(!session.reader().read().overview());
    session.call("setOverview",&[json!({}),json!(true)]).unwrap();
    assert_eq!(effects(&call(&mut view,"backdrop",Value::Null,json!({})))[0]["kind"],"overview","Snap Assist retains its own lifecycle");
}

#[test]
fn stale_assist_view_cannot_close_a_newer_normal_overview() {
    let mut session = crate::winmodel::Session::default();
    for app in ["a","b"] { session.call("open",&[json!({}),json!({"app":app})]).unwrap(); }
    let facts = json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true,
        "work":{"x":0,"y":28,"w":1000,"h":600}}],"apps":{},"snap":true});
    session.call("snap",&[facts.clone(),json!("a"),json!("left")]).unwrap();
    let shared = session.desktop_service();
    let token = shared.borrow_mut().open_assist(&mut session,&json!({"id":"a","zone":"left","display":1,"layout":[],"facts":facts}))["token"].as_u64().unwrap();
    session.call("setOverview",&[json!({}),json!(true)]).unwrap();
    let mut view = Overview::with_session(session.clone());
    view.request(&json!({"cmd":"sync","args":args()}));
    let before = session.reader().revision();
    assert!(effects(&call(&mut view,"backdrop",Value::Null,json!({}))).is_empty(),"a view without the active assist token cannot use the fallback");
    assert_eq!(session.reader().revision(),before);
    let mut view_args = args(); view_args["assistToken"] = json!(token);
    view.request(&json!({"cmd":"sync","args":view_args}));
    session.call("overviewOpen",&[json!({}),Value::Null]).unwrap();
    let reader = session.reader(); let before = reader.revision();
    assert!(effects(&call(&mut view,"backdrop",Value::Null,json!({}))).is_empty());
    assert_eq!(reader.revision(),before);
    assert!(reader.read().overview_owned().is_some());
}
