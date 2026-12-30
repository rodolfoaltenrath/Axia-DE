//! Native controls, PDF saving and asynchronous submission for the print dialog.
//! Text and image preparation uses the confined document helper.
use super::NativeApp;
use serde_json::{json, Value};
use std::{fs::OpenOptions, os::{fd::AsRawFd,unix::fs::{FileExt,OpenOptionsExt}},path::Path};
#[cfg(not(test))] use std::os::fd::{FromRawFd,OwnedFd};

#[derive(Default)]
pub(super) struct Options { args: Value, tree: Value, state: Value, printer_task: Option<i32>, printer_result: Option<Value>, printer_data: Option<Value>, printer_started: bool, submit_task: Option<(i32,String)>, save_task: Option<i32>, document_source:Option<DocumentSource>, document:Option<super::print_document::Session>, preparation:Option<super::print_document::Preparation>, prepared_blob:Option<super::print_document::Blob> }

#[derive(Clone,PartialEq)]
enum DocumentSource { Path(String), Blob {id:i32,token:u64}, Generated(Value) }
impl DocumentSource {
    fn token(&self)->u64 {match self {Self::Path(_)|Self::Generated(_)=>0,Self::Blob {token,..}=>*token}}
    fn open(&self)->Result<super::print_document::Session,&'static str> {
        match self {Self::Path(path)=>super::print_document::Session::open(path),Self::Blob {id,..}=>super::print_document::Session::open_blob(*id),Self::Generated(_)=>Err("doc.badSource")}
    }
}

impl Drop for Options {
    fn drop(&mut self) {
        if let Some(id)=self.printer_task.take() {axia_print::tasks::native_abandon(id);}
        if let Some((id,_))=self.submit_task.take() {axia_print::tasks::native_abandon(id);}
        if let Some(id)=self.save_task.take() {axia_print::tasks::native_abandon(id);}
    }
}

/// The same path and PDF checks as `lord.print.submit`, before the worker owns the fd.
fn path_document(path:&str,policy:&crate::files::policy::Policy)->Result<axia_print::tasks::DocFd,&'static str> {
    let real=std::fs::canonicalize(policy.absolute(Path::new(path))).map_err(|_|"print.badDocument")?;
    if !policy.allowed(&real) {return Err("print.badDocument");}
    let file=OpenOptions::new().read(true).custom_flags(libc::O_CLOEXEC|libc::O_NOCTTY|libc::O_NONBLOCK).open(real).map_err(|_|"print.badDocument")?;
    let metadata=file.metadata().map_err(|_|"print.badDocument")?;
    let mut magic=[0u8;5];
    if !metadata.is_file() || file.read_at(&mut magic,0).ok()!=Some(5) || &magic!=b"%PDF-" {return Err("print.badDocument");}
    let len=usize::try_from(metadata.len()).map_err(|_|"print.badDocument")?;
    let flags=unsafe {libc::fcntl(file.as_raw_fd(),libc::F_GETFL)};
    if flags>=0 {unsafe {libc::fcntl(file.as_raw_fd(),libc::F_SETFL,flags & !libc::O_NONBLOCK);}}
    Ok(axia_print::tasks::DocFd {fd:file.into(),len})
}
fn document(args:&Value)->Result<axia_print::tasks::DocFd,&'static str> {
    if let Some(blob)=args["sourceBlob"].as_i64().and_then(|v|i32::try_from(v).ok()).filter(|v|*v>0) {
        #[cfg(not(test))] {
            extern "C" {fn doc_blob_dup(id:i32,len:*mut usize)->i32;}
            let mut len=0;let fd=unsafe {doc_blob_dup(blob,&mut len)};
            if fd<0 {return Err("print.badDocument");}
            return Ok(axia_print::tasks::DocFd {fd:unsafe {OwnedFd::from_raw_fd(fd)},len});
        }
        #[cfg(test)] {let _=blob;return Err("print.badDocument");}
    }
    path_document(args["sourcePath"].as_str().unwrap_or(""),&crate::files::policy::current())
}

const FIELDS: [&str; 7] = ["dest", "copies", "range", "pagesText", "color", "duplex", "paper"];
impl Options {
    pub(super) fn current_args(&self)->&Value {&self.args}
    pub(super) fn current_state(&self)->&Value {&self.state}
    fn save(&mut self)->Value {
        if self.save_task.is_some() || self.submit_task.is_some() || self.args["busy"]==true || self.args["documentReady"]!=true || self.args["badPages"]==true {return json!({});}
        let doc=match document(&self.args) {Ok(doc)=>doc,Err(code)=>return json!({"effect":{"kind":"printSaveResult","ok":false,"data":{"error":code}}})};
        let policy=crate::files::policy::current();
        let title=self.args["title"].as_str().unwrap_or("").to_owned();
        let untitled=self.args["untitled"].as_str().unwrap_or("").to_owned();
        match axia_print::tasks::native_work("save-pdf",move || super::print_save::save(doc,policy,&title,&untitled)) {
            Some(id)=>{self.save_task=Some(id);json!({"effect":{"kind":"printSubmitStarted"}})}
            None=>json!({"effect":{"kind":"printSaveResult","ok":false,"data":{"error":"sys.busy"}}}),
        }
    }
    fn submit(&mut self)->Value {
        if self.submit_task.is_some() || self.save_task.is_some() || self.args["busy"]==true || self.args["documentReady"]!=true || self.args["badPages"]==true {return json!({});}
        let Some(printer)=self.state["dest"].as_str().filter(|name|axia_print::cups::valid_name(name.as_bytes())).map(str::to_owned) else {
            return json!({"effect":{"kind":"printSubmitResult","ok":false,"client":true,"data":{"error":"print.badPrinter"}}});
        };
        let Some(selected)=self.args["printers"].as_array().and_then(|ps|ps.iter().find(|p|p["name"]==printer)) else {return json!({});};
        let plan=crate::launcher::print_model::request(&json!({"cmd":"plan","range":self.state["range"],"pagesText":self.state["pagesText"],
            "count":self.args["count"],"printer":selected,"copies":self.state["copies"],"paper":self.state["paper"],
            "color":self.state["color"],"duplex":self.state["duplex"],"title":self.args["title"]})).unwrap_or(Value::Null);
        if plan["badPages"]!=false {return json!({});}
        let doc=match document(&self.args) {Ok(doc)=>doc,Err(code)=>return json!({"effect":{"kind":"printSubmitResult","ok":false,"client":true,"data":{"error":code}}})};
        let payload=json!({"printer":printer,"options":plan["options"]}).to_string().into_bytes();
        match axia_print::tasks::native_task("submit",Some(payload),Some(doc)) {
            Some(id)=>{self.submit_task=Some((id,printer));json!({"effect":{"kind":"printSubmitStarted"}})}
            None=>json!({"effect":{"kind":"printSubmitResult","ok":false,"data":{"error":"busy"}}}),
        }
    }
    fn sync_args(&mut self, input: &Value) -> Value {
        let mut args=input.clone();
        if args["owned"]!=true { self.state=Value::Null; return args; }
        if !self.state.is_object() {
            self.state=json!({});
            for field in FIELDS { self.state[field]=args[field].clone(); }
        } else if self.state["dest"].is_null() && args["printers"].is_array() && args["dest"].is_string() {
            // The first printer response chooses its default before the list is interactive.
            self.state["dest"]=args["dest"].clone();
        }
        for field in FIELDS { args[field]=self.state[field].clone(); }
        let printer=args["printers"].as_array().and_then(|list|list.iter().find(|p|p["name"]==args["dest"])).cloned().unwrap_or(Value::Null);
        let plan=crate::launcher::print_model::request(&json!({"cmd":"plan","range":args["range"],"pagesText":args["pagesText"],
            "count":args["count"],"printer":printer,"copies":args["copies"],"paper":args["paper"],"color":args["color"],
            "duplex":args["duplex"],"title":args["title"]})).unwrap_or(Value::Null);
        for field in ["hasColor","hasDuplex","badPages"] { args[field]=plan[field].clone(); }
        args
    }
    fn set_owned(&mut self, field: &str, value: &Value) -> Value {
        let value=match field {
            "dest" => {
                let Some(id)=value.as_str() else { return json!({}); };
                if id!="\0pdf" && !self.args["printers"].as_array().is_some_and(|ps|ps.iter().any(|p|p["name"]==id)) { return json!({}); }
                json!(id)
            }
            "copies" => {
                let Some(value)=value.as_str().and_then(|v|v.parse::<i64>().ok()) else {return json!({});};
                json!(value.clamp(1,99))
            }
            "range" if matches!(value.as_str(),Some("all" | "some")) => value.clone(),
            "color" if matches!(value.as_str(),Some("color" | "monochrome")) => value.clone(),
            "duplex" if matches!(value.as_str(),Some("one-sided" | "two-sided-long-edge" | "two-sided-short-edge")) => value.clone(),
            "paper" if matches!(value.as_str(),Some("a4" | "letter" | "legal" | "a5")) => value.clone(),
            "pagesText" if value.is_string() => value.clone(),
            _ => return json!({}),
        };
        if self.state[field]==value { return json!({}); }
        self.state[field]=value;
        json!({"effect":{"kind":"printOptionState","state":self.state}})
    }
}

fn text(label: &Value, color: &Value, size: i32) -> Value {
    json!({"kind":"text","label":label,"style":{"fontSize":size,"color":color,"whiteSpace":"nowrap","overflow":"hidden"}})
}
fn row(label: &Value, children: Vec<Value>, theme: &Value) -> Value {
    json!({"kind":"view","style":{"flexDirection":"row","alignItems":"center","gap":10,"minHeight":30},"children":[
        {"kind":"view","style":{"width":110,"alignItems":"flex-end"},"children":[text(label,&theme["textDim"],12)]},
        {"kind":"view","style":{"flex":1,"minWidth":0,"flexDirection":"row","alignItems":"center","gap":8},"children":children}]})
}
fn choice(field: &str, value: &str, label: &Value, selected: bool, theme: &Value) -> Value {
    let color=if selected {json!("#fff")} else {theme["text"].clone()};
    json!({"kind":"view","key":format!("{field}:{value}"),"events":{"onClick":["set",field,value]},
        "style":{"paddingHorizontal":14,"height":24,"justifyContent":"center","alignItems":"center","borderRadius":6,
            "backgroundColor":if selected {theme["accent"].clone()} else {json!("transparent")}},
        "children":[text(label,&color,12)]})
}
fn segments(field: &str, selected: &str, values: &[(&str, &Value)], theme: &Value) -> Value {
    let children:Vec<Value>=values.iter().map(|(value,label)|choice(field,value,label,*value==selected,theme)).collect();
    json!({"kind":"view","style":{"flexDirection":"row","backgroundColor":theme["control"],"borderRadius":9,"padding":2},"children":children})
}
fn action(label: &Value, cmd: &str, primary: bool, theme: &Value) -> Value {
    let color=if primary {json!("#fff")} else {theme["text"].clone()};
    json!({"kind":"view","key":cmd,"events":{"onClick":[cmd]},"style":{"height":28,"paddingHorizontal":12,"borderRadius":7,
        "alignItems":"center","justifyContent":"center","backgroundColor":if primary {&theme["accent"]} else {&theme["control"]}},
        "children":[text(label,&color,12)]})
}
fn render(args: &Value) -> Value {
    let t=&args["theme"]; let n=&args["names"]; let dest=args["dest"].as_str().unwrap_or("");
    let printers=args["printers"].as_array();
    let selected=printers.and_then(|p|p.iter().find(|p|p["name"].as_str()==Some(dest)));
    let mut items=Vec::new();
    if let Some(printers)=printers {
        for printer in printers {
            let id=printer["name"].as_str().unwrap_or("");
            let label=printer["info"].as_str().filter(|s|!s.is_empty()).unwrap_or(id);
            let status=if printer["state"]==5 {&n["stopped"]} else if printer["state"]==4 {&n["printing"]}
                else if printer["accepting"]!=true {&n["rejecting"]} else {&n["idle"]};
            items.push(printer_row(id,&json!(label),status,dest,t));
        }
        items.push(printer_row("\0pdf",&n["saveAsPdf"],&json!(""),dest,t));
    } else { items.push(json!({"kind":"text","label":n["searching"],"style":{"margin":8,"fontSize":12,"color":t["textDim"]}})); }
    let list=json!({"kind":"view","style":{"flex":1,"height":120,"borderRadius":7,"border":format!("1px solid {}",t["separator"].as_str().unwrap_or("#777")),"backgroundColor":t["inputBg"]},
        "children":[{"kind":"scroll","key":"printers","style":{"flex":1},"children":items}]});
    let mut rows=vec![row(&n["printer"],vec![list],t)];
    if let Some(message)=selected.and_then(|p|p["message"].as_str()).filter(|s|!s.is_empty()) {
        rows.push(row(&json!(""),vec![text(&json!(message),&t["textDim"],11)],t));
    }
    let copies=args["copies"].as_i64().unwrap_or(1).clamp(1,99);
    let step=|label:&str,value:i64|json!({"kind":"view","events":{"onClick":["set","copies",value.to_string()]},
        "style":{"width":26,"height":26,"alignItems":"center","justifyContent":"center"},"children":[text(&json!(label),&t["text"],15)]});
    let stepper=json!({"kind":"view","style":{"flexDirection":"row","alignItems":"center","backgroundColor":t["control"],"borderRadius":7,"height":26},
        "children":[step("−",(copies-1).max(1)),{"kind":"text","label":copies.to_string(),"style":{"width":56,"textAlign":"center","fontSize":12,"fontWeight":600,"color":t["text"]}},step("+",(copies+1).min(99))]});
    rows.push(row(&n["copies"],vec![stepper],t));
    let range=args["range"].as_str().unwrap_or("all");
    let mut range_controls=vec![segments("range",range,&[("all",&n["allPages"]),("some",&n["range"])],t)];
    if range=="some" { range_controls.push(json!({"kind":"input","key":"pages-text","value":args["pagesText"],"placeholder":"1-3, 5",
        "change":["pages"],"style":{"width":110,"height":24}})); }
    rows.push(row(&n["pages"],range_controls,t));
    if dest!="\0pdf" {
        let color=args["color"].as_str().unwrap_or("color");
        let control=if args["hasColor"]==true {segments("color",color,&[("color",&n["colorOn"]),("monochrome",&n["bw"])],t)}
            else {text(&n["bwOnly"],&t["textDim"],12)};
        rows.push(row(&n["color"],vec![control],t));
        if args["hasDuplex"]==true {
            rows.push(row(&n["duplex"],vec![segments("duplex",args["duplex"].as_str().unwrap_or("one-sided"),
                &[("one-sided",&n["oneSided"]),("two-sided-long-edge",&n["longEdge"]),("two-sided-short-edge",&n["shortEdge"])],t)],t));
        }
    }
    rows.push(row(&n["paper"],vec![segments("paper",args["paper"].as_str().unwrap_or("a4"),
        &[("a4",&n["a4"]),("letter",&n["letter"]),("legal",&n["legal"]),("a5",&n["a5"])],t)],t));
    rows.push(json!({"kind":"view","style":{"flex":1}}));
    if args["error"].is_object() || args["error"].as_str().is_some_and(|e|!e.is_empty()) {rows.push(text(&args["error"],&json!("#ff453a"),12));}
    if args["badPages"]==true {rows.push(text(&n["badPages"],&json!("#ff9f0a"),12));}
    let go=if args["busy"]==true {&n["sending"]} else if dest=="\0pdf" {&n["save"]} else {&n["print"]};
    rows.push(json!({"kind":"view","style":{"flexDirection":"row","justifyContent":"flex-end","gap":8,"marginTop":6},
        "children":[action(&n["cancel"],"cancel",false,t),action(go,"go",true,t)]}));
    json!({"kind":"view","key":"print-options","style":{"flex":1,"padding":14,"gap":6},"children":rows})
}
fn printer_row(id: &str, label: &Value, status: &Value, dest: &str, theme: &Value) -> Value {
    let selected=id==dest;
    let color=if selected {json!("#fff")} else {theme["text"].clone()};
    let background=if selected {theme["accent"].clone()} else {json!("transparent")};
    let key=if id=="\0pdf" {"printer:pdf".to_owned()} else {format!("printer:{id}")};
    json!({"kind":"view","key":key,"events":{"onClick":["set","dest",id]},
        "style":{"height":28,"paddingHorizontal":8,"flexDirection":"row","alignItems":"center","gap":8,
            "backgroundColor":background},"children":[
            {"kind":"text","label":if id=="\0pdf" {"📄"} else {"🖨"},"style":{"fontSize":13}},
            {"kind":"view","style":{"flex":1,"minWidth":0},"children":[text(label,&color,12)]},
            text(status,if selected {&color} else {&theme["textDim"]},11)]})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_options_build_and_dispatch_without_owning_io() {
        let mut view=Options::default();
        let args=json!({"theme":{"accent":"#0088ff","control":"#333","text":"#fff","textDim":"#999","separator":"#777","inputBg":"#222"},
            "names":{"printer":"Printer","copies":"Copies","pages":"Pages","range":"Range","allPages":"All","a4":"A4","paper":"Paper","print":"Print","cancel":"Cancel"},
            "printers":[{"name":"Office","accepting":true}],"dest":"Office","copies":1,"range":"some","pagesText":"1-2","paper":"a4"});
        let tree=view.request(&json!({"cmd":"sync","args":args}));
        assert_eq!(tree["tree"]["key"],"print-options");
        assert_eq!(view.request(&json!({"cmd":"sync","args":args}))["same"],true);
        let event=view.request(&json!({"cmd":"set","key":"copies","rest":["2"]}));
        assert_eq!(event["effect"],json!({"kind":"printOption","field":"copies","value":"2"}));
        assert_eq!(view.request(&json!({"cmd":"pages","value":"2-3"}))["effect"]["value"],"2-3");
        assert_eq!(view.request(&json!({"cmd":"go"}))["effect"]["field"],"go");
        assert!(view.request(&json!({"cmd":"set","key":"unexpected","rest":["x"]}))["effect"].is_null());
    }
    #[test]
    fn owned_options_ignore_stale_mirrors_and_deliver_the_latest_snapshot() {
        let mut view=Options::default();
        let mut args=json!({"owned":true,"printers":null,"dest":null,"copies":1,"range":"all","pagesText":"","color":"color","duplex":"one-sided","paper":"a4","count":5});
        view.request(&json!({"cmd":"sync","args":args}));
        args["printers"]=json!([{"name":"Office","color":true,"sides":["two-sided-long-edge"]}]);
        view.request(&json!({"cmd":"sync","args":args}));
        args["dest"]=json!("Office");
        view.request(&json!({"cmd":"sync","args":args}));
        assert_eq!(view.state["dest"],"Office");
        assert_eq!(view.args["hasDuplex"],true);
        assert_eq!(view.request(&json!({"cmd":"set","key":"range","rest":["some"]}))["effect"]["state"]["range"],"some");
        view.request(&json!({"cmd":"pages","value":"2-3"}));
        view.request(&json!({"cmd":"set","key":"copies","rest":["2"]}));
        view.request(&json!({"cmd":"set","key":"paper","rest":["legal"]}));
        // An older JS render cannot replace a newer selection.
        view.request(&json!({"cmd":"sync","args":args}));
        assert_eq!((view.args["range"].clone(),view.args["pagesText"].clone(),view.args["copies"].clone(),view.args["paper"].clone()),
            (json!("some"),json!("2-3"),json!(2),json!("legal")));
        assert_eq!(view.args["badPages"],false);
        assert!(view.request(&json!({"cmd":"set","key":"dest","rest":["unknown"]}))["effect"].is_null());
        assert!(view.request(&json!({"cmd":"set","key":"paper","rest":["unknown"]}))["effect"].is_null());
        let sent=view.request(&json!({"cmd":"go"}));
        assert_eq!(sent["effect"]["state"],view.state);
        assert_eq!(sent["effect"]["state"]["pagesText"],"2-3");
    }
    #[test]
    fn printer_results_are_owned_and_mirrored_once() {
        let mut view=Options::default();view.printer_started=true;
        let args=json!({"nativePrinters":true,"owned":true,"printers":null,"dest":null,"copies":1,"range":"all","pagesText":"","color":"color","duplex":"one-sided","paper":"a4"});
        view.request(&json!({"cmd":"sync","args":args}));
        view.printer_result=Some(json!({"ok":true,"data":{"default":"Office","printers":[{"name":"Office"},{"name":"Other"}]}}));
        let reply=view.request(&json!({"cmd":"sync","args":args}));
        assert_eq!(reply["effect"]["kind"],"printPrinters");
        assert_eq!(view.state["dest"],"Office");
        assert_eq!(view.args["printers"][0]["name"],"Office");
        view.request(&json!({"cmd":"set","key":"dest","rest":["Other"]}));
        let next=view.request(&json!({"cmd":"sync","args":args}));
        assert!(next["effect"].is_null());
        assert_eq!(view.state["dest"],"Other");
        assert_eq!(view.args["dest"],"Other");
        let mut disabled=args.clone();disabled["nativePrinters"]=json!(false);
        view.request(&json!({"cmd":"sync","args":disabled}));
        assert!(!view.printer_started && view.printer_data.is_none());

        let mut failed=Options::default();failed.printer_started=true;
        failed.printer_result=Some(json!({"ok":false,"data":{"error":"no-cups"}}));
        let reply=failed.request(&json!({"cmd":"sync","args":args}));
        assert_eq!(reply["effect"]["data"]["error"],"no-cups");
        assert_eq!(failed.state["dest"],"\0pdf");
        assert_eq!(failed.args["printers"],json!([]));
    }
    #[test]
    fn submit_validates_document_paths_and_dialog_state() {
        use std::os::unix::fs::symlink;
        let root=std::env::temp_dir().join(format!("axia-print-source-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("ok.pdf"),b"%PDF-1").unwrap();
        std::fs::write(root.join("bad.pdf"),b"not pdf").unwrap();
        symlink("/etc/passwd",root.join("outside.pdf")).unwrap();
        let policy=crate::files::policy::Policy::new(&root,"axia-test");
        assert_eq!(path_document("ok.pdf",&policy).unwrap().len,6);
        for name in ["bad.pdf","outside.pdf","missing.pdf",""] {assert!(path_document(name,&policy).is_err(),"{name}");}
        std::fs::remove_dir_all(root).unwrap();

        let mut view=Options::default();
        let mut args=json!({"owned":true,"nativeSubmit":true,"documentReady":false,"printers":[{"name":"Office","color":true}],"dest":"Office",
            "copies":1,"range":"all","pagesText":"","color":"color","duplex":"one-sided","paper":"a4","count":2,"sourceBlob":0,"sourcePath":"/nonexistent"});
        view.request(&json!({"cmd":"sync","args":args}));
        assert!(view.request(&json!({"cmd":"go"}))["effect"].is_null(),"no submission before preparation");
        args["documentReady"]=json!(true);
        view.request(&json!({"cmd":"sync","args":args}));
        let pending=axia_print::tasks::native_task("unknown",None,None).unwrap();
        view.submit_task=Some((pending,"Office".into()));
        assert!(view.request(&json!({"cmd":"go"}))["effect"].is_null(),"a pending submission is not duplicated");
        view.submit_task.take();axia_print::tasks::native_abandon(pending);
        let pending=axia_print::tasks::native_work("save-pdf",||Ok(json!({}))).unwrap();
        view.save_task=Some(pending);
        assert!(view.save()["effect"].is_null(),"a pending save is not duplicated");
        assert!(view.request(&json!({"cmd":"go"}))["effect"].is_null(),"printing waits for a pending save");
        view.save_task.take();axia_print::tasks::native_abandon(pending);
        let error=view.request(&json!({"cmd":"go"}));
        assert_eq!(error["effect"]["data"]["error"],"print.badDocument");
        view.request(&json!({"cmd":"set","key":"range","rest":["some"]}));
        view.request(&json!({"cmd":"pages","value":"0"}));
        view.request(&json!({"cmd":"sync","args":args}));
        assert!(view.request(&json!({"cmd":"go"}))["effect"].is_null(),"invalid ranges never submit");
    }
    #[test]
    fn a_stale_document_cannot_enable_printing_during_path_replacement() {
        let mut view=Options::default();view.document_source=Some(DocumentSource::Path("new.pdf".into()));
        view.document=Some(super::super::print_document::Session::fake_open(7));
        let mut args=json!({"nativeOpenPath":true,"sourcePath":"new.pdf","documentReady":true,"documentSid":6});
        view.request(&json!({"cmd":"sync","args":args}));
        assert_eq!(view.args["documentReady"],false);
        args["documentSid"]=json!(7);
        view.request(&json!({"cmd":"sync","args":args}));
        assert_eq!(view.args["documentReady"],true);
    }
    #[test]
    fn a_replaced_blob_cannot_use_the_previous_blob_for_saving() {
        let mut view=Options::default();view.document_source=Some(DocumentSource::Blob {id:41,token:2});
        view.document=Some(super::super::print_document::Session::fake_open(7));
        let mut args=json!({"nativeOpenBlob":true,"documentBlob":41,"documentToken":2,"sourceBlob":40,"documentReady":true,"documentSid":7});
        view.request(&json!({"cmd":"sync","args":args}));assert_eq!(view.args["documentReady"],false);
        args["sourceBlob"]=json!(41);
        view.request(&json!({"cmd":"sync","args":args}));assert_eq!(view.args["documentReady"],true);
    }
    #[test]
    fn a_generated_document_requires_its_own_blob_and_session() {
        let source=json!({"kind":"text","text":"hello","title":"","mono":false,"paper":"a4"});
        let mut view=Options::default();view.document_source=Some(DocumentSource::Generated(source.clone()));
        view.document=Some(super::super::print_document::Session::fake_open(7));
        view.prepared_blob=Some(super::super::print_document::Blob(41));
        let mut args=json!({"nativePrepare":true,"prepareSource":source,"sourceBlob":40,"documentReady":true,"documentSid":7});
        view.request(&json!({"cmd":"sync","args":args}));assert_eq!(view.args["documentReady"],false);
        args["sourceBlob"]=json!(41);args["documentSid"]=json!(6);
        view.request(&json!({"cmd":"sync","args":args}));assert_eq!(view.args["documentReady"],false);
        args["documentSid"]=json!(7);
        view.request(&json!({"cmd":"sync","args":args}));assert_eq!(view.args["documentReady"],true);
    }
}
impl NativeApp for Options {
    fn invalidated(&self) -> bool { self.printer_task.is_some_and(axia_print::tasks::native_ready) || self.submit_task.as_ref().is_some_and(|(id,_)|axia_print::tasks::native_ready(*id)) || self.save_task.is_some_and(axia_print::tasks::native_ready) || self.document.as_ref().is_some_and(super::print_document::Session::ready) || self.preparation.as_ref().is_some_and(super::print_document::Preparation::ready) }
    fn request(&mut self, input: &Value) -> Value {
        match input["cmd"].as_str().unwrap_or("") {
            "sync" => {
                let mut facts=input["args"].clone();
                let mut effect=Value::Null;
                let mut effects=Vec::new();
                let native_document=facts["nativeOpenPath"]==true || facts["nativeOpenBlob"]==true || facts["nativePrepare"]==true;
                let source=if facts["nativeOpenPath"]==true {
                    Some(DocumentSource::Path(facts["sourcePath"].as_str().unwrap_or("").to_owned()))
                } else if facts["nativePrepare"]==true {
                    Some(DocumentSource::Generated(facts["prepareSource"].clone()))
                } else if facts["nativeOpenBlob"]==true {
                    facts["documentBlob"].as_i64().and_then(|v|i32::try_from(v).ok()).filter(|v|*v>0)
                        .zip(facts["documentToken"].as_u64().filter(|v|*v>0)).map(|(id,token)|DocumentSource::Blob {id,token})
                } else {None};
                if source!=self.document_source {
                    self.preparation=None;self.document=None;self.prepared_blob=None;self.document_source=source.clone();
                    if let Some(source)=&source {
                        effects.push(json!({"kind":"printDocument","pending":true,"token":source.token()}));
                        if let DocumentSource::Generated(args)=source {
                            match super::print_document::Preparation::start(args) {
                                Ok(preparation)=>self.preparation=Some(preparation),
                                Err(_)=>effects.push(json!({"kind":"printDocument","ok":false,"token":0})),
                            }
                        } else {
                            match source.open() {
                                Ok(session)=>self.document=Some(session),
                                Err(_)=>effects.push(json!({"kind":"printDocument","ok":false,"token":source.token()})),
                            }
                        }
                    }
                }
                if native_document {
                    if let Some(result)=self.preparation.as_mut().and_then(super::print_document::Preparation::result) {
                        self.preparation=None;
                        match result {
                            Ok(blob)=>match super::print_document::Session::open_blob(blob.0) {
                                Ok(session)=>{self.document=Some(session);self.prepared_blob=Some(blob);}
                                Err(_)=>effects.push(json!({"kind":"printDocument","ok":false,"token":0})),
                            },
                            Err(())=>effects.push(json!({"kind":"printDocument","ok":false,"token":0})),
                        }
                    }
                    if let Some(session)=self.document.as_mut() {
                        if let Some(result)=session.result() {
                            let token=self.document_source.as_ref().map_or(0,DocumentSource::token);
                            match result {
                                Ok(info)=>effects.push(json!({"kind":"printDocument","ok":true,"sid":session.sid(),"info":info,"token":token,"blob":self.prepared_blob.as_ref().map_or(0,|b|b.0)})),
                                Err(())=>{effects.push(json!({"kind":"printDocument","ok":false,"token":token}));self.document=None;self.prepared_blob=None;}
                            }
                        }
                    }
                    let blob_matches=match &self.document_source {Some(DocumentSource::Blob {id,..})=>facts["sourceBlob"]==*id,Some(DocumentSource::Generated(_))=>self.prepared_blob.as_ref().is_some_and(|b|facts["sourceBlob"]==b.0),Some(DocumentSource::Path(_))=>true,None=>false};
                    if !blob_matches || !self.document.as_ref().is_some_and(|session|session.opened() && facts["documentSid"]==session.sid()) {
                        facts["documentReady"]=json!(false);
                    }
                }
                if facts["nativePrinters"]==true {
                    if !self.printer_started {
                        self.printer_started=true;
                        self.printer_task=axia_print::tasks::native_task("printers",None,None);
                        if self.printer_task.is_none() {self.printer_result=Some(json!({"ok":false,"data":{"error":"busy"}}));}
                    }
                    if self.printer_task.is_some_and(axia_print::tasks::native_ready) {
                        self.printer_result=self.printer_task.take().and_then(axia_print::tasks::native_take);
                    }
                    if let Some(result)=self.printer_result.take() {
                        effect=json!({"kind":"printPrinters","ok":result["ok"],"data":result["data"]});
                        let printers=result["data"]["printers"].as_array().cloned().filter(|_|result["ok"]==true).unwrap_or_default();
                        let default=result["data"]["default"].as_str().filter(|name|printers.iter().any(|p|p["name"]==*name))
                            .map(str::to_owned).or_else(||printers.first().and_then(|p|p["name"].as_str()).map(str::to_owned)).unwrap_or_else(||"\0pdf".into());
                        self.printer_data=Some(json!({"printers":printers,"dest":default}));
                    }
                    if let Some(data)=&self.printer_data {
                        facts["printers"]=data["printers"].clone();
                        facts["dest"]=data["dest"].clone();
                    }
                } else if self.printer_started {
                    if let Some(id)=self.printer_task.take() {axia_print::tasks::native_abandon(id);}
                    self.printer_started=false;self.printer_result=None;self.printer_data=None;
                }
                if self.submit_task.as_ref().is_some_and(|(id,_)|axia_print::tasks::native_ready(*id)) {
                    let (id,printer)=self.submit_task.take().unwrap();
                    if let Some(result)=axia_print::tasks::native_take(id) {
                        effects.push(json!({"kind":"printSubmitResult","ok":result["ok"],"data":result["data"],"printer":printer}));
                    }
                }
                if self.save_task.is_some_and(axia_print::tasks::native_ready) {
                    let id=self.save_task.take().unwrap();
                    if let Some(result)=axia_print::tasks::native_take(id) {effects.push(json!({"kind":"printSaveResult","ok":result["ok"],"data":result["data"]}));}
                }
                if self.submit_task.is_some() || self.save_task.is_some() {facts["busy"]=json!(true);}
                let args=self.sync_args(&facts);
                if args==self.args && !self.tree.is_null() {return json!({"same":true,"effect":effect,"effects":effects});}
                self.args=args; self.tree=render(&self.args);
                json!({"tree":self.tree,"effect":effect,"effects":effects})
            }
            "set" => {
                let field=input["key"].as_str().unwrap_or("");
                if !matches!(field,"dest"|"copies"|"range"|"color"|"duplex"|"paper") {return json!({});}
                if self.state.is_object() {return self.set_owned(field,&input["rest"][0]);}
                json!({"effect":{"kind":"printOption","field":field,"value":input["rest"][0]}})
            }
            "pages" => if self.state.is_object() {self.set_owned("pagesText",&input["value"])} else {json!({"effect":{"kind":"printOption","field":"pagesText","value":input["value"]}})},
            "go" if self.args["nativeSave"]==true && self.state.is_object() && self.state["dest"]=="\0pdf" => self.save(),
            "go" if self.args["nativeSubmit"]==true && self.state.is_object() && self.state["dest"]!="\0pdf" => self.submit(),
            "cancel" | "go" => json!({"effect":{"kind":"printOption","field":input["cmd"],"state":self.state}}),
            _ => json!({})
        }
    }
}
