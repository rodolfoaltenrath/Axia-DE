use super::{titlebar::TitleBar, Host};
use crate::runtime::native as scene;
use serde_json::{json, Value};

#[test]
fn fallback_drag_moves_in_session_and_hands_off_when_facts_disappear() {
    use super::NativeApp;
    let root=scene::create(scene::VIEW);let outer=scene::create(scene::VIEW);let inner=scene::create(scene::VIEW);
    assert!(scene::insert(root,outer,0));assert!(scene::insert(outer,inner,0));
    let home=std::env::temp_dir().join(format!("axia-titlebar-fallback-{}",std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let mut owner=crate::winmodel::Session::default();
    owner.debug_load(&[json!({"id":"probe","app":"probe","x":100,"y":100,"w":300,"h":200,"desktop":1})]);
    let service=owner.desktop_service();
    let facts=json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":800,"work":{"x":0,"y":28,"w":1000,"h":772}}],
        "apps":{},"snap":true,"resizeRevision":1});
    service.borrow_mut().bind_settings(home.to_str().unwrap());
    service.borrow_mut().theme_facts(&facts,true);
    assert!(service.borrow_mut().frames.as_mut().unwrap().bind("probe",inner,crate::window_frame::Plan::default(),false,false,false,false,false,true,true));
    let mut title=TitleBar::with_session(owner.clone());
    title.request(&json!({"cmd":"sync","args":{"id":"probe"}}));
    let start=title.request(&json!({"cmd":"fallbackDrag","screenX":180,"screenY":130}));
    assert_eq!(start["capture"],true);assert_eq!(start["effects"][0]["ok"],true);
    let moved=title.request(&json!({"cmd":"pointerMove","screenX":200,"screenY":150}));
    assert_eq!(moved["capture"],true);assert_eq!(moved["effects"][0]["kind"],"windowModel");
    let frame=owner.reader().read().window("probe").unwrap().frame();
    assert_eq!((frame.x,frame.y),(120.,120.));
    service.borrow_mut().theme_facts(&facts,false);
    let lost=title.request(&json!({"cmd":"pointerMove","screenX":220,"screenY":160}));
    assert_eq!(lost["capture"],false);
    assert_eq!(lost["effects"][0],json!({"kind":"winFallback","ok":false,"dx":80.,"dy":30.,"currentX":220.,"currentY":160.}));
    assert_eq!(title.request(&json!({"cmd":"pointerMove","screenX":230,"screenY":170}))["capture"],false);
    assert_eq!(title.request(&json!({"cmd":"fallbackDrag","screenX":180,"screenY":130}))["effects"][0]["ok"],false);
    service.borrow_mut().theme_facts(&facts,true);
    assert_eq!(title.request(&json!({"cmd":"fallbackDrag","screenX":180,"screenY":130}))["capture"],true);
    title.request(&json!({"cmd":"sync","args":{"id":"other"}}));
    assert_eq!(title.request(&json!({"cmd":"pointerMove","screenX":240,"screenY":180}))["capture"],false,"a rebound header cannot move the old window");
    let frame=owner.reader().read().window("probe").unwrap().frame();assert_eq!((frame.x,frame.y),(120.,120.));
    assert_eq!(title.request(&json!({"cmd":"dragEnd"}))["capture"],false);
    scene::destroy(root);let _=std::fs::remove_dir_all(home);
}

#[test]
fn model_revisions_update_headers_without_facts_and_are_scoped_to_their_owner() {
    let mut a = crate::winmodel::Session::default();
    let mut b = crate::winmodel::Session::default();
    for (session, title) in [(&mut a, "Owner A"), (&mut b, "Owner B")] {
        session
            .call("open", &[json!({}), json!({"app":"probe"})])
            .unwrap();
        session
            .call(
                "patch",
                &[json!({}), json!("probe"), json!({"title":title})],
            )
            .unwrap();
    }
    let node_a = scene::create(scene::VIEW);
    let node_b = scene::create(scene::VIEW);
    let mut host_a = Host::new(
        node_a,
        Box::new(TitleBar::with_windows(a.reader())),
        "",
        None,
    );
    let mut host_b = Host::new(
        node_b,
        Box::new(TitleBar::with_windows(b.reader())),
        "",
        None,
    );
    let facts = json!({"args":{"id":"probe","fallbackTitle":"Probe","height":40,"controls":[],"tokens":{}}});
    host_a.facts(facts.clone());
    host_b.facts(facts);
    assert_ne!(host_a.find_text("Owner A"), 0);
    assert_ne!(host_b.find_text("Owner B"), 0);
    assert!(host_a.deadline().is_none());
    a.call(
        "patch",
        &[json!({}), json!("probe"), json!({"title":"Updated A"})],
    )
    .unwrap();
    assert!(
        host_a.deadline().is_some(),
        "the loop receives an immediate invalidation"
    );
    assert!(
        host_b.deadline().is_none(),
        "another context's model never invalidates this header"
    );
    host_a.tick(0.);
    assert_ne!(host_a.find_text("Updated A"), 0);
    assert_eq!(host_a.find_text("Owner A"), 0);
    assert!(
        host_a.deadline().is_none(),
        "no idle timer remains after consuming the revision"
    );
    drop(a);
    host_a.tick(0.);
    assert_ne!(host_a.find_text("Updated A"), 0);
    drop(host_a);
    drop(host_b);
    scene::destroy(node_a);
    scene::destroy(node_b);
}

#[test]
fn double_click_on_a_control_never_bubbles_to_header_maximize() {
    let mount = scene::create(scene::VIEW);
    let mut host = Host::new(mount, Box::new(TitleBar::default()), "", None);
    host.facts(json!({"args":{"id":"probe","title":"Probe","focused":true,"height":40,
        "tokens":{"titleBg":"#222","text":"#fff","textDim":"#888","lightOff":"#555"},
        "controls":[{"key":"min","glyph":"−"}],
        "chrome":{"header":{"height":40},"controls":{},"button":{"width":28,"height":28},"glyph":{},"title":{}}}}));
    let glyph = host.find_text("−");
    for _ in 0..2 {
        host.pointer("down", glyph, 10., 10., 0);
        host.pointer("up", glyph, 10., 10., 0);
    }
    let effects = host.take().unwrap();
    let effects = effects.as_array().unwrap();
    assert_eq!(
        effects
            .iter()
            .filter(|e| e["kind"] == "winAct" && e["key"] == "min")
            .count(),
        2
    );
    assert!(
        !effects
            .iter()
            .any(|e| e["kind"] == "winMax" || e["kind"] == "winDrag"),
        "{effects:?}"
    );
    drop(host);
    scene::destroy(mount);
}

#[test]
fn double_click_on_the_header_emits_one_maximize_and_keeps_drag_coordinates() {
    let mount = scene::create(scene::VIEW);
    let mut host = Host::new(mount, Box::new(TitleBar::default()), "", None);
    host.facts(json!({"args":{"id":"probe","title":"Probe","focused":true,"height":40,"controls":[],"tokens":{}}}));
    let title = host.find_text("Probe");
    for _ in 0..2 {
        host.pointer("down", title, 80., 20., 0);
        host.pointer("up", title, 80., 20., 0);
    }
    let effects: Value = host.take().unwrap();
    let effects = effects.as_array().unwrap();
    assert_eq!(effects.iter().filter(|e| e["kind"] == "winMax").count(), 1);
    assert_eq!(
        effects
            .iter()
            .filter(|e| e["kind"] == "winDrag" && e["x"] == 80. && e["y"] == 20.)
            .count(),
        2
    );
    drop(host);
    scene::destroy(mount);
}

#[test]
fn profile_revisions_restyle_bound_headers_without_facts_and_keep_profile_ownership() {
    let root = std::env::temp_dir().join(format!("axia-titlebar-appearance-{}", std::process::id()));
    let assets = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets");
    let homes = [root.join("a"), root.join("b")];
    let mut session = crate::winmodel::Session::default();
    session.call("open", &[json!({}), json!({"app":"probe"})]).unwrap();
    session.call("patch", &[json!({}), json!("probe"), json!({"title":"Native title"})]).unwrap();
    let mut hosts = Vec::new();
    let mut mounts = Vec::new();
    for home in &homes {
        std::fs::create_dir_all(home).unwrap();
        let home = home.to_str().unwrap();
        crate::settings::with(home, |s| {
            s.command(&json!({"cmd":"initialize"}));
            s.set("mode", &json!("dark"));
            s.set("nativeAppearance", &json!("adwaita"));
        });
        let mount = scene::create(scene::VIEW);
        let mut host = Host::new(mount, Box::new(TitleBar::with_windows(session.reader())), assets, Some(home));
        host.bind_locale(home, assets);
        host.facts(json!({"args":{"id":"probe","tokens":{"text":"#ff0000"},"controls":[],"chrome":{"header":{}}}}));
        let title = host.find_text("Native title");
        assert_ne!(title, 0);
        assert_eq!(unsafe { (*crate::runtime::node_get(title)).s.color }, 0xffeeeeec);
        assert_ne!(host.find_text("□"), 0);
        assert!(host.deadline().is_none());
        mounts.push(mount); hosts.push(host);
    }
    crate::settings::with(homes[0].to_str().unwrap(), |s| {
        s.set("mode", &json!("light")); s.set("nativeAppearance", &json!("axia"));
    });
    assert_eq!(hosts[0].deadline(), Some(0.));
    assert!(hosts[1].deadline().is_none());
    hosts[0].tick(1000.);
    let title = hosts[0].find_text("Native title");
    assert_eq!(unsafe { (*crate::runtime::node_get(title)).s.color }, 0xff1d1d1f);
    assert_ne!(hosts[0].find_text("□"), 0, "maximize remains visible after changing styles");
    assert_ne!(hosts[1].find_text("□"), 0);
    assert!(hosts[0].deadline().is_none());
    drop(hosts);
    for mount in mounts { scene::destroy(mount); }
    std::fs::remove_dir_all(root).unwrap();
}
