//! Compose the print dialog's existing native options and preview in one modal.
use super::{print_options::Options, print_preview::Preview, NativeApp};
use serde_json::{json, Value};

#[derive(Default)]
pub(super) struct Dialog {
    options: Options,
    preview: Preview,
    options_tree: Value,
    preview_tree: Value,
    frame: Value,
}

impl NativeApp for Dialog {
    fn invalidated(&self) -> bool { self.options.invalidated() || self.preview.invalidated() }
    fn request(&mut self, input:&Value) -> Value {
        if input["cmd"]!="sync" {
            return if matches!(input["cmd"].as_str(),Some("previous"|"next")) {self.preview.request(input)} else {self.options.request(input)};
        }
        let args=&input["args"];
        let mut child=input.clone();
        child["args"]=args["options"].clone();
        let mut reply=self.options.request(&child);
        child["args"]=args["preview"].clone();
        let mut preview=self.preview.request(&child);
        if reply["tree"].is_object() {self.options_tree=reply["tree"].take();}
        if preview["tree"].is_object() {self.preview_tree=preview["tree"].take();}
        let theme=&args["theme"];
        let frame=json!({"kind":"view","key":"print-backdrop",
            "style":{"flex":1,"backgroundColor":"rgba(0,0,0,0.35)","alignItems":"center","justifyContent":"center"},
            "children":[{"kind":"view","key":"print-frame","style":{"width":720,"borderRadius":14,"backgroundColor":theme["windowBg"],
                "border":format!("1px solid {}",theme["separator"].as_str().unwrap_or("#777")),"boxShadow":"0 20px 50px rgba(0,0,0,0.5)","overflow":"hidden"},
                "children":[{"kind":"view","style":{"height":40,"justifyContent":"center","paddingHorizontal":16},"children":[
                    {"kind":"text","label":args["title"],"style":{"fontSize":14,"fontWeight":700,"color":theme["text"],"whiteSpace":"nowrap","overflow":"hidden"}}]},
                    {"kind":"view","style":{"height":1,"backgroundColor":theme["separator"]}},
                    {"kind":"view","style":{"flexDirection":"row"},"children":[
                        {"kind":"view","style":{"backgroundColor":if theme["mode"]=="dark" {"rgba(0,0,0,0.2)"} else {"rgba(0,0,0,0.04)"}},"children":[self.preview_tree]},
                        self.options_tree]}]}]});
        if frame!=self.frame {
            self.frame=frame.clone();
            if let Some(obj)=reply.as_object_mut() {obj.remove("same");}
            reply["tree"]=frame;
        } else {reply["same"]=json!(true);}
        reply
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frame_composes_native_children_and_dispatches_actions() {
        let mut view=Dialog::default();
        let args=json!({"title":"Print document","theme":{"windowBg":"#222","separator":"#777","text":"#fff","mode":"dark"},
            "options":{"owned":true,"range":"all","paper":"a4","copies":1},
            "preview":{"document":1,"total":2,"sizes":[[595,842],[842,595]],"nativeNavigation":true,"nativeRender":true}});
        let first=view.request(&json!({"cmd":"sync","args":args}));
        let frame=&first["tree"]["children"][0];
        assert_eq!(frame["key"],"print-frame");
        assert_eq!(frame["children"][0]["children"][0]["label"],"Print document");
        assert_eq!(frame["children"][2]["children"][0]["children"][0]["key"],"print-preview");
        assert_eq!(frame["children"][2]["children"][1]["key"],"print-options");
        assert!(view.request(&json!({"cmd":"next"}))["effect"].is_null());
        let next=view.request(&json!({"cmd":"sync","args":args}));
        assert_eq!(next["tree"]["children"][0]["children"][2]["children"][0]["children"][0]["children"][0]["style"]["height"],177.);
        assert_eq!(view.request(&json!({"cmd":"cancel"}))["effect"]["field"],"cancel");
    }
}
