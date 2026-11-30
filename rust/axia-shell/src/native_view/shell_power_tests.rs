use super::*;
fn power(control: &mut Controller, action: &str, extra: Value) -> Value {
    let mut input = json!({"cmd":"powerCommand","action":action});
    input.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    control.request(&input)
}
fn status(control: &mut Controller) -> Value { power(control,"status",json!({})) }

#[test]
fn power_fast_confirmation_is_native_claimed_once_and_refusal_is_correlated() {
    let (mut session,mut control,root) = fixture();
    assert_eq!(power(&mut control,"ask",json!({"power":"suspend"}))["error"],"app.invalidRequest");
    assert_eq!(power(&mut control,"ask",json!({"power":"reboot"}))["opened"],true);
    let nonce = status(&mut control)["nonce"].clone();
    assert_eq!(status(&mut control)["handle"],0,"confirmation can precede the scene mount");
    assert_eq!(control.request(&json!({"cmd":"shellKeyboard"}))["busy"],true);
    assert_eq!(session.physical_key(28,1,"Enter",0,true),1);
    let effects = session.take_service_effects().unwrap();
    let sends: Vec<_> = effects.as_array().unwrap().iter().filter(|effect|effect["kind"]=="powerSend").collect();
    assert_eq!(sends.len(),1);
    assert_eq!(sends[0]["nonce"],nonce);
    assert_eq!(sends[0]["action"],"reboot");
    assert_eq!(power(&mut control,"claim",json!({"nonce":nonce}))["allowed"],true);
    assert_eq!(power(&mut control,"claim",json!({"nonce":nonce}))["allowed"],false);
    assert_eq!(power(&mut control,"ask",json!({"power":"poweroff"}))["opened"],false);
    assert_eq!(status(&mut control)["nonce"],nonce);
    assert_eq!(power(&mut control,"result",json!({"nonce":999,"ok":false,"why":"denied"}))["resume"],false);
    assert_eq!(status(&mut control)["sent"],true);
    assert_eq!(power(&mut control,"result",json!({"nonce":nonce,"ok":false,"why":"denied"}))["resume"],true);
    assert_eq!(power(&mut control,"result",json!({"nonce":nonce,"ok":false}))["resume"],false);
    tick(&mut session);
    assert_ne!(status(&mut control)["handle"],0);
    session.physical_key(1,1,"Escape",0,true);
    tick(&mut session);
    assert_eq!(status(&mut control)["opened"],false);
    assert_eq!(session.physical_key(1,2,"Escape",0,true),1,"late repeats stay with the sheet");
    assert_eq!(session.physical_key(1,0,"Escape",0,true),1,"do not give an app a release without its press");
    assert_eq!(session.physical_key(1,0,"Escape",0,true),0);
    assert_eq!(status(&mut control)["handle"],0);
    assert_eq!(control.request(&json!({"cmd":"shellKeyboard"}))["busy"],false);
    assert!(session.service_wait(Instant::now()).is_none());
    scene::destroy(root);
}

#[test]
fn power_scene_mounts_without_js_blocks_shortcuts_and_preserves_layer_siblings() {
    let (mut session,mut control,root) = fixture();
    let layer = control.request(&json!({"cmd":"shellLayer","z":60}))["node"].as_i64().unwrap() as i32;
    let sibling = scene::create(scene::VIEW);
    assert!(scene::insert(layer,sibling,0));
    power(&mut control,"ask",json!({"power":"poweroff"}));
    tick(&mut session);
    let first = status(&mut control);
    let node = first["node"].as_i64().unwrap() as i32;
    let generation = scene::generation(node);
    assert_eq!(scene::parent(node),layer);
    assert_eq!(session.physical_key(15,1,"Tab",16,true),1);
    assert_eq!(control.request(&json!({"cmd":"switcherStatus"}))["opened"],false);
    assert!(session.physical_swipe(0,3,0.,0.));
    assert!(session.physical_swipe(1,3,120.,0.));
    assert!(session.physical_swipe(2,3,0.,0.));
    assert_eq!(session.reader().read().active_desktop(),1);
    power(&mut control,"ask",json!({"power":"reboot"}));
    tick(&mut session);
    assert!(status(&mut control)["nonce"].as_u64().unwrap()>first["nonce"].as_u64().unwrap());
    assert_ne!(scene::generation(node),generation,"a recycled node has a new owner");
    assert_eq!(scene::parent(sibling),layer);
    session.physical_key(1,1,"Escape",0,true);
    tick(&mut session);
    assert_eq!(scene::parent(sibling),layer);
    assert!(session.service_wait(Instant::now()).is_none());
    scene::destroy(root);
}

#[test]
fn obsolete_power_request_is_discarded_before_the_host_and_claimed_request_survives_remount() {
    let (mut session,mut control,root) = fixture();
    power(&mut control,"ask",json!({"power":"reboot"}));
    let old = status(&mut control)["nonce"].clone();
    session.physical_key(28,1,"Enter",0,true);
    scene::destroy(root);
    tick(&mut session);
    let effects = session.take_service_effects().unwrap();
    assert!(!effects.as_array().unwrap().iter().any(|effect|effect["kind"]=="powerSend"));
    assert_eq!(power(&mut control,"claim",json!({"nonce":old}))["allowed"],false);
    let next = scene::create(scene::VIEW);
    scene::set_test_root(next);
    assert_eq!(control.request(&json!({"cmd":"shellRoot","node":next}))["bound"],true);
    assert_eq!(session.physical_key(28,1,"Enter",0,true),0,"root replacement releases old key ownership");
    power(&mut control,"ask",json!({"power":"poweroff"}));
    tick(&mut session);
    let nonce = status(&mut control)["nonce"].clone();
    session.physical_key(28,1,"Enter",0,true);
    assert_eq!(power(&mut control,"claim",json!({"nonce":nonce}))["allowed"],true);
    session.take_service_effects();
    scene::destroy(next);
    tick(&mut session);
    assert_eq!(control.request(&json!({"cmd":"shellKeyboard"}))["busy"],false);
    assert_eq!(power(&mut control,"ask",json!({"power":"reboot"}))["opened"],false);
    let third = scene::create(scene::VIEW);
    scene::set_test_root(third);
    control.request(&json!({"cmd":"shellRoot","node":third}));
    tick(&mut session);
    assert_eq!(status(&mut control)["nonce"],nonce);
    assert_eq!(status(&mut control)["sent"],true);
    assert_ne!(status(&mut control)["handle"],0);
    assert!(!session.take_service_effects().unwrap().as_array().unwrap().iter().any(|effect|effect["kind"]=="powerSend"));
    assert_eq!(power(&mut control,"result",json!({"nonce":old,"ok":false}))["resume"],false);
    assert_eq!(power(&mut control,"result",json!({"nonce":nonce,"ok":false}))["resume"],true);
    scene::destroy(third);
    tick(&mut session);
}

#[test]
fn power_commands_validate_results_and_the_resident_host_does_not_retain_its_session() {
    let (mut session,mut control,root) = fixture();
    let weak = session.downgrade();
    for (action,extra) in [("ask",json!({})),("claim",json!({"nonce":-1})),("result",json!({"nonce":1,"ok":"false"})),("unknown",json!({}))] {
        assert_eq!(power(&mut control,action,extra)["error"],"app.invalidRequest");
        assert_eq!(status(&mut control)["opened"],false);
    }
    power(&mut control,"ask",json!({"power":"reboot"}));
    tick(&mut session);
    let handle = status(&mut control)["handle"].as_u64().unwrap() as u32;
    assert_ne!(handle,0);
    drop(control);
    drop(session);
    assert!(weak.upgrade().is_none(),"the model retains readers and a weak owner only");
    assert!(super::super::super::with_host(handle, |_|()).is_none());
    scene::destroy(root);
}
