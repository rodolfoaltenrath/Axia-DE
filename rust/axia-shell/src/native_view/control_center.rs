//! The Control Center: dark mode, effects, brightness, sound, what is playing, the accent colour,
//! Settings and Log Out. A scene view of the session (see `shell_scene.rs`): it fills the display
//! below the menu bar, so a click outside the panel closes it, and the panel sits at the top right.
use super::NativeApp;
use crate::native_style::shell_theme;
use serde_json::{json, Value};
use std::{cell::Cell, rc::Rc};

/// The panel is 320 px wide, 10 px from the right edge; its content starts 12 px in.
const PANEL: f64 = 320.;
const MARGIN: f64 = 10.;
const PAD: f64 = 12.;
/// A slider row: the icon (26), 8 px, the track, 8 px, the value (34).
const ICON: f64 = 26.;
const TRACK: f64 = 196.;
const BRIGHTNESS_MIN: f64 = 1.;
const BRIGHTNESS_MAX: f64 = 100.;

/// Everything the Control Center reads or changes. The session implements it (`Live`); the tests fake it.
pub(super) trait Sources {
    /// `{mode, effects, accent}` of the profile.
    fn settings(&self) -> Value;
    fn set_settings(&self, patch: Value);
    /// The default output: `{index, level, mute, description}`, or null while there is none.
    fn sound(&self) -> Value;
    fn set_level(&self, index: u64, level: f64);
    fn set_mute(&self, index: u64, mute: bool);
    /// `{devices: [{name, percent}], busy, error}`.
    fn brightness(&self) -> Value;
    fn set_brightness(&self, name: &str, percent: u32);
    /// What the playing app published (title, artist, cover, playing, pos, duration), or null.
    fn now_playing(&self) -> Value;
    /// A request to the shell: `logout`, `settings` or a media key (`toggle`, `next`, `prev`).
    fn shell(&self, action: &str);
}

#[derive(Clone, PartialEq)]
enum Drag {
    Brightness(String),
    Volume(u64),
}

pub(super) struct View {
    sources: Box<dyn Sources>,
    /// The width of the area the view fills; the panel hugs its right edge.
    width: f64,
    /// The panel never grows past this (the area minus the bar).
    max_height: f64,
    open: Rc<Cell<bool>>,
    appearance: Option<Rc<Value>>,
    drag: Option<Drag>,
    /// While the brightness slider is dragged, its value (the hardware answers a moment later).
    draft: Option<f64>,
    tree: Value,
}

impl View {
    pub(super) fn new(sources: Box<dyn Sources>, width: f64, max_height: f64, open: Rc<Cell<bool>>) -> Self {
        Self { sources, width, max_height, open, appearance: None, drag: None, draft: None, tree: Value::Null }
    }
    fn close(&self) {
        self.open.set(false);
    }
    fn theme(&self, input: &Value) -> Value {
        self.appearance.as_deref().cloned().unwrap_or_else(|| input["context"]["theme"].clone())
    }
    /// The left edge of a slider track, in the view's own coordinates.
    fn track_left(&self) -> f64 {
        self.width - MARGIN - PANEL + PAD + PAD + ICON + 8.
    }
    fn fraction(&self, x: f64) -> f64 {
        ((x - self.track_left()) / TRACK).clamp(0., 1.)
    }
    fn move_slider(&mut self, x: f64) {
        let f = self.fraction(x);
        match self.drag.clone() {
            Some(Drag::Brightness(name)) => {
                let percent = (BRIGHTNESS_MIN + f * (BRIGHTNESS_MAX - BRIGHTNESS_MIN)).round();
                self.draft = Some(percent);
                self.sources.set_brightness(&name, percent as u32);
            }
            Some(Drag::Volume(index)) => self.sources.set_level(index, f),
            None => {}
        }
    }

    fn render(&self, theme: &Value) -> Value {
        let settings = self.sources.settings();
        let dark = settings["mode"] == "dark";
        let effects = settings["effects"] != false;
        let glass = shell_theme::dock_surface(theme);
        let text_color = theme["text"].clone();
        let dim = theme["textDim"].clone();
        let tile = |key: &str, extra: Value, children: Vec<Value>| {
            let mut style = json!({"padding": PAD, "borderRadius": 12});
            merge(&mut style, &glass);
            merge(&mut style, &extra);
            json!({"kind":"view","key":key,"style":style,"children":children})
        };
        let caption = |label: Value| label_text(label, 12., 600, &text_color);

        let mut tiles = vec![json!({"kind":"view","key":"switches","style":{"flexDirection":"row","gap":10},"children":[
            tile("dark", json!({"flex":1,"gap":8}), vec![caption(json!({"key":"shell.cc.dark"})), toggle("dark", dark, theme)]),
            tile("effects", json!({"flex":1,"gap":8}), vec![caption(json!({"key":"shell.cc.effects"})), toggle("effects", effects, theme)]),
        ]})];

        tiles.push(tile("brightness", json!({"gap":8}), vec![caption(json!({"key":"prefs.display.brightness"})), self.brightness_row(theme, &dim)]));
        if let Some(sound) = self.sound_tile(&tile, theme, &text_color, &dim) {
            tiles.push(sound);
        }
        if let Some(playing) = self.playing_tile(theme, &text_color, &dim) {
            tiles.push(playing);
        }

        let accent_name = settings["accent"].as_str().unwrap_or("azul");
        let swatches: Vec<Value> = theme["accents"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|pair| Some((pair[0].as_str()?, pair[1].as_str()?)))
            .map(|(name, color)| {
                json!({"kind":"view","key":format!("accent:{name}"),"events":{"onClick":["accent", name]},
                    "style":{"width":22,"height":22,"borderRadius":11,"backgroundColor":color,
                        "border":if accent_name == name { format!("2px solid {}", text_color.as_str().unwrap_or("#fff")) } else { "0 solid transparent".into() }}})
            })
            .collect();
        tiles.push(tile("accent", json!({"gap":10}), vec![caption(json!({"key":"shell.cc.accent"})),
            json!({"kind":"view","key":"swatches","style":{"flexDirection":"row","gap":10},"children":swatches})]));

        let button = |key: &str, label: &str, color: Value| {
            let mut t = tile(key, json!({"flex":1,"alignItems":"center"}), vec![label_text(json!({"key":label}), 12., 600, &color)]);
            t["events"] = json!({"onClick":[key]});
            t["hoverStyle"] = json!({"opacity":0.85});
            t
        };
        tiles.push(json!({"kind":"view","key":"actions","style":{"flexDirection":"row","gap":10},"children":[
            button("settings", "shell.menu.settings", text_color.clone()),
            button("logout", "shell.menu.logout", json!("#ff5f57")),
        ]}));

        let max_height = (690f64).min(self.max_height - 24.);
        let mut panel_style = json!({"width":PANEL,"padding":PAD,"maxHeight":max_height,"borderRadius":16,"boxShadow":"0 8px 24px rgba(0,0,0,0.3)"});
        merge(&mut panel_style, &glass);
        json!({"kind":"view","key":"control-center","events":{"onMouseDown":["close"]},
            "style":{"position":"absolute","left":0,"top":0,"right":0,"bottom":0,"alignItems":"flex-end","paddingTop":6,"paddingRight":MARGIN},
            "children":[{"kind":"view","key":"panel","events":{"onMouseDown":["keep"]},"style":panel_style,"children":[
                {"kind":"scroll","key":"cc-scroll","style":{"flexGrow":0,"flexShrink":1,"flexBasis":"auto"},"children":[
                    {"kind":"view","key":"cc-tiles","style":{"gap":10},"children":tiles}]}]}]})
    }

    fn brightness_row(&self, theme: &Value, dim: &Value) -> Value {
        let state = self.sources.brightness();
        let Some(device) = state["devices"].as_array().and_then(|d| d.first()) else {
            return json!({"kind":"view","key":"brightness-none","style":{"opacity":0.45,"gap":6},"children":[
                json!({"kind":"view","style":{"height":20,"justifyContent":"center"},"children":[
                    {"kind":"view","style":{"height":4,"borderRadius":2,"backgroundColor":theme["control"]}}]}),
                label_text(json!({"key":"shell.cc.brightnessUnavailable"}), 11., 400, dim)]});
        };
        let percent = self.draft.or_else(|| device["percent"].as_f64()).unwrap_or(BRIGHTNESS_MIN).clamp(BRIGHTNESS_MIN, BRIGHTNESS_MAX);
        let f = (percent - BRIGHTNESS_MIN) / (BRIGHTNESS_MAX - BRIGHTNESS_MIN);
        let mut rows = vec![slider_row("brightness", json!("☀"), f, &format!("{} %", percent.round()), theme, dim, Some(["brightness", device["name"].as_str().unwrap_or("")]), None)];
        if state["error"].as_str().is_some_and(|e| !e.is_empty()) {
            rows.push(label_text(json!({"key":"shell.cc.brightnessFailed"}), 12., 400, &theme["text"]));
        }
        json!({"kind":"view","key":"brightness-body","style":{"gap":8},"children":rows})
    }

    fn sound_tile(&self, tile: &dyn Fn(&str, Value, Vec<Value>) -> Value, theme: &Value, text: &Value, dim: &Value) -> Option<Value> {
        let sink = self.sources.sound();
        let index = sink["index"].as_u64()?;
        let level = sink["level"].as_f64().unwrap_or(0.);
        let mute = sink["mute"] == true;
        let pct = (level * 100.).round();
        let glyph = if mute || pct == 0. { "🔇" } else if pct < 40. { "🔈" } else if pct < 75. { "🔉" } else { "🔊" };
        let value = if mute { "—".to_owned() } else { format!("{pct} %") };
        Some(tile("sound", json!({"gap":8}), vec![
            json!({"kind":"view","key":"sound-head","style":{"flexDirection":"row","justifyContent":"space-between"},"children":[
                label_text(json!({"key":"shell.cc.sound"}), 12., 600, text),
                json!({"kind":"text","label":sink["description"].as_str().unwrap_or(""),"style":{"fontSize":11,"color":dim,"whiteSpace":"nowrap","maxWidth":200,"overflow":"hidden"}})]}),
            slider_row("volume", json!(glyph), level.min(1.), &value, theme, dim, None, Some(index)),
        ]))
    }

    fn playing_tile(&self, theme: &Value, text: &Value, dim: &Value) -> Option<Value> {
        let info = self.sources.now_playing();
        if !info.is_object() {
            return None;
        }
        let pct = match info["duration"].as_f64() {
            Some(d) if d > 0. => (info["pos"].as_f64().unwrap_or(0.) / d).clamp(0., 1.),
            _ => 0.,
        };
        let cover = match info["cover"].as_str().filter(|c| !c.is_empty()) {
            Some(src) => json!({"kind":"image","src":src,"style":{"width":44,"height":44,"objectFit":"cover"}}),
            None => label_text(json!("♪"), 20., 400, text),
        };
        let title = info["title"].as_str().filter(|t| !t.is_empty()).map_or(json!({"key":"media.nowPlaying.unknown"}), |t| json!(t));
        let artist = info["artist"].as_str().filter(|t| !t.is_empty()).map_or(json!({"key":"media.nowPlaying.title"}), |t| json!(t));
        let button = |key: &str, glyph: &str, size: f64| {
            json!({"kind":"view","key":key,"events":{"onClick":[key]},"hoverStyle":{"backgroundColor":theme["hover"]},
                "style":{"width":28,"height":28,"borderRadius":14,"alignItems":"center","justifyContent":"center"},
                "children":[label_text(json!(glyph), size, 400, text)]})
        };
        Some(json!({"kind":"view","key":"playing","style":{"padding":PAD,"borderRadius":12,"backgroundColor":theme["hover"],
            "border":format!("1px solid {}", theme["separator"].as_str().unwrap_or("transparent")),"gap":8},"children":[
            {"kind":"view","key":"playing-head","style":{"flexDirection":"row","alignItems":"center","gap":10},"children":[
                {"kind":"view","key":"cover","style":{"width":44,"height":44,"borderRadius":8,"overflow":"hidden","backgroundColor":theme["control"],"alignItems":"center","justifyContent":"center"},"children":[cover]},
                {"kind":"view","key":"playing-text","style":{"flex":1,"gap":2,"overflow":"hidden"},"children":[
                    json!({"kind":"text","label":title,"style":{"fontSize":12,"fontWeight":600,"color":text,"whiteSpace":"nowrap"}}),
                    json!({"kind":"text","label":artist,"style":{"fontSize":11,"color":dim,"whiteSpace":"nowrap"}})]},
                {"kind":"view","key":"playing-keys","style":{"flexDirection":"row","alignItems":"center","direction":"ltr"},"children":[
                    button("prev", "⏮", 16.), button("toggle", if info["playing"] == true { "⏸" } else { "▶" }, 18.), button("next", "⏭", 16.)]}]},
            {"kind":"view","key":"playing-bar","style":{"height":3,"borderRadius":2,"backgroundColor":theme["control"],"direction":"ltr"},"children":[
                {"kind":"view","style":{"width":format!("{}%", (pct * 100.).round()),"height":3,"borderRadius":2,"backgroundColor":theme["accent"]}}]}]}))
    }
}

fn merge(target: &mut Value, extra: &Value) {
    if let (Some(target), Some(extra)) = (target.as_object_mut(), extra.as_object()) {
        for (key, value) in extra {
            target.insert(key.clone(), value.clone());
        }
    }
}
fn label_text(label: Value, size: f64, weight: u32, color: &Value) -> Value {
    json!({"kind":"text","label":label,"style":{"fontSize":size,"fontWeight":weight,"color":color}})
}
/// A 42 x 24 switch, like the SDK's `Toggle`.
fn toggle(key: &str, on: bool, theme: &Value) -> Value {
    json!({"kind":"view","key":format!("toggle:{key}"),"events":{"onClick":["switch", key]},
        "style":{"width":42,"height":24,"borderRadius":12,"direction":"ltr","backgroundColor":if on { &theme["accent"] } else { &theme["control"] }},
        "children":[{"kind":"view","style":{"position":"absolute","top":2,"left":if on { 42. - 20. - 2. } else { 2. },"width":20,"height":20,"borderRadius":10,
            "backgroundColor":"#ffffff","boxShadow":"0 1px 3px rgba(0,0,0,0.35)"}}]})
}
/// An icon, a 196 px slider and its value. `brightness` carries the device, `volume` the sink.
#[allow(clippy::too_many_arguments)]
fn slider_row(key: &str, icon: Value, f: f64, value: &str, theme: &Value, dim: &Value, device: Option<[&str; 2]>, sink: Option<u64>) -> Value {
    let down = match (device, sink) {
        (Some([cmd, name]), _) => json!([cmd, name]),
        (_, Some(index)) => json!(["volume", index]),
        _ => json!(["keep"]),
    };
    let icon_node = json!({"kind":"view","key":format!("{key}-icon"),"style":{"width":ICON,"alignItems":"center"},"children":[label_text(icon, if key == "volume" { 15. } else { 18. }, 400, dim)]});
    let mut icon_node = icon_node;
    if key == "volume" {
        icon_node["events"] = json!({"onClick":["mute", sink.unwrap_or(0)]});
    }
    json!({"kind":"view","key":format!("{key}-row"),"style":{"flexDirection":"row","alignItems":"center","gap":8,"direction":"ltr"},"children":[
        icon_node,
        {"kind":"view","key":format!("{key}-track"),"events":{"onMouseDown":down},"style":{"width":TRACK,"height":20,"justifyContent":"center","direction":"ltr"},"children":[
            {"kind":"view","style":{"height":4,"borderRadius":2,"backgroundColor":theme["control"]},"children":[
                {"kind":"view","style":{"width":(f * TRACK).max(0.),"height":4,"borderRadius":2,"backgroundColor":theme["accent"]}}]},
            {"kind":"view","style":{"position":"absolute","left":f * (TRACK - 16.),"top":2,"width":16,"height":16,"borderRadius":8,
                "backgroundColor":"#ffffff","boxShadow":"0 1px 3px rgba(0,0,0,0.4)"}}]},
        {"kind":"text","label":value,"style":{"fontSize":11,"color":dim,"width":34,"textAlign":"end"}}]})
}

impl NativeApp for View {
    fn uses_native_appearance(&self) -> bool {
        true
    }
    fn uses_shell_appearance(&self) -> bool {
        true
    }
    fn set_native_appearance(&mut self, theme: Rc<Value>) {
        self.appearance = Some(theme);
    }
    /// The sources (sound, brightness, what is playing) change on their own: look again every 250 ms.
    fn refresh_ms(&self) -> Option<f64> {
        Some(250.)
    }
    fn request(&mut self, input: &Value) -> Value {
        match input["cmd"].as_str() {
            Some("sync") => {
                let tree = self.render(&self.theme(input));
                // the draft stays until the hardware has caught up with the last write
                if self.drag.is_none() && self.sources.brightness()["busy"] != true {
                    self.draft = None;
                }
                if tree == self.tree {
                    json!({"same":true})
                } else {
                    self.tree = tree.clone();
                    json!({"tree":tree})
                }
            }
            Some("close") => {
                self.close();
                json!({})
            }
            Some("switch") => {
                let settings = self.sources.settings();
                match input["key"].as_str() {
                    Some("dark") => self.sources.set_settings(json!({"mode": if settings["mode"] == "dark" { "light" } else { "dark" }})),
                    Some("effects") => self.sources.set_settings(json!({"effects": settings["effects"] == false})),
                    _ => {}
                }
                json!({})
            }
            Some("accent") => {
                if let Some(name) = input["key"].as_str() {
                    self.sources.set_settings(json!({"accent": name}));
                }
                json!({})
            }
            Some("mute") => {
                if let Some(index) = input["key"].as_u64() {
                    let sink = self.sources.sound();
                    self.sources.set_mute(index, sink["mute"] != true);
                }
                json!({})
            }
            Some("brightness") => {
                self.drag = input["key"].as_str().map(|name| Drag::Brightness(name.to_owned()));
                self.start(input)
            }
            Some("volume") => {
                self.drag = input["key"].as_u64().map(Drag::Volume);
                self.start(input)
            }
            Some("pointerMove") => {
                if let Some(x) = input["x"].as_f64() {
                    self.move_slider(x);
                }
                json!({"capture":true})
            }
            Some("dragEnd") => {
                self.drag = None;
                json!({"capture":false})
            }
            Some(action @ ("toggle" | "prev" | "next")) => {
                self.sources.shell(action);
                json!({})
            }
            Some(action @ ("settings" | "logout")) => {
                self.sources.shell(action);
                self.close();
                json!({})
            }
            _ => json!({}),
        }
    }
}
impl View {
    /// The pointer went down on a slider: it follows the pointer until the button is released.
    fn start(&mut self, input: &Value) -> Value {
        if self.drag.is_some() {
            if let Some(x) = input["x"].as_f64() {
                self.move_slider(x);
            }
        }
        json!({"capture": self.drag.is_some()})
    }
}

#[cfg(test)]
#[path = "control_center_tests.rs"]
mod tests;
