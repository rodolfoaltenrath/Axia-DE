//! A minimized surface's placeholder inside its transformed window frame.
use super::NativeApp;
use axia_state::{Reader, Subscription};
use serde_json::{json, Value};
use std::rc::Rc;

pub(super) struct Placeholder {
    windows: Reader<crate::winmodel::WindowState>,
    window_changes: Subscription,
    projection: Reader<Option<Value>>,
    projection_changes: Subscription,
    appearance: Option<Rc<Value>>,
    id: String,
    tree: Value,
}

impl Placeholder {
    pub(super) fn new(session: &crate::winmodel::Session) -> Self {
        let windows = session.reader();
        let window_changes = windows.subscribe();
        let projection = session.desktop_service().borrow().chrome_reader();
        let projection_changes = projection.subscribe();
        Self { windows, window_changes, projection, projection_changes, appearance: None, id: String::new(), tree: Value::Null }
    }

    fn render(&self, input: &Value) -> Value {
        let empty = ||json!({"kind":"view","key":"overview-placeholder","style":{"pointerEvents":"none"}});
        let windows = self.windows.read();
        let Some(window) = windows.window(&self.id) else { return empty(); };
        if !windows.overview() || !window.minimized() || !window.surface() { return empty(); }
        let projection = self.projection.read();
        let Some(state) = projection.as_ref() else { return empty(); };
        let Some(scale) = state["places"][&self.id]["scale"].as_f64().filter(|scale|scale.is_finite() && *scale >= 48. / 512.) else { return empty(); };
        let Some(row) = state["nativeChrome"].as_array().and_then(|rows|rows.iter().find(|row|row["id"]==self.id && row["title"].is_string() && row["icon"].is_object())) else { return empty(); };
        let theme = self.appearance.as_deref().unwrap_or(&input["context"]["theme"]);
        let rounded = |size: f64| (size / scale).round();
        json!({"kind":"view","key":"overview-placeholder","style":{
            "position":"absolute","left":0,"top":0,"right":0,"bottom":0,
            "alignItems":"center","justifyContent":"center","gap":rounded(10.),"padding":rounded(12.),
            "backgroundColor":theme["windowBg"],"borderRadius":if window.maximized(){0}else{8},
            "overflow":"hidden","pointerEvents":"none"},"children":[
                super::icons::from_descriptor(&row["icon"],rounded(48.),row["title"].as_str().unwrap_or("")),
                {"kind":"text","key":"title","label":row["title"],"style":{"maxWidth":"100%","fontSize":rounded(13.),
                    "color":theme["textDim"],"whiteSpace":"nowrap","textOverflow":"ellipsis"}}
            ]})
    }
}

impl NativeApp for Placeholder {
    fn uses_native_appearance(&self) -> bool { true }
    fn uses_shell_appearance(&self) -> bool { true }
    fn set_native_appearance(&mut self, theme: Rc<Value>) { self.appearance = Some(theme); }
    fn invalidated(&self) -> bool { self.window_changes.pending() || self.projection_changes.pending() }
    fn request(&mut self, input: &Value) -> Value {
        if input["cmd"] != "sync" { return json!({}); }
        self.window_changes.take();
        self.projection_changes.take();
        if let Some(id) = input["args"]["id"].as_str() { self.id = id.to_owned(); }
        let tree = self.render(input);
        if tree == self.tree { return json!({"same":true}); }
        self.tree = tree.clone();
        json!({"tree":tree})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_tracks_the_session_and_ignores_non_surface_windows() {
        super::super::services::displays::update(&json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true}]})).unwrap();
        let mut session = crate::winmodel::Session::default();
        session.debug_load(&[json!({"id":"linux#7","app":"linux","title":"Example","x":0,"y":0,"w":400,"h":300,"desktop":1,"minimized":true,"args":{"surface":7,"appId":"org.example"}})]);
        let facts = json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true,"work":{"x":0,"y":28,"w":1000,"h":600}}],"apps":{},"snap":true});
        let metadata = json!({"registry":[],"catalog":[]});
        let service = session.desktop_service();
        service.borrow_mut().theme_facts(&facts,true);
        session.call("overviewOpen",&[json!({}),Value::Null]).unwrap();
        let projection = service.borrow_mut().overview_now(&mut session,&metadata);
        let scale = projection["places"]["linux#7"]["scale"].as_f64().unwrap();
        let mut view = Placeholder::new(&session);
        let input = json!({"cmd":"sync","args":{"id":"linux#7"},"context":{"theme":{"windowBg":"#111111","textDim":"#aaaaaa"}}});
        let tree = view.request(&input)["tree"].clone();
        assert_eq!(tree["style"]["gap"],json!((10. / scale).round()));
        assert_eq!(tree["children"][1]["label"],"Example");
        assert_eq!(tree["children"][0]["style"]["width"],json!((48. / scale).round()));
        assert!(!view.invalidated());
        session.call("patch",&[json!({}),json!("linux#7"),json!({"title":"Changed"})]).unwrap();
        service.borrow_mut().overview_effects(&mut session,&metadata);
        assert!(view.invalidated());
        assert_eq!(view.request(&input)["tree"]["children"][1]["label"],"Changed");
        session.call("setArgs",&[json!({}),json!("linux#7"),json!({"surface":0})]).unwrap();
        assert_eq!(view.request(&input)["tree"]["style"]["pointerEvents"],"none");
        assert!(view.tree["children"].is_null());
        session.call("setArgs",&[json!({}),json!("linux#7"),json!({"surface":7,"appId":"org.example"})]).unwrap();
        session.call("toggleMaximize",&[json!({}),json!("linux#7")]).unwrap();
        service.borrow_mut().overview_effects(&mut session,&metadata);
        assert_eq!(view.request(&input)["tree"]["style"]["borderRadius"],0);
        let weak = session.downgrade();
        drop(service); drop(session);
        assert!(weak.upgrade().is_none(),"the placeholder does not retain the session");
    }
}
