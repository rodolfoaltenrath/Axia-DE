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
