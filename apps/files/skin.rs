//! Files-specific controls, combined with the shared native surface palette.
//! The user's theme still supplies the accent and glass settings.
use serde_json::{json, Value};

const DARK: [(&str, &str); 9] = [
    ("sidebarBg", "#111214"),
    ("windowBg", "#1a1b1e"),
    ("popupBg", "#232428"),
    ("separator", "#2a2c30"),
    ("control", "#25262a"),
    ("inputBg", "#131416"),
    ("hover", "rgba(255,255,255,0.06)"),
    ("text", "#e6e6e8"),
    ("textDim", "#9a9ca3"),
];
const LIGHT: [(&str, &str); 9] = [
    ("sidebarBg", "#ececef"),
    ("windowBg", "#ffffff"),
    ("popupBg", "#ffffff"),
    ("separator", "#dcdde1"),
    ("control", "#ececf0"),
    ("inputBg", "#f4f4f6"),
    ("hover", "rgba(0,0,0,0.05)"),
    ("text", "#1d1d1f"),
    ("textDim", "#6b6d75"),
];

fn dark(theme: &Value) -> bool {
    theme["mode"] != "light"
}

pub fn color(theme: &Value, key: &str) -> Option<&'static str> {
    let palette = axia_native::axia_libs::surfaces::palette(theme);
    match key {
        "windowBg" => return Some(palette.bg),
        "text" => return Some(palette.text),
        "textDim" => return Some(palette.dim),
        "separator" => return Some(palette.line),
        _ => (),
    }
    let table = if dark(theme) { &DARK } else { &LIGHT };
    table.iter().find(|(name, _)| *name == key).map(|(_, value)| *value)
}

/// The shared tokens with the Files surfaces on top, for the widgets that
/// `native.rs` colours itself (toolbar buttons and groups).
pub fn apply(theme: &Value) -> Value {
    let mut out = if theme.is_object() { theme.clone() } else { json!({}) };
    for (key, value) in if dark(theme) { &DARK } else { &LIGHT } {
        out[*key] = json!(color(theme, key).unwrap_or(value));
    }
    out
}

/// A soft tint of the user's accent, so a selected file stays readable.
pub fn selection(theme: &Value) -> String {
    let alpha = if dark(theme) { 0.22 } else { 0.16 };
    let accent = theme["accent"].as_str().unwrap_or("#3584e4");
    let channel = |at: usize| {
        accent
            .get(at..at + 2)
            .and_then(|pair| u8::from_str_radix(pair, 16).ok())
    };
    match (accent.len(), channel(1), channel(3), channel(5)) {
        (7, Some(r), Some(g), Some(b)) => format!("rgba({r},{g},{b},{alpha})"),
        _ => format!("rgba(53,132,228,{alpha})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_selection_is_a_tint_of_the_accent_in_both_modes() {
        let theme = json!({"mode":"dark","accent":"#0a84ff"});
        assert_eq!(selection(&theme), "rgba(10,132,255,0.22)");
        let theme = json!({"mode":"light","accent":"#30d158"});
        assert_eq!(selection(&theme), "rgba(48,209,88,0.16)");
        assert_eq!(selection(&json!({"accent":"red"})), "rgba(53,132,228,0.22)");
    }

    #[test]
    fn the_panel_stands_apart_from_the_sidebar_and_keeps_the_accent() {
        for mode in ["dark", "light"] {
            let theme = json!({"mode":mode,"accent":"#bf5af2","windowBg":"#123456"});
            let skinned = apply(&theme);
            assert_ne!(skinned["windowBg"], skinned["sidebarBg"]);
            assert_eq!(skinned["accent"], "#bf5af2");
            assert_eq!(skinned["windowBg"], color(&theme, "windowBg").unwrap());
        }
    }
}
