//! The Overview backdrop is placed below the windows by the theme's anchor.
//! Its geometry, visibility and empty state come from the session projection.
use super::NativeApp;
use axia_state::{Reader, Subscription};
use serde_json::{json, Value};

pub(super) struct Backdrop {
    session: Option<crate::winmodel::WeakSession>,
    projection: Reader<Option<Value>>,
    changes: Subscription,
    tree: Value,
    locale: Value,
}

impl Backdrop {
    pub(super) fn new(session: &crate::winmodel::Session) -> Self {
        let projection = session.desktop_service().borrow().chrome_reader();
        Self { session: Some(session.downgrade()), ..Self::from_reader(projection) }
    }

    fn from_reader(projection: Reader<Option<Value>>) -> Self {
        let changes = projection.subscribe();
        Self { session: None, projection, changes, tree: Value::Null, locale: Value::Null }
    }

    fn render(&self) -> Value {
        let projection = self.projection.read();
        let Some(state) = projection.as_ref() else {
            return json!({"kind":"view","key":"overview-backdrop","style":{"pointerEvents":"none"}});
        };
        let area = &state["area"];
        let children = if state["list"].as_array().is_some_and(|list|list.is_empty()) {
            vec![json!({"kind":"text","key":"empty","label":{"key":"shell.desktops.empty"},"style":{"fontSize":15,"color":"#fff"}})]
        } else { Vec::new() };
        json!({"kind":"view","key":"overview-backdrop","events":{"onClick":["backdrop"]},
            "style":{"position":"absolute","left":area["x"],"top":area["y"],"width":area["w"],"height":area["h"],
                "backgroundColor":"rgba(8,10,16,0.45)","alignItems":"center","justifyContent":"center"},"children":children})
    }

    fn close(&mut self) -> Value {
        let Some(owner) = &self.session else {
            return json!({"effects":[{"kind":"overview","op":"backdrop"}]});
        };
        let Some(mut session) = owner.upgrade() else { return json!({}); };
        let reader = session.reader();
        let state = reader.read();
        if !state.overview() { return json!({}); }
        let normal = state.overview_owned().is_some();
        drop(state);
        if !normal {
            let token = self.projection.read().as_ref().and_then(|state|state["assistToken"].as_u64());
            let Some(token) = token else { return json!({}); };
            let service = session.desktop_service();
            let reply = service.borrow_mut().assist_action(&mut session,token,"backdrop","");
            return reply;
        }
        let Ok(reply) = session.call("overviewClose",&[json!({})]) else { return json!({}); };
        let mut effects = Vec::new();
        if reply["state"].is_object() { effects.push(json!({"kind":"windowModel","reply":reply})); }
        effects.push(json!({"kind":"overviewState","state":null}));
        json!({"effects":effects})
    }
}

impl NativeApp for Backdrop {
    fn invalidated(&self) -> bool { self.changes.pending() }

    fn request(&mut self, input: &Value) -> Value {
        match input["cmd"].as_str() {
            Some("sync") => {
                self.changes.take();
                let tree = self.render();
                let locale = json!([input["lang"],input["context"]["localeRevision"]]);
                if tree == self.tree && locale == self.locale { return json!({"same":true}); }
                self.tree = tree.clone();
                self.locale = locale;
                json!({"tree":tree})
            }
            Some("backdrop") => self.close(),
            _ => json!({}),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axia_state::Store;

    #[test]
    fn follows_projection_geometry_empty_state_and_lifetime() {
        let state = Store::new(None);
        let mut view = Backdrop::from_reader(state.reader());
        let sync = json!({"cmd":"sync","lang":"en","context":{"localeRevision":1}});
        assert_eq!(view.request(&sync)["tree"]["style"]["pointerEvents"],"none");
        state.set(Some(json!({"area":{"x":-200,"y":40,"w":900,"h":600},"list":[]})));
        assert!(view.invalidated());
        let tree = view.request(&sync)["tree"].clone();
        assert_eq!(tree["style"]["left"],-200);
        assert_eq!(tree["style"]["height"],600);
        assert_eq!(tree["children"][0]["label"]["key"],"shell.desktops.empty");
        assert!(!view.invalidated());
        assert_eq!(view.request(&sync)["same"],true);
        assert!(view.request(&json!({"cmd":"sync","lang":"pt","context":{"localeRevision":2}}))["tree"].is_object());
        state.set(Some(json!({"area":{"x":0,"y":20,"w":1000,"h":700},"list":["a"]})));
        assert_eq!(view.request(&sync)["tree"]["children"],json!([]));
        assert_eq!(view.request(&json!({"cmd":"backdrop"}))["effects"][0]["op"],"backdrop");
        state.set(None);
        assert_eq!(view.request(&sync)["tree"]["style"]["pointerEvents"],"none");
        assert!(!view.invalidated());
    }

    #[test]
    fn closes_normal_and_assist_in_the_session_and_ignores_late_clicks() {
        super::super::services::displays::update(&json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true}]})).unwrap();
        let mut session = crate::winmodel::Session::default();
        for app in ["a","b"] { session.call("open",&[json!({}),json!({"app":app,"frame":{"x":40,"y":50,"w":300,"h":200}})]).unwrap(); }
        let service = session.desktop_service();
        let facts = json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":700,"main":true,"work":{"x":0,"y":28,"w":1000,"h":600}}],"apps":{},"snap":true});
        let metadata = json!({"registry":[{"id":"a","name":"A"},{"id":"b","name":"B"}],"catalog":[]});
        session.call("overviewOpen",&[json!({}),Value::Null]).unwrap();
        service.borrow_mut().overview_now(&mut session,&metadata);
        let mut view = Backdrop::new(&session);
        let close = view.request(&json!({"cmd":"backdrop"}));
        assert!(close["effects"].as_array().unwrap().iter().any(|effect|effect["kind"]=="overviewState"&&effect["state"].is_null()));
        assert!(!session.reader().read().overview());
        assert!(view.request(&json!({"cmd":"backdrop"}))["effects"].is_null());
        session.call("snap",&[facts.clone(),json!("a"),json!("left")]).unwrap();
        let assist = service.borrow_mut().open_assist(&mut session,&json!({"id":"a","zone":"left","display":1,"facts":facts}));
        assert!(assist["state"].is_object());
        let close = view.request(&json!({"cmd":"backdrop"}));
        assert!(close["effects"].as_array().unwrap().iter().any(|effect|effect["kind"]=="snapAssistState"&&effect["nativeClosed"]==true));
        assert!(!session.reader().read().overview());
    }

    #[test]
    fn backdrop_does_not_keep_the_session_alive() {
        let session = crate::winmodel::Session::default();
        let weak = session.downgrade();
        let mut view = Backdrop::new(&session);
        drop(session);
        assert!(weak.upgrade().is_none());
        assert!(view.request(&json!({"cmd":"backdrop"}))["effects"].is_null());
    }
}
