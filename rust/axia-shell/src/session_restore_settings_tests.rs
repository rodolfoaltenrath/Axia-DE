use super::*;
use crate::{session_restore::View, winmodel::Session};
use axia_native::NativeApp;

fn fixture(name: &str) -> (String, Session) {
    let root = std::env::temp_dir().join(format!("axia-restore-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let home = root.to_str().unwrap().to_owned();
    with(&home, |s| {
        s.command(&json!({"cmd":"initialize","text":json!({"schema":3,
            "sessionRestore":"ask","sessionBrowsers":false,"unrelated":{"keep":7},
            "sessionSaved":{"clean":false,"windows":[{"id":"app:notes","f":{"x":40,"y":60,"w":300,"h":220}}]}
        }).to_string()}));
    });
    let session = Session::default();
    session.restore_service().borrow_mut().bind_settings(&home);
    (home, session)
}
fn command(session: &mut Session, action: &str) -> Value {
    session.restore_service().borrow_mut().command(session,
        &json!({"registry":[{"id":"notes","name":"Notes"}],"catalog":[]}),
        &json!({"action":action,"settingsRevision":99999,"settings":{"sessionRestore":"off","sessionSaved":null}}),
        Instant::now())
}
fn disk(home: &str) -> Value {
    serde_json::from_slice(&io::host::load(home).unwrap()).unwrap()
}

#[test]
fn restore_reads_the_profile_and_saves_durable_markers_without_any_view_or_js_writer() {
    let (home, mut session) = fixture("markers");
    let reply = command(&mut session, "start");
    assert!(reply["effects"].as_array().unwrap().iter().all(|e| e["op"] != "save"));
    assert_eq!(disk(&home)["sessionSaved"]["windows"][0]["id"], "app:notes");
    assert_eq!(disk(&home)["sessionSaved"]["clean"], false);
    assert_eq!(disk(&home)["unrelated"]["keep"], 7);
    assert!(io::host::writes().last().unwrap().2);
    let writes = io::host::writes().len();
    assert!(command(&mut session, "start")["effects"].as_array().unwrap().is_empty());
    assert_eq!(command(&mut session, "preferences")["result"], json!({"mode":"ask","browsers":false}));
    assert_eq!(io::host::writes().len(), writes);
    command(&mut session, "flush");
    assert_eq!(disk(&home)["sessionSaved"]["clean"], true);
    command(&mut session, "resume");
    assert_eq!(disk(&home)["sessionSaved"]["clean"], false);
    command(&mut session, "theme");
    assert_eq!(disk(&home)["sessionSaved"]["clean"], "theme");
    assert!(io::host::writes().iter().all(|w| w.2));
    std::fs::remove_dir(home).unwrap();
}

#[test]
fn native_policy_changes_wake_the_view_and_stale_facts_cannot_restore_it() {
    let (home, mut session) = fixture("policy");
    command(&mut session, "start");
    let mut view = View::new(session.clone());
    let facts = json!({"cmd":"sync","settings":{"sessionRestore":"always"},
        "context":{"preferenceRevision":999999,"renderEpoch":2}});
    view.request(&facts);
    let reader = with(&home, |s| s.reader());
    let revision = reader.revision();
    for _ in 0..3 { command(&mut session, "preferences"); }
    assert_eq!(reader.revision(), revision);
    with(&home, |s| { s.set("sessionRestore", &json!("off")); });
    assert!(view.invalidated());
    view.request(&facts);
    assert!(reader.read()["sessionSaved"].is_null());
    assert!(disk(&home)["sessionSaved"].is_null());
    assert_eq!(command(&mut session, "preferences")["result"]["mode"], "off");
    // Consume the service's own write, then a quiet frame must not write again.
    view.request(&facts);
    let writes = io::host::writes().len();
    view.request(&facts);
    assert!(!view.invalidated());
    assert_eq!(io::host::writes().len(), writes);
    let owner = session.restore_service();
    let invalid = owner.borrow_mut().command(&mut session, &Value::Null,
        &json!({"action":"setMode","mode":"invalid"}), Instant::now());
    assert_eq!(invalid["error"], "app.invalidRequest");
    assert_eq!(reader.read()["sessionRestore"], "off");
    std::fs::remove_dir(home).unwrap();
}

#[test]
fn failed_durable_save_keeps_native_data_without_retrying_on_quiet_frames() {
    let (home, mut session) = fixture("failure");
    io::host::fail(true);
    command(&mut session, "start");
    let snapshot = with(&home, |s| s.snapshot());
    assert_eq!(snapshot["dirty"], true);
    assert_eq!(snapshot["pending"], false);
    assert_eq!(snapshot["saveError"], "settings.saveFailed");
    let mut view = View::new(session.clone());
    for _ in 0..3 { view.request(&json!({"cmd":"sync"})); }
    assert_eq!(io::host::writes().len(), 1);
    io::host::fail(false);
    command(&mut session, "flush");
    assert_eq!(disk(&home)["sessionSaved"]["clean"], true);
    assert_eq!(with(&home, |s| s.snapshot())["dirty"], false);
    std::fs::remove_dir(home).unwrap();
}

fn power_fixture(name: &str, start: bool) -> (String, Session, crate::app_control::Controller, i32) {
    let (home, mut session) = fixture(name);
    with(&home, |settings| {
        settings.set("sessionRestore", &json!("always"));
        settings.set("sessionSaved", &Value::Null);
    });
    let root = crate::runtime::native::create(crate::runtime::native::VIEW);
    crate::runtime::native::set_test_root(root);
    session.activate_services();
    let mut control = crate::app_control::Controller::new(session.clone());
    control.request(&json!({"cmd":"metadata","registry":[{"id":"notes","name":"Notes"}],"catalog":[]}));
    assert_eq!(control.request(&json!({"cmd":"shellRoot","node":root}))["bound"],true);
    if start { command(&mut session,"start"); }
    session.call("open",&[json!({}),json!({"app":"notes","args":{"slug":"keep-me","command":"discard"},"frame":{"x":110,"y":90,"w":420,"h":300}})]).unwrap();
    (home,session,control,root)
}
fn power_claim(session: &mut Session, control: &mut crate::app_control::Controller) -> Value {
    assert_eq!(control.request(&json!({"cmd":"powerCommand","action":"ask","power":"reboot"}))["opened"],true);
    let nonce = control.request(&json!({"cmd":"powerCommand","action":"status"}))["nonce"].clone();
    session.physical_key(28,1,"Enter",0,true);
    assert_eq!(control.request(&json!({"cmd":"powerCommand","action":"claim","nonce":nonce,"model":{"windows":[],"registry":[]}}))["allowed"],true);
    nonce
}
fn power_writes(home: &str) -> usize { io::host::writes().iter().filter(|write|write.0==home).count() }

#[test]
fn power_claim_durably_saves_native_windows_before_returning_and_refusal_resumes_once() {
    let (home, mut session, mut control, root) = power_fixture("power-checkpoint",true);
    let nonce = power_claim(&mut session,&mut control);
    let saved = disk(&home)["sessionSaved"].clone();
    assert_eq!(saved["clean"],true);
    assert_eq!(saved["windows"][0]["id"],"app:notes");
    assert_eq!(saved["windows"][0]["args"],json!({"slug":"keep-me"}));
    let frame = session.reader().read().window("notes").unwrap().frame().to_value();
    for field in ["x","y","w","h"] { assert_eq!(saved["windows"][0]["f"][field].as_f64(),frame[field].as_f64()); }
    assert!(io::host::writes().iter().filter(|write|write.0==home).all(|write|write.2));
    let count = power_writes(&home);
    assert_eq!(control.request(&json!({"cmd":"powerCommand","action":"claim","nonce":nonce}))["allowed"],false);
    assert_eq!(power_writes(&home),count);
    assert_eq!(control.request(&json!({"cmd":"powerCommand","action":"result","nonce":nonce,"ok":true}))["resume"],false);
    assert_eq!(power_writes(&home),count);
    session.call("close",&[json!({}),json!("notes")]).unwrap();
    session.restore_service().borrow_mut().background_tick(&mut session,Instant::now()+std::time::Duration::from_secs(30));
    assert_eq!(disk(&home)["sessionSaved"],saved,"window teardown must not replace the clean snapshot");
    assert_eq!(control.request(&json!({"cmd":"powerCommand","action":"result","nonce":999,"ok":false}))["resume"],false);
    assert_eq!(power_writes(&home),count);
    assert_eq!(control.request(&json!({"cmd":"powerCommand","action":"result","nonce":nonce,"ok":false,"why":"denied"}))["resume"],true);
    assert_eq!(disk(&home)["sessionSaved"]["clean"],false);
    assert_eq!(disk(&home)["sessionSaved"]["windows"],saved["windows"]);
    assert_eq!(power_writes(&home),count+1);
    control.request(&json!({"cmd":"powerCommand","action":"result","nonce":nonce,"ok":false}));
    assert_eq!(power_writes(&home),count+1);
    crate::runtime::native::destroy(root);
    std::fs::remove_dir(home).unwrap();
}

#[test]
fn power_refusal_does_not_resume_a_freeze_owned_by_logout_or_theme_switch() {
    for action in ["flush","theme"] {
        let (home, mut session, mut control, root) = power_fixture(&format!("power-existing-{action}"),true);
        command(&mut session,action);
        let saved = disk(&home)["sessionSaved"].clone();
        let count = power_writes(&home);
        let nonce = power_claim(&mut session,&mut control);
        assert_eq!(power_writes(&home),count);
        control.request(&json!({"cmd":"powerCommand","action":"result","nonce":nonce,"ok":false}));
        assert_eq!(disk(&home)["sessionSaved"],saved);
        assert_eq!(power_writes(&home),count,"power owns no checkpoint here");
        crate::runtime::native::destroy(root);
        std::fs::remove_dir(home).unwrap();
    }
}

#[test]
fn power_preserves_disabled_or_unstarted_restore_and_reads_current_native_preferences() {
    for started in [false,true] {
        let (home, mut session, mut control, root) = power_fixture(&format!("power-disabled-{started}"),started);
        // Change the authoritative profile after startup; no SDK configure call.
        with(&home, |settings| { settings.set("sessionRestore",&json!("off")); });
        let nonce = power_claim(&mut session,&mut control);
        let count = power_writes(&home);
        control.request(&json!({"cmd":"powerCommand","action":"result","nonce":nonce,"ok":false}));
        assert_eq!(power_writes(&home),count);
        assert!(with(&home,|settings| settings.reader()).read()["sessionSaved"].is_null());
        if !started { assert_eq!(count,0,"power does not start persistence in a live/isolated session"); }
        crate::runtime::native::destroy(root);
        std::fs::remove_dir(home).unwrap();
    }
}
