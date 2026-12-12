use super::*;

#[test]
fn disk_alerts_are_localized_and_actions_keep_the_disk_identity() {
    let assets = std::ffi::CString::new(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets")
            .to_str()
            .unwrap(),
    )
    .unwrap();
    unsafe {
        crate::native_view::axia_view_init(assets.as_ptr(), std::ptr::null());
    }
    let now = Instant::now();
    let mut service = Service::default();
    let effects = service.disk_alerts(
        &[json!({"disk":{"name":"sda","model":"Test disk","temp":81.2},"max":70,"critical":true})],
        now,
    );
    assert!(effects
        .iter()
        .any(|effect| effect["kind"] == "notificationState"));
    let reader = service.reader();
    let state = reader.read();
    assert_eq!(state.shown.len(), 1);
    let notice = state.shown[0].data.clone();
    drop(state);
    assert!(notice["title"].as_str().unwrap().contains("Test disk"));
    assert!(notice["body"].as_str().unwrap().contains("81"));
    assert_eq!(notice["sticky"], true);
    let id = notice["id"].as_u64().unwrap();
    let reply = service.command(&json!({"action":"act","id":id,"index":0}), now);
    assert!(reply["effects"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["kind"] == "openApp" && e["args"]["disk"] == "sda"));
    let reply = service.command(
        &json!({"action":"act","id":id,"index":0,"history":true}),
        now,
    );
    assert!(reply["effects"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["kind"] == "openApp" && e["args"]["disk"] == "sda"));
    service.command(&json!({"action":"clearHistory"}), now);
    assert!(service.disk_actions.is_empty());
}
#[test]
fn disk_alerts_obey_live_notification_preferences() {
    let path = std::env::temp_dir().join(format!("axia-disk-notify-{}", std::process::id()));
    std::fs::create_dir_all(&path).unwrap();
    let home = path.to_str().unwrap();
    crate::settings::with(home, |s| {
        s.command(&json!({"cmd":"initialize"}));
        s.set("notifications", &json!({"dnd":true}));
    });
    let mut service = Service::default();
    service.bind_settings(home);
    let alert = json!({"disk":{"name":"sda","temp":80},"max":70,"critical":false});
    service.disk_alerts(&[alert.clone()], Instant::now());
    let reader = service.reader();
    assert!(reader.read().shown.is_empty());
    assert_eq!(reader.read().history.len(), 1);
    crate::settings::with(home, |s| {
        s.set(
            "notifications",
            &json!({"apps":{"monitor":{"allow":false}}}),
        );
    });
    service.disk_alerts(&[alert], Instant::now());
    assert!(reader.read().shown.is_empty());
    assert_eq!(reader.read().history.len(), 1);
    let _ = std::fs::remove_dir_all(path);
}

#[test]
fn health_alert_opens_disks_and_keeps_failing_notice_sticky() {
    let now = Instant::now();
    let mut service = Service::default();
    service.disk_health_alert(
        &json!({"disk":{"name":"nvme0n1","model":"Flash"},"health":"failing"}),
        now,
    );
    let reader = service.reader();
    let notice = reader.read().shown[0].data.clone();
    assert_eq!(notice["sticky"], true);
    let reply = service.command(&json!({"action":"act","id":notice["id"],"index":0}), now);
    assert!(reply["effects"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["kind"] == "openApp" && e["app"] == "disks" && e["args"]["disk"] == "nvme0n1"));
}
