//! Native scene for the Dock's preview cards. Hover policy and capture remain
//! in `dock_preview`; the adapter supplies the current layout and effects.
use super::NativeApp;
use serde_json::{json, Value};
use crate::winmodel::{Session, WeakSession};

#[derive(Default)]
pub(super) struct DockPreview {
    tree: Value,
    session: Option<WeakSession>,
    state: Value,
    handle: u32,
    windows_revision: u64,
    catalog_revision: u64,
    scheduling: bool,
    native_inside: bool,
}

#[cfg(not(test))]
fn capture(handle:u32) { extern "C" { fn axia_dock_preview_capture(handle:u32)->i32; } unsafe {axia_dock_preview_capture(handle); } }
#[cfg(test)]
fn capture(_handle:u32) {}
#[cfg(not(test))]
fn fullscreen()->bool { extern "C" { fn wl_fullscreen_active()->i32; } unsafe {wl_fullscreen_active()!=0} }
#[cfg(test)]
fn fullscreen()->bool { false }

impl DockPreview {
    pub(super) fn with_session(session:&Session) -> Self { Self { session:Some(session.downgrade()), ..Self::default() } }
    fn current(&self) -> Option<(Session,Vec<String>)> {
        let session=self.session.as_ref()?.upgrade()?;
        let windows=session.reader();
        let catalog=session.catalog_reader();
        if windows.revision()!=self.windows_revision || catalog.revision()!=self.catalog_revision { return None; }
        let key=self.state["key"].as_str()?;
        let ids=crate::dock_preview::window_ids(&windows.read(),&catalog.read(),key)?;
        Some((session,ids))
    }
    fn focus(&mut self,id:&str) -> Option<Value> {
        let (mut session,ids)=self.current()?;
        if !ids.iter().any(|current|current==id) || !crate::dock_preview::native_dismiss_card(self.handle,&self.state,id) { return None; }
        let reply=session.call("focus",&[json!({}),json!(id)]).ok()?;
        Some(json!({"effects":[{"kind":"dockPreview","action":"nativeDismiss"},{"kind":"windowModel","reply":reply}]}))
    }
    fn page(&mut self,back:bool) -> Option<Value> {
        let (_,ids)=self.current()?;
        crate::dock_preview::native_page(self.handle,&self.state,back,ids.len()).then(||json!({"effects":[{"kind":"dockPreview","action":"refresh"}]}))
    }
    fn render(args: &Value) -> Value {
        let state=&args["state"];
        let theme=&args["theme"];
        let handle=args["handle"].as_u64().unwrap_or(0);
        let mut panel=json!({"position":"absolute","left":state["left"],"top":state["top"],
            "width":state["width"],"height":state["height"],"padding":8,"borderRadius":16,
            "boxShadow":"0 8px 24px rgba(0,0,0,0.3)","direction":"ltr"});
        if let (Some(style),Some(glass))=(panel.as_object_mut(),args["glass"].as_object()) {
            for (key,value) in glass { style.insert(key.clone(),value.clone()); }
        }
        let cards:Vec<Value>=state["cards"].as_array().into_iter().flatten().map(|card| {
            let id=card["id"].as_str().unwrap_or("");
            let width=card["width"].as_f64().unwrap_or(0.);
            let image_width=card["imageWidth"].as_f64().unwrap_or(0.);
            let mut images=vec![super::icons::from_descriptor(&card["icon"],40.,id)];
            if card["node"].as_i64().unwrap_or(0)>0 || card["surface"].as_i64().unwrap_or(0)>0 {
                images.push(json!({"kind":"image","key":format!("image:{id}"),"previewImage":{"handle":handle,"window":id},
                    "style":{"position":"absolute","left":(width-image_width)/2.,"top":0,"width":image_width,
                        "height":card["imageHeight"],"objectFit":"contain","pointerEvents":"none"}}));
            }
            json!({"kind":"view","key":format!("card:{id}"),"events":{"onClick":["focus",id]},
                "style":{"width":width,"borderRadius":10,"overflow":"hidden","cursor":"pointer"},"children":[
                    {"kind":"view","key":"header","style":{"height":30,"flexDirection":"row","alignItems":"center","paddingLeft":6,"gap":4},"children":[
                        {"kind":"text","key":"title","label":card["title"],"style":{"flex":1,"minWidth":0,"fontSize":12,
                            "color":theme["text"],"whiteSpace":"nowrap","textOverflow":"ellipsis"}},
                        {"kind":"view","key":"close","tooltip":args["closeLabel"],"events":{"onClick":["close",id]},
                            "style":{"height":26,"minWidth":26,"width":26,"borderRadius":6,"flexShrink":0,"flexDirection":"row",
                                "alignItems":"center","justifyContent":"center","backgroundColor":"transparent"},
                            "hoverStyle":{"backgroundColor":theme["hover"]},"children":[
                                {"kind":"text","label":"×","style":{"fontSize":13,"color":theme["text"],"textAlign":"center"}}]}
                    ]},
                    {"kind":"view","key":"preview","style":{"width":width,"height":card["imageHeight"],
                        "alignItems":"center","justifyContent":"center"},"children":images}
                ]})
        }).collect();
        let mut children=vec![json!({"kind":"view","key":"cards","style":{"flexDirection":"row","gap":8},"children":cards})];
        let pages=state["pages"].as_u64().unwrap_or(1);
        if pages>1 {
            let page=state["page"].as_u64().unwrap_or(0);
            children.push(json!({"kind":"view","key":"pages","style":{"height":28,"flexDirection":"row","alignItems":"center","justifyContent":"center","gap":14},"children":[
                {"kind":"view","key":"back","events":{"onClick":["page","back"]},"style":{"width":28,"height":26,"alignItems":"center","justifyContent":"center","cursor":"pointer"},"children":[{"kind":"text","label":"‹","style":{"color":theme["text"]}}]},
                {"kind":"text","key":"page","label":format!("{} / {}",page+1,pages),"style":{"color":theme["textDim"],"fontSize":11}},
                {"kind":"view","key":"next","events":{"onClick":["page","next"]},"style":{"width":28,"height":26,"alignItems":"center","justifyContent":"center","cursor":"pointer"},"children":[{"kind":"text","label":"›","style":{"color":theme["text"]}}]}
            ]}));
        }
        json!({"kind":"view","key":"dock-preview","style":panel,"events":{"onMouseEnter":["inside",true],"onMouseLeave":["inside",false]},"children":children})
    }
}

impl NativeApp for DockPreview {
    fn pointer_moved(&mut self, inside:bool)->bool {
        self.scheduling && self.native_inside &&
            crate::dock_preview::native_inside(self.handle,inside,super::host::now_ms())==Some(true)
    }
    fn refresh_ms(&self)->Option<f64> {
        self.scheduling.then(||crate::dock_preview::native_delay(self.handle,super::host::now_ms())).flatten()
    }
    fn background_refresh_ms(&self)->Option<f64> { self.refresh_ms() }
    fn request(&mut self,input:&Value)->Value {
        match input["cmd"].as_str().unwrap_or("") {
            "sync" => {
                let handle=input["args"]["handle"].as_u64().and_then(|v|u32::try_from(v).ok()).unwrap_or(0);
                if self.scheduling && (handle!=self.handle || input["args"]["nativeScheduler"]!=true) {
                    crate::dock_preview::native_stop(self.handle);self.scheduling=false;
                }
                self.handle=handle;
                self.native_inside=input["args"]["nativeInside"]==true;
                self.state=input["args"]["state"].clone();
                if let Some(session)=self.session.as_ref().and_then(WeakSession::upgrade) {
                    self.windows_revision=session.reader().revision();
                    self.catalog_revision=session.catalog_reader().revision();
                }
                let mut effects=Vec::new();
                if !self.scheduling && self.session.is_some() && input["args"]["nativeScheduler"]==true
                    && crate::dock_preview::native_start(handle) {
                    self.scheduling=true;
                    effects.push(json!({"kind":"dockPreview","action":"scheduler"}));
                }
                if self.scheduling {crate::dock_preview::native_dismiss_enabled(handle,input["args"]["nativeOutside"]==true,input["args"]["nativeEscape"]==true);}
                if self.scheduling {
                    if let Some((state,stale))=crate::dock_preview::native_tick(handle,super::host::now_ms(),fullscreen()) {
                        if stale {effects.push(json!({"kind":"dockPreview","action":"refresh"}));}
                        else {
                            if state["open"]==true {capture(handle);}
                            let mut shown=self.state.clone();
                            if let Some(cards)=shown["cards"].as_array_mut() { for card in cards {if let Some(card)=card.as_object_mut(){card.remove("icon");}} }
                            if state!=shown {effects.push(json!({"kind":"dockPreview","action":"nativeState","state":state}));}
                        }
                    } else {self.scheduling=false;effects.push(json!({"kind":"dockPreview","action":"schedulerStopped"}));}
                }
                let tree=Self::render(&input["args"]);
                if tree==self.tree { return json!({"same":true,"effects":effects}); }
                self.tree=tree.clone();
                json!({"tree":tree,"effects":effects})
            }
            "focus" => self.focus(input["key"].as_str().unwrap_or("")).unwrap_or_else(||json!({"effects":[{"kind":"dockPreview","action":"focus","key":input["key"]}]})),
            "page" => self.page(input["key"]=="back").unwrap_or_else(||json!({"effects":[{"kind":"dockPreview","action":"page","key":input["key"]}]})),
            "close" if input["key"].is_null() => {crate::dock_preview::native_stop(self.handle);self.scheduling=false;json!({})},
            "inside" if self.scheduling && self.native_inside &&
                crate::dock_preview::native_inside(self.handle,input["key"]==true,super::host::now_ms()).is_some() => json!({}),
            "inside" | "close" => json!({"effects":[{"kind":"dockPreview","action":input["cmd"],"key":input["key"]}]}),
            _ => json!({}),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn preview_request(value:Value,now:f64)->Value {
        let input=std::ffi::CString::new(value.to_string()).unwrap();
        let output=unsafe { crate::dock_preview::axia_dock_preview_request(input.as_ptr(),now) };
        assert!(!output.is_null());
        let result=serde_json::from_slice(unsafe { std::ffi::CStr::from_ptr(output).to_bytes() }).unwrap();
        unsafe { crate::dock_preview::axia_dock_preview_free(output); }
        result
    }
    #[test]
    fn panel_pointer_stays_native_only_when_the_adapter_supports_it() {
        crate::dock_preview::axia_dock_preview_reset();
        let session=Session::default();
        let now=super::super::host::now_ms();
        let handle=preview_request(json!({"op":"create"}),now)["id"].as_u64().unwrap();
        let poll=json!({"op":"poll","id":handle,"key":"app:notes","inside":false,"aw":1000,"ah":700,
            "windows":[{"id":"notes#1","width":200,"height":100}]});
        preview_request(poll.clone(),now-200.);
        let state=preview_request(poll,now);
        let mut view=DockPreview::with_session(&session);
        view.request(&json!({"cmd":"sync","args":{"handle":handle,"state":state,"nativeScheduler":true,"nativeInside":true}}));
        assert_eq!(view.request(&json!({"cmd":"inside","key":true})),json!({}));
        assert_eq!(preview_request(json!({"op":"insideState","id":handle}),now)["inside"],true);
        assert!(view.pointer_moved(false),"a first move outside after remount must update hover");
        assert!(!view.pointer_moved(false),"unchanged pointer state must not reconcile");
        assert!(view.pointer_moved(true));
        assert_eq!(view.request(&json!({"cmd":"inside","key":false})),json!({}));
        assert_eq!(preview_request(json!({"op":"insideState","id":handle}),now)["inside"],false);
        view.native_inside=false;
        assert_eq!(view.request(&json!({"cmd":"inside","key":true}))["effects"][0]["action"],"inside");
        preview_request(json!({"op":"close","id":handle}),now);
    }
    #[test]
    fn native_focus_revalidates_the_session_and_publishes_the_model() {
        crate::dock_preview::axia_dock_preview_reset();
        let mut session=Session::default();
        session.call("setDesktops",&[json!({}),json!([1,2]),json!(1)]).unwrap();
        session.debug_load(&[json!({"id":"notes#a","app":"notes","desktop":2,"minimized":true}),json!({"id":"notes#b","app":"notes","desktop":1})]);
        session.catalog_store().set(json!({"registry":[{"id":"notes"}],"catalog":[]}));
        let handle=preview_request(json!({"op":"create"}),0.)["id"].as_u64().unwrap();
        let poll=json!({"op":"poll","id":handle,"key":"app:notes","aw":1000,"ah":700,
            "windows":[{"id":"notes#b","width":200,"height":100},{"id":"notes#a","width":200,"height":100}]});
        preview_request(poll.clone(),0.);
        let state=preview_request(poll,200.);
        let mut view=DockPreview::with_session(&session);
        view.request(&json!({"cmd":"sync","args":{"handle":handle,"state":state}}));
        session.call("patch",&[json!({}),json!("notes#b"),json!({"title":"Changed"})]).unwrap();
        assert_eq!(view.request(&json!({"cmd":"focus","key":"notes#a"}))["effects"][0]["action"],"focus",
            "a model change since the displayed view must use the compatibility path");
        assert_eq!(session.reader().read().windows().last().unwrap().id(),"notes#b");
        view.request(&json!({"cmd":"sync","args":{"handle":handle,"state":state}}));
        let reply=view.request(&json!({"cmd":"focus","key":"notes#a"}));
        assert_eq!(reply["effects"][0]["action"],"nativeDismiss");
        assert_eq!(reply["effects"][1]["kind"],"windowModel");
        assert!(reply["effects"][1]["reply"]["state"].is_object());
        assert_eq!(session.reader().read().windows().last().unwrap().id(),"notes#a");
        assert_eq!(session.reader().read().active_desktop(),2);
        assert!(!session.reader().read().window("notes#a").unwrap().minimized());
        assert_eq!(view.request(&json!({"cmd":"focus","key":"notes#b"}))["effects"][0]["action"],"focus",
            "a delayed action falls back instead of changing the native session twice");
        assert_eq!(session.reader().read().windows().last().unwrap().id(),"notes#a");
        preview_request(json!({"op":"close","id":handle}),201.);
        let weak=session.downgrade();
        drop(session);
        assert!(weak.upgrade().is_none(),"the preview does not keep the session alive");
    }
    #[test]
    fn cards_bind_images_and_keep_controls_and_pages() {
        let args=json!({"handle":17,"theme":{"text":"#fff","textDim":"#aaa","hover":"#333"},"closeLabel":"Close",
            "glass":{"backgroundColor":"#222","border":"1px solid #444"},"state":{"left":20,"top":30,"width":200,"height":180,"page":1,"pages":3,
                "cards":[{"id":"a","title":"Example","width":100,"imageWidth":80,"imageHeight":50,"node":9,"icon":{"kind":"letter","name":"Example"}},
                    {"id":"private","title":"Private","width":70,"imageWidth":60,"imageHeight":40,"node":0,"surface":0,"icon":{"kind":"letter","name":"Private"}}]}});
        let tree=DockPreview::render(&args);
        assert_eq!(tree["style"]["backgroundColor"],"#222");
        let cards=&tree["children"][0]["children"];
        assert_eq!(cards[0]["events"]["onClick"],json!(["focus","a"]));
        assert_eq!(cards[0]["children"][0]["children"][1]["events"]["onClick"],json!(["close","a"]));
        assert_eq!(cards[0]["children"][1]["children"][1]["previewImage"],json!({"handle":17,"window":"a"}));
        assert_eq!(cards[1]["children"][1]["children"].as_array().unwrap().len(),1);
        assert_eq!(tree["children"][1]["children"][1]["label"],"2 / 3");
        let mut view=DockPreview::default();
        assert_eq!(view.request(&json!({"cmd":"sync","args":args}))["tree"],tree);
        assert_eq!(view.request(&json!({"cmd":"sync","args":args}))["same"],true);
        assert_eq!(view.request(&json!({"cmd":"close","key":"a"}))["effects"][0],json!({"kind":"dockPreview","action":"close","key":"a"}));
    }
}
