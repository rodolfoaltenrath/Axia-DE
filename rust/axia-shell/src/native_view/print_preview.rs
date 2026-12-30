//! The print preview's page frame, navigation and confined PDF render requests.
//! The adapter still owns the PDF session and prepares the document.
use super::NativeApp;
use serde_json::{json, Value};

#[derive(Default)]
pub(super) struct Preview { args: Value, tree: Value, index: usize, target: Option<(i32,usize)>, pending: Option<(i32,i32)>, image: i32 }
impl Preview {
    fn cancel(&mut self) { if let Some(request)=self.pending.take() {crate::doc_events::abandon(request);} }
    fn release(&mut self) { if self.image>0 {super::release_image(self.image);self.image=0;} }
    fn render_source(&mut self,args:&Value) -> Value {
        if args["nativeRender"]!=true {
            self.cancel();self.release();self.target=None;return args.clone();
        }
        let sid=args["sid"].as_i64().and_then(|n|i32::try_from(n).ok()).unwrap_or(0);
        let target=(sid>0 && count(args)>0).then(||(sid,page(args,self.index)));
        if target!=self.target {
            if self.target.map(|t|t.0)!=target.map(|t|t.0) {self.release();}
            self.cancel();self.target=target;
            self.pending=target.and_then(|(sid,page)|crate::doc_events::render(sid,page));
        }
        if self.pending.is_some_and(crate::doc_events::ready) {
            let key=self.pending.take().unwrap();
            for event in crate::doc_events::take(key).unwrap_or_default() {
                if let Some(image)=event["image"].as_i64().and_then(|n|i32::try_from(n).ok()).filter(|n|*n>0) {
                    self.release();self.image=image;
                } else {crate::doc_events::release_resources(&event);}
            }
        }
        let mut effective=args.clone();effective["image"]=json!(self.image);effective
    }
}
impl Drop for Preview { fn drop(&mut self) {self.cancel();self.release();} }

fn count(args: &Value) -> usize {
    args["selection"].as_array().filter(|p|!p.is_empty()).map_or_else(
        || args["total"].as_u64().and_then(|n|usize::try_from(n).ok()).unwrap_or(0), Vec::len)
}
fn page(args: &Value, index: usize) -> usize {
    args["selection"].as_array().filter(|p|!p.is_empty()).and_then(|p|p.get(index))
        .and_then(Value::as_u64).and_then(|p|usize::try_from(p).ok()).unwrap_or(index)
}
fn render(args: &Value, index: usize) -> Value {
    let theme=&args["theme"]; let count=count(args);
    let selected=page(args,index);
    let size=&args["sizes"][selected];
    let width=size[0].as_f64().filter(|v|v.is_finite()&&*v>0.).unwrap_or(595.);
    let height=size[1].as_f64().filter(|v|v.is_finite()&&*v>0.).unwrap_or(842.);
    let h=(250.*height/width).round(); let fit=if h>330. {330./h} else {1.};
    let w=250.*fit; let h=h*fit;
    let image=args["image"].as_i64().unwrap_or(0).max(0);
    let content=if image>0 {
        json!({"kind":"documentImage","key":"page-image","image":image,"style":{"width":w,"height":h,"objectFit":"contain"}})
    } else {json!({"kind":"text","label":args["preparing"],"style":{"margin":20,"fontSize":11,"color":"#888","textAlign":"center"}})};
    let button=|key:&str,label:&str,enabled:bool|json!({"kind":"view","key":key,"events":{"onClick":[key]},
        "style":{"paddingHorizontal":8,"opacity":if enabled {1.} else {0.3}},
        "children":[{"kind":"text","label":label,"style":{"fontSize":15,"color":theme["text"]}}]});
    json!({"kind":"view","key":"print-preview","style":{"width":280,"alignItems":"center","gap":8,"paddingVertical":10},"children":[
        {"kind":"view","key":"page","style":{"width":w,"height":h,"backgroundColor":"#ffffff","boxShadow":"0 4px 14px rgba(0,0,0,0.35)",
            "border":format!("1px solid {}",theme["separator"].as_str().unwrap_or("#777"))},"children":[content]},
        {"kind":"view","style":{"flexDirection":"row","alignItems":"center","gap":10,"direction":"ltr"},"children":[
            button("previous","‹",index>0),
            {"kind":"text","label":if count>0 {json!({"key":"print.pageOf","params":{"page":index+1,"count":count}})} else {json!("")},
                "style":{"fontSize":11,"color":theme["textDim"]}},
            button("next","›",index+1<count)]}]})
}
impl NativeApp for Preview {
    fn invalidated(&self) -> bool {self.pending.is_some_and(crate::doc_events::ready)}
    fn request(&mut self, input: &Value) -> Value {
        match input["cmd"].as_str().unwrap_or("") {
            "sync" => {
                let args=&input["args"];
                if args["document"]!=self.args["document"] || args["selection"]!=self.args["selection"] {self.index=0;}
                self.index=self.index.min(count(args).saturating_sub(1));
                let effective=self.render_source(args);
                let tree=render(&effective,self.index);
                if tree==self.tree {self.args=args.clone();return json!({"same":true});}
                self.args=args.clone();self.tree=tree.clone();json!({"tree":tree})
            }
            "previous" | "next" => {
                let before=self.index;
                if input["cmd"]=="previous" {self.index=self.index.saturating_sub(1);}
                else {self.index=(self.index+1).min(count(&self.args).saturating_sub(1));}
                if self.index==before {return json!({});}
                // A native renderer owns navigation and the page dimensions.
                // Older hosts still need the index to render the page in JS.
                if self.args["nativeRender"]==true && self.args["nativeNavigation"]==true {json!({})}
                else {json!({"effect":{"kind":"printPreviewPage","index":self.index}})}
            }
            _ => json!({})
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selected_pages_navigate_reset_and_bind_the_image() {
        let mut view=Preview::default();
        let mut args=json!({"document":1,"total":5,"selection":[1,3],"sizes":[[595,842],[600,800],[595,842],[800,600]],
            "theme":{"separator":"#888"},"image":42,"preparing":"Preparing"});
        let first=view.request(&json!({"cmd":"sync","args":args}));
        assert_eq!(first["tree"]["children"][0]["children"][0]["kind"],"documentImage");
        assert_eq!(first["tree"]["children"][0]["children"][0]["image"],42);
        assert_eq!(view.request(&json!({"cmd":"next"}))["effect"]["index"],1);
        assert!(view.request(&json!({"cmd":"next"}))["effect"].is_null());
        let second=view.request(&json!({"cmd":"sync","args":args}));
        assert_eq!(second["tree"]["children"][0]["style"]["width"],250.);
        assert_eq!(second["tree"]["children"][0]["style"]["height"],188.);
        args["selection"]=json!([]);
        view.request(&json!({"cmd":"sync","args":args}));
        assert_eq!(view.index,0,"an empty selection resets navigation while showing all pages");
        assert_eq!(count(&args),5);
        args["selection"]=json!([2]);
        view.request(&json!({"cmd":"sync","args":args}));
        assert_eq!(view.index,0);
        args["document"]=json!(2);
        args["image"]=json!(0);
        let reset=view.request(&json!({"cmd":"sync","args":args}));
        assert_eq!(reset["tree"]["children"][0]["children"][0]["kind"],"text");
        assert!(view.request(&json!({"cmd":"previous"}))["effect"].is_null());
    }
    #[test]
    fn native_render_navigates_without_a_javascript_effect() {
        let mut view=Preview::default();
        let args=json!({"document":1,"nativeRender":true,"nativeNavigation":true,"total":2,"sizes":[[595,842],[842,595]]});
        view.request(&json!({"cmd":"sync","args":args}));
        assert!(view.request(&json!({"cmd":"next"}))["effect"].is_null());
        let second=view.request(&json!({"cmd":"sync","args":args}));
        assert_eq!(view.index,1);
        assert_eq!(second["tree"]["children"][0]["style"]["height"],177.);
        let mut older=args;
        older.as_object_mut().unwrap().remove("nativeNavigation");
        view.request(&json!({"cmd":"sync","args":older}));
        assert_eq!(view.request(&json!({"cmd":"previous"}))["effect"]["index"],0);
    }
}
