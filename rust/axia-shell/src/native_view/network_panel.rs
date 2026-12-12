//! The network panel of the menu bar: Wi-Fi on/off, the networks in range, the password of the one
//! being joined. A scene view of the session (see `shell_scene.rs`) like the Control Center: it fills
//! the display below the bar, so a click outside the panel closes it, and the panel hangs under the
//! network icon. What it shows and does is `network.rs` (its `compact` panel, one per view); this only
//! draws that tree with the native host and carries the actions to it.
use super::{panel_nodes, NativeApp};
use crate::native_style::shell_theme;
use serde_json::{json, Value};
use std::{cell::Cell, rc::Rc};

const WIDTH: f64 = 320.;
const MARGIN: f64 = 8.;
const PAD: f64 = 12.;

/// The service behind the panel. The session implements it (`Live`, `network::request`); the tests fake it.
pub(super) trait Backend {
    /// A `network::request`; an error (or no change) is null.
    fn request(&self, input: Value) -> Value;
    /// A request to the shell: `settings` (open the Network page).
    fn shell(&self, action: &str);
}

/// The session's own network service.
pub(super) struct Live {
    owner: crate::winmodel::WeakSession,
}
impl Live {
    pub(super) fn new(owner: crate::winmodel::WeakSession) -> Self {
        Self { owner }
    }
}
impl Backend for Live {
    fn request(&self, input: Value) -> Value {
        crate::network::request(input).unwrap_or(Value::Null)
    }
    fn shell(&self, action: &str) {
        if let Some(owner) = self.owner.upgrade() {
            owner.queue_service_effects(vec![json!({"kind":"barPanel","panel":"network","action":action})]);
        }
    }
}

pub(super) struct View {
    backend: Box<dyn Backend>,
    /// The id of this view's panel in `network.rs`.
    panel: Option<u64>,
    /// The area's width, and the x of the right edge of the icon the panel hangs from (in the view).
    width: f64,
    anchor: f64,
    max_height: f64,
    open: Rc<Cell<bool>>,
    appearance: Option<Rc<Value>>,
    /// The last tree the panel described, as the host draws it.
    inner: Value,
    tree: Value,
}

impl View {
    pub(super) fn new(backend: Box<dyn Backend>, width: f64, anchor: f64, max_height: f64, open: Rc<Cell<bool>>) -> Self {
        let panel = backend.request(json!({"op":"create","compact":true}))["id"].as_u64();
        Self { backend, panel, width, anchor, max_height, open, appearance: None, inner: Value::Null, tree: Value::Null }
    }
    fn theme(&self, input: &Value) -> Value {
        self.appearance.as_deref().cloned().unwrap_or_else(|| input["context"]["theme"].clone())
    }
    /// What `network.rs` takes from the theme.
    fn colors(theme: &Value) -> Value {
        let mut out = serde_json::Map::new();
        for key in ["text", "textDim", "accent", "hover", "selection", "panelBg", "windowBorder", "blur"] {
            out.insert(key.into(), theme[key].clone());
        }
        Value::Object(out)
    }
    /// Asks the panel (an action first, if any) and keeps what it describes; it answers null when
    /// nothing changed.
    fn ask(&mut self, theme: &Value, action: Option<(Value, Value)>) {
        let Some(id) = self.panel else { return };
        let mut input = json!({"op":"poll","id":id,"theme":Self::colors(theme)});
        if let Some((action, value)) = action {
            input["op"] = json!("action");
            input["action"] = action;
            input["value"] = value;
        }
        let answer = self.backend.request(input);
        if answer.is_object() && answer["error"].is_null() {
            self.inner = panel_nodes::convert(&answer);
        }
    }
    fn render(&self, theme: &Value) -> Value {
        let width = WIDTH.min(self.width - 2. * MARGIN);
        let left = (self.anchor - width).clamp(MARGIN, (self.width - width - MARGIN).max(MARGIN));
        let mut style = json!({"position":"absolute","left":left,"top":4,"width":width,"padding":PAD,"borderRadius":16,
            "boxShadow":"0 8px 24px rgba(0,0,0,0.3)"});
        if let (Some(style), Some(glass)) = (style.as_object_mut(), shell_theme::dock_surface(theme).as_object()) {
            style.extend(glass.iter().map(|(k, v)| (k.clone(), v.clone())));
        }
        let height = (440f64).min(self.max_height - 24.);
        json!({"kind":"view","key":"network","events":{"onMouseDown":["close"]},
            "style":{"position":"absolute","left":0,"top":0,"right":0,"bottom":0},
            "children":[{"kind":"view","key":"panel","events":{"onMouseDown":["keep"]},"style":style,"children":[
                {"kind":"scroll","key":"network-scroll","style":{"flexGrow":0,"flexShrink":1,"flexBasis":"auto","maxHeight":height},
                    "children":[self.inner.clone()]}]}]})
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
    /// The scan results and the connection change on their own: look again twice a second.
    fn refresh_ms(&self) -> Option<f64> {
        Some(500.)
    }
    fn request(&mut self, input: &Value) -> Value {
        let theme = self.theme(input);
        match input["cmd"].as_str() {
            Some("sync") => {
                self.ask(&theme, None);
                let tree = self.render(&theme);
                if tree == self.tree {
                    json!({"same":true})
                } else {
                    self.tree = tree.clone();
                    json!({"tree":tree})
                }
            }
            Some("close") => {
                self.open.set(false);
                json!({})
            }
            Some("settings") => {
                self.backend.shell("settings");
                self.open.set(false);
                json!({})
            }
            Some(cmd @ ("scan" | "toggle" | "select" | "password" | "cancel" | "connect")) => {
                let action = if input["key"].is_null() { json!([cmd]) } else { json!([cmd, input["key"]]) };
                self.ask(&theme, Some((action, input["value"].clone())));
                json!({})
            }
            _ => json!({}),
        }
    }
}

#[cfg(test)]
#[path = "network_panel_tests.rs"]
mod tests;
