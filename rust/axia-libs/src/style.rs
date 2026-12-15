//! Toolkit-independent native styling. Adwaita/GTK 3 is the visual reference;
//! Axia keeps its renderer, filesystem workers and bounded widget delivery.
use serde_json::{json, Value};

pub fn files_theme(source: &Value) -> Value {
    if source["nativeAppearance"] == "axia"
        || (source.get("nativeAppearance").is_none() && source["filesAppearance"] == "axia")
    {
        return source.clone();
    }
    let mut out = if source.is_object() {
        source.clone()
    } else {
        json!({})
    };
    let dark = source["mode"] != "light";
    let colors = if dark {
        json!({
            "text":"#eeeeec","textDim":"#aaaaaa","windowBg":"#18181b",
            "sidebarBg":"#303030","titleBg":"#202024","windowBorder":"#1b1b1b",
            "separator":"#202020","hover":"rgba(255,255,255,0.09)","control":"#404040",
            "inputBg":"#252525","popupBg":"#353535"
        })
    } else {
        json!({
            "text":"#2e3436","textDim":"#686c6d","windowBg":"#ffffff",
            "sidebarBg":"#f6f5f4","titleBg":"#e6e5e3","windowBorder":"#b6b5b3",
            "separator":"#d5d4d2","hover":"rgba(0,0,0,0.07)","control":"#e8e7e5",
            "inputBg":"#ffffff","popupBg":"#f6f5f4"
        })
    };
    out.as_object_mut()
        .unwrap()
        .extend(colors.as_object().unwrap().clone());
    out.as_object_mut().unwrap().extend(
        json!({
            "nativeStyle":"adwaita","controlRadius":4,"controlRadiusSmall":3,
        "groupRadius":5,"dialogRadius":6,"menuRadius":4,"menuItemRadius":2,"buttonBorder":true,
            "menuHighlight":"accent","selection":"fill","inputFocus":"ring",
            "radius":5,"contextMenuRadius":4,"contextMenuItemRadius":2,
            "mode":if dark{"dark"}else{"light"}
        })
        .as_object()
        .unwrap()
        .clone(),
    );
    if !out["accent"].is_string() {
        out["accent"] = json!("#3584e4");
    }
    // Visual geometry changes must never turn off the user's glass. The
    // compositor's Rust/C backdrop path and its caches remain untouched.
    if source["effects"] != false {
        out["popupBg"] = json!(if dark {
            "rgba(53,53,53,0.82)"
        } else {
            "rgba(246,245,244,0.84)"
        });
    }
    out["panelBg"] = source
        .get("panelBg")
        .cloned()
        .unwrap_or_else(|| out["popupBg"].clone());
    out
}

// A declarative frame plan, reusable by other apps when the pilot is approved.
// The host binds its action names to the existing window manager only. Heights
// stay identical to Axia's current chrome, preserving content/window geometry.
pub fn frame(theme: &Value) -> Value {
    let mut plan = frame_layout(theme);
    if let Some(plan) = plan.as_object_mut() { plan.insert("tokens".into(), theme.clone()); }
    plan
}

/// Native consumers borrow their palette separately instead of copying it into the frame.
pub fn frame_layout(theme: &Value) -> Value {
    if theme["nativeStyle"] != "adwaita" {
        return Value::Null;
    }
    let dark = theme["mode"] != "light";
    json!({
        "schema":1,"radius":6,
        "header":{"height":40,"flexDirection":"row","alignItems":"center",
            "background":if dark{"linear-gradient(180deg, #242428, #202024)"}else{"linear-gradient(180deg, #eae9e7, #deddda)"}},
        "title":{"paddingHorizontal":112,"textOverflow":"ellipsis","numberOfLines":1,"overflow":"hidden"},
        "controls":{"position":"absolute","right":8,"top":6,"flexDirection":"row","gap":4,"alignItems":"center"},
        "shadowFocused":"0 6px 16px rgba(0,0,0,0.35)",
        "shadowInactive":"0 3px 8px rgba(0,0,0,0.22)",
        "button":{"width":28,"height":28,"borderRadius":4,"alignItems":"center","justifyContent":"center","backgroundColor":"transparent"},
        "buttonHover":{"backgroundColor":theme["hover"]},
        "glyph":{"fontSize":17,"lineHeight":24,"fontWeight":400},
        "buttons":[{"key":"min","glyph":"−"},{"key":"max","glyph":"□"},{"key":"close","glyph":"×"}]
    })
}

// Fixed-size Dock feedback. Only flat fills and opacity change on pointer
// transitions: no animation loop, blur, shadow or geometry invalidation.
pub fn dock_feedback(dark: bool) -> Value {
    json!({
        "hover": {"backgroundColor": if dark {"rgba(255,255,255,0.12)"} else {"rgba(0,0,0,0.08)"}, "opacity": 1},
        "pressed": {"backgroundColor": if dark {"rgba(255,255,255,0.24)"} else {"rgba(0,0,0,0.18)"}, "opacity": 0.72}
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dark_window_palette_keeps_the_title_distinct_from_the_body() {
        let dark = files_theme(&json!({"mode":"dark","nativeAppearance":"adwaita"}));
        assert_eq!(dark["windowBg"], "#18181b");
        assert_eq!(dark["titleBg"], "#202024");
        let light = files_theme(&json!({"mode":"light","nativeAppearance":"adwaita"}));
        assert_eq!(light["windowBg"], "#ffffff");
        assert_eq!(light["titleBg"], "#e6e5e3");
    }
    #[test]
    fn dock_feedback_is_visible_without_magnification_or_expensive_effects() {
        for dark in [false, true] {
            let feedback = dock_feedback(dark);
            assert_ne!(
                feedback["hover"]["backgroundColor"],
                feedback["pressed"]["backgroundColor"]
            );
            assert_eq!(feedback["hover"]["opacity"], 1);
            assert_eq!(feedback["pressed"]["opacity"], 0.72);
            for state in ["hover", "pressed"] {
                let style = feedback[state].as_object().unwrap();
                assert_eq!(style.len(), 2);
                assert!(style.contains_key("backgroundColor") && style.contains_key("opacity"));
            }
        }
    }
    #[test]
    fn scoped_style_preserves_shell_accent_and_legacy_tokens() {
        let source = json!({"mode":"light","accent":"#9141ac","windowBg":"#abcdef","filesAppearance":"adwaita"});
        let before = source.clone();
        let local = files_theme(&source);
        assert_eq!(source, before);
        assert_eq!(local["accent"], source["accent"]);
        assert_eq!(local["windowBg"], "#ffffff");
        let old = json!({"mode":"dark","filesAppearance":"axia","windowBg":"#123456"});
        assert_eq!(files_theme(&old), old);
        assert!(frame(&old).is_null());
    }
    #[test]
    fn shared_style_preserves_glass_and_obeys_global_rollback() {
        let source = json!({"mode":"dark","effects":true,"blur":24,"panelBg":"rgba(36,36,42,0.72)","nativeAppearance":"adwaita"});
        let styled = files_theme(&source);
        assert_eq!(styled["effects"], true);
        assert_eq!(styled["blur"], 24);
        assert_eq!(styled["panelBg"], source["panelBg"]);
        assert!(styled["popupBg"].as_str().unwrap().starts_with("rgba("));
        let off = files_theme(&json!({"effects":false}));
        assert_eq!(off["effects"], false);
        assert_eq!(off["popupBg"], "#353535");
        let old =
            json!({"nativeAppearance":"axia","filesAppearance":"adwaita","effects":true,"blur":18});
        assert_eq!(files_theme(&old), old);
        assert!(frame(&old).is_null());
    }
    #[test]
    fn traditional_frame_keeps_geometry_and_action_semantics() {
        let plan = frame(&files_theme(&json!({"mode":"dark"})));
        let theme = files_theme(&json!({"mode":"dark"}));
        let layout = frame_layout(&theme);
        assert!(layout.get("tokens").is_none());
        let mut without_tokens = plan.clone();
        without_tokens.as_object_mut().unwrap().remove("tokens");
        assert_eq!(layout, without_tokens);
        assert_eq!(plan["header"]["height"], 40);
        assert_eq!(
            plan["buttons"]
                .as_array()
                .unwrap()
                .iter()
                .map(|b| b["key"].as_str().unwrap())
                .collect::<Vec<_>>(),
            vec!["min", "max", "close"]
        );
        assert!(plan["controls"].get("right").is_some());
        assert!(plan["header"].get("backdropBlur").is_none());
    }
}
