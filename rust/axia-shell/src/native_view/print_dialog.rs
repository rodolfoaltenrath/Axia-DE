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
    render_epoch: Value,
    appearance: Option<std::rc::Rc<Value>>,
    document: Value,
    resident_options: bool,
    resident_feedback: bool,
    native_completion: bool,
    completed: bool,
    no_cups: bool,
    busy: bool,
    error: Value,
}

fn failure(event:&Value)->Value {
    let code=event["data"]["error"].as_str().unwrap_or("");
    if event["kind"]=="printSubmitResult" && code=="bad-pages" {return json!({"key":"print.badPages"});}
    let client=event["kind"]=="printSaveResult" || event["client"]==true;
    let message=if client {json!({"error":code})}
    else if matches!(code,"forbidden"|"notFound"|"other"|"encode"|"no-cups"|"http"|"bad-response"|"bad-request"|"bad-pages"|"unreachable"|"busy"|"timeout"|"write"|"unknown") {
        json!({"key":format!("print.err.{code}"),"params":{"detail":event["data"]["detail"].as_str().unwrap_or("")}})
    } else if code.is_empty() {json!({"error":"sys.unknown"})} else {json!({"error":code})};
    json!({"key":"print.failed","params":{"error":message}})
}

fn labels(count:&Value)->Value {
    let mut names=json!({});
    for key in ["printer","searching","noCups","saveAsPdf","copies","pages","range","color","colorOn","bw","bwOnly","duplex","oneSided","longEdge","shortEdge","paper","badPages","cancel","sending","save","print"] {
        names[key]=json!({"key":format!("print.{key}")});
    }
    for key in ["stopped","printing","rejecting","idle"] {names[key]=json!({"key":format!("print.state.{key}")});}
    for key in ["a4","letter","legal","a5"] {names[key]=json!({"key":format!("print.paper.{key}")});}
    names["allPages"]=json!({"key":"print.allPages","params":{"count":count}});
    names
}

impl Dialog {
    fn defaults(args:&mut Value,region:&Value) {
        let paper=crate::launcher::print_model::request(&json!({"cmd":"defaultPaper","region":region}))
            .ok().map(|v|v["paper"].clone()).unwrap_or(json!("a4"));
        for (key,value) in [("copies",json!(1)),("range",json!("all")),("pagesText",json!("")),
            ("color",json!("color")),("duplex",json!("one-sided")),("paper",paper.clone())] {args[key]=value;}
        if matches!(args["prepareSource"]["kind"].as_str(),Some("text"|"image")) {args["prepareSource"]["paper"]=paper;}
    }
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
        if self.resident_feedback {
            args["busy"]=json!(self.busy);
            if !self.error.is_null() {args["error"]=self.error.clone();}
        }
        if self.no_cups && args["error"].as_str().is_none_or(str::is_empty) && !args["error"].is_object() {
            args["error"]=args["names"]["noCups"].clone();
        }
    }
    /// Keep resident transitions in the dialog and deliver its final result to the caller.
    fn effects(&mut self, reply:&mut Value, resident:bool, out:&mut Vec<Value>)->bool {
        let mut items=Vec::new();
        if !reply["effect"].is_null() {items.push(reply["effect"].take());}
        if let Some(effects)=reply["effects"].take().as_array() {items.extend(effects.iter().cloned());}
        let mut changed=false;
        for event in items {
            if self.native_completion && event["kind"]=="printOption" && event["field"]=="cancel" {
                if !self.completed {out.push(json!({"kind":"printComplete","result":null}));self.completed=true;}
                continue;
            }
            if self.resident_feedback && event["kind"]=="printSubmitStarted" {
                self.busy=true;changed=true;continue;
            }
            if self.resident_feedback && matches!(event["kind"].as_str(),Some("printSubmitResult"|"printSaveResult")) {
                self.busy=false;changed=true;
                if self.native_completion && self.completed {continue;}
                if event["ok"]!=true {self.error=failure(&event);continue;}
                if self.native_completion {
                    let result=if event["kind"]=="printSaveResult" {json!({"saved":event["data"]["saved"]})}
                        else {json!({"job":event["data"]["job"],"printer":event["printer"]})};
                    out.push(json!({"kind":"printComplete","result":result}));self.completed=true;continue;
                }
            }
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
                if self.resident_feedback {self.error=json!({"key":"print.cantPrepare"});continue;}
            }
            out.push(event);
        }
        changed
    }
}
impl NativeApp for Dialog {
    fn uses_native_appearance(&self) -> bool { true }
    fn set_native_appearance(&mut self, theme: std::rc::Rc<Value>) { self.appearance=Some(theme); }
    fn localized_strings(&self) -> &'static [&'static str] { &["print.untitled"] }
    fn invalidated(&self) -> bool { self.options.invalidated() || self.preview.invalidated() }
    fn request(&mut self, input:&Value) -> Value {
        if input["cmd"]!="sync" {
            if self.native_completion && self.completed {return json!({});}
            if matches!(input["cmd"].as_str(),Some("previous"|"next")) {return self.preview.request(input);}
            let mut reply=self.options.request(input);
            if self.resident_feedback {
                let mut effects=Vec::new();self.effects(&mut reply,true,&mut effects);reply["effects"]=json!(effects);return reply;
            }
            if self.resident_options && reply["effect"]["kind"]=="printOptionState" {reply["effect"]=Value::Null;}
            return reply;
        }
        let args=&input["args"];
        let appearance=self.appearance.clone();
        let theme=appearance.as_deref().unwrap_or(&args["theme"]);
        let mut child=input.clone();
        child["args"]=args["options"].clone();
        child["args"]["theme"]=theme.clone();
        if args["nativeDefaultName"]==true {child["args"]["untitled"]=input["context"]["nativeStrings"]["print.untitled"].clone();}
        if args["nativeLabels"]==true {child["args"]["names"]=labels(&child["args"]["count"]);}
        let resident=args["residentDocument"]==true;
        self.resident_options=resident && args["residentOptions"]==true;
        if self.resident_options && args["nativeDefaults"]==true {Self::defaults(&mut child["args"],&input["context"]["region"]);}
        self.resident_feedback=self.resident_options && args["residentFeedback"]==true;
        self.native_completion=self.resident_feedback && args["nativeCompletion"]==true;
        if !self.native_completion {self.completed=false;}
        if !self.resident_feedback {self.busy=false;self.error=Value::Null;}
        if self.resident_options {self.option_facts(&mut child["args"]);} else {self.no_cups=false;}
        if resident {self.document_facts(&mut child["args"]);} else {self.document=Value::Null;}
        let mut reply=self.options.request(&child);
        if reply["tree"].is_object() {self.options_tree=reply["tree"].take();}
        let mut effects=Vec::new();
        if self.effects(&mut reply,resident,&mut effects) && resident {
            child["args"]=args["options"].clone();
            child["args"]["theme"]=theme.clone();
            if args["nativeDefaultName"]==true {child["args"]["untitled"]=input["context"]["nativeStrings"]["print.untitled"].clone();}
            if args["nativeLabels"]==true {child["args"]["names"]=labels(&child["args"]["count"]);}
            if self.resident_options && args["nativeDefaults"]==true {Self::defaults(&mut child["args"],&input["context"]["region"]);}
            if self.resident_options {self.option_facts(&mut child["args"]);}
            self.document_facts(&mut child["args"]);
            let mut next=self.options.request(&child);
            if next["tree"].is_object() {self.options_tree=next["tree"].take();}
            self.effects(&mut next,resident,&mut effects);
            reply=next;
        }
        reply["effects"]=json!(effects);
        child["args"]=args["preview"].clone();
        child["args"]["theme"]=theme.clone();
        if args["nativeLabels"]==true {child["args"]["preparing"]=json!({"key":"print.preparing"});}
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
        let title=if args["nativeLabels"]==true {
            if let Some(title)=args["sourceTitle"].as_str().filter(|s|!s.is_empty()) {json!({"key":"print.titleOf","params":{"title":title}})}
            else {json!({"key":"print.title"})}
        } else {args["title"].clone()};
        let frame=json!({"kind":"view","key":"print-backdrop",
            "style":{"flex":1,"backgroundColor":"rgba(0,0,0,0.35)","alignItems":"center","justifyContent":"center"},
            "children":[{"kind":"view","key":"print-frame","style":{"width":720,"borderRadius":14,"backgroundColor":theme["windowBg"],
                "border":format!("1px solid {}",theme["separator"].as_str().unwrap_or("#777")),"boxShadow":"0 20px 50px rgba(0,0,0,0.5)","overflow":"hidden"},
                "children":[{"kind":"view","style":{"height":40,"justifyContent":"center","paddingHorizontal":16},"children":[
                    {"kind":"text","label":title,"style":{"fontSize":14,"fontWeight":700,"color":theme["text"],"whiteSpace":"nowrap","overflow":"hidden"}}]},
                    {"kind":"view","style":{"height":1,"backgroundColor":theme["separator"]}},
                    {"kind":"view","style":{"flexDirection":"row"},"children":[
                        {"kind":"view","style":{"backgroundColor":if theme["mode"]=="dark" {"rgba(0,0,0,0.2)"} else {"rgba(0,0,0,0.04)"}},"children":[self.preview_tree]},
                        self.options_tree]}]}]});
        if frame!=self.frame || self.render_epoch!=input["context"]["renderEpoch"] {
            self.frame=frame.clone();
            self.render_epoch=input["context"]["renderEpoch"].clone();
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
    fn native_appearance_reaches_frame_options_and_preview_without_losing_state() {
        let mut view=Dialog::default();
        let theme=|bg:&str,text:&str,accent:&str| std::rc::Rc::new(json!({"windowBg":bg,"separator":"#777","text":text,"textDim":"#aaa","accent":accent,"control":"#333","inputBg":"#222","mode":"dark"}));
        let args=json!({"residentDocument":true,"residentOptions":true,"theme":{"windowBg":"stale"},
            "options":{"owned":true,"paper":"a4","range":"all","copies":1,"names":{}},"preview":{}});
        view.set_native_appearance(theme("#111","#eee","#08f"));
        let first=view.request(&json!({"cmd":"sync","args":args}));
        assert_eq!(first["tree"]["children"][0]["style"]["backgroundColor"],"#111");
        assert_eq!(view.options.current_args()["theme"]["accent"],"#08f");
        view.request(&json!({"cmd":"set","key":"copies","rest":["3"]}));
        view.set_native_appearance(theme("#ddd","#111","#f80"));
        let next=view.request(&json!({"cmd":"sync","args":args}));
        assert_eq!(next["tree"]["children"][0]["style"]["backgroundColor"],"#ddd");
        assert_eq!(view.options.current_args()["theme"]["accent"],"#f80");
        assert_eq!(view.options.current_args()["copies"],3);
        assert_eq!(next["tree"]["children"][0]["children"][2]["children"][0]["children"][0]["children"][1]["children"][0]["children"][0]["style"]["color"],"#111");
    }
    #[test]
    fn native_labels_cover_title_options_and_preview_with_live_page_count() {
        let mut view=Dialog::default();
        let args=json!({"nativeLabels":true,"sourceTitle":"Report","title":"stale","residentDocument":true,
            "theme":{"separator":"#777"},"options":{"owned":true,"paper":"a4","range":"all","copies":1,
                "names":{"printer":"stale"}},"preview":{"preparing":"stale"}});
        view.document=json!({"sid":7,"info":{"pages":4,"sizes":[]}});
        let reply=view.request(&json!({"cmd":"sync","args":args}));
        assert_eq!(reply["tree"]["children"][0]["children"][0]["children"][0]["label"],json!({"key":"print.titleOf","params":{"title":"Report"}}));
        assert_eq!(view.options.current_args()["names"]["printer"]["key"],"print.printer");
        assert_eq!(view.options.current_args()["names"]["allPages"]["params"]["count"],4);
        assert_eq!(view.options.current_args()["names"]["stopped"]["key"],"print.state.stopped");
        assert_eq!(view.options.current_args()["names"]["letter"]["key"],"print.paper.letter");
        assert_eq!(reply["tree"]["children"][0]["children"][2]["children"][0]["children"][0]["children"][0]["children"][0]["label"]["key"],"print.preparing");
        let mut untitled=args;untitled["sourceTitle"]=json!("");
        let reply=view.request(&json!({"cmd":"sync","args":untitled}));
        assert_eq!(reply["tree"]["children"][0]["children"][0]["children"][0]["label"]["key"],"print.title");
    }
    #[test]
    fn unchanged_tree_is_reconciled_when_host_epoch_changes() {
        let mut view=Dialog::default();
        let sync=|epoch|json!({"cmd":"sync","context":{"renderEpoch":epoch},"args":{"nativeLabels":true,
            "theme":{"separator":"#777"},"options":{"owned":true,"paper":"a4","range":"all","copies":1},"preview":{}}});
        assert!(view.request(&sync(1))["tree"].is_object());
        assert_eq!(view.request(&sync(1))["same"],true);
        assert!(view.request(&sync(2))["tree"].is_object());
    }
    #[test]
    fn resident_defaults_use_region_once_and_keep_subsequent_choices() {
        for (region,paper) in [("en_US","letter"),("pt_BR","a4"),("","a4")] {
            let mut view=Dialog::default();
            let args=json!({"nativeDefaults":true,"residentDocument":true,"residentOptions":true,"theme":{"separator":"#777"},
                "options":{"owned":true,"copies":99,"range":"some","paper":"legal","prepareSource":{"kind":"text","paper":"legal"},"names":{}},"preview":{}});
            view.request(&json!({"cmd":"sync","context":{"region":region},"args":args}));
            assert_eq!(view.options.current_args()["paper"],paper);
            assert_eq!(view.options.current_args()["prepareSource"]["paper"],paper);
            assert_eq!(view.options.current_args()["copies"],1);
            assert_eq!(view.options.current_args()["range"],"all");
            view.request(&json!({"cmd":"set","key":"paper","rest":["a5"]}));
            view.request(&json!({"cmd":"set","key":"copies","rest":["3"]}));
            view.request(&json!({"cmd":"sync","context":{"region":"en_US"},"args":args}));
            assert_eq!(view.options.current_args()["paper"],"a5");
            assert_eq!(view.options.current_args()["prepareSource"]["paper"],"a5");
            assert_eq!(view.options.current_args()["copies"],3);
        }
    }
    #[test]
    fn default_save_name_uses_current_host_translation_when_supported() {
        let mut view=Dialog::default();
        let mut args=json!({"nativeDefaultName":true,"theme":{"separator":"#777"},
            "options":{"owned":true,"copies":1,"paper":"a4","range":"all","untitled":"stale"},"preview":{}});
        let sync=|args:&Value,name:&str|json!({"cmd":"sync","context":{"nativeStrings":{"print.untitled":name}},"args":args});
        view.request(&sync(&args,"document"));assert_eq!(view.options.current_args()["untitled"],"document");
        view.request(&sync(&args,"documento"));assert_eq!(view.options.current_args()["untitled"],"documento");
        args["nativeDefaultName"]=json!(false);
        view.request(&sync(&args,"documento"));assert_eq!(view.options.current_args()["untitled"],"stale");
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
    #[test]
    fn resident_feedback_keeps_errors_and_busy_state_but_forwards_success() {
        let mut view=Dialog::default();view.resident_feedback=true;view.resident_options=true;view.no_cups=true;
        let mut out=Vec::new();
        let mut doc=json!({"effects":[{"kind":"printDocument","ok":false}]});
        assert!(view.effects(&mut doc,true,&mut out));assert!(out.is_empty());
        let mut facts=json!({"names":{"noCups":"No CUPS"}});view.option_facts(&mut facts);
        assert_eq!(facts["error"]["key"],"print.cantPrepare");
        let mut start=json!({"effect":{"kind":"printSubmitStarted"}});
        assert!(view.effects(&mut start,true,&mut out));assert!(view.busy);assert!(out.is_empty());
        let mut fail=json!({"effects":[{"kind":"printSubmitResult","ok":false,"data":{"error":"http","detail":"503"}}]});
        assert!(view.effects(&mut fail,true,&mut out));assert!(!view.busy);assert!(out.is_empty());
        assert_eq!(view.error["key"],"print.failed");assert_eq!(view.error["params"]["error"]["key"],"print.err.http");
        assert_eq!(view.error["params"]["error"]["params"]["detail"],"503");
        let mut saved=json!({"effect":{"kind":"printSaveResult","ok":true,"data":{"saved":"/tmp/file.pdf"}}});
        assert!(view.effects(&mut saved,true,&mut out));assert_eq!(out[0]["data"]["saved"],"/tmp/file.pdf");
        assert_eq!(failure(&json!({"kind":"printSubmitResult","data":{"error":"bad-pages"}}))["key"],"print.badPages");
        assert_eq!(failure(&json!({"kind":"printSaveResult","data":{"error":"fs.exists"}}))["params"]["error"]["error"],"fs.exists");
        assert_eq!(failure(&json!({"kind":"printSubmitResult","data":{"error":"unknown-code"}}))["params"]["error"]["error"],"unknown-code");
    }
    #[test]
    fn native_completion_returns_one_result_for_save_submit_or_cancel() {
        let mut view=Dialog::default();view.resident_feedback=true;view.native_completion=true;
        let mut out=Vec::new();
        let mut failed=json!({"effect":{"kind":"printSubmitResult","ok":false,"data":{"error":"busy"}}});
        view.effects(&mut failed,true,&mut out);assert!(out.is_empty());assert!(!view.completed);
        let mut submitted=json!({"effect":{"kind":"printSubmitResult","ok":true,"printer":"Office","data":{"job":42}}});
        view.effects(&mut submitted,true,&mut out);
        assert_eq!(out,json!([{"kind":"printComplete","result":{"job":42,"printer":"Office"}}]).as_array().unwrap().clone());
        let mut duplicate=json!({"effects":[{"kind":"printSaveResult","ok":true,"data":{"saved":"/tmp/late.pdf"}},
            {"kind":"printOption","field":"cancel"}]});
        view.effects(&mut duplicate,true,&mut out);assert_eq!(out.len(),1);
        let mut saved=Dialog::default();saved.resident_feedback=true;saved.native_completion=true;let mut replies=Vec::new();
        saved.effects(&mut json!({"effect":{"kind":"printSaveResult","ok":true,"data":{"saved":"/tmp/file.pdf"}}}),true,&mut replies);
        assert_eq!(replies[0],json!({"kind":"printComplete","result":{"saved":"/tmp/file.pdf"}}));
        let mut cancelled=Dialog::default();cancelled.resident_feedback=true;cancelled.native_completion=true;let mut replies=Vec::new();
        cancelled.effects(&mut json!({"effect":{"kind":"printOption","field":"cancel"}}),true,&mut replies);
        cancelled.effects(&mut json!({"effect":{"kind":"printSubmitResult","ok":true,"data":{"job":1}}}),true,&mut replies);
        assert_eq!(replies,json!([{"kind":"printComplete","result":null}]).as_array().unwrap().clone());
    }
}
