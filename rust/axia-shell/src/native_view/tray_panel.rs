//! The tray panel of the menu bar: the icons of the applications that run in the background, their
//! full names, and their menus. A scene view of the session (see `shell_scene.rs`) like the network
//! panel: it fills the display below the bar, so a click outside the panel closes it, and the panel
//! hangs under the tray button. What it shows and does is `tray.rs` (one panel per view); this draws
//! that tree with the native host and carries the actions to it.
use super::{panel_nodes, NativeApp};
use crate::native_style::shell_theme;
use serde_json::{json, Value};
use std::{cell::Cell, rc::Rc};

const MARGIN: f64 = 8.;

/// The service behind the panel. The session implements it (`Live`, `tray::request`); the tests fake it.
pub(super) trait Backend {
    /// A `tray::request`; an error (or no change) is null.
    fn request(&self, input: Value) -> Value;
}

/// The session's own tray service.
pub(super) struct Live;
impl Backend for Live {
    fn request(&self, input: Value) -> Value {
        crate::tray::request(input).unwrap_or(Value::Null)
    }
}

pub(super) struct View {
    backend: Box<dyn Backend>,
    /// The id of this view's panel in `tray.rs`.
    panel: Option<u64>,
    /// The area's width, the x of the right edge of the button the panel hangs from (in the view)
    /// and the view's origin on the screen (an application is told where it was clicked).
    width: f64,
    anchor: f64,
    origin: (f64, f64),
    open: Rc<Cell<bool>>,
    appearance: Option<Rc<Value>>,
    /// The last panel the service described, as the host draws it.
    inner: Value,
    tree: Value,
}

impl View {
    pub(super) fn new(backend: Box<dyn Backend>, width: f64, anchor: f64, origin: (f64, f64), open: Rc<Cell<bool>>) -> Self {
        let panel = backend.request(json!({"op":"create"}))["id"].as_u64();
        let mut view = Self { backend, panel, width, anchor, origin, open, appearance: None, inner: Value::Null, tree: Value::Null };
        // the service starts a panel closed: this one is open from the start
        view.ask(&Value::Null, Some(json!(["toggle"])), Value::Null);
        view
    }
    fn theme(&self, input: &Value) -> Value {
        self.appearance.as_deref().cloned().unwrap_or_else(|| input["context"]["theme"].clone())
    }
    /// What `tray.rs` takes from the theme.
    fn colors(theme: &Value) -> Value {
        let mut out = serde_json::Map::new();
        for key in ["text", "textDim", "accent", "hover", "panelBg", "windowBorder", "blur"] {
            out.insert(key.into(), theme[key].clone());
        }
        Value::Object(out)
    }
    /// Asks the panel (an action first, if any) and keeps what it describes; it answers null when
    /// nothing changed. A tray with no applications left, or one the service closed, closes the view.
    fn ask(&mut self, theme: &Value, action: Option<Value>, at: Value) {
        let Some(id) = self.panel else { return };
        let mut input = json!({"op":"poll","id":id,"theme":Self::colors(theme)});
        if let Some(action) = action {
            input["op"] = json!("action");
            input["action"] = action;
            input["screenX"] = at["x"].clone();
            input["screenY"] = at["y"].clone();
        }
        let answer = self.backend.request(input);
        if !answer.is_object() || !answer["error"].is_null() {
            return;
        }
        if answer["open"] != true {
            self.open.set(false);
            return;
        }
        self.inner = self.place(&panel_nodes::convert(&answer["panel"]), theme);
    }
    /// The panel under its button, in the glass of the other panels.
    fn place(&self, panel: &Value, theme: &Value) -> Value {
        let mut out = panel.clone();
        let width = out["style"]["width"].as_f64().unwrap_or(184.);
        let left = (self.anchor - width).clamp(MARGIN, (self.width - width - MARGIN).max(MARGIN));
        if let Some(style) = out["style"].as_object_mut() {
            for key in ["right", "backgroundColor", "backdropFilter", "border"] {
                style.remove(key);
            }
            style.insert("left".into(), json!(left));
            style.insert("top".into(), json!(4));
            if let Some(glass) = shell_theme::dock_surface(theme).as_object() {
                style.extend(glass.iter().map(|(k, v)| (k.clone(), v.clone())));
            }
        }
        out["key"] = json!("panel");
        out["events"] = json!({"onMouseDown":["keep"]});
        out
    }
    fn render(&self) -> Value {
        json!({"kind":"view","key":"tray","events":{"onMouseDown":["close"]},
            "style":{"position":"absolute","left":0,"top":0,"right":0,"bottom":0},
            "children":[self.inner.clone()]})
    }
    /// Where a pointer event was, on the screen.
    fn at(&self, input: &Value) -> Value {
        json!({"x":input["x"].as_f64().unwrap_or(0.) + self.origin.0,"y":input["y"].as_f64().unwrap_or(0.) + self.origin.1})
    }
}

impl Drop for View {
    fn drop(&mut self) {
        if let Some(id) = self.panel {
            self.backend.request(json!({"op":"close","id":id}));
        }
    }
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
    /// Applications come and go, and their icons change: look again twice a second.
    fn refresh_ms(&self) -> Option<f64> {
        Some(500.)
    }
    fn request(&mut self, input: &Value) -> Value {
        let theme = self.theme(input);
        match input["cmd"].as_str() {
            Some("sync") => {
                self.ask(&theme, None, Value::Null);
                let tree = self.render();
                if tree == self.tree {
                    json!({"same":true})
                } else {
                    self.tree = tree.clone();
                    json!({"tree":tree})
                }
            }
            Some("close") => {
                self.ask(&theme, Some(json!(["dismiss"])), Value::Null);
                self.open.set(false);
                json!({})
            }
            Some(cmd @ ("activate" | "menu")) => {
                let at = self.at(input);
                self.ask(&theme, Some(json!([cmd, input["key"]])), at);
                json!({})
            }
            Some("closeContext") => {
                self.ask(&theme, Some(json!(["closeContext"])), Value::Null);
                json!({})
            }
            Some("menuEvent") => {
                // ["menuEvent", item, id]: the id comes after the key
                self.ask(&theme, Some(json!(["menuEvent", input["key"], input["rest"][0]])), Value::Null);
                json!({})
            }
            _ => json!({}),
        }
    }
}

#[cfg(test)]
#[path = "tray_panel_tests.rs"]
mod tests;
