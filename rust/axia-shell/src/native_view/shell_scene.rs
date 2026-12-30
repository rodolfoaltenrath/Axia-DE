//! Session-owned shell mounts. React supplies the root identity once; native
//! services create their own hosts, actions and lifetimes below shared layers.
use super::{Host, switcher::Switcher};
use crate::{runtime::native as scene, winmodel::{Session, WeakSession, SwitcherOpening}};
use axia_state::{Reader, Subscription};
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};
#[path = "shell_swipe.rs"]
mod swipe;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Node(pub(super) i32, u64);
impl Node {
    pub(super) fn bind(id: i32) -> Option<Self> { scene::generation(id).map(|generation| Self(id,generation)) }
    pub(super) fn live(self) -> bool { scene::generation(self.0) == Some(self.1) }
}

#[cfg(test)]
#[path = "shell_scene_tests.rs"]
mod tests;
pub(super) struct Mount { pub(super) nonce: u64, pub(super) handle: u32, pub(super) node: Node }
impl Drop for Mount {
    fn drop(&mut self) {
        if super::VIEWS.try_with(|_|()).is_ok() { super::axia_view_unmount(self.handle); }
        if scene::alive() && self.node.live() { scene::destroy(self.node.0); }
    }
}
/// The panels that hang from the menu bar. Only one is open at a time.
#[derive(Clone,Copy,PartialEq)]
enum Panel { Control, Network, Tray, Emoji }
impl Panel {
    fn name(self) -> &'static str { match self { Panel::Control => "control", Panel::Network => "network", Panel::Tray => "tray", Panel::Emoji => "emoji" } }
    /// The panel with a field to type into takes the keyboard from the application underneath.
    fn types(self) -> bool { matches!(self, Panel::Network | Panel::Emoji) }
}
/// The open bar panel: its mount, whether it is still open (the view clears it) and the display
/// rectangle it was opened on (it closes when that display goes away).
struct Control { which: Panel, mount: Mount, open: std::rc::Rc<std::cell::Cell<bool>>, area: [f64; 4] }
pub(crate) struct Service {
    owner: WeakSession,
    root: Option<Node>,
    layers: BTreeMap<i32, Node>,
    opening: Reader<Option<SwitcherOpening>>,
    changes: Subscription,
    mounted: Option<Mount>,
    hud: Option<Mount>,
    identify: Option<(Mount, std::rc::Rc<std::cell::Cell<bool>>)>,
    display_confirm: Option<Mount>,
    control: Option<Control>,
    playing: super::control_center_live::Playing,
    powerbox: Option<Mount>,
    print: Option<Mount>,
    print_sdk_result: bool,
    print_nonce: u64,
    print_keys: std::collections::BTreeSet<i32>,
    displays: Reader<Vec<Value>>,
    display_changes: Subscription,
    print_display_changes: Subscription,
    display_keys: std::collections::BTreeSet<i32>,
    power: super::shell_power::Service,
    swipe: swipe::Swipe,
    pending: VecDeque<(u64, Value)>,
    input: super::shell_input::Input,
    snap_facts: Option<crate::winmodel::Facts>,
    snap_facts_value: Value,
    native_assist: bool,
    native_overview: bool,
    gesture_overview: bool,
    backdrop_anchor: Option<(Node,u64)>,
    backdrop_generation: u64,
    backdrop: Option<Mount>,
    backdrop_source: Reader<Option<Value>>,
    backdrop_changes: Subscription,
    overview_registration: Option<u64>,
    overview_generation: u64,
    overview_mount: Option<Mount>,
    commands: crate::forcequit::App,
}
impl Service {
    pub(crate) fn new(owner: &Session) -> Self {
        let opening = owner.switcher_reader();
        let changes = opening.subscribe();
        let home = super::resource_roots().1.unwrap_or_default();
        let displays = super::services::displays::reader();
        let display_changes = displays.subscribe();
        let print_display_changes = displays.subscribe();
        let backdrop_source = owner.desktop_service().borrow().chrome_reader();
        let backdrop_changes = backdrop_source.subscribe();
        Self { owner: owner.downgrade(), root: None, layers: BTreeMap::new(),
            opening, changes, mounted: None, hud: None, identify: None, display_confirm:None, control:None, playing:Default::default(), powerbox:None, print:None, print_sdk_result:false, print_nonce:0, print_keys:Default::default(), displays, display_changes, print_display_changes, display_keys:Default::default(), power:Default::default(), swipe: Default::default(), pending: VecDeque::new(), input: super::shell_input::Input::new(&home),
            snap_facts: None, snap_facts_value: Value::Null, native_assist: false, native_overview: false, gesture_overview: false,
            backdrop_anchor: None, backdrop_generation: 0, backdrop: None, backdrop_source, backdrop_changes,
            overview_registration: None, overview_generation: 0, overview_mount: None,
            commands: crate::forcequit::App::with_window_metadata(std::rc::Rc::new(crate::winmodel::WindowReader(owner.reader())),owner.catalog_store()) }
    }
    pub(crate) fn set_gesture_overview(&mut self, enabled: bool) { self.gesture_overview = enabled; }
    pub(crate) fn native_assist(&self) -> bool { self.native_assist }
    pub(crate) fn set_snap_facts(&mut self, facts: &Value, native_assist: bool, native_overview: bool) -> bool {
        self.native_overview = native_overview;
        if !facts["displays"].as_array().is_some_and(|v| !v.is_empty() && v.len() <= 16)
            || !facts["apps"].as_object().is_some_and(|v| v.len() <= 4096) {
            self.snap_facts = None;
            self.snap_facts_value = Value::Null;
            self.native_assist = false;
            return false;
        }
        self.snap_facts = Some(crate::winmodel::Facts::from_value(facts));
        self.snap_facts_value = facts.clone();
        self.native_assist = native_assist && facts["snap"] == true;
        true
    }
    fn root_live(&self) -> bool {
        self.root.is_some_and(|root| scene::root() == Some((root.0,root.1)))
    }
    pub(crate) fn bind_root(&mut self, owner: &mut Session, id: i32) -> bool {
        let Some((root,generation)) = scene::root().filter(|(root,_)| *root == id) else { return false; };
        let next = Node(root,generation);
        if self.root == Some(next) { return true; }
        self.finish_print(owner,Value::Null);
        self.clear_powerbox(owner);
        if self.root.is_some() { self.cancel(owner); self.power.reset_root(owner); }
        self.hud = None;
        self.backdrop = None;
        self.backdrop_anchor = None;
        self.overview_registration = None;
        self.overview_mount = None;
        self.identify = None;
        self.display_confirm = None;
        self.close_control(owner);
        self.display_keys.clear();
        self.swipe.reset();
        self.layers.clear();
        self.root = Some(next);
        crate::launcher::powerbox::native_mount((root,generation));
        if self.power.opened() { owner.queue_service_effects(vec![json!({"kind":"shellKeyboard"})]); }
        self.ensure_hud(owner);
        true
    }
    fn ensure_hud(&mut self, owner: &Session) {
        if !self.root_live() { return; }
        if self.hud.as_ref().is_some_and(|mount|mount.node.live() && super::with(|registry|registry.hosts.contains_key(&mount.handle))) { return; }
        self.hud = None;
        let Some(layer) = self.layer(80) else { return; };
        let id = scene::create(scene::VIEW);
        let Some(node) = Node::bind(id) else { scene::destroy(id); return; };
        use scene::Prop::{Num,Str};
        let props = [("position",Str("absolute".into())),("left",Num(0.)),("top",Num(0.)),
            ("width",Num(0.)),("height",Num(0.)),("pointerEvents",Str("box-none".into()))];
        scene::set_style(id,&props.iter().map(|(key,value)|(*key,Some(value))).collect::<Vec<_>>());
        if !scene::insert(layer,id,0) { scene::destroy(id); return; }
        let (assets,home) = super::resource_roots();
        let mut host = Host::new(id,Box::new(super::desktop_hud::DesktopHud::with_displays(owner.reader(),super::services::displays::reader())),&assets,home.as_deref());
        host.bind_locale(home.as_deref().unwrap_or(""),&assets);
        host.facts(json!({}));
        let handle = super::register_host(host,Some(self.owner.clone()));
        self.hud = Some(Mount { nonce:0,handle,node });
    }
    /// Bind the theme's insertion point, preserving sibling order and rejecting stale unbinds.
    pub(crate) fn backdrop_bind(&mut self, id: i32) -> Option<u64> {
        if !self.root_live() { return None; }
        let node = Node::bind(id)?;
        if !self.backdrop_anchor_live(node) { return None; }
        self.backdrop = None;
        self.backdrop_generation = (self.backdrop_generation % 9_007_199_254_740_991) + 1;
        let token = self.backdrop_generation;
        self.backdrop_anchor = Some((node,token));
        Some(token)
    }
    fn backdrop_anchor_live(&self, node: Node) -> bool {
        if !self.root_live() || !node.live() { return false; }
        let root = self.root.unwrap().0;
        if node.0 == root { return false; }
        let mut at = node.0;
        while at != root && at != 0 { at = scene::parent(at); }
        at == root
    }
    pub(crate) fn backdrop_unbind(&mut self, token: u64) -> bool {
        if !self.backdrop_anchor.is_some_and(|(_,current)|current==token) { return false; }
        self.backdrop = None;
        self.backdrop_anchor = None;
        true
    }
    pub(crate) fn backdrop_status(&self) -> Value {
        let mount = self.backdrop.as_ref().filter(|mount|mount.node.live());
        json!({"bound":self.backdrop_anchor.is_some_and(|(node,_)|self.backdrop_anchor_live(node)),
            "handle":mount.map_or(0,|mount|mount.handle),"node":mount.map_or(0,|mount|mount.node.0)})
    }
    fn sync_backdrop(&mut self, owner: &Session) {
        self.backdrop_changes.take();
        let Some((anchor,token)) = self.backdrop_anchor.filter(|(node,_)|self.backdrop_anchor_live(*node)) else {
            self.backdrop = None; self.backdrop_anchor = None; return;
        };
        let active = self.backdrop_source.read().is_some();
        if self.backdrop.as_ref().is_some_and(|mount| !active || mount.nonce != token || !mount.node.live()
            || !super::with(|registry|registry.hosts.contains_key(&mount.handle))) { self.backdrop = None; }
        if active && self.backdrop.is_none() {
            let id = scene::create(scene::VIEW);
            let Some(node) = Node::bind(id) else { scene::destroy(id); return; };
            use scene::Prop::{Num,Str};
            let props = [("position",Str("absolute".into())),("left",Num(0.)),("top",Num(0.)),
                ("width",Str("100%".into())),("height",Str("100%".into())),("pointerEvents",Str("box-none".into()))];
            scene::set_style(id,&props.iter().map(|(key,value)|(*key,Some(value))).collect::<Vec<_>>());
            if !scene::insert(anchor.0,id,0) { scene::destroy(id); return; }
            let (assets,home) = super::resource_roots();
            let mut host = Host::new(id,Box::new(super::overview_backdrop::Backdrop::new(owner)),&assets,home.as_deref());
            host.bind_locale(home.as_deref().unwrap_or(""),&assets);
            host.facts(json!({"focused":true}));
            let handle = super::register_host(host,Some(self.owner.clone()));
            self.backdrop = Some(Mount {nonce:token,handle,node});
        }
        if let Some(mount) = &self.backdrop { super::with_host(mount.handle,|host|host.tick(super::now_ms())); }
    }
    pub(crate) fn overview_register(&mut self) -> Option<u64> {
        if !self.root_live() { return None; }
        self.overview_mount = None;
        self.overview_generation = (self.overview_generation % 9_007_199_254_740_991) + 1;
        let token = self.overview_generation;
        self.overview_registration = Some(token);
        Some(token)
    }
    pub(crate) fn overview_unregister(&mut self, token: u64) -> bool {
        if self.overview_registration != Some(token) { return false; }
        self.overview_mount = None;
        self.overview_registration = None;
        true
    }
    fn overview_wanted(&self) -> bool {
        self.overview_registration.is_some() && self.backdrop_source.read().as_ref().is_some_and(super::overview::resident_ready)
    }
    pub(crate) fn overview_status(&self) -> Value {
        let mount = self.overview_mount.as_ref().filter(|mount|mount.node.live());
        json!({"registered":self.root_live() && self.overview_registration.is_some(),
            "handle":mount.map_or(0,|mount|mount.handle),"node":mount.map_or(0,|mount|mount.node.0)})
    }
    fn sync_overview(&mut self, owner: &Session) {
        let wanted = self.overview_wanted();
        if self.overview_mount.as_ref().is_some_and(|mount| !wanted || Some(mount.nonce)!=self.overview_registration
            || !mount.node.live() || !super::with(|registry|registry.hosts.contains_key(&mount.handle))) { self.overview_mount = None; }
        if wanted && self.overview_mount.is_none() {
            let Some(layer) = self.layer(40) else { return; };
            let id = scene::create(scene::VIEW);
            let Some(node) = Node::bind(id) else { scene::destroy(id); return; };
            use scene::Prop::{Num,Str};
            let props = [("position",Str("absolute".into())),("left",Num(0.)),("top",Num(0.)),
                ("width",Str("100%".into())),("height",Str("100%".into())),("pointerEvents",Str("box-none".into()))];
            scene::set_style(id,&props.iter().map(|(key,value)|(*key,Some(value))).collect::<Vec<_>>());
            if !scene::insert(layer,id,0) { scene::destroy(id); return; }
            let (assets,home) = super::resource_roots();
            let mut host = Host::new(id,Box::new(super::overview::Overview::with_session(owner.clone())),&assets,home.as_deref());
            host.bind_locale(home.as_deref().unwrap_or(""),&assets);
            host.facts(json!({"focused":true,"args":{"nativeModel":true,"nativeWallpaper":true}}));
            let handle = super::register_host(host,Some(self.owner.clone()));
            self.overview_mount = Some(Mount {nonce:self.overview_registration.unwrap(),handle,node});
        }
        if let Some(mount) = &self.overview_mount { super::with_host(mount.handle,|host|host.tick(super::now_ms())); }
    }
    pub(crate) fn power_opened(&self) -> bool { self.root_live() && self.power.opened() }
    pub(crate) fn powerbox_opened(&self) -> bool { self.root_live() && crate::launcher::powerbox::native_key().is_some() }
    pub(crate) fn print_opened(&self) -> bool { self.root_live() && self.print.as_ref().is_some_and(|mount|mount.node.live()) }
    pub(crate) fn print_status(&self) -> Value {
        let mount=self.print.as_ref().filter(|mount|self.root_live() && mount.node.live());
        json!({"open":mount.is_some(),"handle":mount.map_or(0,|m|m.handle),"node":mount.map_or(0,|m|m.node.0),"key":mount.map(|m|m.nonce)})
    }
    fn finish_print(&mut self,owner:&Session,result:Value) {
        if let Some(mount)=self.print.take() {
            let mut effects=Vec::new();
            if self.print_sdk_result {effects.push(json!({"kind":"shellPrintResult","key":mount.nonce,"result":result}));}
            self.print_sdk_result=false;effects.push(json!({"kind":"shellKeyboard"}));owner.queue_service_effects(effects);
        }
    }
    pub(crate) fn print_open(&mut self,owner:&Session,source:&Value,sdk_result:bool)->Value {
        if !self.root_live() {return json!({"supported":false});}
        if self.print.is_some() {return json!({"supported":true,"busy":true});}
        let title=source["title"].as_str().unwrap_or("");
        let (path,prepare)=if let Some(text)=source["text"].as_str() {
            ("",json!({"kind":"text","text":text,"title":title,"mono":source["mono"]==true}))
        } else if let Some(image)=source["image"].as_str().filter(|s|!s.is_empty()) {
            ("",json!({"kind":"image","path":image}))
        } else if let Some(sid)=source["sid"].as_i64().filter(|sid|*sid>0 && *sid<=i32::MAX as i64) {
            ("",json!({"kind":"document","sid":sid}))
        } else if let Some(path)=source["path"].as_str().filter(|s|!s.is_empty()) {
            (path,Value::Null)
        } else {return json!({"supported":false});};
        let Some(layer)=self.layer(60) else {return json!({"supported":false});};
        let id=scene::create(scene::VIEW);
        let Some(node)=Node::bind(id) else {scene::destroy(id);return json!({"supported":false});};
        Self::place_powerbox(id,&self.displays.read());
        self.print_display_changes.take();
        if !scene::insert(layer,id,0) {scene::destroy(id);return json!({"supported":false});}
        let (assets,home)=super::resource_roots();
        let mut host=Host::new(id,Box::new(super::print_dialog::Dialog::default()),&assets,home.as_deref());
        host.bind_session_clipboard();host.bind_locale(home.as_deref().unwrap_or(""),&assets);
        let is_path=!path.is_empty();
        host.facts(json!({"focused":true,"args":{"nativeLabels":true,"sourceTitle":title,"residentDocument":true,
            "residentOptions":true,"residentFeedback":true,"nativeDefaults":true,"nativeDefaultName":true,"nativeCompletion":true,
            "options":{"owned":true,"nativePrinters":true,"nativeSubmit":true,"nativeSave":true,
                "nativeOpenPath":is_path,"nativePrepare":!is_path,"prepareSource":prepare,"sourcePath":path,"title":title},
            "preview":{"nativeRender":true,"nativeNavigation":true}}}));
        // This scene drains completion itself; an owned host would forward its
        // effects directly to the compatibility bridge before the scene sees them.
        let handle=super::register_host(host,None);
        self.print_nonce=self.print_nonce%9_007_199_254_740_991+1;
        let key=self.print_nonce;self.print=Some(Mount {nonce:key,handle,node});self.print_sdk_result=sdk_result;
        owner.queue_service_effects(vec![json!({"kind":"shellKeyboard"})]);
        json!({"supported":true,"opened":true,"key":key})
    }
    fn sync_print(&mut self,owner:&Session) {
        let Some(mount)=self.print.as_ref() else {return;};
        if !mount.node.live() || !super::with(|registry|registry.hosts.contains_key(&mount.handle)) {self.finish_print(owner,Value::Null);return;}
        if self.print_display_changes.take().is_some() {Self::place_powerbox(mount.node.0,&self.displays.read());}
        let handle=mount.handle;
        let events=super::with_host(handle,|host|{host.tick(super::now_ms());host.take()});
        if let Some(Some(Value::Array(events)))=events {
            for event in events {
                if event["kind"]=="printComplete" {self.finish_print(owner,event["result"].clone());break;}
            }
        }
    }
    pub(crate) fn powerbox_status(&self) -> Value {
        let mount = self.powerbox.as_ref().filter(|mount| self.root_live() && mount.node.live());
        json!({"handle":mount.map_or(0,|mount|mount.handle),"node":mount.map_or(0,|mount|mount.node.0),"key":mount.map(|mount|mount.nonce)})
    }
    fn clear_powerbox(&mut self, owner: &Session) {
        if let Some(mount) = self.powerbox.take() {
            owner.queue_service_effects(vec![json!({"kind":"nativeFilesUnmount","handle":mount.handle}),json!({"kind":"shellKeyboard"})]);
        }
    }
    fn sync_powerbox(&mut self, owner: &Session) {
        let key = crate::launcher::powerbox::native_key();
        if self.powerbox.as_ref().is_some_and(|mount|Some(mount.nonce)!=key || !mount.node.live() || !super::with(|registry|registry.hosts.contains_key(&mount.handle))) {
            self.clear_powerbox(owner);
        }
        let Some(key) = key else { self.display_changes.take(); return; };
        if let Some(mount) = &self.powerbox {
            if self.display_changes.take().is_some() { Self::place_powerbox(mount.node.0,&self.displays.read()); }
            return;
        }
        let item = crate::launcher::powerbox::native_head();
        if item["key"].as_u64() != Some(key) { return; }
        let cancel = || { crate::launcher::powerbox::answer(key,&json!({"kind":"cancel"})); };
        let (Some(layer),Some(popover),Some(modal),Some(tooltip)) = (self.layer(100),self.layer(50),self.layer(60),self.layer(80)) else { cancel(); return; };
        let id = scene::create(scene::VIEW);
        let Some(node) = Node::bind(id) else { scene::destroy(id); cancel(); return; };
        Self::place_powerbox(id,&self.displays.read());
        self.display_changes.take();
        if !scene::insert(layer,id,0) { scene::destroy(id); cancel(); return; }
        let (assets,home) = super::resource_roots();
        let files = super::files_effects::FilesEffects::new(Box::new(crate::files::FilesView::default())).with_session(owner);
        let dialog = super::modal_files::ModalFiles::new(Box::new(files)).with_powerbox(key);
        let mut host = Host::new(id,Box::new(dialog),&assets,home.as_deref());
        host.bind_session_clipboard();
        host.bind_locale(home.as_deref().unwrap_or(""),&assets);
        let mut dialog = item["native"].clone();
        dialog["nativeFrame"] = json!(true);
        dialog["powerboxKey"] = json!(key);
        host.facts(json!({"focused":true,"keyboard":true,"args":{"mode":dialog["mode"],"dialog":dialog},"layers":{"popover":popover,"modal":modal,"tooltip":tooltip}}));
        let handle = super::register_host(host,None);
        self.powerbox = Some(Mount {nonce:key,handle,node});
        owner.queue_service_effects(vec![json!({"kind":"nativeFilesMount","handle":handle,"node":id}),json!({"kind":"shellKeyboard"})]);
    }
    fn place_powerbox(id: i32, displays: &[Value]) {
        use scene::Prop::{Num,Str};
        let main = displays.iter().find(|display|display["main"] == true).or_else(||displays.first());
        let number = |key|main.and_then(|display|display[key].as_f64());
        let props = [("position",Str("absolute".into())),("left",Num(number("x").unwrap_or(0.))),
            ("top",Num(number("y").unwrap_or(0.))),
            ("width",number("w").map_or_else(||Str("100%".into()),Num)),
            ("height",number("h").map_or_else(||Str("100%".into()),Num))];
        scene::set_style(id,&props.iter().map(|(key,value)|(*key,Some(value))).collect::<Vec<_>>());
    }
    pub(crate) fn power_allows(&self, effect: &Value) -> bool {
        self.generation().is_some_and(|generation| effect["scene"].as_u64()==Some(generation))
            && effect["nonce"].as_u64().is_some_and(|nonce|self.power.allows(nonce))
    }
    pub(crate) fn power_command(&mut self, owner: &mut Session, input: &Value) -> Value {
        match input["action"].as_str() {
            Some("status") => self.power.status(),
            Some("ask") => {
                let Some(action) = input["power"].as_str().filter(|action|matches!(*action,"reboot"|"poweroff")) else { return json!({"error":"app.invalidRequest"}); };
                if !self.root_live() { return json!({"opened":false}); }
                let opened = self.power.ask(owner,action);
                if opened { self.cancel(owner); }
                json!({"opened":opened})
            },
            Some("claim") => {
                let Some(nonce) = input["nonce"].as_u64() else { return json!({"error":"app.invalidRequest"}); };
                if !self.root_live() { return json!({"allowed":false}); }
                let reply = self.power.claim(nonce);
                if reply["allowed"] == true { self.power.checkpoint(nonce,owner.power_checkpoint()); }
                reply
            },
            Some("result") => {
                let (Some(nonce),Some(ok)) = (input["nonce"].as_u64(),input["ok"].as_bool()) else { return json!({"error":"app.invalidRequest"}); };
                let reply = self.power.result(nonce,ok,input["why"].as_str().unwrap_or("unavailable"));
                if reply["resume"] == true && self.power.take_checkpoint(nonce) { owner.power_resume(); }
                reply
            },
            _ => json!({"error":"app.invalidRequest"}),
        }
    }
    /// The commands of the menu bar's panels: `open` (with the display rectangle, the bar height and,
    /// for the network panel, the right edge of its icon), `close`, `status` and `playing` (what the
    /// playing app published for the Control Center; null withdraws it).
    pub(crate) fn control_command(&mut self, owner: &mut Session, input: &Value) -> Value {
        match input["action"].as_str() {
            Some("status") => {
                let mount = self.control.as_ref().filter(|_| self.control_open()).map(|control| &control.mount);
                json!({"open":mount.is_some(),"handle":mount.map_or(0,|mount|mount.handle),"node":mount.map_or(0,|mount|mount.node.0)})
            },
            Some("playing") => {
                *self.playing.borrow_mut() = if input["info"].is_object() { input["info"].clone() } else { Value::Null };
                json!({})
            },
            Some("close") => { self.close_control(owner); json!({"open":false}) },
            Some("open") => {
                let rect = ["x","y","w","h"].map(|key| input["area"][key].as_f64().filter(|n| n.is_finite()));
                let top = input["top"].as_f64().filter(|n| n.is_finite() && (0. ..=200.).contains(n));
                let (Some(top), [Some(x),Some(y),Some(w),Some(h)]) = (top, rect) else { return json!({"error":"app.invalidRequest"}); };
                if w < 1. || h <= top { return json!({"error":"app.invalidRequest"}); }
                let which = match input["panel"].as_str() { Some("network") => Panel::Network, Some("tray") => Panel::Tray, Some("emoji") => Panel::Emoji, _ => Panel::Control };
                let caret = ['x','y','h'].map(|key| input["caret"][key.to_string()].as_f64().filter(|n| n.is_finite()));
                let caret = if let [Some(x),Some(y),Some(h)] = caret { Some([x,y,h]) } else { None };
                let anchor = input["anchor"].as_f64().filter(|n| n.is_finite()).unwrap_or(x + w);
                json!({"open":self.open_control(owner,which,[x,y,w,h],top,anchor - x,caret)})
            },
            _ => json!({"error":"app.invalidRequest"}),
        }
    }
    fn control_open(&self) -> bool {
        self.root_live() && self.control.as_ref().is_some_and(|control| control.open.get() && control.mount.node.live())
    }
    pub(crate) fn panel_keyboard(&self) -> bool {
        self.control_open() && self.control.as_ref().is_some_and(|control| control.which.types())
    }
    fn open_control(&mut self, owner: &mut Session, which: Panel, area: [f64; 4], top: f64, anchor: f64, caret: Option<[f64; 3]>) -> bool {
        if !self.root_live() { return false; }
        self.close_control(owner);
        let Some(layer) = self.layer(50) else { return false; };
        let id = scene::create(scene::VIEW);
        let Some(node) = Node::bind(id) else { scene::destroy(id); return false; };
        use scene::Prop::{Num,Str};
        // below the bar: a click on the part of the display it leaves free closes the panel
        let props = [("position",Str("absolute".into())),("left",Num(area[0])),("top",Num(area[1] + top)),
            ("width",Num(area[2])),("height",Num(area[3] - top))];
        scene::set_style(id,&props.iter().map(|(key,value)|(*key,Some(value))).collect::<Vec<_>>());
        if !scene::insert(layer,id,0) { scene::destroy(id); return false; }
        let (assets,home) = super::resource_roots();
        let open = std::rc::Rc::new(std::cell::Cell::new(true));
        let mut host = match which {
            Panel::Control => {
                let sources = super::control_center_live::Live::new(home.as_deref().unwrap_or(""),self.playing.clone(),owner.downgrade());
                Host::new(id,Box::new(super::control_center::View::new(Box::new(sources),area[2],area[3] - top,open.clone())),&assets,home.as_deref())
            },
            Panel::Tray => {
                let view = super::tray_panel::View::new(Box::new(super::tray_panel::Live),area[2],anchor,(area[0],area[1] + top),open.clone());
                Host::new(id,Box::new(view),&assets,home.as_deref())
            },
            Panel::Emoji => {
                let live = super::emoji_panel::Live::new(owner.downgrade(),home.as_deref().unwrap_or(""));
                let caret = caret.map(|[x,y,h]| [x - area[0], y - area[1] - top, h]);
                Host::new(id,Box::new(super::emoji_panel::View::new(Box::new(live),(area[2],area[3] - top),caret,open.clone())),&assets,home.as_deref())
            },
            Panel::Network => {
                let live = super::network_panel::Live::new(owner.downgrade());
                Host::new(id,Box::new(super::network_panel::View::new(Box::new(live),area[2],anchor,area[3] - top,open.clone())),&assets,home.as_deref())
            },
        };
        host.bind_locale(home.as_deref().unwrap_or(""),&assets);
        // the tray has menus and names that show beside an icon: they go in the layers above the panel
        let tooltip = if which == Panel::Tray { self.layer(80) } else { None };
        match tooltip {
            Some(tooltip) => host.facts(json!({"focused":true,"layers":{"popover":layer,"tooltip":tooltip}})),
            None => host.facts(json!({"focused":true})),
        }
        let handle = super::register_host(host,Some(owner.downgrade()));
        self.control = Some(Control { which, mount: Mount { nonce:0,handle,node }, open, area });
        let mut effects = vec![Self::announce(which,true)];
        if which.types() { effects.push(json!({"kind":"shellKeyboard"})); }
        owner.queue_service_effects(effects);
        true
    }
    /// What the bar hears when a panel opens or closes.
    fn announce(which: Panel, open: bool) -> Value {
        match which {
            Panel::Control => json!({"kind":"controlCenter","action":"state","open":open}),
            Panel::Emoji => json!({"kind":"emojiPanel","action":"state","open":open}),
            Panel::Network | Panel::Tray => json!({"kind":"barPanel","panel":which.name(),"action":"state","open":open}),
        }
    }
    /// Takes the panel down; the bar button hears about it through the `state` effect.
    fn close_control(&mut self, owner: &Session) {
        if let Some(control) = self.control.take() {
            let mut effects = vec![Self::announce(control.which,false)];
            if control.which.types() { effects.push(json!({"kind":"shellKeyboard"})); }
            owner.queue_service_effects(effects);
        }
    }
    fn sync_control(&mut self, owner: &Session) {
        let Some(control) = &self.control else { return; };
        // a session that has not been told about its displays has the one the bar was drawn on
        let on_display = { let known = self.displays.read();
            known.is_empty() || known.iter().any(|d| ["x","y","w","h"].iter().zip(control.area)
                .all(|(key,n)| d[*key].as_f64().is_some_and(|v| (v - n).abs() < 1.))) };
        let stale = !control.open.get() || !control.mount.node.live() || !on_display
            || !super::with(|registry|registry.hosts.contains_key(&control.mount.handle));
        if stale { self.close_control(owner); return; }
        super::with_host(control.mount.handle,|host|host.tick(super::now_ms()));
    }
    pub(crate) fn hud_status(&self) -> Value {
        let mount = self.hud.as_ref().filter(|mount|self.root_live() && mount.node.live());
        json!({"handle":mount.map_or(0,|mount|mount.handle),"node":mount.map_or(0,|mount|mount.node.0)})
    }
    pub(crate) fn identify_displays(&mut self, owner: &Session, ids: &Value) -> bool {
        if !self.root_live() || ids.as_array().is_some_and(|ids| ids.len() > 16) { return false; }
        let alive = std::rc::Rc::new(std::cell::Cell::new(true));
        let Some(view) = super::display_identify::Identify::new(super::services::displays::reader(), super::services::displays::mirror_reader(), ids, alive.clone()) else { return false; };
        let Some(layer) = self.layer(70) else { return false; };
        let id = scene::create(scene::VIEW);
        let Some(node) = Node::bind(id) else { scene::destroy(id); return false; };
        use scene::Prop::{Num,Str};
        let props = [("position",Str("absolute".into())),("left",Num(0.)),("top",Num(0.)),
            ("width",Num(0.)),("height",Num(0.)),("pointerEvents",Str("none".into()))];
        scene::set_style(id,&props.iter().map(|(key,value)|(*key,Some(value))).collect::<Vec<_>>());
        if !scene::insert(layer,id,0) { scene::destroy(id); return false; }
        let (assets,home) = super::resource_roots();
        let mut host = Host::new(id,Box::new(view),&assets,home.as_deref());
        host.facts(json!({"focused":true}));
        let handle = super::register_host(host,Some(owner.downgrade()));
        self.identify = Some((Mount { nonce:0, handle, node }, alive));
        true
    }
    pub(crate) fn identify_status(&self) -> Value {
        let mount = self.identify.as_ref().filter(|(mount,alive)|self.root_live() && alive.get() && mount.node.live());
        json!({"handle":mount.map_or(0,|(mount,_)|mount.handle),"node":mount.map_or(0,|(mount,_)|mount.node.0)})
    }
    pub(crate) fn display_confirm_status(&self) -> Value {
        let mount = self.display_confirm.as_ref().filter(|mount|self.root_live() && mount.node.live());
        json!({"handle":mount.map_or(0,|mount|mount.handle),"node":mount.map_or(0,|mount|mount.node.0)})
    }
    fn sync_display_confirm(&mut self, owner: &Session) {
        if !owner.display_confirm_open() { self.display_confirm = None; return; }
        if self.display_confirm.as_ref().is_some_and(|mount|!mount.node.live() || !super::with(|registry|registry.hosts.contains_key(&mount.handle))) { self.display_confirm = None; }
        if self.display_confirm.is_none() {
            let Some(layer) = self.layer(100) else { return; };
            let id = scene::create(scene::VIEW);
            let Some(node) = Node::bind(id) else { scene::destroy(id); return; };
            use scene::Prop::{Num,Str};
            let props = [("position",Str("absolute".into())),("left",Num(0.)),("top",Num(0.)),("width",Num(0.)),("height",Num(0.)),("pointerEvents",Str("box-none".into()))];
            scene::set_style(id,&props.iter().map(|(key,value)|(*key,Some(value))).collect::<Vec<_>>());
            if !scene::insert(layer,id,0) { scene::destroy(id); return; }
            let (assets,home) = super::resource_roots();
            let view = super::display_confirm_view::View::new(owner.downgrade(),super::services::displays::reader());
            let mut host = Host::new(id,Box::new(view),&assets,home.as_deref());
            host.bind_locale(home.as_deref().unwrap_or(""),&assets);
            host.facts(json!({"focused":true}));
            let handle = super::register_host(host,Some(owner.downgrade()));
            self.display_confirm = Some(Mount {nonce:0,handle,node});
        }
        if let Some(mount) = &self.display_confirm { super::with_host(mount.handle,|host|host.tick(super::now_ms())); }
    }
    pub(crate) fn show_desktop_hud(&mut self, owner: &Session) {
        self.ensure_hud(owner);
        if let Some(mount) = &self.hud { super::with_host(mount.handle,|host|host.action(&json!({"action":["show"]}))); }
    }
    fn cancel(&mut self, owner: &mut Session) {
        let nonce = self.opening.read().as_ref().map(|opening| opening.nonce);
        if let Some(nonce) = nonce {
            if let Ok(reply) = owner.cancel_switcher(nonce) {
                owner.queue_service_effects(vec![json!({"kind":"switcher","nonce":nonce,"reply":reply})]);
            }
        }
        self.mounted = None;
        self.pending.clear();
        self.changes.take();
    }
    pub(crate) fn generation(&self) -> Option<u64> { self.root.filter(|_|self.root_live()).map(|root|root.1) }
    pub(crate) fn swipe(&mut self, owner: &mut Session, phase: i32, fingers: i32, dx: f64, dy: f64) -> bool {
        let Some(generation) = self.generation() else { self.swipe.reset(); return false; };
        if owner.display_confirm_open() || self.opening.read().is_some() || self.power.opened() || self.powerbox_opened() || self.print_opened() { self.swipe.reset(); return true; }
        if let Some(gesture) = self.swipe.event(phase,fingers,dx,dy) {
            let native_overview = self.gesture_overview && self.native_overview &&
                (gesture.direction == "down" || gesture.direction == "up" && gesture.fingers >= 4);
            if matches!(gesture.direction,"left"|"right") {
                let reply = owner.desktop_service().borrow().swipe(owner,gesture.direction=="left");
                if reply["result"]["boundary"]==true { self.show_desktop_hud(owner); }
                if reply["state"].is_object() { owner.queue_service_effects(vec![json!({"kind":"windowModel","reply":reply})]); }
            }
            if native_overview {
                if gesture.direction == "up" { owner.open_native_overview(false); }
                else { owner.close_native_overview(); }
            }
            owner.queue_service_effects(vec![json!({"kind":"shellGesture","scene":generation,"direction":gesture.direction,"fingers":gesture.fingers,"at":super::now_ms(),"nativeOverview":native_overview})]);
        }
        true
    }
    /// Layers remain scene children until the root is destroyed. They may also
    /// contain React portals; tearing down a service must never delete siblings.
    pub(crate) fn layer(&mut self, z: i32) -> Option<i32> {
        if !self.root_live() || !(1..=110).contains(&z) { return None; }
        if let Some(node) = self.layers.get(&z).filter(|node| node.live() && scene::parent(node.0)==self.root.unwrap().0) {
            return Some(node.0);
        }
        let id = scene::create(scene::VIEW);
        let node = Node::bind(id)?;
        use scene::Prop::{Num, Str};
        let props = [("position",Str("absolute".into())),("left",Num(0.)),("top",Num(0.)),
            ("width",Str("100%".into())),("height",Str("100%".into())),
            ("pointerEvents",Str("box-none".into())),("zIndex",Num(z as f64))];
        scene::set_style(id,&props.iter().map(|(key,value)|(*key,Some(value))).collect::<Vec<_>>());
        if !scene::insert(self.root.unwrap().0,id,0) { scene::destroy(id); return None; }
        self.layers.insert(z,node);
        Some(id)
    }
    pub(crate) fn status(&self) -> Value {
        let opening = self.opening.read();
        let nonce = opening.as_ref().map(|opening| opening.nonce);
        let mounted = self.mounted.as_ref().filter(|mount|Some(mount.nonce)==nonce && mount.node.live());
        json!({"opened":opening.is_some(),"nonce":nonce,
            "handle":mounted.map_or(0,|mount|mount.handle),"node":mounted.map_or(0,|mount|mount.node.0)})
    }
    pub(crate) fn action(&mut self, owner: &mut Session, nonce: u64, action: Value) {
        if self.opening.read().as_ref().is_none_or(|opening| opening.nonce!=nonce) { return; }
        if action[0] == "cancel" { self.cancel(owner); return; }
        if let Some(mount) = self.mounted.as_ref().filter(|mount|mount.nonce==nonce && mount.node.live()) {
            super::with_host(mount.handle, |host| host.action(&json!({"action":action})));
        } else { self.pending.push_back((nonce,action)); }
    }
    pub(crate) fn key(&mut self, owner: &mut Session, code: i32, value: i32, key: &str, flags: i32, enabled: bool) -> i32 {
        if !self.root_live() { return 0; }
        let display_open = owner.display_confirm_open();
        if (0..=767).contains(&code) && (0..=2).contains(&value) {
            let claimed = if value == 0 { self.display_keys.remove(&code) || display_open }
                else if display_open { self.display_keys.insert(code); true } else { self.display_keys.contains(&code) };
            if claimed {
                if display_open && value == 0 { self.power.claim_key(code, value); }
                if display_open && value == 1 {
                    let action = match key { "Enter" => Some("keep"), "Escape" => Some("revert"), _ => None };
                    if let Some(action) = action { owner.display_confirm_command(&json!({"action":action})); }
                }
                return 1 | if super::shell_input::Input::modifier(code) {2} else {0};
            }
        }
        if self.power.claim_key(code,value) {
            if value != 0 && self.power.opened() { self.power.key(owner,key,self.root.unwrap().1); }
            return 1 | if super::shell_input::Input::modifier(code) {2} else {0};
        }
        if self.powerbox_opened() { return 0; }
        if (0..=767).contains(&code) {
            if value==0 && self.print_keys.remove(&code) {return 1;}
            if self.print_keys.contains(&code) {return 1;}
            if value==1 && key=="Escape" && self.print_opened() {
                self.print_keys.insert(code);self.finish_print(owner,Value::Null);return 1;
            }
        }
        if value == 1 && key == "Escape" && self.control_open() { self.close_control(owner); return 1; }
        self.sync_input(owner);
        let nonce = self.opening.read().as_ref().map(|opening|opening.nonce);
        use super::shell_input::{Claim,Input};
        match self.input.claim(nonce.is_some(),code,value,key,flags,enabled,self.snap_facts.is_some(),self.native_overview) {
            Claim::Pass => return 0,
            Claim::Consumed => {},
            Claim::Launch(app) => {
                owner.queue_service_effects(vec![json!({"kind":"shellLaunch","scene":self.generation(),"app":app})]);
            },
            Claim::CloseWindow => {
                let id = owner.reader().read().focused_window().map(str::to_owned);
                if let Some(id) = id {
                    owner.queue_service_effects(vec![json!({"kind":"shellCloseWindow","scene":self.generation(),"id":id})]);
                }
            },
            Claim::Overview(app_only) => owner.toggle_native_overview(app_only),
            Claim::Snap(dir) => {
                let id = owner.reader().read().focused_window().map(str::to_owned);
                if let (Some(id), Some(facts)) = (id,self.snap_facts.as_ref()) {
                    if let Ok(reply) = owner.snap_key(facts,&id,dir) {
                        let zone = reply["result"].as_str().map(str::to_owned);
                        if reply["state"].is_object() { owner.queue_service_effects(vec![json!({"kind":"windowModel","reply":reply})]); }
                        if let Some(zone) = zone {
                            if self.native_assist {
                                let display = owner.reader().read().window(&id).and_then(|w|facts.display_id_for(w.frame()));
                                if let Some(display) = display {
                                    owner.offer_native_assist(&id,&zone,&display,&Value::Null,&self.snap_facts_value);
                                }
                            } else {
                                owner.queue_service_effects(vec![json!({"kind":"shellSnapAssist","scene":self.generation(),"id":id,"zone":zone})]);
                            }
                        }
                    }
                }
            },
            Claim::Desktop(command) => {
                use super::shell_input::Desktop;
                self.ensure_hud(owner);
                let reply = match command {
                    Desktop::Arrow(left) => owner.desktop_service().borrow().arrow(owner,left),
                    Desktop::Add => owner.app_command(crate::winmodel::AppCommand::AddDesktopAndShow,&[]).unwrap_or(Value::Null),
                    Desktop::Close => owner.app_command(crate::winmodel::AppCommand::CloseActiveDesktop,&[]).unwrap_or(Value::Null),
                };
                if reply["result"]["boundary"]==true { self.show_desktop_hud(owner); }
                if reply["state"].is_object() { owner.queue_service_effects(vec![json!({"kind":"windowModel","reply":reply})]); }
            },
            Claim::Window(command) => {
                let reply = crate::app_control::window_command(owner,&self.commands,command,None,&Value::Null);
                if reply["state"].is_object() { owner.queue_service_effects(vec![json!({"kind":"windowModel","reply":reply})]); }
            },
            Claim::Open { hold,back } => {
                let (fullscreen,surface) = crate::app_control::switcher_source::current();
                if let Ok(reply) = owner.prepare_switcher(fullscreen,surface,hold,back) {
                    if reply.get("state").is_some() { owner.queue_service_effects(vec![json!({"kind":"windowModel","nonce":reply["result"]["nonce"],"reply":reply})]); }
                }
            },
            Claim::Active => {
                let mods = (flags & 1) | ((flags & 4) >> 1) | ((flags & 2) << 1) | ((flags & 16) >> 1);
                let reply = owner.switcher_key(nonce.unwrap(),key,mods,value!=0,flags & 1!=0);
                if reply["action"].is_array() { self.action(owner,nonce.unwrap(),reply["action"].clone()); }
            },
        }
        1 | if Input::modifier(code) { 2 } else { 0 }
    }
    pub(crate) fn sync_grabs(&self) { if self.root_live() { self.input.sync_grabs(); } }
    pub(crate) fn sync_input(&mut self, owner: &mut Session) {
        if self.input.sync() { self.cancel(owner); }
    }
    pub(crate) fn tick(&mut self, owner: &mut Session) {
        if self.root.is_none() { return; }
        self.sync_input(owner);
        if !self.root_live() {
            self.cancel(owner);
            self.power.reset_root(owner);
            self.hud = None;
            self.backdrop = None;
            self.backdrop_anchor = None;
            self.overview_registration = None;
            self.overview_mount = None;
            self.identify = None;
            self.display_confirm = None;
            self.close_control(owner);
            self.clear_powerbox(owner);
            self.finish_print(owner,Value::Null);
            if let Some(root) = self.root { crate::launcher::powerbox::native_unmount((root.0,root.1)); }
            self.display_keys.clear();
            self.print_keys.clear();
            self.swipe.reset();
            self.root = None;
            self.layers.clear();
            return;
        }
        self.sync_display_confirm(owner);
        self.sync_backdrop(owner);
        self.sync_overview(owner);
        self.sync_control(owner);
        self.sync_powerbox(owner);
        self.sync_print(owner);
        let power_layer = if self.power.opened() { self.layer(60) } else { None };
        self.power.tick(owner,power_layer,self.root.unwrap().1);
        self.ensure_hud(owner);
        if let Some(mount) = &self.hud { super::with_host(mount.handle,|host|host.tick(super::now_ms())); }
        if let Some((mount, _)) = &self.identify { super::with_host(mount.handle,|host|host.tick(super::now_ms())); }
        if self.identify.as_ref().is_some_and(|(mount,alive)|!alive.get() || !mount.node.live() || !super::with(|r|r.hosts.contains_key(&mount.handle))) { self.identify = None; }
        self.changes.take();
        let nonce = self.opening.read().as_ref().map(|opening| opening.nonce);
        if self.mounted.as_ref().is_some_and(|mount| Some(mount.nonce)!=nonce || !mount.node.live()
            || !super::with(|registry|registry.hosts.contains_key(&mount.handle))) {
            self.mounted = None;
        }
        if let Some(nonce) = nonce {
            if self.mounted.is_none() {
                let Some(layer) = self.layer(40) else { self.cancel(owner); return; };
                let id = scene::create(scene::VIEW);
                let Some(node) = Node::bind(id) else { self.cancel(owner); return; };
                use scene::Prop::{Num, Str};
                let props = [("position",Str("absolute".into())),("left",Num(0.)),("top",Num(0.)),
                    ("width",Num(0.)),("height",Num(0.)),("pointerEvents",Str("box-none".into()))];
                scene::set_style(id,&props.iter().map(|(key,value)|(*key,Some(value))).collect::<Vec<_>>());
                if !scene::insert(layer,id,0) { scene::destroy(id); self.cancel(owner); return; }
                let (assets,home) = super::resource_roots();
                let mut host = Host::new(id,Box::new(Switcher::resident(owner)),&assets,home.as_deref());
                host.bind_locale(home.as_deref().unwrap_or(""),&assets);
                host.facts(json!({"args":{"nonce":nonce},"focused":true}));
                let handle = super::register_host(host,Some(self.owner.clone()));
                self.mounted = Some(Mount { nonce,handle,node });
            }
            let handle = self.mounted.as_ref().unwrap().handle;
            while let Some((wanted,action)) = self.pending.pop_front() {
                if wanted==nonce && self.opening.read().as_ref().is_some_and(|opening|opening.nonce==nonce) {
                    super::with_host(handle,|host|host.action(&json!({"action":action})));
                }
            }
            super::with_host(handle,|host|host.tick(super::now_ms()));
            if self.opening.read().is_none() { self.mounted = None; self.changes.take(); }
        } else { self.pending.clear(); }
    }
    pub(crate) fn pending(&self) -> bool {
        let active = self.owner.upgrade().is_some_and(|owner|owner.display_confirm_open());
        let display_pending = active != self.display_confirm.is_some()
            || self.display_confirm.as_ref().is_some_and(|mount|!mount.node.live() || !super::with(|registry|registry.hosts.contains_key(&mount.handle)));
        let powerbox_pending = crate::launcher::powerbox::native_key() != self.powerbox.as_ref().map(|mount|mount.nonce)
            || self.powerbox.as_ref().is_some_and(|mount|!mount.node.live() || !super::with(|registry|registry.hosts.contains_key(&mount.handle)));
        let control_pending = self.control.as_ref().is_some_and(|control|!control.open.get() || !control.mount.node.live()
            || !super::with(|registry|registry.hosts.contains_key(&control.mount.handle)));
        let backdrop_pending = self.backdrop_changes.pending() || self.backdrop_anchor.is_some_and(|(node,_)|!self.backdrop_anchor_live(node))
            || self.backdrop_anchor.is_some() && (self.backdrop_source.read().is_some() != self.backdrop.is_some()
                || self.backdrop.as_ref().is_some_and(|mount|!mount.node.live() || !super::with(|registry|registry.hosts.contains_key(&mount.handle))));
        let overview_pending = self.overview_wanted() != self.overview_mount.is_some()
            || self.overview_mount.as_ref().is_some_and(|mount|!mount.node.live() || !super::with(|registry|registry.hosts.contains_key(&mount.handle)));
        let print_pending=self.print.as_ref().is_some_and(|mount|self.print_display_changes.pending() || !mount.node.live() || super::with_host(mount.handle,|host|host.pending()).unwrap_or(true));
        self.root.is_some() && (print_pending || overview_pending || backdrop_pending || control_pending || powerbox_pending || self.powerbox.is_some() && self.display_changes.pending() || display_pending || self.power.pending() || self.changes.pending() || self.input.pending() || !self.pending.is_empty() || !self.root_live())
    }
}
