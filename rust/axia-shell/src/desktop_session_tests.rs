use super::*;

#[test]
fn context_service_keeps_pending_count_without_an_observer_or_idle_timer() {
    let mut session = Session::default();
    command(&mut session, json!({"action":"start","settings":{"desktopCount":2}}));
    let shared = session.desktop_service();
    call(&mut session, "createDesktop", &[]);
    assert!(shared.borrow().invalidated());
    assert_eq!(shared.borrow_mut().effects()[0]["patch"]["desktopCount"], 3);
    assert!(!shared.borrow().invalidated());
    assert!(shared.borrow_mut().effects().is_empty());
    drop(shared);
    let weak = std::rc::Rc::downgrade(&session.desktop_service());
    drop(session);
    assert!(weak.upgrade().is_none(), "the service must not retain its owning Session");
}

fn command(session: &mut Session, input: Value) -> Value {
    session
        .desktop_service()
        .borrow_mut()
        .command(session, &input)
}
fn call(session: &mut Session, op: &str, args: &[Value]) {
    let mut all = vec![json!({})];
    all.extend_from_slice(args);
    session.call(op, &all).unwrap();
}

#[test]
fn start_is_atomic_and_shared_across_remounts_without_reinitializing_windows() {
    let mut session = Session::default();
    let reader = session.reader();
    let revision = reader.revision();
    let reply = command(
        &mut session,
        json!({"action":"start","settings":{"desktopCount":4,"themeDesktops":{"active":2}}}),
    );
    assert_eq!(reader.read().desktops(), &[1, 2, 3, 4]);
    assert_eq!(reader.read().active_desktop(), 3);
    assert_eq!(reader.revision(), revision + 1);
    assert_eq!(
        reply["effects"],
        json!([{"kind":"settings","patch":{"themeDesktops":null}}])
    );
    let revision = reader.revision();
    let clone = session.clone();
    assert!(std::rc::Rc::ptr_eq(
        &session.desktop_service(),
        &clone.desktop_service()
    ));
    call(
        &mut session,
        "open",
        &[json!({"app":"notes","instance":"first"})],
    );
    let before = reader.revision();
    command(
        &mut session,
        json!({"action":"start","settings":{"desktopCount":1}}),
    );
    assert_eq!(reader.revision(), before);
    assert!(before > revision);
    assert_eq!(reader.read().desktops(), &[1, 2, 3, 4]);
    assert_eq!(reader.read().windows().count(), 1);
    assert!(!std::rc::Rc::ptr_eq(
        &session.desktop_service(),
        &Session::default().desktop_service()
    ));
}

#[test]
fn saved_counts_and_theme_positions_are_validated_without_inventing_desktops() {
    for count in [
        json!(0),
        json!(10),
        json!(2.5),
        json!("3"),
        Value::Null,
        json!(true),
    ] {
        let mut session = Session::default();
        command(
            &mut session,
            json!({"action":"start","settings":{"desktopCount":count,"themeDesktops":{"active":8}}}),
        );
        assert_eq!(session.reader().read().desktops(), &[1]);
        assert_eq!(session.reader().read().active_desktop(), 1);
    }
    let mut session = Session::default();
    command(
        &mut session,
        json!({"action":"start","settings":{"desktopCount":9,"themeDesktops":{"active":7}}}),
    );
    assert_eq!(session.reader().read().active_desktop(), 8);
}

#[test]
fn count_effects_follow_native_changes_once_and_do_not_require_a_js_subscriber() {
    let mut session = Session::default();
    let service = session.desktop_service();
    assert!(service.borrow_mut().effects().is_empty());
    command(
        &mut session,
        json!({"action":"start","settings":{"desktopCount":2}}),
    );
    assert!(service.borrow_mut().effects().is_empty());
    call(&mut session, "createDesktop", &[]);
    call(&mut session, "createDesktop", &[]);
    assert!(service.borrow().invalidated());
    assert_eq!(
        service.borrow_mut().effects(),
        vec![json!({"kind":"settings","patch":{"desktopCount":4}})]
    );
    assert!(!service.borrow().invalidated());
    assert!(service.borrow_mut().effects().is_empty());
    call(&mut session, "setActiveDesktop", &[json!(2)]);
    assert!(service.borrow_mut().effects().is_empty());
    call(&mut session, "closeDesktop", &[json!(2)]);
    assert_eq!(
        service.borrow_mut().effects()[0]["patch"]["desktopCount"],
        3
    );
}

#[test]
fn positional_queries_and_preparation_use_current_native_state_in_one_revision() {
    let mut session = Session::default();
    command(
        &mut session,
        json!({"action":"start","settings":{"desktopCount":2}}),
    );
    let reader = session.reader();
    let revision = reader.revision();
    let reply = command(&mut session, json!({"action":"at","index":8}));
    assert_eq!(reply["result"], 9);
    assert_eq!(reply["effects"][0]["patch"]["desktopCount"], 9);
    assert_eq!(reader.revision(), revision + 1);
    assert_eq!(reader.read().active_desktop(), 1);
    call(
        &mut session,
        "setDesktops",
        &[json!([10, 30, 60]), json!(60)],
    );
    assert_eq!(
        command(&mut session, json!({"action":"at","index":1}))["result"],
        30
    );
    assert_eq!(
        command(&mut session, json!({"action":"index","id":30}))["result"],
        1
    );
    assert_eq!(
        command(&mut session, json!({"action":"index","id":999}))["result"],
        0
    );
    assert_eq!(
        command(&mut session, json!({"action":"active"}))["result"],
        2
    );
    let revision = reader.revision();
    for index in [json!(-1), json!(10), json!(1.5), json!("2"), Value::Null] {
        assert_eq!(
            command(&mut session, json!({"action":"at","index":index}))["result"],
            10
        );
    }
    assert_eq!(reader.revision(), revision);
}

#[test]
fn surface_hand_off_uses_native_membership_and_validates_the_saved_mapping() {
    let mut session = Session::default();
    command(
        &mut session,
        json!({"action":"start","settings":{"desktopCount":2,"themeDesktops":{
        "active":1,"surfaces":{"71":4,"72":1,"73":-1,"74":"2","75":9,"__proto__":2,"-9":1}}}}),
    );
    assert_eq!(
        command(&mut session, json!({"action":"surface","surface":72}))["result"],
        2
    );
    assert_eq!(
        command(&mut session, json!({"action":"surface","surface":71}))["result"],
        5
    );
    assert_eq!(session.reader().read().active_desktop(), 2);
    for id in [
        json!(73),
        json!(74),
        json!(75),
        json!(-9),
        json!("71"),
        json!(71.5),
    ] {
        assert!(
            command(&mut session, json!({"action":"surface","surface":id}))["result"].is_null()
        );
    }
    call(
        &mut session,
        "open",
        &[json!({"app":"linux","instance":"71","desktop":5,"args":{"surface":71}})],
    );
    call(
        &mut session,
        "open",
        &[json!({"app":"linux","instance":"72","desktop":2,"args":{"surface":72}})],
    );
    call(
        &mut session,
        "open",
        &[json!({"app":"notes","instance":"private","desktop":1})],
    );
    let revision = session.reader().revision();
    let reply = command(&mut session, json!({"action":"theme"}));
    assert_eq!(
        reply["result"],
        json!({"active":1,"surfaces":{"71":4,"72":1}})
    );
    assert_eq!(session.reader().revision(), revision);
    assert!(reply["state"].is_null());
}

#[test]
fn controller_requires_the_bound_context_and_rejects_unknown_actions() {
    let mut control = crate::app_control::Controller::default();
    assert_eq!(
        control.request(&json!({"cmd":"desktopSession","action":"start"}))["error"],
        "app.invalidRequest"
    );
    let mut session = Session::default();
    assert_eq!(
        command(&mut session, json!({"action":"unknown"}))["error"],
        "app.invalidRequest"
    );
    assert!(!session.desktop_service().borrow().started);
}

#[test]
fn native_profile_initializes_desktops_consumes_handoff_and_persists_count_once() {
    let root = std::env::temp_dir().join(format!("axia-desktop-profile-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let home = root.to_str().unwrap();
    let preferences = crate::settings::with(home, |s| {
        s.command(&json!({"cmd":"initialize"}));
        s.set("desktopCount", &json!(3));
        s.set("themeDesktops", &json!({"active":1,"surfaces":{"71":2}}));
        s.set("unrelated", &json!({"keep":7}));
        s.reader()
    });
    let mut session = Session::default();
    let shared = session.desktop_service();
    shared.borrow_mut().bind_settings(home);
    let reply = command(&mut session, json!({"action":"start","settings":{"desktopCount":1}}));
    assert_eq!(session.reader().read().desktops(), &[1,2,3]);
    assert_eq!(session.reader().read().active_desktop(), 2);
    assert!(preferences.read()["themeDesktops"].is_null());
    assert!(reply["effects"].as_array().unwrap().iter().all(|e|e["kind"]!="settings"));
    call(&mut session, "createDesktop", &[]);
    let reply = shared.borrow_mut().effects();
    assert_eq!(preferences.read()["desktopCount"], 4);
    assert_eq!(reply[0]["kind"], "settingsState");
    shared.borrow_mut().effects();
    let revision = preferences.revision();
    shared.borrow_mut().effects();
    assert_eq!(preferences.revision(), revision);
    assert!(!shared.borrow().invalidated());
    let reply = command(&mut session, json!({"action":"theme"}));
    assert_eq!(preferences.read()["themeDesktops"], reply["result"]);
    assert_eq!(preferences.read()["unrelated"]["keep"], 7);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn native_reduced_motion_overrides_facts_and_restores_animation_immediately() {
    use crate::runtime::native as scene;
    let root = std::env::temp_dir().join(format!("axia-desktop-reduced-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let home = root.to_str().unwrap();
    crate::settings::with(home, |s| { s.command(&json!({"cmd":"initialize"})); s.set("reduceMotion", &json!(false)); });
    let mut session = Session::default();
    command(&mut session, json!({"action":"start","settings":{"desktopCount":2}}));
    call(&mut session, "open", &[json!({"app":"notes","instance":"a","desktop":1})]);
    call(&mut session, "open", &[json!({"app":"notes","instance":"b","desktop":2})]);
    let shared = session.desktop_service();
    shared.borrow_mut().bind_settings(home);
    let node = scene::create(scene::VIEW);
    shared.borrow_mut().animation.bind("notes#b", node, crate::native_view::now_ms());
    shared.borrow_mut().effects();
    call(&mut session, "setActiveDesktop", &[json!(2)]);
    shared.borrow_mut().effects();
    assert_ne!(scene::animation_props(node).unwrap().translate_x, 0.);
    crate::settings::with(home, |s| { s.set("reduceMotion", &json!(true)); });
    assert!(shared.borrow().invalidated());
    command(&mut session, json!({"action":"active"}));
    assert_eq!(scene::animation_props(node).unwrap().translate_x, 0., "commands must consume native motion changes too");
    shared.borrow_mut().effects();
    assert_eq!(scene::animation_props(node).unwrap().translate_x, 0.);
    assert!(!shared.borrow().invalidated());
    scene::destroy(node);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn input_policy_borrows_current_locale_and_preferences_without_window_mirrors() {
    let mut session = Session::default();
    call(&mut session, "setDesktops", &[json!([10,20,30]), json!(20)]);
    let locale = axia_state::Store::new(crate::locale::State { dir: "ltr", ..Default::default() });
    let preferences = axia_state::Store::new(json!({"desktopArrows":false}));
    let service = session.desktop_service();
    {
        let mut service = service.borrow_mut();
        service.locale = Some((locale.reader(), locale.subscribe()));
        service.settings = Some((String::new(), preferences.reader(), preferences.subscribe()));
    }
    let reader = session.reader();
    let revision = reader.revision();
    assert_eq!(command(&mut session, json!({"action":"arrowsEnabled","settings":{"desktopArrows":true}}))["result"], false);
    assert_eq!(reader.revision(), revision);
    preferences.update(|settings| { settings["desktopArrows"] = json!(true); ((), true) });
    assert_eq!(command(&mut session, json!({"action":"arrowsEnabled"}))["result"], true);
    let revision = reader.revision();
    let reply = command(&mut session, json!({"action":"arrow","direction":"left","rtl":true,"active":30,"desktops":[999]}));
    assert_eq!(reply["result"]["boundary"], false);
    assert_eq!(reader.read().active_desktop(), 10);
    assert_eq!(reader.revision(), revision+1);
    locale.update(|locale| { locale.dir = "rtl"; ((), true) });
    command(&mut session, json!({"action":"arrow","direction":"left","rtl":false}));
    assert_eq!(reader.read().active_desktop(), 20);
    command(&mut session, json!({"action":"swipe","direction":"left","rtl":false}));
    assert_eq!(reader.read().active_desktop(), 10);
    let revision = reader.revision();
    assert_eq!(command(&mut session, json!({"action":"swipe","direction":"left"}))["result"]["boundary"], true);
    assert_eq!(reader.revision(), revision);
    for action in ["arrow","swipe"] {
        for direction in [json!("up"),json!(""),json!(true),Value::Null] {
            assert_eq!(command(&mut session, json!({"action":action,"direction":direction}))["error"], "app.invalidRequest");
        }
    }
    assert_eq!(reader.revision(), revision);
    call(&mut session, "setDesktops", &[json!([10]),json!(10)]);
    for app in ["first","second"] { call(&mut session,"open",&[json!({"app":app})]); }
    command(&mut session, json!({"action":"swipe","direction":"left"}));
    assert_eq!(reader.read().focused_window(), Some("first"));
}

#[test]
fn menu_moves_validate_the_live_target_and_create_only_one_revision() {
    let mut session = Session::default();
    call(&mut session, "setDesktops", &[json!([10,20]),json!(10)]);
    call(&mut session, "open", &[json!({"app":"notes","frame":{"x":30,"y":40,"w":300,"h":220}})]);
    let reader = session.reader();
    let revision = reader.revision();
    let moved = command(&mut session, json!({"action":"move","id":"notes","desktop":20,"desktops":[999]}));
    assert_eq!(moved["result"], 20);
    assert_eq!(reader.revision(), revision+1);
    assert_eq!(reader.read().active_desktop(), 10);
    assert_eq!(reader.read().window("notes").unwrap().desktop(), 20);
    let revision = reader.revision();
    command(&mut session, json!({"action":"move","id":"notes","desktop":20}));
    for input in [json!({"action":"moveNew","id":"gone"}),json!({"action":"move","id":"notes","desktop":999})] {
        assert!(command(&mut session, input)["result"].is_null());
    }
    assert_eq!(reader.revision(), revision);
    assert_eq!(reader.read().desktops(), &[10,20]);
    let moved = command(&mut session, json!({"action":"moveNew","id":"notes","desktop":999,"active":999}));
    assert_eq!(moved["result"], 21);
    assert_eq!(reader.revision(), revision+1);
    assert_eq!(reader.read().active_desktop(), 10);
    assert_eq!(reader.read().window("notes").unwrap().desktop(), 21);
    assert_eq!(reader.read().window("notes").unwrap().frame(), crate::winmodel::Rect::new(30.,40.,300.,220.));
    while reader.read().desktops().len()<crate::winmodel::desktops::MAX_DESKTOPS { call(&mut session,"createDesktop",&[]); }
    let revision = reader.revision();
    assert!(command(&mut session, json!({"action":"moveNew","id":"notes"}))["result"].is_null());
    assert_eq!(reader.revision(), revision);
    for input in [
        json!({"action":"move","id":"notes","desktop":1.5}),
        json!({"action":"move","id":"notes","desktop":"10"}),
        json!({"action":"moveNew","id":""}),json!({"action":"moveNew"}),
    ] { assert_eq!(command(&mut session,input)["error"], "app.invalidRequest"); }
    assert_eq!(reader.revision(), revision);
    call(&mut session,"setDesktops",&[json!([i64::MAX]),json!(i64::MAX)]);
    let revision = reader.revision();
    assert!(command(&mut session,json!({"action":"moveNew","id":"notes"}))["result"].is_null());
    assert_eq!(reader.revision(), revision, "exhausted identifiers must not overflow or create a desktop");
}

#[test]
fn the_overview_the_session_owns_is_told_again_only_when_it_changes() {
    crate::native_view::services::displays::update(&json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true}]})).unwrap();
    let mut session = Session::default();
    let service = session.desktop_service();
    let metadata = json!({"registry":[{"id":"files","name":"Files"}],"catalog":[]});
    call(&mut session, "open", &[json!({"app":"files","new":true,"frame":{"x":10,"y":40,"w":300,"h":200}})]);
    assert!(service.borrow_mut().overview_effects(&mut session,&metadata).is_empty(), "closed, and told nothing");
    call(&mut session, "overviewOpen", &[Value::Null]);
    let told = service.borrow_mut().overview_effects(&mut session,&metadata);
    assert_eq!(told[0]["kind"], "overviewState");
    assert_eq!(told[0]["state"]["list"].as_array().unwrap().len(), 1);
    assert!(service.borrow_mut().overview_effects(&mut session,&metadata).is_empty(), "the same Overview is not said twice");
    call(&mut session, "open", &[json!({"app":"files","new":true,"frame":{"x":50,"y":60,"w":300,"h":200}})]);
    let told = service.borrow_mut().overview_effects(&mut session,&metadata);
    assert_eq!(told[0]["state"]["list"].as_array().unwrap().len(), 2, "a window that opens joins it");
    call(&mut session, "overviewClose", &[]);
    assert!(session.reader().read().overview_owned().is_none());
    assert!(!session.reader().read().overview());
    let told = service.borrow_mut().overview_effects(&mut session,&metadata);
    assert_eq!(told[0]["state"], Value::Null, "and closing tells JS it is gone");
}

#[test]
fn native_overview_projection_publishes_changes_and_goes_idle_after_close() {
    crate::native_view::services::displays::update(&json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true}]})).unwrap();
    let mut session = Session::default();
    call(&mut session,"setDesktops",&[json!([1,2]),json!(1)]);
    let service = session.desktop_service();
    let reader = service.borrow().chrome_reader();
    let changes = reader.subscribe();
    let metadata = json!({"registry":[],"catalog":[]});
    call(&mut session,"overviewOpen",&[Value::Null]);
    service.borrow_mut().overview_now(&mut session,&metadata);
    assert!(changes.take().is_some());
    assert_eq!(reader.read().as_ref().unwrap()["activeDesktop"],1);
    service.borrow_mut().overview_now(&mut session,&metadata);
    assert!(!changes.pending());
    call(&mut session,"setActiveDesktop",&[json!(2)]);
    service.borrow_mut().overview_now(&mut session,&metadata);
    assert!(changes.take().is_some(),"even empty desktops must update the selection");
    assert_eq!(reader.read().as_ref().unwrap()["activeDesktop"],2);
    call(&mut session,"overviewClose",&[]);
    service.borrow_mut().overview_now(&mut session,&metadata);
    assert!(changes.take().is_some());
    assert!(reader.read().is_none());
    service.borrow_mut().overview_now(&mut session,&metadata);
    assert!(!changes.pending());
}

#[test]
fn native_overview_places_follow_theme_geometry_and_fall_back_when_disabled() {
    crate::native_view::services::displays::update(&json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true}]})).unwrap();
    let mut session = Session::default();
    call(&mut session,"open",&[json!({"app":"files","frame":{"x":50,"y":60,"w":300,"h":200}})]);
    call(&mut session,"toggleMaximize",&[json!("files")]);
    let service = session.desktop_service();
    let mut facts = json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true,
        "work":{"x":40,"y":30,"w":900,"h":600}}],"apps":{}});
    service.borrow_mut().theme_facts(&facts,true);
    call(&mut session,"overviewOpen",&[Value::Null]);
    let metadata = json!({"registry":[{"id":"files"}],"catalog":[]});
    let state = service.borrow_mut().overview_now(&mut session,&metadata);
    assert_eq!(state["nativePlaces"],true);
    let place = session.reader().read().overview_place("files").unwrap();
    assert_eq!(place.dx,state["places"]["files"]["x"].as_f64().unwrap()-40.);
    assert_eq!(place.dy,state["places"]["files"]["y"].as_f64().unwrap()-30.);
    facts["displays"][0]["work"]["x"] = json!(80);
    service.borrow_mut().theme_facts(&facts,true);
    assert!(service.borrow().invalidated());
    service.borrow_mut().effects();
    let update = service.borrow_mut().overview_effects(&mut session,&metadata);
    assert_eq!(update.len(),1,"the maximized thumbnail follows the changed work area");
    assert_ne!(update[0]["state"]["strip"]["cards"][0]["windows"],state["strip"]["cards"][0]["windows"]);
    let moved = session.reader().read().overview_place("files").unwrap();
    assert_eq!(moved.dx,place.dx-40.,"the native transform follows the changed theme area");
    service.borrow_mut().effects();
    assert!(service.borrow_mut().overview_effects(&mut session,&metadata).is_empty());
    assert!(!service.borrow().invalidated(),"updating the native positions settles without an idle loop");
    service.borrow_mut().theme_facts(&facts,false);
    service.borrow_mut().effects();
    assert_eq!(service.borrow_mut().overview_effects(&mut session,&metadata)[0]["state"]["nativePlaces"],false);
    call(&mut session,"overviewClose",&[]);
    assert!(session.reader().read().overview_place("files").is_none());
}

#[test]
fn native_overview_updates_thumbnails_of_windows_on_other_desktops() {
    crate::native_view::services::displays::update(&json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true}]})).unwrap();
    let mut session = Session::default();
    call(&mut session,"setDesktops",&[json!([1,2]),json!(1)]);
    call(&mut session,"open",&[json!({"app":"files","frame":{"x":50,"y":60,"w":300,"h":200}})]);
    call(&mut session,"moveToDesktop",&[json!("files"),json!(2)]);
    let service = session.desktop_service();
    let mut facts = json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true,"work":{"x":0,"y":28,"w":1000,"h":600}}],"apps":{}});
    let metadata = json!({"registry":[{"id":"files"}],"catalog":[]});
    service.borrow_mut().theme_facts(&facts,true);
    call(&mut session,"overviewOpen",&[Value::Null]);
    let initial = service.borrow_mut().overview_now(&mut session,&metadata);
    let initial_x = initial["strip"]["cards"][1]["windows"][0]["x"].as_f64().unwrap();
    service.borrow_mut().effects();
    call(&mut session,"setFrame",&[json!("files"),json!({"x":150,"y":60,"w":300,"h":200})]);
    service.borrow_mut().effects();
    let effects = service.borrow_mut().overview_effects(&mut session,&metadata);
    assert_eq!(effects.len(),1);
    assert!(effects[0]["state"]["list"].as_array().unwrap().is_empty());
    assert!(effects[0]["state"]["strip"]["cards"][1]["windows"][0]["x"].as_f64().unwrap() > initial_x);
    service.borrow_mut().effects();
    assert!(service.borrow_mut().overview_effects(&mut session,&metadata).is_empty());
    facts["apps"]["files"] = json!({"builtin":true});
    service.borrow_mut().theme_facts(&facts,true);
    service.borrow_mut().effects();
    let effects = service.borrow_mut().overview_effects(&mut session,&metadata);
    assert_eq!(effects[0]["state"]["strip"]["cards"][1]["windows"],json!([]),"theme app changes invalidate the thumbnails");
}

#[test]
fn overview_republishes_thumbnail_icons_when_catalog_changes_and_then_idles() {
    crate::native_view::services::displays::update(&json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true}]})).unwrap();
    let mut session = Session::default();
    call(&mut session,"open",&[json!({"app":"files","frame":{"x":50,"y":60,"w":300,"h":200}})]);
    let catalog = session.catalog_store();
    let mut metadata = json!({"registry":[{"id":"files","name":"Files","icon":true,"iconData":{"kind":"image","path":"/old.png"}}],"catalog":[]});
    catalog.set(metadata.clone());
    let service = session.desktop_service();
    let facts = json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true,"work":{"x":0,"y":28,"w":1000,"h":600}}],"apps":{}});
    service.borrow_mut().theme_facts(&facts,true);
    call(&mut session,"overviewOpen",&[Value::Null]);
    let initial = service.borrow_mut().overview_now(&mut session,&metadata);
    assert_eq!(initial["strip"]["cards"][0]["windows"][0]["icon"]["path"],"/old.png");
    assert_eq!(initial["nativeChrome"][0]["title"],"Files");
    service.borrow_mut().effects();
    metadata["registry"][0]["iconData"]["path"] = json!("/new.png");
    assert!(catalog.set(metadata.clone()));
    assert!(service.borrow().invalidated());
    service.borrow_mut().effects();
    let effects = service.borrow_mut().overview_effects(&mut session,&metadata);
    assert_eq!(effects[0]["state"]["strip"]["cards"][0]["windows"][0]["icon"]["path"],"/new.png");
    assert_eq!(effects[0]["state"]["nativeChrome"][0]["icon"]["path"],"/new.png");
    service.borrow_mut().effects();
    assert!(!service.borrow().invalidated());
    assert!(!catalog.set(metadata));
    assert!(!service.borrow().invalidated());
}

#[test]
fn an_overview_js_draws_is_not_the_sessions_and_closing_it_the_old_way_clears_both() {
    let mut session = Session::default();
    call(&mut session, "setOverview", &[json!(true)]);
    assert!(session.reader().read().overview());
    assert!(session.reader().read().overview_owned().is_none(), "setOverview does not create a normal Overview");
    call(&mut session, "overviewOpen", &[json!("notes")]);
    assert_eq!(session.reader().read().overview_owned(), Some(Some("notes")));
    call(&mut session, "setOverview", &[json!(false)]);
    assert!(session.reader().read().overview_owned().is_none());
}

#[test]
fn snap_assist_tracks_native_revisions_facts_and_generation_without_polling() {
    let mut session = Session::default();
    call(&mut session,"open",&[json!({"app":"notes","frame":{"x":20,"y":40,"w":300,"h":200}})]);
    call(&mut session,"open",&[json!({"app":"files","frame":{"x":80,"y":90,"w":300,"h":200}})]);
    let facts = json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true,
        "work":{"x":0,"y":28,"w":1000,"h":600}}],"apps":{},"snap":true});
    session.call("snap",&[facts.clone(),json!("notes"),json!("left")]).unwrap();
    let shared = session.desktop_service();
    let args = json!({"id":"notes","zone":"left","display":1,"layout":[],"facts":facts});
    let opened = shared.borrow_mut().open_assist(&mut session,&args);
    let token = opened["token"].as_u64().unwrap();
    assert_eq!(opened["state"]["list"],json!(["files"]));
    assert_eq!(opened["windowReply"]["state"]["overview"],true);
    assert!(session.reader().read().overview());
    shared.borrow_mut().effects();
    assert!(shared.borrow_mut().assist_effects(&mut session,&json!({})).is_empty());
    {
        let reader = session.reader(); let state = reader.read(); let place = state.overview_place("files").unwrap();
        assert_eq!(place.dx,opened["state"]["places"]["files"]["x"].as_f64().unwrap()-80.);
        assert_eq!(place.dy,opened["state"]["places"]["files"]["y"].as_f64().unwrap()-90.);
    }
    call(&mut session,"setFrame",&[json!("files"),json!({"x":80,"y":90,"w":700,"h":500})]);
    assert!(shared.borrow().invalidated());
    shared.borrow_mut().effects();
    let effects = shared.borrow_mut().assist_effects(&mut session,&json!({}));
    assert_eq!(effects.len(),1);
    assert_eq!(effects[0]["token"],token);
    assert_ne!(effects[0]["state"]["places"]["files"],opened["state"]["places"]["files"]);
    shared.borrow_mut().effects();
    assert!(shared.borrow_mut().assist_effects(&mut session,&json!({})).is_empty(),"unchanged state is not republished");
    assert!(!shared.borrow().invalidated(),"the service becomes idle after handling the revision");
    let mut new_facts = facts.clone();
    new_facts["displays"][0]["work"]["w"] = json!(800);
    shared.borrow_mut().assist_facts(&new_facts);
    assert!(shared.borrow().invalidated(),"theme geometry schedules a native update");
    shared.borrow_mut().effects();
    assert_eq!(shared.borrow_mut().assist_effects(&mut session,&json!({}))[0]["state"]["area"]["w"],400);
    assert!(shared.borrow_mut().close_assist(&mut session,token + 1).is_none());
    assert!(session.reader().read().overview(),"a stale close cannot close the active overview");
    assert!(session.reader().read().overview_place("files").is_some(),"a stale close cannot clear the active layout");
    assert!(shared.borrow_mut().open_assist(&mut session,&json!({"id":"missing"}))["state"].is_null());
    assert!(session.reader().read().overview_place("files").is_some(),"a failed open preserves the active layout");
    assert!(shared.borrow_mut().open_assist(&mut session,&args)["token"].as_u64().unwrap() > token);
    assert!(shared.borrow_mut().close_assist(&mut session,token).is_none());
    call(&mut session,"close",&[json!("notes")]);
    shared.borrow_mut().effects();
    let closed = shared.borrow_mut().assist_effects(&mut session,&json!({}));
    assert_eq!(closed.len(),1);
    assert_ne!(closed[0]["token"],token);
    assert!(closed[0]["state"].is_null());
    assert_eq!(closed[0]["nativeClosed"],true);
    assert!(session.reader().read().overview_place("files").is_none(),"losing the anchor clears native transforms immediately");
    assert!(shared.borrow_mut().assist_effects(&mut session,&json!({})).is_empty());
}

#[test]
fn native_assist_opens_for_sdk_snap_key_and_drag_with_layout_and_isolated_fallback() {
    let facts = json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true,
        "work":{"x":0,"y":28,"w":1000,"h":600}}],"apps":{},"snap":true});
    let mut isolated = Session::default();
    let no_owner = isolated.call("snap",&[facts.clone(),json!("missing"),json!("left"),Value::Null,json!({"nativeAssist":true})]).unwrap();
    assert!(no_owner.get("nativeAssist").is_none(),"an isolated host retains the compatibility path");
    let mut session = Session::default();
    session.activate_services();
    for app in ["notes","files"] { call(&mut session,"open",&[json!({"app":app,"frame":{"x":30,"y":40,"w":300,"h":200}})]); }
    let layout = json!(["left","right"]);
    let reply = session.call("snap",&[facts.clone(),json!("notes"),json!("left"),json!(0),json!({"nativeAssist":true,"layout":layout})]).unwrap();
    assert_eq!(reply["nativeAssist"],true);
    assert!(session.reader().read().overview());
    let effects = session.take_service_effects().unwrap();
    let opening = effects.as_array().unwrap().iter().find(|e|e["kind"]=="snapAssistOpened").unwrap();
    assert_eq!(opening["display"],1);
    assert_eq!(opening["layout"],layout);
    let token = opening["token"].as_u64().unwrap();
    let service = session.desktop_service();
    service.borrow_mut().close_assist(&mut session,token);
    session.call("snap",&[facts.clone(),json!("notes"),json!("restore"),Value::Null]).unwrap();
    let reply = session.call("snapKey",&[facts.clone(),json!("notes"),json!("left"),json!({"nativeAssist":true})]).unwrap();
    assert_eq!(reply["nativeAssist"],true);
    let effects = session.take_service_effects().unwrap();
    let opening = effects.as_array().unwrap().iter().find(|e|e["kind"]=="snapAssistOpened").unwrap();
    assert_eq!(opening["zone"],"left");
    let token = opening["token"].as_u64().unwrap();
    service.borrow_mut().close_assist(&mut session,token);
    session.call("snap",&[facts.clone(),json!("notes"),json!("restore"),Value::Null]).unwrap();
    let grab = json!({"id":"notes","f":{"x":30,"y":40,"w":300,"h":200},"dx":5,"dy":0,"edges":0,
        "zone":"left","pointer":{"x":1,"y":50}});
    let reply = session.call("grabEnd",&[facts,grab,json!({"nativeAssist":true})]).unwrap();
    assert_eq!(reply["nativeAssist"],true);
    let effects = session.take_service_effects().unwrap();
    assert!(effects.as_array().unwrap().iter().any(|e|e["kind"]=="snapAssistOpened" && e["id"]=="notes"));
}

#[test]
fn assist_republishes_native_chrome_when_titles_or_catalog_change() {
    let mut session = Session::default();
    for app in ["notes","files"] { call(&mut session,"open",&[json!({"app":app,"frame":{"x":30,"y":40,"w":300,"h":200}})]); }
    let facts = json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true,"work":{"x":0,"y":28,"w":1000,"h":600}}],"apps":{},"snap":true});
    let catalog = session.catalog_store();
    let mut metadata = json!({"registry":[{"id":"files","name":"Files","icon":true,"iconData":{"kind":"image","path":"/old.png"}}],"catalog":[]});
    catalog.set(metadata.clone());
    session.call("snap",&[facts.clone(),json!("notes"),json!("left")]).unwrap();
    let service = session.desktop_service();
    let opened = service.borrow_mut().open_assist(&mut session,&json!({"id":"notes","zone":"left","display":1,"facts":facts}));
    assert_eq!(opened["state"]["nativeChrome"][0]["title"],"Files");
    service.borrow_mut().effects();
    call(&mut session,"patch",&[json!("files"),json!({"title":"New title"})]);
    service.borrow_mut().effects();
    let effects = service.borrow_mut().assist_effects(&mut session,&metadata);
    assert_eq!(effects[0]["state"]["nativeChrome"][0]["title"],"New title");
    metadata["registry"][0]["iconData"]["path"] = json!("/new.png");
    catalog.set(metadata.clone());
    assert!(service.borrow().invalidated());
    service.borrow_mut().effects();
    let effects = service.borrow_mut().assist_effects(&mut session,&metadata);
    assert_eq!(effects[0]["state"]["nativeChrome"][0]["icon"]["path"],"/new.png");
    service.borrow_mut().effects();
    assert!(service.borrow_mut().assist_effects(&mut session,&metadata).is_empty());
    assert!(!service.borrow().invalidated());
}

#[test]
fn assist_close_clears_only_its_own_transforms() {
    let mut session = Session::default();
    call(&mut session,"open",&[json!({"app":"notes","frame":{"x":20,"y":40,"w":300,"h":200}})]);
    call(&mut session,"open",&[json!({"app":"files","frame":{"x":80,"y":90,"w":300,"h":200}})]);
    let facts = json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true,
        "work":{"x":0,"y":28,"w":1000,"h":600}}],"apps":{},"snap":true});
    session.call("snap",&[facts.clone(),json!("notes"),json!("left")]).unwrap();
    let shared = session.desktop_service();
    let args = json!({"id":"notes","zone":"left","display":1,"layout":[],"facts":facts});
    let token = shared.borrow_mut().open_assist(&mut session,&args)["token"].as_u64().unwrap();
    assert!(session.reader().read().overview_place("files").is_some());
    let revision = session.reader().revision();
    let reply = shared.borrow_mut().close_assist(&mut session,token).unwrap();
    assert_eq!(session.reader().revision(),revision + 1,"the layout and overview close together");
    assert_eq!(reply["state"]["overview"],false);
    assert!(!session.reader().read().overview(),"explicit assist close ends the native overview");
    assert!(session.reader().read().overview_place("files").is_none(),"explicit close clears the layout");
    let token = shared.borrow_mut().open_assist(&mut session,&args)["token"].as_u64().unwrap();
    call(&mut session,"overviewOpen",&[Value::Null]);
    call(&mut session,"setPlaces",&[json!({"files":{"dx":123,"dy":45,"scale":0.5}})]);
    let place = session.reader().read().overview_place("files").unwrap();
    assert!(shared.borrow_mut().open_assist(&mut session,&args)["state"].is_null());
    assert!(shared.borrow_mut().close_assist(&mut session,token).unwrap().is_null());
    assert!(session.reader().read().overview(),"a newer normal Overview remains open");
    assert_eq!(session.reader().read().overview_place("files"),Some(place),"a newer normal Overview retains its layout");
    call(&mut session,"overviewClose",&[]);
    assert!(session.reader().read().overview_place("files").is_none(),"closing the normal Overview clears its own layout");
}

#[test]
fn losing_assist_anchor_closes_the_native_overview_and_publishes_its_reply() {
    let mut session = Session::default();
    for app in ["notes","files"] { call(&mut session,"open",&[json!({"app":app,"frame":{"x":30,"y":40,"w":300,"h":200}})]); }
    let facts = json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true,"work":{"x":0,"y":28,"w":1000,"h":600}}],"apps":{}});
    session.call("snap",&[facts.clone(),json!("notes"),json!("left")]).unwrap();
    let service = session.desktop_service();
    let token = service.borrow_mut().open_assist(&mut session,&json!({"id":"notes","zone":"left","display":1,"facts":facts}))["token"].as_u64().unwrap();
    call(&mut session,"setOverview",&[json!(true)]);
    call(&mut session,"close",&[json!("notes")]);
    service.borrow_mut().effects();
    let revision = session.reader().revision();
    let effects = service.borrow_mut().assist_effects(&mut session,&json!({}));
    assert_eq!(session.reader().revision(),revision + 1,"automatic cleanup updates the flag and layout together");
    assert_eq!(effects.len(),1);
    assert_eq!(effects[0]["token"],token);
    assert_eq!(effects[0]["nativeClosed"],true);
    assert_eq!(effects[0]["windowReply"]["state"]["overview"],false);
    assert!(!session.reader().read().overview());
    assert!(session.reader().read().overview_place("files").is_none());
    assert!(service.borrow_mut().assist_effects(&mut session,&json!({})).is_empty());
}

#[test]
fn external_overview_close_releases_an_active_assist() {
    let mut session = Session::default();
    for app in ["notes","files"] { call(&mut session,"open",&[json!({"app":app,"frame":{"x":30,"y":40,"w":300,"h":200}})]); }
    let facts = json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true,"work":{"x":0,"y":28,"w":1000,"h":600}}],"apps":{}});
    session.call("snap",&[facts.clone(),json!("notes"),json!("left")]).unwrap();
    let service = session.desktop_service();
    let token = service.borrow_mut().open_assist(&mut session,&json!({"id":"notes","zone":"left","display":1,"facts":facts}))["token"].as_u64().unwrap();
    call(&mut session,"setOverview",&[json!(true)]);
    service.borrow_mut().effects();
    assert!(service.borrow_mut().assist_effects(&mut session,&json!({})).is_empty());
    call(&mut session,"setOverview",&[json!(false)]);
    service.borrow_mut().effects();
    let effects = service.borrow_mut().assist_effects(&mut session,&json!({}));
    assert_eq!(effects.len(),1);
    assert_eq!(effects[0]["token"],token);
    assert_eq!(effects[0]["nativeClosed"],true);
    assert!(effects[0]["state"].is_null());
    assert!(session.reader().read().overview_place("files").is_none());
    assert!(!service.borrow().assist_active());
}

#[test]
fn normal_overview_takes_over_from_assist_without_losing_its_layout() {
    crate::native_view::services::displays::update(&json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true}]})).unwrap();
    let mut session = Session::default();
    for app in ["notes","files"] { call(&mut session,"open",&[json!({"app":app,"frame":{"x":30,"y":40,"w":300,"h":200}})]); }
    let facts = json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true,"work":{"x":0,"y":28,"w":1000,"h":600}}],"apps":{}});
    session.call("snap",&[facts.clone(),json!("notes"),json!("left")]).unwrap();
    let service = session.desktop_service();
    let token = service.borrow_mut().open_assist(&mut session,&json!({"id":"notes","zone":"left","display":1,"facts":facts}))["token"].as_u64().unwrap();
    call(&mut session,"setOverview",&[json!(true)]);
    call(&mut session,"overviewOpen",&[Value::Null]);
    call(&mut session,"setPlaces",&[json!({"files":{"dx":123,"dy":45,"scale":0.5}})]);
    let place = session.reader().read().overview_place("files").unwrap();
    let metadata = json!({"registry":[{"id":"notes"},{"id":"files"}],"catalog":[]});
    service.borrow_mut().effects();
    let _ = service.borrow_mut().overview_effects(&mut session,&metadata);
    let effects = service.borrow_mut().assist_effects(&mut session,&metadata);
    assert_eq!(effects.len(),2);
    assert_eq!(effects[0]["token"],token);
    assert_eq!(effects[0]["nativeClosed"],true);
    assert_eq!(effects[1]["kind"],"overviewState");
    assert!(effects[1]["state"].is_object());
    assert!(session.reader().read().overview_owned().is_some());
    assert_eq!(session.reader().read().overview_place("files"),Some(place));
}

#[test]
fn assist_actions_advance_and_close_natively_with_generation_checks() {
    let mut session = Session::default();
    for app in ["notes","files","calculator"] {
        call(&mut session,"open",&[json!({"app":app,"frame":{"x":50,"y":60,"w":300,"h":200}})]);
    }
    let facts = json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true,
        "work":{"x":0,"y":28,"w":1000,"h":600}}],"apps":{},"snap":true});
    session.call("snap",&[facts.clone(),json!("notes"),json!("top-left")]).unwrap();
    let shared = session.desktop_service();
    let args = json!({"id":"notes","zone":"top-left","display":1,"layout":[],"facts":facts});
    let token = shared.borrow_mut().open_assist(&mut session,&args)["token"].as_u64().unwrap();
    call(&mut session,"setOverview",&[json!(true)]);
    let first = shared.borrow_mut().assist_action(&mut session,token,"pick","files");
    let effects = first["effects"].as_array().unwrap();
    assert!(effects.iter().any(|effect|effect["kind"]=="windowModel"));
    let next = effects.iter().find(|effect|effect["kind"]=="snapAssistState").unwrap();
    assert_eq!(next["token"],token);
    let next_token = next["nextToken"].as_u64().unwrap();
    assert!(next_token > token);
    assert_eq!(next["state"]["target"],"bottom-left");
    assert_eq!(session.reader().read().window("files").unwrap().snapped(),Some("top-right"));
    assert!(session.reader().read().overview());
    let revision = session.reader().revision();
    assert!(shared.borrow_mut().assist_action(&mut session,token,"backdrop","")["effects"].is_null());
    assert!(shared.borrow_mut().assist_action(&mut session,next_token,"pick","missing")["effects"].is_null());
    assert_eq!(session.reader().revision(),revision,"stale generations and invalid candidates do nothing");
    let last = shared.borrow_mut().assist_action(&mut session,next_token,"pick","calculator");
    let effects = last["effects"].as_array().unwrap();
    assert!(effects.iter().any(|effect|effect["kind"]=="snapAssistState" && effect["state"].is_null() && effect["nativeClosed"]==true));
    assert_eq!(session.reader().read().window("calculator").unwrap().snapped(),Some("bottom-left"));
    assert!(!session.reader().read().overview());
    assert!(session.reader().read().overview_place("files").is_none());
    session.call("snap",&[facts.clone(),json!("calculator"),json!("restore")]).unwrap();
    let token = shared.borrow_mut().open_assist(&mut session,&args)["token"].as_u64().unwrap();
    call(&mut session,"setOverview",&[json!(true)]);
    let closed = shared.borrow_mut().assist_action(&mut session,token,"backdrop","");
    assert!(closed["effects"].as_array().unwrap().iter().any(|e|e["nativeClosed"]==true));
    assert!(!session.reader().read().overview());
}

#[test]
fn native_assist_transforms_are_relative_to_a_maximized_windows_work_area() {
    let mut session = Session::default();
    call(&mut session,"open",&[json!({"app":"files","frame":{"x":100,"y":100,"w":400,"h":300}})]);
    call(&mut session,"toggleMaximize",&[json!("files")]);
    let facts = crate::winmodel::Facts::from_value(&json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,
        "work":{"x":50,"y":28,"w":900,"h":600},"main":true}],"apps":{}}));
    let layout = json!({"places":{"files":{"x":310,"y":150,"scale":0.4},"missing":{"x":1,"y":2,"scale":0.5}}});
    session.set_overview_places(&facts,&layout);
    let reader = session.reader(); let state = reader.read();
    let place = state.overview_place("files").unwrap();
    assert_eq!((place.dx,place.dy,place.scale),(260.,122.,0.4));
    assert!(state.overview_place("missing").is_none());
}
