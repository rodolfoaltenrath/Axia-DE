use super::*;
use crate::app_control::Controller;
use std::time::Instant;
#[path = "shell_window_input_tests.rs"]
mod window_input;
#[path = "shell_launch_input_tests.rs"]
mod launch_input;
#[path = "shell_desktop_input_tests.rs"]
mod desktop_input;
#[path = "shell_swipe_tests.rs"]
mod swipe_input;

fn fixture() -> (Session,Controller,i32) {
    fixture_home(None)
}
fn fixture_home(home: Option<&str>) -> (Session,Controller,i32) {
    let root = scene::create(scene::VIEW);
    scene::set_test_root(root);
    super::super::services::displays::update(&json!({"displays":[{"id":1,"x":0,"y":0,"w":640,"h":700,"main":true}]})).unwrap();
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    super::super::with(|registry| { registry.assets = assets.to_str().unwrap().into(); registry.home = home.map(Into::into); });
    let mut session = Session::default();
    for app in ["files","notes","calculator"] { session.call("open",&[json!({}),json!({"app":app})]).unwrap(); }
    session.activate_services();
    let mut control = Controller::new(session.clone());
    control.request(&json!({"cmd":"metadata","catalog":[],"registry":[{"id":"files","name":"Files"},{"id":"notes","name":"Notes"},{"id":"calculator","name":"Calculator"}]}));
    assert_eq!(control.request(&json!({"cmd":"shellRoot","node":root}))["bound"],true);
    (session,control,root)
}

struct InputHome(String);
impl Drop for InputHome { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }
fn input_fixture(name: &str, profile: &str) -> (InputHome,Session,Controller,i32) {
    let home = InputHome(std::env::temp_dir().join(format!("axia-input-{name}-{}",std::process::id())).to_str().unwrap().into());
    std::fs::create_dir_all(&home.0).unwrap();
    let initialized = crate::settings::with(&home.0,|settings|settings.command(&json!({"cmd":"initialize","text":json!({"schema":3,"shortcutProfile":profile}).to_string()})));
    assert!(initialized.get("error").is_none());
    let (session,control,root) = fixture_home(Some(&home.0));
    (home,session,control,root)
}

#[test]
fn physical_switcher_keys_own_repeats_fast_commit_and_late_releases() {
    let (_home,mut session,mut control,root) = input_fixture("releases","macos");
    assert_eq!(session.physical_key(15,1,"Tab",16,false),0,"the theme has not enabled shortcuts");
    assert_eq!(session.physical_key(125,1,"Meta",16,true),0);
    assert_eq!(session.physical_key(15,1,"Tab",16,true),1);
    let first = control.request(&json!({"cmd":"switcherStatus"}))["nonce"].as_u64().unwrap();
    assert_eq!(handle(&mut control),0);
    assert_eq!(session.physical_key(125,0,"Meta",0,true),3);
    tick(&mut session);
    assert_eq!(session.reader().read().focused_window(),Some("notes"));
    assert_eq!(session.physical_key(15,2,"Tab",0,true),1);
    assert_eq!(session.physical_key(15,0,"Tab",0,true),1);
    assert_eq!(session.physical_key(15,0,"Tab",0,true),0,"a release is claimed only once");
    assert_eq!(session.physical_key(15,1,"Tab",17,true),1);
    tick(&mut session);
    assert_eq!(session.physical_key(15,2,"Tab",17,true),1,"repeat steps instead of opening a second nonce");
    assert!(control.request(&json!({"cmd":"switcherStatus"}))["nonce"].as_u64().unwrap()>first);
    assert_eq!(session.physical_key(1,1,"Escape",17,true),1);
    assert!(!control.request(&json!({"cmd":"switcherStatus"}))["opened"].as_bool().unwrap());
    assert_eq!(session.physical_key(1,0,"Escape",17,true),1);
    assert_eq!(session.physical_key(125,0,"Meta",1,true),3,"must not become a Super tap after Escape");
    assert_eq!(session.physical_key(42,0,"Shift",0,true),3);
    assert_eq!(session.physical_key(15,0,"Tab",0,true),1);
    assert_eq!(session.physical_key(30,1,"a",0,true),0);
    tick(&mut session);
    let effects = session.take_service_effects().unwrap();
    let keyboard = effects.as_array().unwrap().iter().position(|effect|effect["kind"]=="shellKeyboard").unwrap();
    assert!(effects.as_array().unwrap().iter().enumerate().all(|(index,effect)|!effect["reply"]["state"].is_object() || index<keyboard));
    assert!(session.service_wait(Instant::now()).is_none());
    scene::destroy(root);
}

#[test]
fn physical_activation_and_profile_cancellation_read_native_preferences() {
    let (home,mut session,mut control,root) = input_fixture("profiles","linux");
    assert_eq!(session.physical_key(15,1,"Tab",6,true),0,"Ctrl+Alt+Tab is not reserved");
    assert_eq!(session.physical_key(15,1,"Tab",12,true),0,"AltGr is not Alt");
    assert_eq!(session.physical_key(15,1,"Tab",4,true),1);
    tick(&mut session);
    crate::settings::with(&home.0,|settings|settings.command(&json!({"cmd":"patch","patch":{"shortcutProfile":"macos"}})));
    assert_eq!(session.service_wait(Instant::now()),Some(0.));
    tick(&mut session);
    assert_eq!(control.request(&json!({"cmd":"switcherStatus"}))["opened"],false);
    assert_eq!(session.physical_key(56,0,"Alt",0,true),3);
    assert_eq!(session.physical_key(15,0,"Tab",0,true),1);
    assert_eq!(session.physical_key(15,1,"Tab",4,true),0,"the same combination now belongs to the app");
    assert_eq!(session.physical_key(15,1,"Tab",16,true),1);
    tick(&mut session);
    assert_eq!(session.physical_key(96,1,"Enter",16,true),1);
    assert_eq!(session.reader().read().focused_window(),Some("notes"));
    assert_eq!(session.physical_key(125,0,"Meta",0,true),3);
    scene::destroy(root); tick(&mut session);
    assert_eq!(session.physical_key(15,1,"Tab",16,true),0,"an obsolete root cannot capture input");
}
fn tick(session: &mut Session) { session.service_tick(Instant::now()); }
fn handle(control: &mut Controller) -> u32 { control.request(&json!({"cmd":"switcherStatus"}))["handle"].as_u64().unwrap() as u32 }

#[test]
fn print_scene_owns_modal_lifetime_and_rejects_overlapping_requests() {
    let (mut session,mut control,root)=fixture();
    let opening=control.request(&json!({"cmd":"shellPrint","action":"open","source":{"text":"test","title":"Report"}}));
    assert_eq!(opening["opened"],true);
    let key=opening["key"].as_u64().unwrap();
    let status=control.request(&json!({"cmd":"shellPrint","action":"status"}));
    assert_eq!(status["key"],key);assert!(status["handle"].as_u64().unwrap()>0);
    let node=status["node"].as_i64().unwrap() as i32;
    assert_eq!(scene::test_box_style(node),Some((0.,0.,640.,700.)));
    super::super::services::displays::update(&json!({"displays":[{"id":1,"x":120,"y":30,"w":800,"h":600,"main":true}]})).unwrap();
    assert_eq!(session.service_wait(Instant::now()),Some(0.));tick(&mut session);
    assert_eq!(scene::test_box_style(node),Some((120.,30.,800.,600.)));
    assert_eq!(control.request(&json!({"cmd":"shellKeyboard"}))["busy"],true);
    assert_eq!(control.request(&json!({"cmd":"shellPrint","action":"open","source":{"text":"second"}}))["busy"],true);
    assert_eq!(session.physical_key(1,1,"Escape",0,true),1);
    assert_eq!(session.physical_key(1,2,"Escape",0,true),1);
    assert_eq!(session.physical_key(1,0,"Escape",0,true),1);
    assert_eq!(control.request(&json!({"cmd":"shellKeyboard"}))["busy"],false);
    let effects=session.take_service_effects().unwrap();
    let replies:Vec<_>=effects.as_array().unwrap().iter().filter(|e|e["kind"]=="shellPrintResult").collect();
    assert_eq!(replies.len(),1);assert_eq!(replies[0]["key"],key);assert!(replies[0]["result"].is_null());
    let next=control.request(&json!({"cmd":"shellPrint","action":"open","source":{"path":"/missing.pdf"}}));
    assert_eq!(next["opened"],true);assert_ne!(next["key"],key);
    let handle=control.request(&json!({"cmd":"shellPrint","action":"status"}))["handle"].as_u64().unwrap() as u32;
    super::super::with_host(handle,|host|host.action(&json!({"action":["cancel"]})));
    assert_eq!(session.service_wait(Instant::now()),Some(0.));tick(&mut session);
    let effects=session.take_service_effects().unwrap();
    assert!(effects.as_array().unwrap().iter().any(|e|e["kind"]=="shellPrintResult" && e["key"]==next["key"] && e["result"].is_null()));
    let service=session.shell_scene();
    let native=service.borrow_mut().print_open(&session,&json!({"text":"native app"}),false);
    assert_eq!(native["opened"],true);
    assert_eq!(session.physical_key(1,1,"Escape",0,true),1);assert_eq!(session.physical_key(1,0,"Escape",0,true),1);
    let effects=session.take_service_effects().unwrap();
    assert!(effects.as_array().unwrap().iter().all(|e|e["kind"]!="shellPrintResult"),"native callers do not create SDK replies");
    let next=control.request(&json!({"cmd":"shellPrint","action":"open","source":{"text":"root change"}}));
    scene::destroy(root);tick(&mut session);
    let effects=session.take_service_effects().unwrap();
    assert!(effects.as_array().unwrap().iter().any(|e|e["kind"]=="shellPrintResult" && e["key"]==next["key"] && e["result"].is_null()));
    assert_eq!(control.request(&json!({"cmd":"shellPrint","action":"open","source":{"text":"no root"}}))["supported"],false);
}

#[test]
fn overview_backdrop_mount_belongs_to_session_and_checks_anchor_generation() {
    let (mut session,mut control,root) = fixture();
    let orphan = scene::create(scene::VIEW);
    assert_eq!(control.request(&json!({"cmd":"shellBackdrop","node":orphan}))["bound"],false);
    let anchor = scene::create(scene::VIEW);
    assert!(scene::insert(root,anchor,0));
    let first = control.request(&json!({"cmd":"shellBackdrop","node":anchor}))["token"].as_u64().unwrap();
    tick(&mut session);
    assert_eq!(control.request(&json!({"cmd":"shellBackdropStatus"}))["handle"],0);
    session.call("overviewOpen",&[json!({}),Value::Null]).unwrap();
    let service = session.desktop_service();
    service.borrow_mut().overview_now(&mut session,&json!({"registry":[],"catalog":[]}));
    tick(&mut session);
    let status = control.request(&json!({"cmd":"shellBackdropStatus"}));
    let node = status["node"].as_i64().unwrap() as i32;
    assert_ne!(status["handle"],0);
    assert_eq!(scene::parent(node),anchor);
    let second = control.request(&json!({"cmd":"shellBackdrop","node":anchor}))["token"].as_u64().unwrap();
    assert_ne!(first,second);
    assert_eq!(control.request(&json!({"cmd":"shellBackdrop","unbind":first}))["unbound"],false);
    tick(&mut session);
    assert_ne!(control.request(&json!({"cmd":"shellBackdropStatus"}))["handle"],0);
    scene::destroy(anchor);
    tick(&mut session);
    assert_eq!(control.request(&json!({"cmd":"shellBackdropStatus"}))["bound"],false);
    let replacement = scene::create(scene::VIEW);
    assert!(scene::insert(root,replacement,0));
    let third = control.request(&json!({"cmd":"shellBackdrop","node":replacement}))["token"].as_u64().unwrap();
    assert_eq!(control.request(&json!({"cmd":"shellBackdrop","unbind":second}))["unbound"],false);
    tick(&mut session);
    assert_ne!(control.request(&json!({"cmd":"shellBackdropStatus"}))["handle"],0);
    session.call("overviewClose",&[json!({})]).unwrap();
    service.borrow_mut().overview_now(&mut session,&json!({"registry":[],"catalog":[]}));
    tick(&mut session);
    assert_eq!(control.request(&json!({"cmd":"shellBackdropStatus"}))["handle"],0);
    assert_eq!(control.request(&json!({"cmd":"shellBackdrop","unbind":third}))["unbound"],true);
    assert_eq!(control.request(&json!({"cmd":"shellBackdropStatus"}))["bound"],false);
    let next_root = scene::create(scene::VIEW);
    scene::set_test_root(next_root);
    assert_eq!(control.request(&json!({"cmd":"shellRoot","node":next_root}))["bound"],true);
    assert_eq!(control.request(&json!({"cmd":"shellBackdrop","node":replacement}))["bound"],false);
    scene::destroy(orphan); scene::destroy(root); scene::destroy(next_root);
}

#[test]
fn overview_chrome_mounts_only_with_complete_native_facts() {
    let (mut session,mut control,root) = fixture();
    let first = control.request(&json!({"cmd":"shellOverview"}))["token"].as_u64().unwrap();
    let facts = json!({"displays":[{"id":1,"x":0,"y":0,"w":640,"h":700,"main":true,"work":{"x":0,"y":28,"w":640,"h":600}}],"apps":{},"snap":true});
    let metadata = json!({"registry":[{"id":"files","name":"Files"},{"id":"notes","name":"Notes"},{"id":"calculator","name":"Calculator"}],"catalog":[]});
    session.call("overviewOpen",&[json!({}),Value::Null]).unwrap();
    let service = session.desktop_service();
    service.borrow_mut().theme_facts(&facts,false);
    service.borrow_mut().overview_now(&mut session,&metadata);
    tick(&mut session);
    assert_eq!(control.request(&json!({"cmd":"shellOverviewStatus"}))["handle"],0);
    service.borrow_mut().theme_facts(&facts,true);
    let state = service.borrow_mut().overview_now(&mut session,&metadata);
    assert!(super::super::overview::resident_ready(&state));
    tick(&mut session);
    let status = control.request(&json!({"cmd":"shellOverviewStatus"}));
    assert_ne!(status["handle"],0);
    assert_eq!(scene::parent(status["node"].as_i64().unwrap() as i32),control.request(&json!({"cmd":"shellLayer","z":40}))["node"].as_i64().unwrap() as i32);
    let second = control.request(&json!({"cmd":"shellOverview"}))["token"].as_u64().unwrap();
    assert_eq!(control.request(&json!({"cmd":"shellOverview","unregister":first}))["unregistered"],false);
    tick(&mut session);
    assert_ne!(control.request(&json!({"cmd":"shellOverviewStatus"}))["handle"],0);
    session.call("overviewClose",&[json!({})]).unwrap();
    service.borrow_mut().overview_now(&mut session,&metadata);
    tick(&mut session);
    assert_eq!(control.request(&json!({"cmd":"shellOverviewStatus"}))["handle"],0);
    assert_eq!(control.request(&json!({"cmd":"shellOverview","unregister":second}))["unregistered"],true);
    let stale = control.request(&json!({"cmd":"shellOverview"}))["token"].as_u64().unwrap();
    let next_root = scene::create(scene::VIEW);
    scene::set_test_root(next_root);
    assert_eq!(control.request(&json!({"cmd":"shellRoot","node":next_root}))["bound"],true);
    assert_eq!(control.request(&json!({"cmd":"shellOverviewStatus"}))["registered"],false);
    let fresh = control.request(&json!({"cmd":"shellOverview"}))["token"].as_u64().unwrap();
    assert_ne!(stale,fresh);
    assert_eq!(control.request(&json!({"cmd":"shellOverview","unregister":stale}))["unregistered"],false);
    assert_eq!(control.request(&json!({"cmd":"shellOverview","unregister":fresh}))["unregistered"],true);
    scene::destroy(root); scene::destroy(next_root);
}

#[test]
fn powerbox_mount_is_owned_by_the_session_and_survives_root_replacement() {
    use crate::launcher::powerbox;
    powerbox::reset();
    let (mut session,mut control,root) = fixture();
    unsafe {
        assert_eq!(powerbox::axia_powerbox_broker_open(71,c"demo".as_ptr(),0,c"".as_ptr()),1);
        assert_eq!(powerbox::axia_powerbox_broker_open(72,c"demo".as_ptr(),1,c"doc.txt".as_ptr()),1);
    }
    let key = powerbox::native_key().unwrap();
    assert!(powerbox::request(&json!({"cmd":"drain"})).unwrap()["head"].is_null(), "the compatibility drain cannot mount the same request");
    assert_eq!(session.service_wait(Instant::now()),Some(0.));
    tick(&mut session);
    let status = control.request(&json!({"cmd":"powerboxStatus"}));
    let first = status["handle"].as_u64().unwrap() as u32;
    assert_ne!(first,0);
    assert_eq!(status["key"],key);
    assert_eq!(control.request(&json!({"cmd":"shellKeyboard"}))["busy"],true);
    let effects = session.take_service_effects().unwrap();
    assert!(effects.as_array().unwrap().iter().any(|effect|effect["kind"]=="nativeFilesMount" && effect["handle"]==first));
    let next_root = scene::create(scene::VIEW);
    scene::set_test_root(next_root);
    assert_eq!(control.request(&json!({"cmd":"shellRoot","node":next_root}))["bound"],true);
    tick(&mut session);
    let second = control.request(&json!({"cmd":"powerboxStatus"}))["handle"].as_u64().unwrap() as u32;
    assert_ne!(second,0); assert_ne!(second,first);
    assert_eq!(powerbox::native_key(),Some(key));
    assert!(super::super::with_host(first, |_| ()).is_none());
    super::super::with_host(second,|host|host.action(&json!({"action":["cancel"]})));
    assert_ne!(powerbox::native_key(),Some(key));
    tick(&mut session);
    let third = control.request(&json!({"cmd":"powerboxStatus"}))["handle"].as_u64().unwrap() as u32;
    assert_ne!(third,0); assert_ne!(third,second);
    super::super::with_host(third,|host|host.action(&json!({"action":["cancel"]})));
    tick(&mut session);
    assert!(powerbox::native_key().is_none());
    assert_eq!(control.request(&json!({"cmd":"shellKeyboard"}))["busy"],false);
    scene::destroy(root); scene::destroy(next_root); tick(&mut session);
    powerbox::reset();
}

#[test]
fn closing_a_portal_request_replaces_only_its_native_mount() {
    use crate::launcher::powerbox;
    powerbox::reset();
    let (mut session,mut control,root) = fixture();
    unsafe {
        for id in [81,82] {
            assert_eq!(powerbox::axia_powerbox_portal_open(id,c"open".as_ptr(),c"Title".as_ptr(),c"".as_ptr(),c"".as_ptr(),0,c"".as_ptr()),1);
        }
    }
    tick(&mut session);
    let first = control.request(&json!({"cmd":"powerboxStatus"}));
    let first_handle = first["handle"].as_u64().unwrap() as u32;
    let first_key = first["key"].as_u64().unwrap();
    assert_ne!(first_handle,0);
    powerbox::axia_powerbox_portal_close(81);
    tick(&mut session);
    let second = control.request(&json!({"cmd":"powerboxStatus"}));
    assert_ne!(second["key"],first_key);
    assert_ne!(second["handle"],first_handle);
    assert!(super::super::with_host(first_handle,|host|host.action(&json!({"action":["cancel"]}))).is_none());
    assert_eq!(powerbox::native_key(),second["key"].as_u64());
    powerbox::axia_powerbox_portal_close(82);
    tick(&mut session);
    assert_eq!(control.request(&json!({"cmd":"powerboxStatus"}))["handle"],0);
    scene::destroy(root); tick(&mut session);
    powerbox::reset();
}

#[test]
fn resident_mount_queues_fast_release_and_closes_without_a_js_component() {
    let (mut session,mut control,root) = fixture();
    let layer = control.request(&json!({"cmd":"shellLayer","z":40}))["node"].as_i64().unwrap() as i32;
    assert_eq!(control.request(&json!({"cmd":"shellLayer","z":40}))["node"],layer);
    let sibling = scene::create(scene::VIEW); scene::insert(layer,sibling,0);
    let opened = control.request(&json!({"cmd":"switcherPrepare","hold":8}));
    let nonce = opened["result"]["nonce"].as_u64().unwrap();
    assert_eq!(handle(&mut control),0);
    assert_eq!(control.request(&json!({"cmd":"shellKeyboard"}))["busy"],true);
    assert_eq!(control.request(&json!({"cmd":"switcherKey","key":"Meta","mods":0,"down":false,"shift":false}))["consumed"],true);
    tick(&mut session);
    assert_eq!(session.reader().read().focused_window(),Some("notes"));
    assert_eq!(control.request(&json!({"cmd":"switcherStatus"}))["opened"],false);
    assert_eq!(handle(&mut control),0);
    assert!(scene::exists(sibling));
    let effects = session.take_service_effects().unwrap();
    assert!(effects.as_array().unwrap().iter().any(|effect|effect["kind"]=="switcher" && effect["nonce"]==nonce && effect["reply"].is_object()));
    let hud = control.request(&json!({"cmd":"desktopHudStatus"}))["handle"].as_u64().unwrap() as u32;
    assert!(super::super::with(|registry|registry.owned.keys().copied().collect::<Vec<_>>()==vec![hud]));
    assert!(session.service_wait(Instant::now()).is_none());
    control.request(&json!({"cmd":"switcherPrepare","hold":8}));
    tick(&mut session);
    let mounted = handle(&mut control); assert!(mounted>0);
    assert_ne!(super::super::with_host(mounted,|host|host.find_text("Calculator")),Some(0));
    let bogus = std::ffi::CString::new(json!({"args":{"nonce":0},"registry":[],"context":{"theme":{"text":"#ff0000"}}}).to_string()).unwrap();
    unsafe { super::super::axia_view_facts(mounted,bogus.as_ptr()); }
    assert_ne!(super::super::with_host(mounted,|host|host.find_text("Calculator")),Some(0));
    control.request(&json!({"cmd":"switcherCancel"})); tick(&mut session);
    assert!(super::super::with_host(mounted,|_|()).is_none());
    assert!(scene::exists(sibling));
    scene::destroy(root);
}

#[test]
fn native_hosts_do_not_retain_a_context_and_cannot_destroy_recycled_nodes() {
    let (mut session,mut control,root) = fixture();
    let weak = session.downgrade();
    control.request(&json!({"cmd":"switcherPrepare","hold":8})); tick(&mut session);
    let status = control.request(&json!({"cmd":"switcherStatus"}));
    let mounted = status["handle"].as_u64().unwrap() as u32;
    let node = status["node"].as_i64().unwrap() as i32;
    let generation = scene::generation(node);
    scene::destroy(node);
    let reused = scene::create(scene::VIEW);
    assert_eq!(reused,node);
    assert_ne!(scene::generation(reused),generation);
    scene::insert(root,reused,0);
    tick(&mut session);
    assert!(scene::exists(reused));
    assert!(super::super::with_host(mounted,|_|()).is_none());
    let current = handle(&mut control); assert!(current>mounted);
    drop(control); drop(session);
    assert!(weak.upgrade().is_none(),"the registered native host must borrow the owner weakly");
    assert!(super::super::with_host(current,|_|()).is_none());
    assert!(scene::exists(reused));
    scene::destroy(root);
}

#[test]
fn replacing_the_root_cancels_the_old_opening_and_rejects_stale_keys() {
    let (mut session,mut control,root) = fixture();
    let nonce = control.request(&json!({"cmd":"switcherPrepare","hold":8}))["result"]["nonce"].as_u64().unwrap();
    tick(&mut session); let old = handle(&mut control);
    let next = scene::create(scene::VIEW); scene::set_test_root(next);
    assert_eq!(control.request(&json!({"cmd":"shellRoot","node":root}))["bound"],false);
    assert_eq!(control.request(&json!({"cmd":"shellRoot","node":next}))["bound"],true);
    assert!(super::super::with_host(old,|_|()).is_none());
    assert_eq!(control.request(&json!({"cmd":"shellKeyboard"}))["busy"],false);
    let opened = control.request(&json!({"cmd":"switcherPrepare","hold":8}));
    assert!(opened["result"]["nonce"].as_u64().unwrap()>nonce);
    assert_eq!(control.request(&json!({"cmd":"switcherKey","nonce":nonce,"key":"Meta","mods":0,"down":false,"shift":false}))["consumed"],false);
    tick(&mut session); assert!(handle(&mut control)>old);
    scene::destroy(next); tick(&mut session);
    assert_eq!(control.request(&json!({"cmd":"switcherStatus"}))["opened"],false);
    assert!(session.service_wait(Instant::now()).is_none());
    scene::destroy(root);
}

#[test]
fn superseded_completions_are_filtered_before_the_compatibility_drain() {
    let (mut session,mut control,root) = fixture();
    let first = control.request(&json!({"cmd":"switcherPrepare","hold":8}))["result"]["nonce"].as_u64().unwrap();
    control.request(&json!({"cmd":"switcherKey","key":"Meta","mods":0,"down":false,"shift":false}));
    tick(&mut session);
    assert!(session.service_pending());
    let second = control.request(&json!({"cmd":"switcherPrepare","hold":8}))["result"]["nonce"].as_u64().unwrap();
    assert!(second>first);
    let effects = session.take_service_effects().unwrap();
    assert!(effects.as_array().unwrap().iter().all(|effect|effect["kind"]!="switcher"));
    assert_eq!(control.request(&json!({"cmd":"switcherStatus"}))["nonce"],second);
    tick(&mut session);
    control.request(&json!({"cmd":"switcherCancel"})); tick(&mut session);
    scene::destroy(root);
}

#[path = "shell_power_tests.rs"]
mod power_tests;

#[test]
fn display_identification_is_resident_and_releases_only_its_own_nodes() {
    let (mut session,mut control,root)=fixture();
    let layer=control.request(&json!({"cmd":"shellLayer","z":70}))["node"].as_i64().unwrap() as i32;
    let sibling=scene::create(scene::VIEW);scene::insert(layer,sibling,0);
    assert_eq!(control.request(&json!({"cmd":"displayIdentify","ids":[99]}))["shown"],false);
    assert_eq!(control.request(&json!({"cmd":"displayIdentify","ids":null}))["shown"],true);
    let status=control.request(&json!({"cmd":"displayIdentifyStatus"}));
    let handle=status["handle"].as_u64().unwrap() as u32;
    assert_ne!(super::super::with_host(handle,|host|host.find_text("1")),Some(0));
    assert!(scene::exists(sibling));
    assert_eq!(control.request(&json!({"cmd":"displayIdentify","ids":[1]}))["shown"],true);
    let next=control.request(&json!({"cmd":"displayIdentifyStatus"}))["handle"].as_u64().unwrap() as u32;
    assert_ne!(handle,next);
    assert!(super::super::with_host(handle,|_|()).is_none());
    super::super::services::displays::update(&json!({"mirror":true,"displays":[{"id":1,"x":0,"y":0,"w":640,"h":700,"main":true}]})).unwrap();
    tick(&mut session);
    assert_eq!(control.request(&json!({"cmd":"displayIdentifyStatus"}))["handle"],0);
    assert!(scene::exists(sibling));
    assert_eq!(control.request(&json!({"cmd":"displayIdentify"}))["shown"],false);
    scene::destroy(root);tick(&mut session);
}

#[test]
fn settings_calls_identify_in_its_bound_session_without_js_effects() {
    let (session,mut control,root)=fixture();
    let mount=scene::create(scene::VIEW);scene::insert(root,mount,0);
    let assets=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let mut host=Host::new(mount,Box::new(crate::settings_app::App::default()),assets.to_str().unwrap(),None);
    host.bind_display_identify(&session);
    host.facts(json!({"args":{},"context":{"focused":true}}));
    host.action(&json!({"action":["do",json!({"op":"call","name":"display.identify","args":[]}).to_string()]}));
    let status=control.request(&json!({"cmd":"displayIdentifyStatus"}));
    assert!(status["handle"].as_u64().unwrap()>0);
    let effects=host.take().unwrap_or(json!([]));
    assert!(!effects.as_array().unwrap().iter().any(|e|e.to_string().contains("display.identify")));
    let old=status["handle"].as_u64().unwrap();
    host.action(&json!({"action":["do",json!({"op":"call","name":"display.identify","args":[[99]]}).to_string()]}));
    assert_eq!(control.request(&json!({"cmd":"displayIdentifyStatus"}))["handle"],old,"invalid IDs do not replace the active scene");
    drop(control);drop(session);
    host.action(&json!({"action":["do",json!({"op":"call","name":"display.identify","args":[]}).to_string()]}));
    drop(host);scene::destroy(root);
}

#[test]
fn display_confirmation_mounts_natively_survives_root_change_and_claims_keys() {
    crate::display_confirm::test_platform(true);
    let (mut session, mut control, root) = fixture();
    let current = json!({"id":1,"active":true,"mode":{"w":1920,"h":1080,"refresh":60000},"rotation":0,"scale":100});
    let mode = json!({"w":1280,"h":720,"refresh":60000,"rotation":0,"scale":100});
    let apply = json!({"cmd":"displayConfirmCommand","action":"apply","current":current,"mode":mode});
    assert_eq!(control.request(&apply)["ok"], true);
    assert_eq!(control.request(&json!({"cmd":"shellKeyboard"}))["busy"], true);
    tick(&mut session);
    let first = control.request(&json!({"cmd":"displayConfirmStatus"}))["handle"].as_u64().unwrap() as u32;
    assert!(first > 0);
    let text = super::super::with_host(first, |host|host.text()).unwrap();
    assert!(text.contains("15") && text.lines().count() >= 4, "native confirmation text: {text}");
    assert!(session.physical_swipe(1,3,0.,0.));
    assert!(session.physical_swipe(2,3,200.,0.));
    assert!(session.physical_swipe(3,3,0.,0.));
    assert_eq!(session.physical_key(30,1,"a",0,true), 1);
    assert_eq!(session.physical_key(30,0,"a",0,true), 1);
    let next = scene::create(scene::VIEW);
    scene::set_test_root(next);
    assert_eq!(control.request(&json!({"cmd":"shellRoot","node":next}))["bound"], true);
    tick(&mut session);
    let second = control.request(&json!({"cmd":"displayConfirmStatus"}))["handle"].as_u64().unwrap() as u32;
    assert!(second > 0 && second != first);
    assert!(super::super::with_host(first, |_|()).is_none());
    assert!(control.request(&json!({"cmd":"displayConfirmCommand","action":"status"}))["state"].is_object());
    assert_eq!(session.physical_key(28,1,"Enter",0,true),1);
    assert_eq!(session.physical_key(28,0,"Enter",0,true),1);
    assert_eq!(crate::display_confirm::test_calls(),(1,vec![1]));
    tick(&mut session);
    assert_eq!(control.request(&json!({"cmd":"displayConfirmStatus"}))["handle"],0);
    assert_eq!(control.request(&json!({"cmd":"shellKeyboard"}))["busy"],false);
    assert_eq!(control.request(&apply)["ok"], true);
    tick(&mut session);
    let handle = control.request(&json!({"cmd":"displayConfirmStatus"}))["handle"].as_u64().unwrap() as u32;
    super::super::with_host(handle, |host|host.action(&json!({"action":["revert"]})));
    tick(&mut session);
    assert_eq!(crate::display_confirm::test_calls(),(3,vec![1]));
    assert!(control.request(&json!({"cmd":"displayConfirmCommand","action":"status"}))["state"].is_null());
    scene::destroy(root); scene::destroy(next);
    crate::display_confirm::test_platform(false);
}

fn control_effects(session: &Session) -> Vec<bool> {
    session.take_service_effects().and_then(|effects| effects.as_array().cloned()).unwrap_or_default().iter()
        .filter(|effect| effect["kind"] == "controlCenter" && effect["action"] == "state")
        .map(|effect| effect["open"].as_bool().unwrap()).collect()
}
fn open_control(control: &mut Controller) -> Value {
    control.request(&json!({"cmd":"controlCenter","action":"open","top":28,"area":{"x":0,"y":0,"w":640,"h":700}}))
}

#[test]
fn the_control_center_is_a_session_mount_below_the_bar_that_the_session_closes() {
    let (mut session,mut control,root)=fixture();
    assert_eq!(control.request(&json!({"cmd":"controlCenter","action":"open","area":{"x":0,"y":0,"w":640,"h":700}}))["error"],"app.invalidRequest","the bar height is required");
    assert_eq!(control.request(&json!({"cmd":"controlCenter","action":"open","top":900,"area":{"x":0,"y":0,"w":640,"h":700}}))["error"],"app.invalidRequest","the bar cannot be taller than the display");
    assert_eq!(open_control(&mut control)["open"],true);
    assert_eq!(control_effects(&session),vec![true]);
    let status=control.request(&json!({"cmd":"controlCenter","action":"status"}));
    let node=status["node"].as_i64().unwrap() as i32;
    tick(&mut session);
    assert_eq!(scene::parent(node),control.request(&json!({"cmd":"shellLayer","z":50}))["node"].as_i64().unwrap() as i32);
    let first=status["handle"].as_u64().unwrap() as u32;
    assert_eq!(open_control(&mut control)["open"],true,"opening again replaces the panel");
    assert!(super::super::with_host(first,|_|()).is_none());
    assert_eq!(control_effects(&session),vec![false,true]);
    // what the playing app published reaches the panel, and a null withdraws it
    control.request(&json!({"cmd":"controlCenter","action":"playing","info":{"title":"Song"}}));
    assert_eq!(session.physical_key(1,1,"Escape",0,true),1,"Escape closes the panel");
    assert_eq!(control_effects(&session),vec![false]);
    assert_eq!(control.request(&json!({"cmd":"controlCenter","action":"status"}))["open"],false);
    assert_eq!(session.physical_key(1,1,"Escape",0,true),0,"and only while it is open");
    scene::destroy(root);tick(&mut session);
}

#[test]
fn the_control_center_closes_with_its_display_and_with_the_root() {
    let (mut session,mut control,root)=fixture();
    open_control(&mut control);control_effects(&session);
    tick(&mut session);
    assert_eq!(control.request(&json!({"cmd":"controlCenter","action":"status"}))["open"],true,"a tick keeps a healthy panel");
    super::super::services::displays::update(&json!({"displays":[{"id":1,"x":0,"y":0,"w":800,"h":600,"main":true}]})).unwrap();
    tick(&mut session);
    assert_eq!(control.request(&json!({"cmd":"controlCenter","action":"status"}))["open"],false,"its display changed");
    assert_eq!(control_effects(&session),vec![false]);
    super::super::services::displays::update(&json!({"displays":[{"id":1,"x":0,"y":0,"w":640,"h":700,"main":true}]})).unwrap();
    open_control(&mut control);control_effects(&session);
    scene::destroy(root);tick(&mut session);
    assert_eq!(control_effects(&session),vec![false],"a new root starts without the old panel");
}

fn panel_effects(session: &Session) -> Vec<(String,bool)> {
    session.take_service_effects().and_then(|effects| effects.as_array().cloned()).unwrap_or_default().iter()
        .filter(|effect| effect["action"] == "state")
        .map(|effect| (effect["panel"].as_str().unwrap_or("control").to_owned(),effect["open"].as_bool().unwrap())).collect()
}
fn open_network(control: &mut Controller) -> Value {
    control.request(&json!({"cmd":"controlCenter","action":"open","panel":"network","anchor":600,"top":28,"area":{"x":0,"y":0,"w":640,"h":700}}))
}

#[test]
fn the_network_panel_replaces_the_control_center_and_takes_the_keyboard_while_it_is_open() {
    let (mut session,mut control,root)=fixture();
    assert_eq!(control.request(&json!({"cmd":"shellKeyboard"}))["busy"],false);
    assert_eq!(open_control(&mut control)["open"],true);
    assert_eq!(control.request(&json!({"cmd":"shellKeyboard"}))["busy"],false,"the Control Center has nothing to type into");
    assert_eq!(panel_effects(&session),vec![("control".to_owned(),true)]);
    assert_eq!(open_network(&mut control)["open"],true);
    assert_eq!(panel_effects(&session),vec![("control".to_owned(),false),("network".to_owned(),true)],"one panel at a time");
    assert_eq!(control.request(&json!({"cmd":"shellKeyboard"}))["busy"],true,"the password field is typed into");
    let status=control.request(&json!({"cmd":"controlCenter","action":"status"}));
    tick(&mut session);
    assert_eq!(scene::parent(status["node"].as_i64().unwrap() as i32),control.request(&json!({"cmd":"shellLayer","z":50}))["node"].as_i64().unwrap() as i32);
    assert_eq!(session.physical_key(1,1,"Escape",0,true),1,"Escape closes it");
    assert_eq!(panel_effects(&session),vec![("network".to_owned(),false)]);
    assert_eq!(control.request(&json!({"cmd":"shellKeyboard"}))["busy"],false);
    assert_eq!(open_network(&mut control)["open"],true);
    panel_effects(&session);
    scene::destroy(root);tick(&mut session);
    assert_eq!(panel_effects(&session),vec![("network".to_owned(),false)],"a new root starts without the old panel");
}

#[test]
fn the_tray_panel_is_a_bar_panel_that_closes_when_the_tray_has_nothing_to_show() {
    let (mut session,mut control,root)=fixture();
    assert_eq!(control.request(&json!({"cmd":"controlCenter","action":"open","panel":"tray","anchor":600,"top":28,"area":{"x":0,"y":0,"w":640,"h":700}}))["open"],true);
    assert_eq!(panel_effects(&session),vec![("tray".to_owned(),true)]);
    assert_eq!(control.request(&json!({"cmd":"shellKeyboard"}))["busy"],false,"the tray has nothing to type into");
    // no application has an icon here: the service closes its panel and the view follows
    tick(&mut session);
    assert_eq!(control.request(&json!({"cmd":"controlCenter","action":"status"}))["open"],false);
    assert_eq!(panel_effects(&session),vec![("tray".to_owned(),false)]);
    scene::destroy(root);tick(&mut session);
}
