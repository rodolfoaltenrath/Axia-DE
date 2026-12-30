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
    document: Value,
    resident_options: bool,
    no_cups: bool,
}

impl Dialog {
    fn document_facts(&self, args:&mut Value) {
        let info=&self.document["info"];
        args["documentReady"]=json!(self.document["sid"].as_i64().is_some_and(|sid|sid>0));
        args["documentSid"]=self.document["sid"].as_i64().map_or(json!(0),|sid|json!(sid));
        args["sourceBlob"]=self.document["blob"].as_i64().map_or(json!(0),|id|json!(id));
        args["count"]=info["pages"].as_u64().map_or(json!(0),|count|json!(count));
        args["names"]["allPages"]=json!({"key":"print.allPages","params":{"count":args["count"]}});
    }
    fn option_facts(&self, args:&mut Value) {
        if matches!(args["prepareSource"]["kind"].as_str(),Some("text"|"image")) {
            if let Some(paper)=self.options.current_state()["paper"].as_str() {
                args["prepareSource"]["paper"]=json!(paper);
            }
        }
        if self.no_cups && args["error"].as_str().is_none_or(str::is_empty) {
            args["error"]=args["names"]["noCups"].clone();
        }
    }
    /// A composed dialog owns successful document transitions; errors still reach the adapter.
    fn effects(&mut self, reply:&mut Value, resident:bool, out:&mut Vec<Value>)->bool {
        let mut items=Vec::new();
        if !reply["effect"].is_null() {items.push(reply["effect"].take());}
        if let Some(effects)=reply["effects"].take().as_array() {items.extend(effects.iter().cloned());}
        let mut changed=false;
        for event in items {
            if self.resident_options && event["kind"]=="printPrinters" {
                self.no_cups=event["ok"]!=true && event["data"]["error"]=="no-cups";
                changed=true;continue;
            }
            if self.resident_options && event["kind"]=="printOptionState" {continue;}
            if resident && event["kind"]=="printDocument" {
                changed=true;
                if event["pending"]==true {self.document=Value::Null;continue;}
                if event["ok"]==true && event["sid"].as_i64().is_some_and(|v|v>0) && event["info"].is_object() {
                    self.document=json!({"sid":event["sid"],"info":event["info"],"blob":event["blob"]});continue;
                }
                self.document=Value::Null;
            }
            out.push(event);
        }
        changed
    }
}
impl NativeApp for Dialog {
    fn invalidated(&self) -> bool { self.options.invalidated() || self.preview.invalidated() }
    fn request(&mut self, input:&Value) -> Value {
        if input["cmd"]!="sync" {
            if matches!(input["cmd"].as_str(),Some("previous"|"next")) {return self.preview.request(input);}
            let mut reply=self.options.request(input);
            if self.resident_options && reply["effect"]["kind"]=="printOptionState" {reply["effect"]=Value::Null;}
            return reply;
        }
        let args=&input["args"];
        let mut child=input.clone();
        child["args"]=args["options"].clone();
        let resident=args["residentDocument"]==true;
        self.resident_options=resident && args["residentOptions"]==true;
        if self.resident_options {self.option_facts(&mut child["args"]);} else {self.no_cups=false;}
        if resident {self.document_facts(&mut child["args"]);} else {self.document=Value::Null;}
        let mut reply=self.options.request(&child);
        if reply["tree"].is_object() {self.options_tree=reply["tree"].take();}
        let mut effects=Vec::new();
        if self.effects(&mut reply,resident,&mut effects) && resident {
            child["args"]=args["options"].clone();
            if self.resident_options {self.option_facts(&mut child["args"]);}
            self.document_facts(&mut child["args"]);
            let mut next=self.options.request(&child);
            if next["tree"].is_object() {self.options_tree=next["tree"].take();}
            self.effects(&mut next,resident,&mut effects);
            reply=next;
        }
        reply["effects"]=json!(effects);
        child["args"]=args["preview"].clone();
        if resident {
            let options=self.options.current_args();
            let plan=crate::launcher::print_model::request(&json!({"cmd":"plan","range":options["range"],"pagesText":options["pagesText"],
                "count":options["count"],"printer":null,"title":options["title"],"copies":options["copies"],"paper":options["paper"],
                "color":options["color"],"duplex":options["duplex"]})).unwrap_or(Value::Null);
            child["args"]["document"]=self.document["sid"].clone();
            child["args"]["sid"]=self.document["sid"].clone();
            child["args"]["total"]=options["count"].clone();
            child["args"]["sizes"]=self.document["info"]["sizes"].clone();
            child["args"]["selection"]=plan["pages"].clone();
        }
        let mut preview=self.preview.request(&child);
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
    #[test]
    fn resident_document_is_owned_and_selection_drives_the_preview() {
        let mut view=Dialog::default();let mut out=Vec::new();
        let mut event=json!({"effects":[{"kind":"printDocument","ok":true,"sid":7,"blob":41,"info":{"pages":4,"sizes":[[595,842],[842,595],[595,842],[842,595]]}},
            {"kind":"unrelated"}]});
        assert!(view.effects(&mut event,true,&mut out));
        assert_eq!(out,json!([{"kind":"unrelated"}]).as_array().unwrap().clone());
        let args=json!({"residentDocument":true,"title":"Print","theme":{"separator":"#777"},
            "options":{"owned":true,"range":"some","pagesText":"2,4","paper":"a4","copies":1,"names":{}},
            "preview":{"nativeNavigation":true,"nativeRender":true}});
        let reply=view.request(&json!({"cmd":"sync","args":args}));
        assert_eq!(view.options.current_args()["documentSid"],7);
        assert_eq!(view.options.current_args()["sourceBlob"],41);
        assert_eq!(view.options.current_args()["count"],4);
        assert_eq!(reply["tree"]["children"][0]["children"][2]["children"][0]["children"][0]["children"][0]["style"]["height"],177.);
        let mut failure=json!({"effects":[{"kind":"printDocument","ok":false}]});
        let mut errors=Vec::new();assert!(view.effects(&mut failure,true,&mut errors));
        assert!(view.document.is_null());assert_eq!(errors[0]["ok"],false);
    }
    #[test]
    fn resident_options_ignore_stale_paper_and_keep_printer_errors_native() {
        let mut view=Dialog::default();
        let args=json!({"residentDocument":true,"residentOptions":true,"theme":{"separator":"#777"},
            "options":{"owned":true,"paper":"a4","range":"all","copies":1,"names":{"noCups":"No CUPS"},
                "prepareSource":{"kind":"text","paper":"a4"}},"preview":{}});
        view.request(&json!({"cmd":"sync","args":args}));
        assert!(view.request(&json!({"cmd":"set","key":"paper","rest":["letter"]}))["effect"].is_null());
        let mut facts=args["options"].clone();view.option_facts(&mut facts);
        assert_eq!(facts["prepareSource"]["paper"],"letter");
        let mut event=json!({"effect":{"kind":"printPrinters","ok":false,"data":{"error":"no-cups"}}});
        let mut effects=Vec::new();assert!(view.effects(&mut event,true,&mut effects));assert!(effects.is_empty());
        view.option_facts(&mut facts);assert_eq!(facts["error"],"No CUPS");
        facts["error"]=json!("Document error");view.option_facts(&mut facts);assert_eq!(facts["error"],"Document error");
    }
}
