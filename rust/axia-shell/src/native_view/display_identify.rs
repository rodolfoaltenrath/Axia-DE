//! Native, transient display-identification badges.
use super::NativeApp;
use axia_state::{Reader, Subscription};
use serde_json::{json, Value};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

pub(super) struct Identify {
    displays: Reader<Vec<Value>>,
    changes: Subscription,
    mirror: Reader<bool>,
    mirror_changes: Subscription,
    wanted: Option<Vec<Value>>,
    until: Instant,
    alive: Rc<Cell<bool>>,
    last: Value,
}
impl Identify {
    pub fn new(
        displays: Reader<Vec<Value>>,
        mirror: Reader<bool>,
        ids: &Value,
        alive: Rc<Cell<bool>>,
    ) -> Option<Self> {
        if *mirror.read() {
            return None;
        }
        let wanted = if ids.is_null() {
            None
        } else if let Some(ids) = ids.as_array() {
            Some(ids.clone())
        } else {
            Some(vec![ids.clone()])
        };
        if !displays
            .read()
            .iter()
            .any(|d| wanted.as_ref().is_none_or(|ids| ids.contains(&d["id"])))
        {
            return None;
        }
        let changes = displays.subscribe();
        let mirror_changes = mirror.subscribe();
        Some(Self {
            displays,
            changes,
            mirror,
            mirror_changes,
            wanted,
            until: Instant::now() + Duration::from_secs(2),
            alive,
            last: Value::Null,
        })
    }
    fn tree(&self) -> Value {
        let displays = self.displays.read();
        let main = displays.iter().position(|d| d["main"] == true);
        let order = main
            .into_iter()
            .chain((0..displays.len()).filter(|i| Some(*i) != main));
        let mut numbers = vec![0; displays.len()];
        for (n, i) in order.enumerate() {
            numbers[i] = n + 1;
        }
        let children:Vec<_>=displays.iter().enumerate().filter(|(_,d)|self.wanted.as_ref().is_none_or(|ids|ids.contains(&d["id"]))).map(|(i,d)| {
            let w=d["w"].as_f64().unwrap_or(0.); let h=d["h"].as_f64().unwrap_or(0.);
            let size=(w.min(h)*0.3).clamp(120.,240.).round();
            json!({"kind":"view","key":format!("display-{i}"),"style":{"position":"absolute","left":d["x"],"top":d["y"],"width":w,"height":h,
                "alignItems":"center","justifyContent":"center","pointerEvents":"none","backgroundColor":"rgba(0,0,0,0.18)"},"children":[{
                "kind":"view","style":{"width":size,"height":size,"borderRadius":(size*0.24).round(),"alignItems":"center","justifyContent":"center",
                    "backgroundColor":"rgba(28,28,32,0.78)","border":"1px solid rgba(255,255,255,0.18)","boxShadow":"0 18px 50px rgba(0,0,0,0.45)","pointerEvents":"none"},"children":[{
                    "kind":"text","label":numbers[i].to_string(),"style":{"fontSize":(size*0.6).round(),"fontWeight":700,"color":"#ffffff","textAlign":"center","pointerEvents":"none"}}]}]})
        }).collect();
        json!({"kind":"view","key":"display-identify","style":{"pointerEvents":"none"},"children":children})
    }
}
impl NativeApp for Identify {
    fn invalidated(&self) -> bool {
        self.changes.pending() || self.mirror_changes.pending()
    }
    fn refresh_ms(&self) -> Option<f64> {
        self.alive.get().then(|| {
            self.until
                .saturating_duration_since(Instant::now())
                .as_secs_f64()
                * 1000.
                + 0.01
        })
    }
    fn background_refresh_ms(&self) -> Option<f64> {
        self.refresh_ms()
    }
    fn request(&mut self, input: &Value) -> Value {
        if input["cmd"] != "sync" {
            return json!({});
        }
        self.changes.take();
        self.mirror_changes.take();
        if Instant::now() >= self.until || *self.mirror.read() {
            self.alive.set(false);
        }
        let tree = if self.alive.get() {
            self.tree()
        } else {
            json!({"kind":"view","style":{"pointerEvents":"none"}})
        };
        if self.last == tree {
            json!({"same":true})
        } else {
            self.last = tree.clone();
            json!({"tree":tree})
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axia_state::Store;

    #[test]
    fn numbers_follow_main_display_filters_hotplug_and_expiry() {
        let displays = Store::new(vec![
            json!({"id":7,"x":-800,"y":0,"w":800,"h":600,"main":false}),
            json!({"id":9,"x":0,"y":0,"w":1000,"h":700,"main":true}),
        ]);
        let mirror = Store::new(false);
        let alive = Rc::new(Cell::new(true));
        let mut view = Identify::new(
            displays.reader(),
            mirror.reader(),
            &json!([7, 9]),
            alive.clone(),
        )
        .unwrap();
        let tree = view.request(&json!({"cmd":"sync"}))["tree"].clone();
        assert_eq!(
            tree["children"][0]["children"][0]["children"][0]["label"],
            "2"
        );
        assert_eq!(
            tree["children"][1]["children"][0]["children"][0]["label"],
            "1"
        );
        assert_eq!(tree["children"][0]["style"]["left"], -800);
        let until = view.until;
        displays.update(|d| {
            d.remove(0);
            ((), true)
        });
        assert!(view.invalidated());
        assert_eq!(
            view.request(&json!({"cmd":"sync"}))["tree"]["children"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(view.until, until);
        view.until = Instant::now() - Duration::from_millis(1);
        view.request(&json!({"cmd":"sync"}));
        assert!(!alive.get());
        assert!(view.refresh_ms().is_none());
        assert!(Identify::new(
            displays.reader(),
            mirror.reader(),
            &json!([7]),
            Rc::new(Cell::new(true))
        )
        .is_none());
        mirror.set(true);
        assert!(Identify::new(
            displays.reader(),
            mirror.reader(),
            &Value::Null,
            Rc::new(Cell::new(true))
        )
        .is_none());
    }
}
