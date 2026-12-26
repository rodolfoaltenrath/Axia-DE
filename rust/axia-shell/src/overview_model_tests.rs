use super::*;
use crate::winmodel::Session;

fn registry() -> Vec<Value> {
    vec![
        json!({"id":"files","name":"Files"}),
        json!({"id":"notes","name":"Notes"}),
        json!({"id":"panel","name":"Panel","builtin":true}),
        json!({"id":"linux","name":"Linux","builtin":true}),
    ]
}
fn displays() -> Vec<Value> {
    vec![json!({"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true}), json!({"id":2,"x":1000,"y":0,"w":800,"h":600,"main":false})]
}
fn prefs() -> Value {
    json!({"dockSize":54,"dockPosition":"bottom","dockAutohide":false,"menuBarAllDisplays":false})
}
fn open(session: &mut Session, app: &str, frame: Value) -> String {
    let id = session.call("open", &[json!({}), json!({"app":app,"new":true,"frame":frame})]).unwrap()["result"].clone();
    id.as_str().unwrap().to_owned()
}
fn call(session: &mut Session, op: &str, args: &[Value]) {
    let mut all = vec![json!({})];
    all.extend_from_slice(args);
    session.call(op, &all).unwrap();
}
fn run(session: &Session, app: Option<&str>, displays: &[Value], rtl: bool) -> Value {
    let registry = registry();
    let prefs = prefs();
    let inputs = Inputs { registry: &registry, catalog: &[], displays, prefs: &prefs, rtl };
    compute(&session.reader().read(), &inputs, app)
}
fn ids(v: &Value) -> Vec<String> {
    v["list"].as_array().unwrap().iter().map(|i| i.as_str().unwrap().to_owned()).collect()
}

#[test]
fn the_windows_of_the_desktop_in_view_are_laid_out_under_the_strip() {
    let mut s = Session::default();
    let a = open(&mut s, "files", json!({"x":100,"y":100,"w":400,"h":300}));
    let b = open(&mut s, "notes", json!({"x":200,"y":150,"w":300,"h":200}));
    let out = run(&s, None, &displays(), false);
    assert_eq!(ids(&out), [a.clone(), b.clone()]);
    let strip_h = out["strip"]["h"].as_f64().unwrap();
    assert_eq!(out["strip"]["cards"].as_array().unwrap().len(), 1);
    assert_eq!(out["area"]["y"], 28, "the bar takes the top of the main display");
    for id in [&a, &b] {
        let p = &out["places"][id.as_str()];
        assert!(p["scale"].as_f64().unwrap() > 0. && p["scale"].as_f64().unwrap() <= 0.85);
        assert!(p["ly"].as_f64().unwrap() >= 28. + strip_h - 1., "the grid starts under the strip: {p}");
    }
}

#[test]
fn panels_fullscreen_pip_and_other_desktops_stay_out() {
    let mut s = Session::default();
    let keep = open(&mut s, "files", json!({"x":10,"y":10,"w":300,"h":200}));
    let panel = open(&mut s, "panel", json!({"x":0,"y":0,"w":100,"h":100}));
    let full = open(&mut s, "notes", json!({"x":10,"y":10,"w":300,"h":200}));
    call(&mut s, "setFullscreen", &[json!(full), json!(true)]);
    let pip = open(&mut s, "notes", json!({"x":10,"y":10,"w":300,"h":200}));
    call(&mut s, "setPip", &[json!(pip), json!({"x":0,"y":0,"w":200,"h":120})]);
    let far = open(&mut s, "notes", json!({"x":10,"y":10,"w":300,"h":200}));
    call(&mut s, "createDesktop", &[]);
    call(&mut s, "moveToDesktop", &[json!(far), json!(2)]);
    let out = run(&s, None, &displays(), false);
    assert_eq!(ids(&out), [keep]);
    assert!(out["places"].get(&panel).is_none());
}

#[test]
fn desktop_miniatures_use_current_windows_and_each_display_work_area() {
    let mut s = Session::default();
    call(&mut s,"setDesktops",&[json!([1,2]),json!(1)]);
    let visible = open(&mut s,"files",json!({"x":100,"y":150,"w":400,"h":300}));
    let panel = open(&mut s,"panel",json!({"x":0,"y":0,"w":100,"h":50}));
    let min = open(&mut s,"notes",json!({"x":20,"y":20,"w":200,"h":100}));
    call(&mut s,"minimize",&[json!(min)]);
    let other = open(&mut s,"notes",json!({"x":1100,"y":100,"w":300,"h":200}));
    call(&mut s,"moveToDesktop",&[json!(other),json!(2)]);
    call(&mut s,"toggleMaximize",&[json!(other)]);
    let facts = crate::winmodel::Facts::from_value(&json!({"displays":[
        {"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true,"work":{"x":0,"y":28,"w":1000,"h":600}},
        {"id":2,"x":1000,"y":0,"w":800,"h":600,"work":{"x":1020,"y":30,"w":760,"h":540}}
    ],"apps":{"panel":{"builtin":true}}}));
    let mut layout = json!({"strip":{"cards":[{"id":1,"w":200},{"id":2,"w":200}]}});
    add_strip_miniatures(&mut layout,&s.reader().read(),&facts,None);
    assert_eq!(layout["strip"]["cards"][0]["windows"],json!([{"id":visible,"x":20.0,"y":30.0,"w":80.0,"h":60.0}]));
    assert_eq!(layout["strip"]["cards"][1]["windows"],json!([{"id":other,"x":204.0,"y":6.0,"w":152.0,"h":108.0}]));
    assert!(!layout.to_string().contains(&panel));
    let mut no_strip = json!({"strip":null});
    add_strip_miniatures(&mut no_strip,&s.reader().read(),&facts,None);
    assert!(no_strip["strip"].is_null(),"app-specific Overview keeps no strip");
}

#[test]
fn thumbnail_icons_match_native_packages_linux_apps_and_fallbacks() {
    let mut s = Session::default();
    s.debug_load(&[
        json!({"id":"files#1","app":"files","args":{}}),
        json!({"id":"notes#1","app":"notes","args":{"appId":"alias"}}),
        json!({"id":"special#1","app":"special","args":{"appId":"alias"}}),
        json!({"id":"linux#pkg","app":"linux","args":{"appId":"pkg"}}),
        json!({"id":"linux#desktop","app":"linux","args":{"appId":"EDITOR"}}),
        json!({"id":"linux#unknown","app":"linux","args":{"appId":"org.Unknown"}}),
    ]);
    let metadata = json!({"registry":[
        {"id":"files","name":"Files","icon":true,"iconData":{"kind":"image","path":"/files.png","name":"Files"}},
        {"id":"notes","name":"Notes","icon":true,"iconData":{"kind":"app","id":"notes","name":"Notes"}},
        {"id":"special","name":"Special","icon":true,"nativeIcon":true,"iconData":{"kind":"app","id":"custom","name":"Custom"}},
        {"id":"alias","name":"Alias"},
        {"id":"pkg","name":"Package","package":true,"icon":true,"iconData":{"kind":"image","path":"/pkg.png","name":"Package"}}
    ],"catalog":[{"kind":"linux","desktopId":"org.Editor","wmClass":"Editor","iconData":{"kind":"image","path":"/editor.png","name":"Editor"}}]});
    let catalog = IconCatalog::new(&metadata).unwrap();
    let reader = s.reader(); let state = reader.read();
    let icon = |id|thumbnail_icon(&state.window(id).unwrap(),&catalog).unwrap();
    assert_eq!(icon("files#1")["path"],"/files.png");
    assert_eq!(icon("notes#1"),json!({"kind":"app","id":"alias","name":"Alias"}));
    assert_eq!(icon("special#1"),json!({"kind":"app","id":"custom","name":"Custom"}));
    assert_eq!(icon("linux#pkg")["path"],"/pkg.png");
    assert_eq!(icon("linux#desktop")["path"],"/editor.png");
    assert_eq!(icon("linux#unknown"),json!({"kind":"letter","name":"org.Unknown"}));
    assert!(IconCatalog::new(&Value::Null).is_none());
}

#[test]
fn native_chrome_uses_session_titles_positions_and_catalog_with_compatibility_fallback() {
    let mut s = Session::default();
    s.debug_load(&[
        json!({"id":"files#1","app":"files","title":"Documentos","x":0,"y":0,"w":300,"h":200}),
        json!({"id":"notes#1","app":"notes","title":"","x":0,"y":0,"w":300,"h":200,"maximized":true})
    ]);
    let metadata = json!({"registry":[
        {"id":"files","name":"Arquivos","icon":true,"nativeIcon":true,"iconData":{"kind":"image","path":"/files.png"}},
        {"id":"notes","name":"Notas","icon":false}
    ],"catalog":[]});
    let mut layout = json!({"list":["notes#1","files#1"],"places":{
        "notes#1":{"x":10,"y":20,"w":200,"h":100,"ly":2,"lh":18},
        "files#1":{"x":220,"y":20,"w":200,"h":100,"ly":2,"lh":18}},"strip":null});
    add_native_chrome(&mut layout,&s.reader().read(),None,&metadata);
    assert_eq!(layout["nativeChrome"][0]["id"],"notes#1");
    assert_eq!(layout["nativeChrome"][0]["title"],"Notas");
    assert_eq!(layout["nativeChrome"][0]["icon"],json!({"kind":"letter","name":"notes#1"}));
    assert_eq!(layout["nativeChrome"][0]["maximized"],true);
    assert_eq!(layout["nativeChrome"][1]["title"],"Documentos");
    assert_eq!(layout["nativeChrome"][1]["icon"]["path"],"/files.png");
    assert_eq!(layout["nativeChrome"][1]["x"],220);
    add_native_chrome(&mut layout,&s.reader().read(),None,&Value::Null);
    assert!(layout["nativeChrome"][0].get("title").is_none());
    assert!(layout["nativeChrome"][1].get("icon").is_none());
    assert!(layout["strip"].is_null());
}

#[test]
fn one_app_gets_no_strip_and_only_its_windows() {
    let mut s = Session::default();
    let one = open(&mut s, "notes", json!({"x":10,"y":10,"w":300,"h":200}));
    let two = open(&mut s, "notes", json!({"x":50,"y":50,"w":300,"h":200}));
    open(&mut s, "files", json!({"x":90,"y":90,"w":300,"h":200}));
    let out = run(&s, Some("notes"), &displays(), false);
    assert_eq!(ids(&out), [one, two]);
    assert!(out["strip"].is_null());
    let first = out["places"].as_object().unwrap().values().map(|p| p["ly"].as_f64().unwrap()).fold(f64::MAX, f64::min);
    assert!(first >= 28. + 14., "with no strip the grid starts 14 px under the bar: {first}");
}

#[test]
fn a_maximized_window_is_drawn_at_the_size_of_the_work_area_of_its_display() {
    let mut s = Session::default();
    let small = open(&mut s, "files", json!({"x":10,"y":40,"w":300,"h":200}));
    let max = open(&mut s, "notes", json!({"x":10,"y":40,"w":300,"h":200}));
    call(&mut s, "toggleMaximize", &[json!(max)]);
    let out = run(&s, None, &displays(), false);
    let (a, b) = (&out["places"][small.as_str()], &out["places"][max.as_str()]);
    // work area of the main display: 1000 x 700, less the 28 px bar and the 54 px Dock plus its margin
    let area_h = {
        let r = crate::window_policy::request(&json!({"op":"workArea","display":{"x":0,"y":0,"w":1000,"h":700,"main":true},"size":54,"position":"bottom","autohide":false,"menuAll":false}));
        r["h"].as_f64().unwrap()
    };
    let ratio = (b["h"].as_f64().unwrap() / b["scale"].as_f64().unwrap() - area_h).abs();
    assert!(ratio < 1., "drawn at the work area's height, not the window's 200: {b}");
    assert!((a["h"].as_f64().unwrap() / a["scale"].as_f64().unwrap() - 200.).abs() < 1., "{a}");
}

#[test]
fn a_maximized_window_on_the_other_display_takes_that_displays_work_area() {
    let mut s = Session::default();
    let id = open(&mut s, "files", json!({"x":1100,"y":40,"w":300,"h":200}));
    call(&mut s, "toggleMaximize", &[json!(id)]);
    let out = run(&s, None, &displays(), false);
    let p = &out["places"][id.as_str()];
    // the second display: 800 x 600, no Dock, a bar only if the profile asks for one on every display
    assert!((p["h"].as_f64().unwrap() / p["scale"].as_f64().unwrap() - 600.).abs() < 1., "{p}");
}

#[test]
fn direct_work_area_matches_the_compatibility_api_for_all_dock_placements() {
    for display in [json!({"x":-800,"y":-50,"w":800,"h":600,"main":false}),
        json!({"x":0,"y":10,"w":1200,"h":800,"main":true}),
        json!({"x":0,"y":0,"w":20,"h":20,"main":true}),
        json!({"x":0,"y":0,"w":0,"h":20,"main":true})] {
        for position in ["bottom", "left", "right", "unknown"] {
            for autohide in [false, true] {
                for menu_all in [false, true] {
                    let prefs = json!({"dockSize":72,"dockPosition":position,"dockAutohide":autohide,"menuBarAllDisplays":menu_all});
                    let inputs = Inputs { registry:&[], catalog:&[], displays:&[], prefs:&prefs, rtl:false };
                    let reply = crate::window_policy::request(&json!({"op":"workArea","display":display,
                        "size":72,"position":position,"autohide":autohide,"menuAll":menu_all}));
                    let previous = rect(&reply).or_else(|| rect(&display)).unwrap_or_default();
                    assert_eq!(work_area(&inputs,&display),previous,"{display} {prefs}");
                }
            }
        }
    }
}

#[test]
fn assist_uses_authoritative_windows_and_follows_occupied_zones() {
    let mut session = Session::default();
    let anchor = open(&mut session,"notes",json!({"x":20,"y":40,"w":300,"h":200}));
    let candidate = open(&mut session,"files",json!({"x":30,"y":70,"w":400,"h":300}));
    let panel = open(&mut session,"panel",json!({"x":0,"y":0,"w":200,"h":100}));
    let other_display = open(&mut session,"files",json!({"x":1100,"y":40,"w":300,"h":200}));
    let input = json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true,"work":{"x":0,"y":28,"w":1000,"h":600}},
        {"id":2,"x":1000,"y":0,"w":800,"h":600,"work":{"x":1000,"y":0,"w":800,"h":600}}],
        "apps":{"panel":{"builtin":true}},"snap":true});
    session.call("snap",&[input.clone(),json!(anchor),json!("top-left")]).unwrap();
    session.call("snap",&[input.clone(),json!(other_display),json!("left")]).unwrap();
    call(&mut session,"minimize",&[json!(candidate)]);
    let facts = crate::winmodel::Facts::from_value(&input);
    let reader = session.reader();
    let result = compute_assist(&reader.read(),&facts,&anchor,"top-left",&json!(1),&[]);
    assert_eq!(result["target"],"top-right");
    assert_eq!(result["area"],json!({"x":500,"y":28,"w":500,"h":300}));
    assert_eq!(result["list"],json!([other_display,candidate]),"minimized and other-display windows remain candidates; panels do not");
    assert!(result["places"][&panel].is_null());
    assert!(result["places"][&candidate]["scale"].as_f64().unwrap() > 0.);
    drop(reader);
    let occupying = open(&mut session,"files",json!({"x":10,"y":40,"w":200,"h":200}));
    session.call("snap",&[input.clone(),json!(occupying),json!("top-right")]).unwrap();
    let reader = session.reader();
    let result = compute_assist(&reader.read(),&facts,&anchor,"top-left",&json!(1),&[]);
    assert_eq!(result["target"],"bottom-left");
    assert!(!result["list"].as_array().unwrap().iter().any(|v|v==&json!(occupying)));
    assert!(compute_assist(&reader.read(),&facts,&anchor,"left",&json!(1),&[]).is_null());
    assert!(compute_assist(&reader.read(),&facts,&anchor,"top-left",&json!(999),&[]).is_null());
}

#[test]
fn assist_preserves_explicit_layout_order_and_limits_candidates() {
    let mut session = Session::default();
    let anchor = open(&mut session,"notes",json!({"x":10,"y":40,"w":300,"h":200}));
    let input = json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true,
        "work":{"x":0,"y":28,"w":1000,"h":600}}],"apps":{},"snap":true});
    session.call("snap",&[input.clone(),json!(anchor),json!("top-left")]).unwrap();
    let mut candidates = Vec::new();
    for _ in 0..15 { candidates.push(open(&mut session,"files",json!({"x":10,"y":40,"w":300,"h":200}))); }
    let fullscreen = open(&mut session,"files",json!({"x":10,"y":40,"w":300,"h":200}));
    call(&mut session,"setFullscreen",&[json!(fullscreen),json!(true)]);
    let pip = open(&mut session,"files",json!({"x":10,"y":40,"w":300,"h":200}));
    call(&mut session,"setPip",&[json!(pip),json!({"x":0,"y":0,"w":200,"h":100})]);
    let layout = [json!("top-left"),json!("bottom-left"),json!("top-right"),json!("bottom-right")];
    let facts = crate::winmodel::Facts::from_value(&input);
    let reader = session.reader();
    let result = compute_assist(&reader.read(),&facts,&anchor,"top-left",&json!(1),&layout);
    assert_eq!(result["target"],"bottom-left");
    let expected: Vec<_> = candidates.iter().rev().take(12).cloned().collect();
    assert_eq!(result["list"],json!(expected));
    assert_eq!(result["places"].as_object().unwrap().len(),12);
}

#[test]
fn assist_pick_snaps_and_focuses_once_and_rejects_stale_choices() {
    let mut session = Session::default();
    let anchor = open(&mut session,"notes",json!({"x":10,"y":40,"w":300,"h":200}));
    let chosen = open(&mut session,"files",json!({"x":30,"y":60,"w":300,"h":200}));
    let other = open(&mut session,"files",json!({"x":80,"y":80,"w":300,"h":200}));
    let input = json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true,
        "work":{"x":0,"y":28,"w":1000,"h":600}}],"apps":{"files":{"minSize":[350,150]}},"snap":true});
    session.call("snap",&[input.clone(),json!(anchor),json!("left")]).unwrap();
    call(&mut session,"minimize",&[json!(chosen)]);
    let reader = session.reader(); let before = reader.revision();
    let args = |id: &str,target: &str| [input.clone(),json!(id),json!(anchor),json!("left"),json!(target),json!(1),json!([])];
    let reply = session.call("snapAssistPick",&args(&chosen,"right")).unwrap();
    assert_eq!(reply["result"],true);
    assert_eq!(reader.revision(),before+1,"snap, unminimize and focus commit in one revision");
    {
        let state = reader.read(); let window = state.window(&chosen).unwrap();
        assert_eq!(window.snapped(),Some("right"));
        assert_eq!((window.frame().x,window.frame().y,window.frame().w,window.frame().h),(500.,28.,500.,600.));
        assert!(!window.minimized());
        assert_eq!(state.focused_window(),Some(chosen.as_str()));
    }
    let revision = reader.revision();
    assert!(session.call("snapAssistPick",&args(&other,"right")).unwrap()["result"].is_null(),"the target is now occupied");
    assert!(session.call("snapAssistPick",&args("missing","right")).unwrap()["result"].is_null());
    assert_eq!(reader.revision(),revision,"stale or missing selections do not mutate windows");
}

#[test]
fn the_strip_has_a_card_per_desktop_the_add_button_until_nine_and_mirrors_in_rtl() {
    let mut s = Session::default();
    open(&mut s, "files", json!({"x":10,"y":10,"w":300,"h":200}));
    call(&mut s, "createDesktop", &[]);
    let ltr = run(&s, None, &displays(), false);
    let rtl = run(&s, None, &displays(), true);
    assert_eq!(ltr["strip"]["cards"].as_array().unwrap().len(), 2);
    assert!(ltr["strip"]["add"].is_object());
    let x = |v: &Value, i: usize| v["strip"]["cards"][i]["x"].as_f64().unwrap();
    assert!(x(&ltr, 0) < x(&ltr, 1) && x(&rtl, 0) > x(&rtl, 1));
    for _ in 0..8 {
        call(&mut s, "createDesktop", &[]);
    }
    assert!(run(&s, None, &displays(), false)["strip"]["add"].is_null(), "nine desktops are the most");
}

#[test]
fn without_a_display_there_is_nothing_to_lay_out() {
    let s = Session::default();
    assert!(run(&s, None, &[], false).is_null());
}
