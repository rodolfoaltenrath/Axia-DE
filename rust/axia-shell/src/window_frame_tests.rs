use super::*;

fn shell() -> Value {
    json!({ "windowBg": "#202020", "windowBorder": "rgba(255,255,255,0.1)", "titleBg": "#303030" })
}

fn plain(plan: Plan, csd: bool, focused: bool, maximized: bool, fullscreen: bool) -> Value {
    style_of(plan, csd, focused, maximized, fullscreen, &shell(), &json!({}), &Value::Null)
}

#[test]
fn a_colour_laid_over_an_opaque_one_becomes_one_opaque_colour() {
    assert_eq!(solid_over("rgba(255,255,255,0.1)", "#303030"), "rgb(69, 69, 69)");
    assert_eq!(solid_over("rgb(10,20,30)", "#000000"), "rgb(10, 20, 30)");
    // what it can't read stays as it was
    assert_eq!(solid_over("transparent", "#303030"), "transparent");
    assert_eq!(solid_over("rgba(1,2,3,0.5)", "red"), "rgba(1,2,3,0.5)");
}

#[test]
fn a_window_the_theme_draws_gets_the_palette_and_a_deeper_shadow_while_focused() {
    let focused = plain(Plan::default(), false, true, false, false);
    assert_eq!(focused["borderRadius"], 12);
    assert_eq!(focused["backgroundColor"], "#202020");
    assert_eq!(focused["border"], "1px solid rgba(255,255,255,0.1)");
    assert_eq!(focused["overflow"], "hidden");
    assert_eq!(focused["boxShadow"], "0 24px 56px rgba(0,0,0,0.55)");
    assert_eq!(plain(Plan::default(), false, false, false, false)["boxShadow"], "0 10px 28px rgba(0,0,0,0.32)");
}

#[test]
fn a_transparent_app_has_no_background_and_an_opaque_border() {
    let style = plain(Plan { own: false, transparent: true }, false, true, false, false);
    assert_eq!(style["backgroundColor"], "transparent");
    assert_eq!(style["border"], "1px solid rgb(69, 69, 69)");
}

#[test]
fn a_client_that_draws_its_own_frame_has_only_the_shadow() {
    let style = plain(Plan::default(), true, true, false, false);
    assert_eq!(style, json!({ "boxShadow": "0 24px 56px rgba(0,0,0,0.5)" }));
    assert_eq!(plain(Plan::default(), true, false, false, false)["boxShadow"], "0 10px 28px rgba(0,0,0,0.3)");
}

#[test]
fn an_app_the_theme_frames_itself_also_gets_the_radius_and_the_clipping() {
    let own = Plan { own: true, transparent: false };
    let style = plain(own, false, false, false, false);
    assert_eq!(style["borderRadius"], 12);
    assert_eq!(style["overflow"], "hidden");
    assert!(style.get("backgroundColor").is_none());
    assert_eq!(plain(own, false, false, true, true)["borderRadius"], 0);
}

#[test]
fn a_maximized_window_has_square_top_corners_unless_it_is_fullscreen() {
    let maximized = plain(Plan::default(), false, true, true, false);
    assert_eq!(maximized["borderTopLeftRadius"], 0);
    assert_eq!(maximized["borderBottomRightRadius"], 12);
    let fullscreen = plain(Plan::default(), false, true, true, true);
    assert_eq!(fullscreen["borderRadius"], 0);
    assert!(fullscreen.get("borderTopLeftRadius").is_none());
}

#[test]
fn a_files_dialog_brings_its_own_frame_and_palette() {
    let chrome = json!({ "schema": 1, "buttons": [], "radius": 18, "shadowFocused": "0 1px 2px red", "tokens": { "windowBg": "#fafafa", "windowBorder": "#ddd" } });
    let style = style_of(Plan::default(), false, true, false, false, &shell(), &json!({}), &chrome);
    assert_eq!(style["borderRadius"], 18);
    assert_eq!(style["backgroundColor"], "#fafafa");
    assert_eq!(style["border"], "1px solid #ddd");
    assert_eq!(style["boxShadow"], "0 1px 2px red");
    // what the dialog doesn't set comes from the shell
    let partial = json!({ "schema": 1, "buttons": [], "tokens": { "windowBg": "#fafafa" } });
    let style = style_of(Plan::default(), false, false, false, false, &shell(), &json!({}), &partial);
    assert_eq!(style["borderRadius"], 12);
    assert_eq!(style["border"], "1px solid rgba(255,255,255,0.1)");
    assert_eq!(style["boxShadow"], "0 10px 28px rgba(0,0,0,0.32)");
}

#[test]
fn native_visibility_tracks_desktops_overview_and_the_minimize_animation() {
    let root = scene::create(scene::VIEW);
    let outer = scene::create(scene::VIEW);
    let inner = scene::create(scene::VIEW);
    assert!(scene::insert(root,outer,0));
    assert!(scene::insert(outer,inner,0));
    let mut session = crate::winmodel::Session::default();
    session.debug_load(&[json!({"id":"notes","app":"notes","x":0,"y":0,"w":400,"h":300,"desktop":1})]);
    let service = session.desktop_service();
    let home = std::env::temp_dir().join(format!("axia-frame-visibility-{}",std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    service.borrow_mut().bind_settings(home.to_str().unwrap());
    let bind = |leaving| assert!(service.borrow_mut().frames.as_mut().unwrap().bind("notes",inner,Plan::default(),false,true,leaving,false,false,false,false));
    let paint = || { let mut service=service.borrow_mut(); let frames=service.frames.as_mut().unwrap(); frames.touch(); frames.paint(); };
    bind(false);
    assert_eq!(scene::test_display_none(outer),Some(false));
    session.call("minimize",&[json!({}),json!("notes")]).unwrap(); paint();
    assert_eq!(scene::test_display_none(outer),Some(true));
    bind(true);
    assert_eq!(scene::test_display_none(outer),Some(false),"the leaving animation remains visible");
    bind(false);
    assert_eq!(scene::test_display_none(outer),Some(true));
    session.call("setPlaces",&[json!({}),json!({"notes":{"dx":0,"dy":0,"scale":0.5}})]).unwrap(); paint();
    assert_eq!(scene::test_display_none(outer),Some(false),"a minimized Overview window is shown");
    session.call("setDesktops",&[json!({}),json!([1,2]),json!(2)]).unwrap(); paint();
    assert_eq!(scene::test_display_none(outer),Some(true),"another desktop stays hidden even during Overview");
    session.call("setActiveDesktop",&[json!({}),json!(1)]).unwrap(); paint();
    assert_eq!(scene::test_display_none(outer),Some(false));
    session.call("setPlaces",&[json!({}),json!({})]).unwrap(); paint();
    assert_eq!(scene::test_display_none(outer),Some(true));
    session.call("focus",&[json!({}),json!("notes")]).unwrap(); paint();
    assert_eq!(scene::test_display_none(outer),Some(false),"restoring makes the window visible");
    let replacement = scene::create(scene::VIEW);
    assert!(scene::insert(root,replacement,0));
    assert!(scene::insert(replacement,inner,0));
    session.call("minimize",&[json!({}),json!("notes")]).unwrap(); paint();
    assert_eq!(scene::test_display_none(replacement),Some(true),"a reparented frame updates its current outer node");
    assert_eq!(scene::test_display_none(outer),Some(false),"the former parent is not changed");
    scene::destroy(root);
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn native_overview_input_follows_places_and_reparenting() {
    let root=scene::create(scene::VIEW);let outer=scene::create(scene::VIEW);let inner=scene::create(scene::VIEW);
    assert!(scene::insert(root,outer,0));assert!(scene::insert(outer,inner,0));
    let mut session=crate::winmodel::Session::default();
    session.debug_load(&[json!({"id":"notes","app":"notes","x":0,"y":0,"w":400,"h":300,"desktop":1})]);
    let service=session.desktop_service();
    let home=std::env::temp_dir().join(format!("axia-frame-input-{}",std::process::id()));
    std::fs::create_dir_all(&home).unwrap();service.borrow_mut().bind_settings(home.to_str().unwrap());
    let paint=|| {let mut service=service.borrow_mut();let frames=service.frames.as_mut().unwrap();frames.touch();frames.paint();};
    assert!(service.borrow_mut().frames.as_mut().unwrap().bind("notes",inner,Plan::default(),false,false,false,false,true,false,false));
    assert_eq!(scene::test_pointer_mode(outer),Some(0));
    session.call("setPlaces",&[json!({}),json!({"notes":{"dx":20,"dy":30,"scale":0.5}})]).unwrap();paint();
    assert_eq!(scene::test_pointer_mode(outer),Some(2),"the Overview passes through the outer box");
    let replacement=scene::create(scene::VIEW);assert!(scene::insert(root,replacement,0));assert!(scene::insert(replacement,inner,0));paint();
    assert_eq!(scene::test_pointer_mode(replacement),Some(2),"a new parent gets the current mode");
    assert_eq!(scene::test_pointer_mode(outer),Some(0),"the former parent no longer passes through");
    session.call("setPlaces",&[json!({}),json!({})]).unwrap();paint();
    assert_eq!(scene::test_pointer_mode(replacement),Some(0),"closing the Overview restores normal hit testing");
    session.call("setPlaces",&[json!({}),json!({"notes":{"dx":20,"dy":30,"scale":0.5}})]).unwrap();paint();
    assert!(service.borrow_mut().frames.as_mut().unwrap().bind("notes",0,Plan::default(),false,false,false,false,false,false,false));
    assert_eq!(scene::test_pointer_mode(replacement),Some(0),"unbinding restores the former parent");
    scene::destroy(root);let _=std::fs::remove_dir_all(home);
}

#[test]
fn native_geometry_tracks_window_work_area_and_overview() {
    let root=scene::create(scene::VIEW);let outer=scene::create(scene::VIEW);let inner=scene::create(scene::VIEW);
    assert!(scene::insert(root,outer,0));assert!(scene::insert(outer,inner,0));
    let mut session=crate::winmodel::Session::default();
    session.debug_load(&[json!({"id":"notes","app":"notes","x":100,"y":80,"w":400,"h":300,"desktop":1})]);
    let service=session.desktop_service();let home=std::env::temp_dir().join(format!("axia-frame-geometry-{}",std::process::id()));
    std::fs::create_dir_all(&home).unwrap();service.borrow_mut().bind_settings(home.to_str().unwrap());
    let facts=json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":800,"work":{"x":10,"y":28,"w":980,"h":700}}],"apps":{}});
    service.borrow_mut().theme_facts(&facts,true);
    assert!(service.borrow().has_frame_geometry());
    assert!(service.borrow_mut().frames.as_mut().unwrap().bind("notes",inner,Plan::default(),false,false,false,false,false,true,true));
    let paint=|| {let mut service=service.borrow_mut();let frames=service.frames.as_mut().unwrap();frames.touch();frames.paint();};
    assert_eq!(scene::test_box_style(outer),Some((94.,74.,412.,312.)));
    session.call("setPlaces",&[facts.clone(),json!({"notes":{"dx":50,"dy":20,"scale":0.5}})]).unwrap();paint();
    assert_eq!(scene::test_box_style(outer),Some((100.,80.,400.,300.)));
    session.call("setPlaces",&[facts.clone(),json!({})]).unwrap();
    session.call("toggleMaximize",&[facts.clone(),json!("notes")]).unwrap();paint();
    assert_eq!(scene::test_box_style(outer),Some((10.,28.,980.,700.)));
    let mut updated=facts.clone();updated["displays"][0]["work"]["y"]=json!(40);updated["displays"][0]["work"]["h"]=json!(650);
    service.borrow_mut().theme_facts(&updated,false);
    {let mut service=service.borrow_mut();service.frames.as_mut().unwrap().paint();}
    assert_eq!(scene::test_box_style(outer),Some((10.,40.,980.,650.)),"work-area changes update even without snap");
    assert!(service.borrow().has_frame_geometry());
    updated["displays"].as_array_mut().unwrap().push(json!({"id":2,"x":-1000,"y":0,"w":1000,"h":800,
        "work":{"x":-990,"y":25,"w":980,"h":730}}));
    service.borrow_mut().theme_facts(&updated,true);
    session.call("toggleMaximize",&[updated.clone(),json!("notes")]).unwrap();
    session.call("setFrame",&[updated.clone(),json!("notes"),json!({"x":-800,"y":100,"w":400,"h":300})]).unwrap();
    session.call("toggleMaximize",&[updated.clone(),json!("notes")]).unwrap();paint();
    assert_eq!(scene::test_box_style(outer),Some((-990.,25.,980.,730.)),"maximized windows use their own monitor's work area");
    session.call("toggleMaximize",&[updated.clone(),json!("notes")]).unwrap();
    assert!(service.borrow_mut().frames.as_mut().unwrap().bind("notes",inner,Plan::default(),false,false,false,false,false,true,false));
    assert_eq!(scene::test_box_style(outer),Some((-800.,100.,400.,300.)),"non-resizable frames have no invisible margin");
    assert!(service.borrow_mut().frames.as_mut().unwrap().bind("notes",inner,Plan::default(),false,false,false,false,false,true,true));
    service.borrow_mut().theme_facts(&json!({"displays":[]}),false);
    assert!(!service.borrow().has_frame_geometry(),"invalid facts return ownership to the theme");
    {let mut service=service.borrow_mut();service.frames.as_mut().unwrap().paint();}
    assert_eq!(scene::test_box_style(inner).map(|v|(v.0,v.1)),Some((6.,6.)),"inner margins remain stable until the theme takes over");
    scene::destroy(root);let _=std::fs::remove_dir_all(home);
}

#[test]
fn resize_zones_belong_to_the_frame_and_revalidate_the_window() {
    let root=scene::create(scene::VIEW);
    let outer=scene::create(scene::VIEW);
    let inner=scene::create(scene::VIEW);
    assert!(scene::insert(root,outer,0));
    assert!(scene::insert(outer,inner,0));
    let mut session=crate::winmodel::Session::default();
    session.debug_load(&[
        json!({"id":"notes","app":"notes","x":0,"y":0,"w":400,"h":300,"desktop":1}),
        json!({"id":"other","app":"notes","x":500,"y":0,"w":200,"h":200,"desktop":1}),
    ]);
    let service=session.desktop_service();
    let home=std::env::temp_dir().join(format!("axia-frame-grips-{}",std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    service.borrow_mut().bind_settings(home.to_str().unwrap());
    {
        let mut service=service.borrow_mut();
        let frames=service.frames.as_mut().unwrap();
        frames.set_grip_owner(session.downgrade());
        assert!(frames.bind("notes",inner,Plan::default(),false,false,false,true,false,false,false));
    }
    let _ = session.take_service_effects();
    let first=scene::next_sibling(inner);
    assert_ne!(first,0);
    assert_eq!(unsafe { crate::native_view::axia_view_pointer(c"down".as_ptr(),first,0.,0.,0) },-outer);
    assert_eq!(unsafe { crate::native_view::axia_view_pointer(c"move".as_ptr(),first,0.,0.,0) },outer);
    assert_eq!(session.reader().read().focused_window(),Some("notes"));
    let effects=session.take_service_effects().unwrap();
    assert_eq!(effects[0]["kind"],"windowModel");
    assert_eq!(effects[0]["reply"]["state"]["views"]["front"],"notes");
    assert_eq!(effects[1],json!({"kind":"shellResize","id":"notes","edges":1}));
    let revision=session.reader().revision();
    assert!(grip_pointer("down",first));
    assert_eq!(session.reader().revision(),revision,"pressing the focused window does not change its revision");
    assert_eq!(session.take_service_effects().unwrap(),json!([{"kind":"shellResize","id":"notes","edges":1}]));
    session.call("toggleMaximize",&[json!({}),json!("notes")]).unwrap();
    let _ = session.take_service_effects();
    assert!(grip_pointer("down",first),"a stale node is consumed before the next paint");
    assert!(session.take_service_effects().is_none(),"a maximized window cannot begin a stale resize");
    { let mut service=service.borrow_mut(); let frames=service.frames.as_mut().unwrap(); frames.touch(); frames.paint(); }
    assert!(!grip_pointer("down",first));
    assert_eq!(scene::next_sibling(inner),0);
    session.call("toggleMaximize",&[json!({}),json!("notes")]).unwrap();
    { let mut service=service.borrow_mut(); let frames=service.frames.as_mut().unwrap(); frames.touch(); frames.paint(); }
    assert_ne!(scene::next_sibling(inner),0);
    session.call("setPlaces",&[json!({}),json!({"notes":{"dx":0,"dy":0,"scale":0.5}})]).unwrap();
    { let mut service=service.borrow_mut(); let frames=service.frames.as_mut().unwrap(); frames.touch(); frames.paint(); }
    assert_eq!(scene::next_sibling(inner),0,"Overview windows have no resize zones");
    session.call("setPlaces",&[json!({}),json!({})]).unwrap();
    { let mut service=service.borrow_mut(); let frames=service.frames.as_mut().unwrap(); frames.touch(); frames.paint();
      assert!(frames.bind("notes",inner,Plan::default(),false,false,false,false,false,false,false)); }
    assert_eq!(scene::next_sibling(inner),0,"non-resizable windows have no resize zones");
    scene::destroy(root);
    let _=std::fs::remove_dir_all(home);
}

#[test]
fn resize_plan_uses_current_display_minimums_and_bound_snapped_neighbours() {
    let root=scene::create(scene::VIEW);
    let mut session=crate::winmodel::Session::default();
    session.debug_load(&[
        json!({"id":"left","app":"notes","x":0,"y":30,"w":500,"h":700,"desktop":1,"snapped":"left","restore":{"x":10,"y":50,"w":300,"h":200}}),
        json!({"id":"right","app":"files","x":500,"y":30,"w":500,"h":700,"desktop":1,"snapped":"right"}),
        json!({"id":"offscreen","app":"notes","x":-900,"y":30,"w":300,"h":400,"desktop":1,"snapped":"left"}),
    ]);
    let service=session.desktop_service();
    let home=std::env::temp_dir().join(format!("axia-resize-plan-{}",std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let facts=json!({"displays":[
        {"id":2,"x":-1000,"y":0,"w":1000,"h":800,"work":{"x":-1000,"y":20,"w":1000,"h":780}},
        {"id":1,"x":0,"y":0,"w":1000,"h":800,"main":true,"work":{"x":0,"y":30,"w":1000,"h":700}}],
        "apps":{"notes":{"minSize":[200,140]},"files":{"minSize":[350,200]}},"snap":true,"resizeRevision":17});
    service.borrow_mut().bind_settings(home.to_str().unwrap());
    service.borrow_mut().theme_facts(&facts,true);
    let make_node=|| {let outer=scene::create(scene::VIEW);let inner=scene::create(scene::VIEW);
        assert!(scene::insert(root,outer,0));assert!(scene::insert(outer,inner,0));(outer,inner)};
    let (left,left_inner)=make_node();let (right,right_inner)=make_node();
    {
        let mut service=service.borrow_mut();let frames=service.frames.as_mut().unwrap();
        assert!(frames.bind("left",left_inner,Plan::default(),false,false,false,true,false,false,false));
        assert!(frames.resize_plan("left",&crate::winmodel::Facts::from_value(&facts)).is_none(),"missing linked binding falls back");
        assert!(frames.bind("right",right_inner,Plan::default(),false,false,false,true,false,false,false));
    }
    let plan=service.borrow().resize_plan("left").unwrap();
    assert_eq!(plan["node"],left);
    assert_eq!(plan["factsRevision"],17);
    assert_eq!(plan["active"],1);
    assert_eq!(plan["overview"],false);
    assert_eq!(plan["windows"].as_array().unwrap().len(),3);
    assert_eq!(plan["frame"],json!({"x":0,"y":30,"w":500,"h":700}));
    assert_eq!(plan["opts"],json!({"inset":6,"minW":200.,"minH":140.,"minTop":30.,
        "areas":[{"x":-1000.,"w":1000.,"y":20.},{"x":0.,"w":1000.,"y":30.}],
        "links":[{"id":"right","node":right,"inset":6,"minW":350.,"minH":200.}],
        "area":{"x":0,"y":30,"w":1000,"h":700}}));
    let stamp=json!({"node":left,"inset":6,"factsRevision":17,"active":plan["active"],"overview":plan["overview"],
        "frame":plan["frame"],"windows":plan["windows"],"bindings":[{"id":"left","node":left,"inset":6},{"id":"right","node":right,"inset":6}]});
    service.borrow_mut().set_atomic_resize(true);
    assert!(service.borrow_mut().prepare_resize("left").is_some());
    assert_eq!(service.borrow_mut().take_checked_resize("left",&stamp),Some(plan.clone()));
    assert!(service.borrow_mut().take_checked_resize("left",&stamp).is_none(),"a press is consumed once");
    for key in ["node","inset","factsRevision","active","overview","windows","bindings","frame"] {
        let mut stale=stamp.clone();stale[key]=Value::Null;
        assert!(service.borrow_mut().prepare_resize("left").is_some());
        assert!(service.borrow_mut().take_checked_resize("left",&stale).is_none(),"{key} must be current");
    }
    let mut stale=stamp.clone();stale["bindings"][1]["node"]=json!(9999);
    assert!(service.borrow_mut().prepare_resize("left").is_some());
    assert!(service.borrow_mut().take_checked_resize("left",&stale).is_none(),"linked bindings must match");
    let mut stale=stamp.clone();stale["windows"][1]["rev"]=json!(9999);
    assert!(service.borrow_mut().prepare_resize("left").is_some());
    assert!(service.borrow_mut().take_checked_resize("left",&stale).is_none(),"all window revisions must match");
    assert!(service.borrow_mut().prepare_resize("left").is_some());
    service.borrow_mut().set_atomic_resize(false);
    assert!(service.borrow_mut().take_checked_resize("left",&stamp).is_none(),"disabled capability invalidates a press");
    service.borrow_mut().set_atomic_resize(true);
    let moving=service.borrow().move_plan("left",true).unwrap();
    assert_eq!(moving["node"],left);assert_eq!(moving["opts"]["inset"],6);
    assert_eq!(moving["opts"]["snap"].as_array().unwrap().len(),2);
    assert_eq!(moving["frame"],plan["frame"]);
    assert!(service.borrow().move_plan("left",false).unwrap()["opts"].get("snap").is_none());
    assert_eq!(service.borrow().move_plan("left",true).unwrap()["opts"]["detach"],json!({"w":312.,"h":212.}));
    let stamp=json!({"node":moving["node"],"inset":moving["opts"]["inset"],"revision":moving["revision"],
        "factsRevision":moving["factsRevision"],"raw":moving["raw"],"maximized":moving["maximized"]});
    assert_eq!(service.borrow().checked_move("left",true,&stamp),Some(moving.clone()));
    for key in ["node","inset","revision","factsRevision","maximized"] {
        let mut stale=stamp.clone();stale[key]=Value::Null;
        assert!(service.borrow().checked_move("left",true,&stale).is_none(),"{key} must be current");
    }
    for key in ["x","y","w","h"] {
        let mut stale=stamp.clone();stale["raw"][key]=json!(-999);
        assert!(service.borrow().checked_move("left",true,&stale).is_none(),"{key} must be current");
    }
    assert!(service.borrow().checked_move("right",true,&stamp).is_none());
    session.call("toggleMaximize",&[facts.clone(),json!("left")]).unwrap();
    assert!(service.borrow().checked_move("left",true,&stamp).is_none(),"maximization invalidates the stamp");
    let maximized=service.borrow().move_plan("left",true).unwrap();
    assert_eq!(maximized["frame"],json!({"x":0,"y":30,"w":1000,"h":700}));
    assert_eq!(maximized["opts"]["inset"],0);
    assert_eq!(maximized["opts"]["detach"],json!({"w":300.,"h":200.}));
    session.call("toggleMaximize",&[facts.clone(),json!("left")]).unwrap();
    assert!(service.borrow_mut().prepare_move("left",true).is_some());
    assert!(service.borrow_mut().take_move("left").is_some());
    assert!(service.borrow_mut().take_move("left").is_none(),"a move plan is consumed once");
    assert!(service.borrow_mut().prepare_move("left",true).is_some());
    service.borrow_mut().discard_move();
    assert!(service.borrow_mut().take_move("left").is_none(),"an atomic start discards a pending legacy plan");
    assert!(service.borrow_mut().prepare_move("left",false).is_some());
    assert!(service.borrow_mut().take_move("right").is_none(),"a move cannot be redirected to another window");
    assert!(service.borrow_mut().prepare_move("left",true).is_some());
    let mut changed_facts=facts.clone();changed_facts["resizeRevision"]=json!(18);
    service.borrow_mut().theme_facts(&changed_facts,true);
    assert!(service.borrow_mut().take_move("left").is_none(),"new theme facts invalidate a move plan");
    service.borrow_mut().theme_facts(&facts,true);
    assert!(service.borrow_mut().prepare_move("left",true).is_some());
    session.call("toggleMaximize",&[facts.clone(),json!("left")]).unwrap();
    assert!(service.borrow_mut().take_move("left").is_none(),"a later window change invalidates a move plan");
    session.call("toggleMaximize",&[facts.clone(),json!("left")]).unwrap();
    assert!(service.borrow_mut().prepare_resize("left").is_some());
    assert!(service.borrow_mut().take_resize("left").is_some());
    assert!(service.borrow_mut().take_resize("left").is_none(),"a plan is consumed once");
    assert!(service.borrow_mut().prepare_resize("left").is_some());
    session.call("minimize",&[json!({}),json!("right")]).unwrap();
    assert!(service.borrow_mut().take_resize("left").is_none(),"a later native window change invalidates the queued plan");
    assert!(service.borrow().resize_plan("left").unwrap()["opts"].get("links").is_none());
    session.call("setPlaces",&[json!({}),json!({"left":{"dx":0,"dy":0,"scale":0.5}})]).unwrap();
    assert!(service.borrow().resize_plan("left").is_none(),"Overview cannot begin a resize");
    session.call("setPlaces",&[json!({}),json!({})]).unwrap();
    service.borrow_mut().theme_facts(&facts,false);
    assert!(service.borrow().resize_plan("left").is_none(),"unsynchronized theme data falls back");
    scene::destroy(root);
    let _=std::fs::remove_dir_all(home);
}

#[test]
fn native_placeholder_is_owned_by_the_bound_frame_and_keeps_siblings() {
    let root = scene::create(scene::VIEW);
    scene::set_test_root(root);
    let frame_node = scene::create(scene::VIEW);
    let sibling = scene::create(scene::VIEW);
    assert!(scene::insert(root,frame_node,0));
    assert!(scene::insert(frame_node,sibling,0));
    crate::native_view::services::displays::update(&json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true}]})).unwrap();
    let home = std::env::temp_dir().join(format!("axia-frame-placeholder-{}",std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let mut session = crate::winmodel::Session::default();
    session.debug_load(&[json!({"id":"linux#7","app":"linux","title":"Example","x":0,"y":0,"w":400,"h":300,"desktop":1,"minimized":true,"args":{"surface":7,"appId":"org.example"}})]);
    let service = session.desktop_service();
    service.borrow_mut().bind_settings(home.to_str().unwrap());
    let facts = json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true,"work":{"x":0,"y":28,"w":1000,"h":600}}],"apps":{},"snap":true});
    let metadata = json!({"registry":[],"catalog":[]});
    service.borrow_mut().theme_facts(&facts,true);
    assert!(service.borrow_mut().frames.as_mut().unwrap().bind("linux#7",frame_node,Plan::default(),true,false,false,false,false,false,false));
    session.call("overviewOpen",&[json!({}),Value::Null]).unwrap();
    let projection = service.borrow_mut().overview_now(&mut session,&metadata);
    assert_eq!(projection["nativePlaceholderResident"],true);
    service.borrow_mut().effects();
    let status = service.borrow().frames.as_ref().unwrap().placeholder_status("linux#7");
    let placeholder = status["node"].as_i64().unwrap() as i32;
    assert_ne!(status["handle"],0);
    assert_eq!(scene::parent(placeholder),frame_node);
    assert_eq!(scene::first_child(frame_node),placeholder,"it must be behind the app's children");
    assert_eq!(scene::parent(sibling),frame_node);
    assert_eq!(unsafe { crate::winmodel::axia_windows_bind_fx(&session,c"linux#7".as_ptr(),frame_node,0) },1);
    assert_eq!(service.borrow().frames.as_ref().unwrap().placeholder_status("linux#7")["handle"],0,"a compatibility frame releases the native child");
    assert_eq!(scene::first_child(frame_node),sibling);
    assert_eq!(unsafe { crate::winmodel::axia_windows_bind_fx(&session,c"linux#7".as_ptr(),frame_node,12) },1);
    assert_ne!(service.borrow().frames.as_ref().unwrap().placeholder_status("linux#7")["handle"],0);
    session.call("setArgs",&[json!({}),json!("linux#7"),json!({"surface":0})]).unwrap();
    service.borrow_mut().effects();
    assert_eq!(service.borrow().frames.as_ref().unwrap().placeholder_status("linux#7")["handle"],0);
    assert_eq!(scene::first_child(frame_node),sibling);
    assert!(service.borrow_mut().frames.as_mut().unwrap().bind("linux#7",0,Plan::default(),false,false,false,false,false,false,false));
    scene::destroy(root);
    let _ = std::fs::remove_dir_all(home);
}
