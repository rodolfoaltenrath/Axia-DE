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
    assert!(service.borrow_mut().frames.as_mut().unwrap().bind("linux#7",frame_node,Plan::default(),true));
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
    assert!(service.borrow_mut().frames.as_mut().unwrap().bind("linux#7",0,Plan::default(),false));
    scene::destroy(root);
    let _ = std::fs::remove_dir_all(home);
}
