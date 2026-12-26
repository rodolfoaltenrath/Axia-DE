//! Shortcut-profile bindings shared by the session and isolated app hosts.
use serde_json::{json, Value};

pub(super) fn request(args: &Value) -> Result<Value, &'static str> {
    match args["cmd"].as_str().unwrap_or("") {
        "bindings" => Ok(json!({
            "macos": {
                "switchApps": ["Meta+Tab", "Meta+Shift+Tab"],
                "cycleWindows": ["Meta+`", "Meta+Shift+`"],
                "minimize": ["Meta+M"], "hide": ["Meta+H"], "hideOthers": ["Meta+Alt+H"],
                "closeWindow": [], "showDesktop": ["Meta+F11"], "files": [], "settings": [],
                "monitor": [], "snap": [], "quick": [], "notif": [], "taskbar": [],
                "captureArea": [], "lock": ["Meta+Ctrl+Q"], "quit": ["Meta+Q"]
            },
            "linux": {
                "switchApps": ["Meta+Tab", "Meta+Shift+Tab", "Alt+Tab", "Alt+Shift+Tab"],
                "cycleWindows": ["Alt+`", "Alt+Shift+`"], "minimize": ["Meta+H"],
                "hide": [], "hideOthers": [], "closeWindow": ["Alt+F4"],
                "showDesktop": ["Meta+D"], "files": ["Meta+E"], "settings": ["Meta+I"],
                "monitor": ["Ctrl+Shift+Escape"], "snap": ["Meta+ArrowLeft", "Meta+ArrowRight", "Meta+ArrowUp", "Meta+ArrowDown"],
                "dockAutohide": [], "forceQuit": [], "appSettings": [], "captureArea": [],
                "capture.full": ["Ctrl+PrintScreen"], "capture.area": ["Meta+Shift+S"],
                "capture.panel": [], "searchCtrl": [], "lock": ["Meta+L"], "quit": []
            }
        })),
        _ => Err("unknown shortcut profile command"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn profiles_preserve_explicit_empty_and_inherited_bindings() {
        let bindings = request(&json!({"cmd":"bindings"})).unwrap();
        let previous: Value = serde_json::from_str(include_str!("shortcut_profile_fixture.json")).unwrap();
        assert_eq!(bindings, previous, "every profile override must match the pre-migration SDK");
        assert_eq!(bindings["macos"]["switchApps"], json!(["Meta+Tab", "Meta+Shift+Tab"]));
        assert_eq!(bindings["linux"]["switchApps"], json!(["Meta+Tab", "Meta+Shift+Tab", "Alt+Tab", "Alt+Shift+Tab"]));
        for (profile, id, expected) in [
            ("linux", "closeWindow", json!(["Alt+F4"])), ("macos", "closeWindow", json!([])),
            ("linux", "files", json!(["Meta+E"])), ("macos", "lock", json!(["Meta+Ctrl+Q"])),
            ("linux", "lock", json!(["Meta+L"])), ("linux", "quit", json!([])),
            ("linux", "searchCtrl", json!([])), ("macos", "quick", json!([])),
            ("linux", "capture.area", json!(["Meta+Shift+S"])),
            ("linux", "capture.full", json!(["Ctrl+PrintScreen"])),
        ] { assert_eq!(bindings[profile][id], expected, "{profile}/{id}"); }
        for profile in ["macos", "linux"] {
            for id in ["search", "capture.selector", "terminalDropdown"] {
                assert!(bindings[profile].get(id).is_none(), "{profile}/{id} must inherit");
            }
        }
        assert!(request(&json!({"cmd":"unexpected"})).is_err());
    }
}
