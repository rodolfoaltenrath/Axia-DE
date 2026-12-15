//! Shared app surfaces and palettes.
use serde_json::{json, Value};

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    /// Content area behind the cards.
    pub bg: &'static str,
    pub card: &'static str,
    pub text: &'static str,
    pub dim: &'static str,
    pub line: &'static str,
    /// Selected sidebar entry and inline chips.
    pub selected: &'static str,
    /// Bar tracks and empty chart areas.
    pub track: &'static str,
    pub shadow: &'static str,
    /// RGBA used by rasters (icons, rings) for text-coloured strokes.
    pub ink_dim: [u8; 4],
    pub ring_track: [u8; 4],
}
pub fn palette(theme: &Value) -> Palette {
    if theme["mode"] == "light" {
        Palette {
            dark: false,
            bg: "#efeef3",
            card: "#ffffff",
            text: "#1d1d1f",
            dim: "#6e6e76",
            line: "#e2e1e7",
            selected: "#d3d2da",
            track: "#e8e7ed",
            shadow: "#0000001f",
            ink_dim: [110, 110, 118, 255],
            ring_track: [0, 0, 0, 22],
        }
    } else {
        Palette {
            dark: true,
            bg: "#1b1b1e",
            card: "#2a2a2f",
            text: "#f2f2f5",
            dim: "#9d9da6",
            line: "#38383f",
            selected: "#3a3a42",
            track: "#3a3a41",
            shadow: "#00000066",
            ink_dim: [157, 157, 166, 255],
            ring_track: [255, 255, 255, 26],
        }
    }
}

/// Glass navigation surface matching the Dock, with opaque fallbacks.
/// Callers can add their own layout and spacing to the returned style.
pub fn glass_sidebar(theme: &Value, palette: &Palette) -> Value {
    let effects = theme["effects"] != false;
    let background = if effects {
        theme["dockBg"].as_str().filter(|s| !s.is_empty()).unwrap_or(if palette.dark {
            "rgba(46,46,56,0.3765)"
        } else {
            "rgba(255,255,255,0.3412)"
        })
    } else if palette.dark { "#2a2a30" } else { "#f2f2f5" };
    let blur = if effects { theme["blur"].as_f64().unwrap_or(24.) } else { 0. };
    let outline = theme["dockBorder"].as_str().unwrap_or(palette.line);
    json!({"backgroundColor": background, "backdropFilter": format!("blur({blur}px)"),
        "borderTopRightRadius": 12, "borderBottomRightRadius": 12,
        "borderEndWidth": 1, "borderEndColor": outline})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_sidebar_respects_theme_and_effects() {
        let dark = json!({"mode":"dark", "effects":true, "dockBg":"rgba(1,2,3,0.5)", "dockBorder":"#abcdef", "blur":18});
        let style = glass_sidebar(&dark, &palette(&dark));
        assert_eq!(style["backgroundColor"], dark["dockBg"]);
        assert_eq!(style["backdropFilter"], "blur(18px)");
        assert_eq!(style["borderEndColor"], "#abcdef");
        assert_eq!(style["borderTopRightRadius"], 12);
        assert_eq!(style["borderBottomRightRadius"], 12);

        for (mode, background) in [("dark", "#2a2a30"), ("light", "#f2f2f5")] {
            let theme = json!({"mode":mode, "effects":false, "blur":24});
            let style = glass_sidebar(&theme, &palette(&theme));
            assert_eq!(style["backgroundColor"], background);
            assert_eq!(style["backdropFilter"], "blur(0px)");
        }
    }
}
