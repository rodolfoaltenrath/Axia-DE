//! Protected on-screen keyboard rows and tap delivery. The SDK retains window
//! avoidance and the observable state used by older clients.
use super::NativeApp;
use crate::launcher::osk_model;
use serde_json::{json, Value};

#[derive(Default)]
pub(super) struct Panel {
    args: Value, tree: Value, down: String, painted_down: String, armed: String,
    repeat: Option<(Value, f64)>, avoid_at: Option<f64>, avoid_tail: Option<f64>, replan_at: Option<(f64,u64)>,
    checks: Vec<(f64,u64)>, last_shift: f64, actions_ready: bool, state_dirty: bool,
}
const HOLD_MS: f64 = 420.;
const REPEAT_MS: f64 = 70.;
const AVOID_MS: f64 = 60.;
const REPLAN_MS: f64 = 80.;
impl Panel {
    fn transition(&mut self, event: &str, value: Value, now: f64) -> Option<Value> {
        if self.args["nativeActions"] != true { return None; }
        let next=osk_model::transition(&json!({"shift":self.args["shift"],"page":self.args["page"],
            "lastShift":self.last_shift,"event":event,"value":value,"now":now})).ok()?;
        self.last_shift=next["lastShift"].as_f64().unwrap_or(0.);
        self.state_dirty |= self.args["shift"] != next["shift"] || self.args["page"] != next["page"];
        self.args["shift"]=next["shift"].clone();self.args["page"]=next["page"].clone();
        Some(next)
    }
    fn control(&mut self, id: &str, now: f64) -> Option<Value> {
        let page=self.args["page"].as_i64().unwrap_or(0);
        match id {
            "shift" => self.transition("shift",Value::Null,now),
            "page" => self.transition("page",json!(if page==0 {1} else {0}),now),
            "symbols" => self.transition("page",json!(if page==1 {2} else {1}),now),
            _ => None,
        }
    }
    fn tapped(&mut self, now: f64) -> Value {
        let state=self.transition("key",Value::Null,now);
        json!({"kind":"osk","action":"nativeTap","state":state})
    }
    fn press(&mut self, key: &Value, now: f64) {
        self.down = key["id"].as_str().unwrap_or("").to_owned();
        self.armed = self.down.clone();
        self.repeat = match (self.down.as_str(), key["repeat"] == true) {
            ("space", true) => Some((action("space", json!({"code":57}), true), now + HOLD_MS)),
            ("backspace", true) => Some((action("backspace", json!({"code":14}), true), now + HOLD_MS)),
            _ => None,
        };
    }
    fn release(&mut self, id: &str) {
        if self.down == id { self.down.clear(); self.repeat = None; }
    }
    fn repeat_due(&mut self, now: f64) -> Option<Value> {
        let (key, deadline) = self.repeat.as_mut()?;
        if now < *deadline { return None; }
        *deadline = now + REPEAT_MS; // Never replay a backlog after a delayed frame.
        Some(key.clone())
    }
    fn native_key(key: &Value) -> Option<(i32, i32, Option<i32>)> {
        let id=key["id"].as_str()?;
        if !(id.starts_with("key:") || matches!(id, "comma" | "dot" | "space" | "backspace" | "return")) {return None;}
        let data=&key["data"];
        let code=i32::try_from(data["code"].as_i64()?).ok()?;
        if matches!(id, "space" | "backspace" | "return") && code != match id {"space"=>57,"backspace"=>14,_=>28} {return None;}
        let level=i32::try_from(data["level"].as_i64().unwrap_or(0)).ok()?;
        if crate::onscreen_keyboard::osk_key_allowed(code)==0 || crate::onscreen_keyboard::osk_level_valid(level)==0 { return None; }
        let after=match data.get("after") {
            None | Some(Value::Null) => None,
            Some(v) => {
                let code=i32::try_from(v.as_i64()?).ok()?;
                if code!=57 {return None;}
                Some(code)
            }
        };
        Some((code,level,after))
    }
    fn send_native_key(&mut self, key: &Value, now: f64) -> bool {
        if self.args["nativeTap"] != true {return false;}
        let Some((code,level,after))=Self::native_key(key) else {return false;};
        crate::onscreen_keyboard::osk_push_layout(code,level);
        if let Some(after)=after {crate::onscreen_keyboard::osk_push_layout(after,0);}
        if self.args["nativeAvoid"] == true { self.schedule_avoid(now); }
        true
    }
    fn schedule_avoid(&mut self, now: f64) {
        let deadline=now + AVOID_MS;
        self.avoid_at=Some(self.avoid_at.map_or(deadline,|old|old.min(deadline)));
        self.avoid_tail=Some(deadline);
    }
    fn avoid_due(&mut self, now: f64) -> bool {
        if !self.avoid_at.is_some_and(|deadline| now >= deadline) { return false; }
        self.avoid_at=self.avoid_tail.filter(|tail| *tail > now);
        if self.avoid_at.is_none() {self.avoid_tail=None;}
        true
    }
    fn schedule_replan(&mut self, now: f64, token: u64, delay: f64) {
        let delay=if delay.is_finite() {delay.clamp(1.,REPLAN_MS)} else {REPLAN_MS};
        let deadline=self.replan_at.map_or(now+delay, |(deadline,_)| deadline.min(now+delay));
        self.replan_at=Some((deadline,token));
    }
    fn replan_due(&mut self, now: f64) -> Option<u64> {
        let (deadline,token)=self.replan_at?;
        if now < deadline {return None;}
        self.replan_at=None; Some(token)
    }
    fn delay(&self, now: f64) -> Option<f64> {
        [self.repeat.as_ref().map(|(_, deadline)| *deadline),self.avoid_at,self.replan_at.map(|(deadline,_)|deadline),self.checks.iter().map(|(deadline,_)|*deadline).reduce(f64::min)].into_iter().flatten()
            .map(|deadline| (deadline-now).max(1.)).reduce(f64::min)
    }
    fn schedule_check(&mut self, now: f64, token: u64, delay: f64) {
        if !delay.is_finite() { return; }
        self.checks.retain(|(_,existing)| *existing != token);
        self.checks.push((now + delay.clamp(1.,400.),token));
    }
    fn checks_due(&mut self, now: f64) -> Vec<u64> {
        self.checks.sort_by(|a,b| a.0.total_cmp(&b.0));
        let count=self.checks.partition_point(|(deadline,_)| *deadline <= now);
        self.checks.drain(..count).map(|(_,token)|token).collect()
    }
}

fn key(id: &str, label: &str, action: Value, flex: f64, tone: &str, args: &Value, down: &str) -> Value {
    let colors = &args["colors"];
    let height = args["size"]["keyH"].as_f64().unwrap_or(48.);
    let radius = args["radius"].as_f64().unwrap_or(10.);
    let font = if matches!(id, "page" | "layout" | "space" | "return" | "symbols") { args["small"].as_f64() } else { args["font"].as_f64() }.unwrap_or(16.);
    let background = if id == down { &colors["down"] } else if tone == "accent" { &colors["accent"] } else if tone == "side" { &colors["side"] } else { &colors["key"] };
    let color = if tone == "accent" { &colors["onAccent"] } else { &colors["text"] };
    let contents = if id == "hide" {
        json!({"kind":"view","style":{"width":18,"height":12,"borderRadius":3,"border":format!("1.4px solid {}",color.as_str().unwrap_or("#fff")),"alignItems":"center","justifyContent":"center","gap":1.5},"children":[
            {"kind":"view","style":{"flexDirection":"row","gap":2},"children":[
                {"kind":"view","style":{"width":2,"height":2,"borderRadius":1,"backgroundColor":color}},
                {"kind":"view","style":{"width":2,"height":2,"borderRadius":1,"backgroundColor":color}},
                {"kind":"view","style":{"width":2,"height":2,"borderRadius":1,"backgroundColor":color}},
                {"kind":"view","style":{"width":2,"height":2,"borderRadius":1,"backgroundColor":color}}]},
            {"kind":"view","style":{"width":9,"height":2,"borderRadius":1,"backgroundColor":color}}]})
    } else {json!({"kind":"text","label":label,"style":{"fontSize":font,"color":color,"whiteSpace":"nowrap"}})};
    json!({"kind":"view", "key":id,
        "events":{"onMouseDown":["down",action],"onMouseUp":["up",id],"onMouseLeave":["leave",id],"onClick":["click",action]},
        "style":{"flex":flex,"height":height,"minWidth":0,"borderRadius":radius,"alignItems":"center","justifyContent":"center",
            "overflow":"hidden","backgroundColor":background,"boxShadow":"0 1px 1px rgba(0,0,0,0.22)"},
        "children":[contents]})
}
fn action(id: &str, data: Value, repeat: bool) -> Value { json!({"id":id,"data":data,"repeat":repeat}) }
fn render(args: &Value, down: &str) -> Value {
    let labels=&args["labels"];
    let page=args["page"].as_i64().unwrap_or(0);
    let shift=args["shift"].as_i64().unwrap_or(0);
    let rows=if page==0 { osk_model::letter_rows(labels,shift) } else { osk_model::symbol_rows(labels,page) };
    let gap=args["size"]["gap"].as_f64().unwrap_or(6.);
    let height=args["size"]["keyH"].as_f64().unwrap_or(48.);
    let names=&args["names"];
    let first_len=rows[0].as_array().map_or(0,Vec::len);
    let mut children=Vec::new();
    for (r,row) in rows.as_array().into_iter().flatten().enumerate() {
        let entries=row.as_array().map_or(&[][..],Vec::as_slice);
        let mut keys=Vec::new();
        if r==2 {
            if page==0 {
                keys.push(key("shift",if shift==2 {"⇪"} else {"⇧"},action("shift",Value::Null,false),1.45,if shift!=0 {"accent"} else {"side"},args,down));
            } else {
                keys.push(key("symbols",if page==1 {"1/2"} else {"2/2"},action("symbols",Value::Null,false),1.45,"side",args,down));
            }
        }
        for (i,k) in entries.iter().enumerate() {
            let id=format!("key:{r}:{i}");
            let text=k["name"].as_str().and_then(|name|names[name].as_str()).or_else(||k["label"].as_str()).unwrap_or("");
            keys.push(key(&id,text,action(&id,k.clone(),false),1.,"key",args,down));
        }
        if r==2 { keys.push(key("backspace","⌫",action("backspace",json!({"code":14}),true),1.45,"side",args,down)); }
        children.push(json!({"kind":"view","key":format!("row:{r}"),"style":{"flexDirection":"row","gap":gap,"height":height,
            "paddingHorizontal":if r==1 && entries.len()<first_len {(height*0.4).round()} else {0.}},"children":keys}));
    }
    let punct=osk_model::punctuation(labels);
    let mut bottom=vec![key("page",if page==0 {"?123"} else {"ABC"},action("page",Value::Null,false),1.45,"side",args,down)];
    if let Some(label)=args["layoutLabel"].as_str().filter(|s|!s.is_empty()) { bottom.push(key("layout",label,action("layout",Value::Null,false),1.,"side",args,down)); }
    for (i,id) in [(0,"comma"),(1,"dot")] {
        if i==1 { bottom.push(key("space",names["space"].as_str().unwrap_or("Space"),action("space",json!({"code":57}),true),4.6,"key",args,down)); }
        let k=punct[i].clone();let label=k["label"].as_str().unwrap_or("");
        bottom.push(key(id,label,action(id,k.clone(),false),1.,"key",args,down));
    }
    bottom.push(key("return",names["return"].as_str().unwrap_or("Return"),action("return",json!({"code":28}),false),1.7,"accent",args,down));
    bottom.push(key("hide","⌨",action("hide",Value::Null,false),1.,"side",args,down));
    children.push(json!({"kind":"view","key":"bottom","style":{"flexDirection":"row","gap":gap,"height":height},"children":bottom}));
    let mut style=json!({"flex":1,"gap":gap,"direction":"ltr"});
    if args["nativeFrame"] == true {
        let top=args["dock"]=="top";
        let border=args["colors"]["separator"].as_str().unwrap_or("#808080");
        style["padding"]=args["size"]["pad"].clone();
        style["borderTopLeftRadius"]=json!(18);style["borderTopRightRadius"]=json!(18);
        style["borderBottomLeftRadius"]=json!(if top {18} else {0});style["borderBottomRightRadius"]=json!(if top {18} else {0});
        style["backgroundColor"]=args["colors"]["panel"].clone();
        style["border"]=json!(format!("1px solid {border}"));
        style["boxShadow"]=json!("0 -6px 24px rgba(0,0,0,0.28)");
    }
    json!({"kind":"view","key":"osk-keys","style":style,"children":children})
}
impl NativeApp for Panel {
    fn capture_protected(&self)->bool { true }
    fn refresh_ms(&self)->Option<f64> { self.delay(super::host::now_ms()) }
    fn background_refresh_ms(&self)->Option<f64> { self.refresh_ms() }
    fn request(&mut self,input:&Value)->Value {
        match input["cmd"].as_str().unwrap_or("") {
            "sync" => {
                if input["args"]["nativeActions"] == true && !self.actions_ready {
                    self.last_shift=input["args"]["lastShift"].as_f64().unwrap_or(0.);
                    self.actions_ready=true;
                } else if input["args"]["nativeActions"] != true { self.actions_ready=false; }
                if input["args"]["nativeRepeat"] != true { self.repeat = None; }
                if input["args"]["nativeAvoid"] != true { self.avoid_at = None; self.avoid_tail = None; }
                if input["args"]["nativeReplan"] != true { self.replan_at = None; }
                if input["args"]["nativeChecks"] != true { self.checks.clear(); }
                let now=super::host::now_ms();
                let repeat=self.repeat_due(now);
                let mut effects=repeat.map_or_else(Vec::new,|key| {
                    if self.send_native_key(&key,now) { vec![self.tapped(now)] }
                    else { vec![json!({"kind":"osk","action":"repeat","key":key})] }
                });
                if self.avoid_due(now) { effects.push(json!({"kind":"osk","action":"avoid","pending":self.avoid_at.is_some()})); }
                if let Some(token)=self.replan_due(now) { effects.push(json!({"kind":"osk","action":"replan","token":token})); }
                effects.extend(self.checks_due(now).into_iter().map(|token|json!({"kind":"osk","action":"check","token":token})));
                if input["args"] == self.args && self.painted_down == self.down && !self.tree.is_null() && !self.state_dirty {
                    return json!({"same":true,"effects":effects});
                }
                self.args=input["args"].clone();
                self.state_dirty=false;
                self.painted_down=self.down.clone();
                self.tree=render(&self.args,&self.down);
                json!({"tree":self.tree,"effects":effects})
            }
            "replan" => {
                if self.args["nativeReplan"] == true {
                    if let Some(token)=input["key"].as_u64().filter(|n|*n>0) {
                        self.schedule_replan(super::host::now_ms(),token,input["rest"][0].as_f64().unwrap_or(REPLAN_MS));
                    }
                }
                json!({})
            }
            "check" => {
                if self.args["nativeChecks"] == true {
                    if let (Some(token),Some(delay))=(input["key"].as_u64().filter(|n|*n>0),input["rest"][0].as_f64()) {
                        self.schedule_check(super::host::now_ms(),token,delay);
                    }
                }
                json!({})
            }
            "down" => {
                self.press(&input["key"],super::host::now_ms());
                if self.args["nativeRepeat"] != true { self.repeat = None; }
                let sent=input["key"]["repeat"]==true && self.send_native_key(&input["key"],super::host::now_ms());
                let mut effects=vec![json!({"kind":"osk","action":"down","key":input["key"],"sentNative":sent})];
                if sent { effects.push(self.tapped(super::host::now_ms())); }
                json!({"effects":effects})
            }
            "up" | "leave" => {
                let id=input["key"].as_str().unwrap_or("");
                self.release(id);
                if input["cmd"]=="leave" && self.armed==id {self.armed.clear();}
                json!({"effects":[{"kind":"osk","action":input["cmd"],"key":input["key"]}]})
            }
            "click" => {
                let id=input["key"]["id"].as_str().unwrap_or("");
                let activated=!id.is_empty() && self.armed==id && input["key"]["repeat"]!=true;
                let sent=activated && self.send_native_key(&input["key"],super::host::now_ms());
                let state=if activated { self.control(id,super::host::now_ms()) } else { None };
                self.armed.clear();
                let mut effects=Vec::new();
                if let Some(state)=&state { effects.push(json!({"kind":"osk","action":"state","state":state})); }
                effects.push(json!({"kind":"osk","action":"click","key":input["key"],"sentNative":sent,"handledNative":state.is_some()}));
                if sent { effects.push(self.tapped(super::host::now_ms())); }
                json!({"effects":effects})
            },
            _ => json!({}),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn controls_and_native_taps_reduce_keyboard_state_without_losing_armed_checks() {
        let mut panel=Panel::default();
        panel.args=json!({"nativeActions":true,"shift":0,"page":0});
        assert_eq!(panel.control("shift",500.).unwrap(),json!({"shift":1,"page":0,"lastShift":500.}));
        assert!(panel.state_dirty);
        assert_eq!(panel.tapped(550.)["state"]["shift"],0);
        assert_eq!(panel.control("shift",800.).unwrap()["shift"],2);
        assert_eq!(panel.tapped(810.)["state"]["shift"],2);
        assert_eq!(panel.control("page",820.).unwrap(),json!({"shift":0,"page":1,"lastShift":800.}));
        assert_eq!(panel.control("symbols",830.).unwrap()["page"],2);
        assert_eq!(panel.control("page",840.).unwrap()["page"],0);
        assert!(panel.control("hide",850.).is_none());
        panel.args["nativeActions"]=json!(false);
        assert!(panel.control("shift",900.).is_none());
        assert!(panel.tapped(900.)["state"].is_null());
        panel.args["nativeActions"]=json!(true);
        let key=action("shift",Value::Null,false);
        let unarmed=panel.request(&json!({"cmd":"click","key":key}));
        assert_eq!(unarmed["effects"][0]["handledNative"],false);
        panel.request(&json!({"cmd":"down","key":key}));
        let armed=panel.request(&json!({"cmd":"click","key":key}));
        assert_eq!(armed["effects"][0]["action"],"state");
        assert_eq!(armed["effects"][1]["handledNative"],true);
        assert_eq!(panel.request(&json!({"cmd":"click","key":key}))["effects"][0]["handledNative"],false);
    }
    #[test]
    fn independent_checks_share_wakeups_without_losing_order() {
        let mut panel=Panel::default();
        panel.schedule_check(100.,1,400.);
        panel.schedule_check(110.,2,40.);
        panel.schedule_check(110.,3,40.);
        panel.schedule_replan(110.,4,80.);
        assert_eq!(panel.delay(110.),Some(40.));
        assert_eq!(panel.checks_due(149.),Vec::<u64>::new());
        assert_eq!(panel.checks_due(150.),vec![2,3]);
        assert_eq!(panel.delay(150.),Some(40.));
        assert_eq!(panel.replan_due(190.),Some(4));
        assert_eq!(panel.delay(190.),Some(310.));
        panel.schedule_check(200.,1,100.); // a transferred token replaces its earlier deadline
        assert_eq!(panel.checks_due(300.),vec![1]);
        assert_eq!(panel.delay(300.),None);
        panel.schedule_check(300.,5,f64::NAN);
        assert!(panel.checks.is_empty());
    }
    #[test]
    fn commit_replanning_coalesces_and_keeps_other_deadlines() {
        let mut panel=Panel::default();
        panel.schedule_replan(100.,1,80.);panel.schedule_replan(150.,2,80.);
        assert_eq!(panel.delay(150.),Some(30.));
        panel.schedule_avoid(150.);
        assert_eq!(panel.delay(150.),Some(30.));
        assert_eq!(panel.replan_due(179.),None);
        assert_eq!(panel.replan_due(180.),Some(2));
        assert_eq!(panel.replan_due(180.),None);
        assert_eq!(panel.delay(180.),Some(30.));
        panel.schedule_replan(181.,3,80.);
        assert!(panel.avoid_due(210.));
        assert_eq!(panel.delay(210.),Some(51.));
        assert_eq!(panel.replan_due(261.),Some(3));
        assert_eq!(panel.delay(261.),None);
    }
    #[test]
    fn native_frame_uses_the_same_panel_geometry_and_dock_corners() {
        let labels=osk_model::request(&json!({"cmd":"fallbackLabels"})).unwrap();
        let mut args=json!({"labels":labels,"page":0,"size":{"keyH":50,"gap":6,"pad":8},"nativeFrame":true,"dock":"top",
            "colors":{"panel":"#123456","separator":"#abcdef"},"names":{}});
        let top=render(&args,"");
        assert_eq!(top["style"]["padding"],8);
        assert_eq!(top["style"]["backgroundColor"],"#123456");
        assert_eq!(top["style"]["border"],"1px solid #abcdef");
        assert_eq!(top["style"]["borderBottomLeftRadius"],18);
        args["dock"]=json!("bottom");
        assert_eq!(render(&args,"")["style"]["borderBottomLeftRadius"],0);
        args["nativeFrame"]=json!(false);
        assert!(render(&args,"")["style"].get("border").is_none());
    }
    #[test]
    fn caret_check_is_coalesced_without_delaying_repeat_or_starving_input() {
        let mut panel=Panel::default();
        panel.schedule_avoid(100.);
        panel.schedule_avoid(140.);
        assert_eq!(panel.delay(140.),Some(20.));
        assert!(!panel.avoid_due(159.));
        assert!(panel.avoid_due(160.));
        assert!(!panel.avoid_due(160.));
        assert_eq!(panel.delay(160.),Some(40.));
        assert!(panel.avoid_due(200.),"the last tap gets its own settled check");
        panel.press(&action("space",json!({"code":57}),true),200.);
        panel.schedule_avoid(200.);
        assert_eq!(panel.delay(200.),Some(60.));
        assert!(panel.avoid_due(260.));
        assert_eq!(panel.delay(260.),Some(360.));
        assert!(panel.repeat_due(620.).is_some());
        assert_eq!(panel.delay(620.),Some(70.));
    }
    #[test]
    fn native_taps_accept_only_allowed_codes_levels_and_dead_key_followups() {
        assert_eq!(Panel::native_key(&action("key:0:0",json!({"code":27,"level":2,"after":57}),false)),Some((27,2,Some(57))));
        for data in [json!({"code":125}),json!({"code":30,"level":4}),json!({"code":30,"after":125}),json!({"code":2147483648_i64})] {
            assert_eq!(Panel::native_key(&action("key:0:0",data,false)),None);
        }
        assert_eq!(Panel::native_key(&action("shift",json!({"code":30}),false)),None);
        assert_eq!(Panel::native_key(&action("space",json!({"code":30}),true)),None);
    }
    #[test]
    fn repeat_deadlines_are_bounded_and_cancelled_on_release_or_departure() {
        let mut panel=Panel::default();
        let space=action("space",json!({"code":999}),true);
        panel.press(&space,100.);
        assert_eq!(panel.delay(100.),Some(420.));
        assert_eq!(panel.repeat_due(519.),None);
        assert_eq!(panel.repeat_due(520.).unwrap()["data"]["code"],57);
        assert_eq!(panel.delay(520.),Some(70.));
        assert!(panel.repeat_due(1000.).is_some());
        assert!(panel.repeat_due(1000.).is_none(),"no catch-up burst");
        panel.release("other");
        assert!(panel.delay(1000.).is_some(),"another key cannot cancel the hold");
        panel.release("space");
        assert_eq!(panel.delay(1000.),None);
        panel.press(&action("backspace",Value::Null,true),2000.);
        assert_eq!(panel.repeat_due(2420.).unwrap()["data"]["code"],14);
        panel.press(&action("shift",Value::Null,true),3000.);
        assert_eq!(panel.delay(3000.),None,"ordinary keys cannot arm repeat");
    }
    #[test]
    fn native_rows_follow_layout_pages_and_are_capture_protected() {
        let labels=osk_model::request(&json!({"cmd":"fallbackLabels"})).unwrap();
        let args=json!({"labels":labels,"page":0,"shift":0,"size":{"keyH":50,"gap":6},"font":20,"small":14,
            "radius":10,"colors":{"key":"#111","side":"#222","down":"#333","accent":"#44f","text":"#eee","onAccent":"#fff"},
            "names":{"space":"Space","return":"Return","tab":"Tab","esc":"Esc"}});
        let mut panel=Panel::default();
        assert!(panel.capture_protected());
        let tree=panel.request(&json!({"cmd":"sync","args":args}))["tree"].clone();
        assert_eq!(tree["children"].as_array().unwrap().len(),4);
        assert_eq!(tree["children"][0]["children"][0]["children"][0]["label"],"q");
        let shifted=render(&json!({"labels":labels,"page":0,"shift":2,"size":{"keyH":50},"colors":{},"names":{}}),"");
        assert_eq!(shifted["children"][0]["children"][0]["children"][0]["label"],"Q");
        let symbols=render(&json!({"labels":labels,"page":2,"shift":0,"size":{"keyH":50},"colors":{},"names":{"tab":"Tab"}}),"");
        assert_eq!(symbols["children"][2]["children"][1]["children"][0]["label"],"Tab");
        assert_eq!(panel.request(&json!({"cmd":"down","key":{"id":"space","data":{"code":57},"repeat":true}}))["effects"][0]["action"],"down");
        assert_eq!(panel.down,"space");
        panel.request(&json!({"cmd":"leave","key":"space"}));
        assert_eq!(panel.down,"");
    }
}
