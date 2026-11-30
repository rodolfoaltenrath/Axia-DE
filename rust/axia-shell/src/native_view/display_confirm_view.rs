//! Resident confirmation sheet; the transaction and clock belong to the session.
use super::NativeApp;
use crate::winmodel::WeakSession;
use axia_state::{Reader, Subscription};
use serde_json::{json, Value};
use std::rc::Rc;

pub(super) struct View {
    owner: WeakSession,
    displays: Reader<Vec<Value>>,
    changes: Subscription,
    appearance: Option<Rc<Value>>,
    seen: Value,
    tree: Value,
}
impl View {
    pub fn new(owner: WeakSession, displays: Reader<Vec<Value>>) -> Self {
        let changes = displays.subscribe();
        Self {
            owner,
            displays,
            changes,
            appearance: None,
            seen: Value::Null,
            tree: Value::Null,
        }
    }
    fn state(&self) -> Value {
        self.owner
            .upgrade()
            .map_or(Value::Null, |s| s.display_confirm_state())
    }
    fn render(&self, state: &Value, theme: &Value) -> Value {
        let displays = self.displays.read();
        let Some(display) = displays
            .iter()
            .find(|d| d["main"] == true)
            .or_else(|| displays.first())
        else {
            return json!({"kind":"view","key":"display-confirm","style":{"pointerEvents":"none"}});
        };
        if state.is_null() {
            return json!({"kind":"view","key":"display-confirm","style":{"pointerEvents":"none"}});
        }
        let dark = theme["mode"] != "light";
        let accent = theme["accent"].as_str().unwrap_or("#0a84ff");
        let text = if dark { "#ffffff" } else { "#1d1d1f" };
        let panel = if dark { "#2b2b2f" } else { "#ececee" };
        let button = |key: &str, primary: bool| {
            json!({"kind":"view","key":key,"events":{"onClick":[key]},
            "hoverStyle":{"opacity":0.88},"style":{"flexGrow":1,"flexBasis":0,"height":28,"borderRadius":7,
                "alignItems":"center","justifyContent":"center","backgroundColor":if primary {accent} else if dark {"rgba(255,255,255,0.14)"} else {"#ffffff"}},
            "children":[{"kind":"text","label":{"key":format!("prefs.display.{key}")},"style":{"fontSize":13,"fontWeight":500,"color":if primary {"#ffffff"} else {text}}}]})
        };
        json!({"kind":"view","key":"display-confirm","style":{"position":"absolute","left":display["x"],"top":display["y"],
        "width":display["w"],"height":display["h"],"alignItems":"center","justifyContent":"center","backgroundColor":"rgba(0,0,0,0.12)"},
        "children":[{"kind":"view","key":"panel","style":{"width":260,"borderRadius":12,"paddingTop":20,"paddingHorizontal":16,"paddingBottom":16,
            "alignItems":"center","backgroundColor":panel,"border":if dark {"1px solid rgba(255,255,255,0.12)"} else {"1px solid rgba(0,0,0,0.1)"},
            "boxShadow":"0 18px 50px rgba(0,0,0,0.4)"},"children":[
            {"kind":"view","style":{"width":56,"height":56,"alignItems":"center"},"children":[
                {"kind":"view","style":{"width":56,"height":38,"borderRadius":4,"border":format!("3px solid {accent}"),"backgroundColor":"rgba(10,132,255,0.12)"}},
                {"kind":"view","style":{"width":7,"height":8,"backgroundColor":accent}},
                {"kind":"view","style":{"width":24,"height":3,"borderRadius":2,"backgroundColor":accent}}]},
            {"kind":"text","label":{"key":"prefs.display.keepTitle"},"style":{"width":228,"marginTop":10,"fontSize":13,"fontWeight":700,"color":text,"textAlign":"center","lineHeight":1.3}},
            {"kind":"text","label":{"key":"prefs.display.keepBody","params":{"count":state["left"]}},"style":{"width":228,"marginTop":6,"fontSize":11,"color":text,"opacity":0.8,"textAlign":"center","lineHeight":1.4}},
            {"kind":"view","style":{"flexDirection":"row","gap":8,"marginTop":16,"alignSelf":"stretch"},"children":[button("revert",false),button("keep",true)]}
        ]}]})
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
    fn invalidated(&self) -> bool {
        self.changes.pending() || self.state() != self.seen
    }
    fn request(&mut self, input: &Value) -> Value {
        match input["cmd"].as_str() {
            Some("sync") => {
                self.changes.take();
                let state = self.state();
                let theme = self
                    .appearance
                    .clone()
                    .unwrap_or_else(|| Rc::new(input["context"]["theme"].clone()));
                let tree = self.render(&state, &theme);
                self.seen = state;
                if self.tree == tree {
                    json!({"same":true})
                } else {
                    self.tree = tree.clone();
                    json!({"tree":tree})
                }
            }
            Some(action @ ("keep" | "revert")) => {
                if let Some(owner) = self.owner.upgrade() {
                    owner.display_confirm_command(&json!({"action":action}));
                }
                json!({})
            }
            _ => json!({}),
        }
    }
}
