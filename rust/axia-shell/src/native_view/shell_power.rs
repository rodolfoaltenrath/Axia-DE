//! Resident power confirmation. The view is the single state owner; the scene
//! and its keyboard controller borrow it. JS only transports the host request.
use super::{Host, NativeApp, shell_scene::{Mount, Node}};
use crate::{power::dialog::View, runtime::native as scene, winmodel::Session};
use serde_json::{json, Value};
use std::{cell::{Cell, RefCell}, collections::BTreeSet, rc::Rc};

struct Model { view: RefCell<View>, revision: Cell<u64> }
impl Model {
    fn request(&self, input: &Value) -> Value {
        let reply = self.view.borrow_mut().request(input);
        self.revision.set(self.revision.get().wrapping_add(1));
        reply
    }
}
struct Resident { model: Rc<Model>, seen: Cell<u64>, nonce: u64, generation: u64 }
impl Resident {
    fn effects(&self, mut reply: Value) -> Value {
        if let Some(effects) = reply["effects"].as_array_mut() {
            // Closing is observed by the scene; the native controller resumes
            // its checkpoint on a matching refusal, exactly once.
            effects.retain(|effect| effect["kind"] == "powerSend");
            for effect in effects { effect["nonce"] = json!(self.nonce); effect["scene"] = json!(self.generation); }
        }
        reply
    }
}
impl NativeApp for Resident {
    fn uses_native_appearance(&self) -> bool { true }
    fn uses_shell_appearance(&self) -> bool { true }
    fn set_native_appearance(&mut self, theme: Rc<Value>) { self.model.view.borrow_mut().set_native_appearance(theme); }
    fn invalidated(&self) -> bool { self.seen.get()!=self.model.revision.get() || self.model.view.borrow().invalidated() }
    fn refresh_ms(&self) -> Option<f64> { self.model.view.borrow().refresh_ms() }
    fn background_refresh_ms(&self) -> Option<f64> { self.refresh_ms() }
    fn key(&mut self, key: &str, chr: &str, flags: i32) -> Option<Value> {
        let reply = self.model.view.borrow_mut().key(key,chr,flags)?;
        Some(self.effects(reply))
    }
    fn request(&mut self, input: &Value) -> Value {
        let reply = self.model.view.borrow_mut().request(input);
        self.seen.set(self.model.revision.get());
        self.effects(reply)
    }
    fn pixels(&self, _: &str) -> Option<(usize, usize, &[u8])> { None }
}
struct Opening { nonce: u64, action: String, model: Rc<Model>, mounted: Option<Mount>, claimed: bool, checkpoint: bool }
#[derive(Default)]
pub(super) struct Service { next: u64, opening: Option<Opening>, held: BTreeSet<i32> }
impl Service {
    pub(super) fn claim_key(&mut self, code: i32, value: i32) -> bool {
        if !(0..=767).contains(&code) || !(0..=2).contains(&value) { return false; }
        if value == 0 { return self.held.remove(&code) || self.opened(); }
        if self.opened() { self.held.insert(code); return true; }
        self.held.contains(&code)
    }
    pub(super) fn opened(&self) -> bool { self.opening.as_ref().is_some_and(|opening| !opening.model.view.borrow().closed()) }
    pub(super) fn status(&self) -> Value {
        let opening = self.opening.as_ref().filter(|opening| !opening.model.view.borrow().closed());
        let mounted = opening.and_then(|opening| opening.mounted.as_ref()).filter(|mount|mount.node.live());
        json!({"opened":opening.is_some(),"nonce":opening.map(|opening|opening.nonce),
            "action":opening.map(|opening|opening.action.as_str()),"sent":opening.is_some_and(|opening|opening.model.view.borrow().sent()),
            "handle":mounted.map_or(0,|mount|mount.handle),"node":mounted.map_or(0,|mount|mount.node.0)})
    }
    pub(super) fn ask(&mut self, owner: &Session, action: &str) -> bool {
        if !matches!(action,"reboot"|"poweroff") || self.opening.as_ref().is_some_and(|opening|opening.model.view.borrow().sent()) { return false; }
        let Some(next) = self.next.checked_add(1).filter(|next|*next<=9_007_199_254_740_991) else { return false; };
        self.next = next;
        self.opening = Some(Opening { nonce:next, action:action.into(), claimed:false, checkpoint:false, mounted:None,
            model:Rc::new(Model { view:RefCell::new(View::open(owner,action)), revision:Cell::new(0) }) });
        owner.queue_service_effects(vec![json!({"kind":"shellKeyboard"})]);
        true
    }
    pub(super) fn allows(&self, nonce: u64) -> bool {
        self.opening.as_ref().is_some_and(|opening|opening.nonce==nonce && !opening.claimed && opening.model.view.borrow().sent())
    }
    pub(super) fn claim(&mut self, nonce: u64) -> Value {
        if !self.allows(nonce) { return json!({"allowed":false}); }
        let opening = self.opening.as_mut().unwrap();
        opening.claimed = true;
        json!({"allowed":true,"action":opening.action})
    }
    pub(super) fn checkpoint(&mut self, nonce: u64, acquired: bool) {
        if let Some(opening) = self.opening.as_mut().filter(|opening|opening.nonce==nonce && opening.claimed) { opening.checkpoint=acquired; }
    }
    pub(super) fn take_checkpoint(&mut self, nonce: u64) -> bool {
        self.opening.as_mut().filter(|opening|opening.nonce==nonce).is_some_and(|opening|std::mem::take(&mut opening.checkpoint))
    }
    pub(super) fn result(&mut self, nonce: u64, ok: bool, why: &str) -> Value {
        let Some(opening) = self.opening.as_mut().filter(|opening|opening.nonce==nonce && opening.claimed && opening.model.view.borrow().sent()) else {
            return json!({"resume":false});
        };
        if ok { return json!({"resume":false}); }
        opening.claimed = false;
        opening.model.request(&json!({"cmd":"refused","why":why}));
        json!({"resume":true})
    }
    pub(super) fn reset_root(&mut self, owner: &Session) {
        self.held.clear();
        let had_opening = self.opening.is_some();
        if self.opening.as_ref().is_some_and(|opening|opening.claimed && opening.model.view.borrow().sent()) {
            self.opening.as_mut().unwrap().mounted = None;
        } else { self.opening = None; }
        if had_opening { owner.queue_service_effects(vec![json!({"kind":"shellKeyboard"})]); }
    }
    pub(super) fn key(&mut self, owner: &Session, key: &str, generation: u64) {
        let Some(opening) = self.opening.as_ref() else { return; };
        if !matches!(key,"Enter"|"Escape") { return; }
        let cmd = if key=="Enter" {"confirm"} else {"cancel"};
        if let Some(mount) = &opening.mounted {
            super::with_host(mount.handle,|host|host.action(&json!({"action":[cmd]})));
        } else {
            let mut reply = opening.model.request(&json!({"cmd":cmd}));
            if let Some(effects) = reply["effects"].as_array_mut() {
                for effect in effects.iter_mut().filter(|effect|effect["kind"]=="powerSend") {
                    effect["nonce"] = json!(opening.nonce);
                    effect["scene"] = json!(generation);
                    owner.queue_service_effects(vec![effect.clone()]);
                }
            }
        }
    }
    pub(super) fn pending(&self) -> bool {
        self.opening.as_ref().is_some_and(|opening|opening.model.view.borrow().closed() || opening.mounted.as_ref().is_none_or(|mount|!mount.node.live() || !super::with(|registry|registry.hosts.contains_key(&mount.handle))))
    }
    pub(super) fn tick(&mut self, owner: &Session, layer: Option<i32>, generation: u64) {
        if self.opening.as_ref().is_some_and(|opening|opening.model.view.borrow().closed()) {
            self.opening = None;
            owner.queue_service_effects(vec![json!({"kind":"shellKeyboard"})]);
        }
        let Some(opening) = self.opening.as_mut() else { return; };
        if opening.mounted.as_ref().is_some_and(|mount|!mount.node.live() || !super::with(|registry|registry.hosts.contains_key(&mount.handle))) { opening.mounted=None; }
        if opening.mounted.is_none() {
            let Some(layer) = layer else { return; };
            let id = scene::create(scene::VIEW);
            let Some(node) = Node::bind(id) else { scene::destroy(id); return; };
            use scene::Prop::{Num,Str};
            let props = [("position",Str("absolute".into())),("left",Num(0.)),("top",Num(0.)),("width",Num(0.)),("height",Num(0.))];
            scene::set_style(id,&props.iter().map(|(key,value)|(*key,Some(value))).collect::<Vec<_>>());
            if !scene::insert(layer,id,0) { scene::destroy(id); return; }
            let (assets,home) = super::resource_roots();
            opening.model.view.borrow_mut().reset_tree();
            let resident = Resident {model:opening.model.clone(),seen:Cell::new(0),nonce:opening.nonce,generation};
            let mut host = Host::new(id,Box::new(resident),&assets,home.as_deref());
            host.bind_locale(home.as_deref().unwrap_or(""),&assets);
            host.facts(json!({"focused":true}));
            let handle = super::register_host(host,Some(owner.downgrade()));
            opening.mounted=Some(Mount {nonce:opening.nonce,handle,node});
        }
        super::with_host(opening.mounted.as_ref().unwrap().handle,|host|host.tick(super::now_ms()));
    }
}
