//! UI-thread ownership of moving/resizing nodes and their original theme styles.
//! Geometry and snapping use native Rust owners rather than opaque FFI handles.
use super::{
    node_get, node_invalidate, node_moved, state,
    types::{Dim, Node},
};
use crate::{
    cursor,
    snap::{
        DragZones, Grab, GrabArea, GrabStart, LinkedResize, SnapDisplay, SnapMember, SnapRect,
        DETACHED, MOVED, SIZED,
    },
};
use std::{cell::RefCell, ptr};
const LINKS: usize = 8;
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct Link {
    node: i32,
    inset: f32,
    min_w: f32,
    min_h: f32,
    max_w: f32,
    max_h: f32,
}
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct Limits {
    inset: f32,
    min_w: f32,
    min_h: f32,
    max_w: f32,
    max_h: f32,
    min_top: f32,
    nareas: i32,
    ax: [f32; 4],
    aw: [f32; 4],
    ay: [f32; 4],
    nsnap: i32,
    snap: [SnapDisplay; 8],
    nlinks: i32,
    links: [Link; LINKS],
    area: SnapRect,
    detach_w: f32,
    detach_h: f32,
}

/// Converts a session-owned grab plan to the same bounded native limits as
/// the compatibility QuickJS bridge. The plan is produced on the UI thread.
fn resize_limits(plan: &serde_json::Value) -> Option<(i32, Limits)> {
    let node = i32::try_from(plan["node"].as_i64()?).ok().filter(|n| *n > 0)?;
    let opts = plan.get("opts")?.as_object()?;
    let num = |o: &serde_json::Map<String, serde_json::Value>, k: &str, default: f64, lo: f64, hi: f64| {
        o.get(k).and_then(|v|v.as_f64()).filter(|v|v.is_finite()).unwrap_or(default).clamp(lo,hi)
    };
    let mut lim = Limits { inset:num(opts,"inset",0.,0.,64.) as f32, min_w:num(opts,"minW",120.,32.,8192.) as f32,
        min_h:num(opts,"minH",80.,32.,8192.) as f32, min_top:num(opts,"minTop",0.,-100000.,100000.) as f32, ..Limits::default() };
    if let Some(areas)=opts.get("areas").and_then(|v|v.as_array()) {
        for area in areas.iter().take(4).filter_map(|v|v.as_object()) {
            let i=lim.nareas as usize;lim.ax[i]=num(area,"x",0.,-100000.,100000.) as f32;
            lim.aw[i]=num(area,"w",0.,0.,100000.) as f32;lim.ay[i]=num(area,"y",0.,-100000.,100000.) as f32;lim.nareas+=1;
        }
    }
    let rect=|o:&serde_json::Map<String,serde_json::Value>| SnapRect::new(
        num(o,"x",0.,-100000.,100000.),num(o,"y",0.,-100000.,100000.),
        num(o,"w",0.,0.,100000.),num(o,"h",0.,0.,100000.));
    if let Some(snap)=opts.get("snap").and_then(|v|v.as_array()) {
        for display in snap.iter().take(8).filter_map(|v|v.as_object()) {
            if let Some(work)=display.get("work").and_then(|v|v.as_object()) {
                lim.snap[lim.nsnap as usize]=SnapDisplay {bounds:rect(display),work:rect(work)};
                lim.nsnap+=1;
            }
        }
    }
    if let Some(detach)=opts.get("detach").and_then(|v|v.as_object()) {
        lim.detach_w=num(detach,"w",0.,0.,16384.) as f32;
        lim.detach_h=num(detach,"h",0.,0.,16384.) as f32;
        if lim.detach_w<32. || lim.detach_h<32. {lim.detach_w=0.;lim.detach_h=0.;}
    }
    if let Some(links)=opts.get("links").and_then(|v|v.as_array()) {
        for link in links.iter().take(LINKS).filter_map(|v|v.as_object()) {
            let id=num(link,"node",0.,0.,2147483647.) as i32;
            if id<=0 {continue;}
            lim.links[lim.nlinks as usize]=Link { node:id, inset:num(link,"inset",0.,0.,64.) as f32,
                min_w:num(link,"minW",120.,32.,8192.) as f32,min_h:num(link,"minH",80.,32.,8192.) as f32,max_w:0.,max_h:0. };
            lim.nlinks+=1;
        }
    }
    if let Some(area)=opts.get("area").and_then(|v|v.as_object()) {
        lim.area=SnapRect::new(num(area,"x",0.,-100000.,100000.),num(area,"y",0.,-100000.,100000.),
            num(area,"w",0.,0.,100000.),num(area,"h",0.,0.,100000.));
    }
    if lim.area.w<=0. || lim.area.h<=0. {lim.nlinks=0;}
    Some((node,lim))
}

pub(crate) fn begin_move(plan:&serde_json::Value)->bool {
    let Some((node,limits))=resize_limits(plan) else {return false;};
    unsafe { grab_begin(node,0,&limits)==0 }
}

pub(crate) fn begin_resize(plan:&serde_json::Value, edges:i32)->bool {
    if edges<=0 || edges>15 || edges&3==3 || edges&12==12 {return false;}
    let Some((node,limits))=resize_limits(plan) else {return false;};
    // `grab_begin` only retains copied limits and requires a pressed button.
    unsafe { grab_begin(node,edges,&limits)==0 }
}

struct NativeGrab {
    owner: crate::winmodel::WeakSession,
    id: String,
    plan: serde_json::Value,
    edges: i32,
}
thread_local! { static NATIVE_GRAB: RefCell<Option<NativeGrab>> = const { RefCell::new(None) }; }

struct NativePreview {
    node:(i32,u64),
    parent:(i32,u64),
    target:(i32,u64),
    owner:crate::winmodel::WeakSession,
    id:String,
    rect:SnapRect,
    shell:crate::native_style::appearance::Source,
    applied:crate::native_view::style::Props,
}
impl Drop for NativePreview {
    fn drop(&mut self) {
        if super::native::alive() && super::native::generation(self.node.0)==Some(self.node.1) {
            super::native::destroy(self.node.0);
        }
    }
}
impl NativePreview {
    fn live(&self) -> bool {
        use super::native as scene;
        self.owner.upgrade().is_some_and(|owner|owner.reader().read().window(&self.id).is_some())
            && scene::generation(self.node.0)==Some(self.node.1) && scene::generation(self.parent.0)==Some(self.parent.1)
            && scene::generation(self.target.0)==Some(self.target.1) && scene::parent(self.target.0)==self.parent.0
    }
    fn paint(&mut self) -> bool {
        use super::native as scene;
        if !self.live() {return false;}
        if scene::parent(self.node.0)!=self.parent.0 || scene::next_sibling(self.node.0)!=self.target.0 {
            if !scene::insert(self.parent.0,self.node.0,self.target.0) {return false;}
        }
        let Some((x,y,_,_))=scene::frame(self.parent.0) else {return false};
        let colors=self.shell.current();
        let value=serde_json::json!({"position":"absolute","left":self.rect.x+6.-x as f64,"top":self.rect.y+6.-y as f64,
            "width":self.rect.w-12.,"height":self.rect.h-12.,"borderRadius":8,"pointerEvents":"none",
            "backgroundColor":if colors["mode"]=="dark" {"rgba(255,255,255,0.10)"} else {"rgba(255,255,255,0.35)"},
            "border":format!("2px solid {}",colors["accent"].as_str().unwrap_or("#0a84ff"))});
        let next=crate::native_view::style::normalize(&value);
        scene::set_style(self.node.0,&crate::native_view::style::diff(&self.applied,&next));
        self.applied=next;
        true
    }
}
thread_local! { static NATIVE_PREVIEW:RefCell<Option<NativePreview>> = const { RefCell::new(None) }; }
pub(crate) fn clear_native_preview() { NATIVE_PREVIEW.with(|slot|*slot.borrow_mut()=None); }
pub(crate) fn refresh_native_preview() {
    NATIVE_PREVIEW.with(|slot| {let mut slot=slot.borrow_mut();if slot.as_mut().is_some_and(|preview|!preview.paint()) {*slot=None;}});
}

/// Paint a session-owned move's snap preview. Return zero for the theme fallback.
#[no_mangle]
pub unsafe extern "C" fn axia_grab_zone_session(zone:i32, raw:*const SnapRect)->i32 {
    let Some(raw)=raw.as_ref() else {return 0};
    let Some((mut owner,id,node))=NATIVE_GRAB.with(|slot| {
        let slot=slot.borrow();let grab=slot.as_ref().filter(|grab|grab.edges==0)?;
        Some((grab.owner.upgrade()?,grab.id.clone(),i32::try_from(grab.plan["node"].as_i64()?).ok()?))
    }) else {clear_native_preview();return 0};
    let service=owner.desktop_service();
    let (home,facts)={let service=service.borrow();
        let Some(home)=service.preview_home(&id,node) else {clear_native_preview();return 0};
        let Some(facts)=service.resize_facts() else {clear_native_preview();return 0};
        (home.to_owned(),facts)};
    if zone<0 {clear_native_preview();return 1;}
    let Some(zone)=crate::snap::Zone::from_index(zone) else {clear_native_preview();return 0};
    let f=crate::winmodel::Facts::from_value(&facts);
    let display=f.display_at(raw.x+raw.w/2.,raw.y+raw.h/2.);
    let reply=owner.call("snapPreview",&[facts,serde_json::json!(id),serde_json::json!(zone.name()),serde_json::json!(display)]).ok();
    let rect=reply.as_ref().and_then(|v|crate::winmodel::Rect::from_value(&v["result"]))
        .map(|r|SnapRect::new(r.x,r.y,r.w,r.h)).unwrap_or(*raw);
    let parent=super::native::parent(node);
    let Some(target_generation)=super::native::generation(node) else {clear_native_preview();return 0};
    let Some(parent_generation)=super::native::generation(parent) else {clear_native_preview();return 0};
    let ok=NATIVE_PREVIEW.with(|slot| {
        let mut slot=slot.borrow_mut();
        if slot.as_ref().is_some_and(|p|!p.live() || p.target!=(node,target_generation) || p.parent!=(parent,parent_generation)) {*slot=None;}
        if slot.is_none() {
            let new=super::native::create(super::native::VIEW);
            let Some(generation)=super::native::generation(new) else {return false};
            *slot=Some(NativePreview {node:(new,generation),parent:(parent,parent_generation),target:(node,target_generation),owner:owner.downgrade(),id:id.clone(),
                rect,shell:crate::native_style::appearance::Source::new_shell(&home),applied:Default::default()});
        }
        let preview=slot.as_mut().unwrap();preview.rect=rect;
        if preview.paint() {true} else {*slot=None;false}
    });
    ok as i32
}

#[cfg(feature="snap-preview-test")]
pub(crate) fn test_preview(owner:&crate::winmodel::Session, input:&serde_json::Value)->serde_json::Value {
    let Some(id)=input["id"].as_str() else {return serde_json::json!({"ok":false})};
    let Some(node)=input["node"].as_i64().and_then(|v|i32::try_from(v).ok()) else {return serde_json::json!({"ok":false})};
    let Some(zone)=input["zone"].as_i64().and_then(|v|i32::try_from(v).ok()) else {return serde_json::json!({"ok":false})};
    let Some(rect)=crate::winmodel::Rect::from_value(&input["rect"]) else {return serde_json::json!({"ok":false})};
    if owner.desktop_service().borrow().preview_home(id,node).is_none() {return serde_json::json!({"ok":false});}
    NATIVE_GRAB.with(|slot| *slot.borrow_mut()=Some(NativeGrab {owner:owner.downgrade(),id:id.to_owned(),
        plan:serde_json::json!({"node":node}),edges:0}));
    let raw=SnapRect::new(rect.x,rect.y,rect.w,rect.h);
    let ok=unsafe {axia_grab_zone_session(zone,&raw)}!=0;
    let preview=NATIVE_PREVIEW.with(|slot|slot.borrow().as_ref().map(|p|p.node.0));
    if zone<0 {NATIVE_GRAB.with(|slot|*slot.borrow_mut()=None);}
    serde_json::json!({"ok":ok,"node":preview})
}

pub(crate) fn begin_session_resize(owner:&crate::winmodel::Session, id:&str, plan:serde_json::Value, edges:i32)->bool {
    if !begin_resize(&plan,edges) { return false; }
    NATIVE_GRAB.with(|slot| *slot.borrow_mut()=Some(NativeGrab { owner:owner.downgrade(),id:id.to_owned(),plan,edges }));
    true
}

pub(crate) fn begin_session_move(owner:&crate::winmodel::Session, id:&str, plan:serde_json::Value)->bool {
    if !begin_move(&plan) { return false; }
    NATIVE_GRAB.with(|slot| *slot.borrow_mut()=Some(NativeGrab { owner:owner.downgrade(),id:id.to_owned(),plan,edges:0 }));
    true
}

/// Finish a session-owned grab; return false to keep the old JS path.
/// The controller has already restored the scene nodes before this is called.
#[no_mangle]
pub unsafe extern "C" fn axia_grab_finish_session(end:*const End)->i32 {
    let Some(end)=end.as_ref() else {return 0};
    clear_native_preview();
    let Some(grab)=NATIVE_GRAB.with(|slot|slot.borrow_mut().take()) else {return 0};
    if grab.plan["node"].as_i64()!=Some(end.node as i64) || grab.edges!=end.edges {return 0;}
    let Some(mut owner)=grab.owner.upgrade() else {return 1;};
    let Some(facts)=owner.desktop_service().borrow().resize_facts() else {return 0;};
    let links=grab.plan["opts"]["links"].as_array();
    let moved:Vec<_>=end.links.iter().take(end.nlinks.clamp(0,LINKS as i32) as usize).filter_map(|link| {
        let id=links?.iter().find(|value|value["node"].as_i64()==Some(link.node as i64))?["id"].as_str()?;
        Some(serde_json::json!({"id":id,"dx":link.dx,"dy":link.dy,"dw":link.dw,"dh":link.dh}))
    }).collect();
    let pointer=CONTROLLER.with(|state|state.borrow().pointer);
    let zone=crate::snap::Zone::from_index(end.zone).map(|zone|zone.name());
    let data=serde_json::json!({"id":grab.id,"f":grab.plan["frame"],"edges":grab.edges,
        "dx":end.dx,"dy":end.dy,"dw":end.dw,"dh":end.dh,"links":moved,
        "pointer":{"x":pointer[0],"y":pointer[1]},"zone":zone,"detached":end.detached!=0});
    let Ok(reply)=owner.call("grabEnd",&[facts.clone(),data]) else {return 0};
    let assist=reply["result"]["assist"].as_str().map(str::to_owned);
    let display=reply["result"]["display"].as_u64();
    if reply["state"].is_object() {owner.queue_service_effects(vec![serde_json::json!({"kind":"windowModel","reply":reply})]);}
    if let Some(zone)=assist {
        let native=owner.shell_scene().borrow().native_assist();
        if native {
            let display=display.and_then(|i|usize::try_from(i).ok())
                .and_then(|i|facts["displays"].get(i)).and_then(|d|d.get("id")).cloned()
                .or_else(||owner.reader().read().window(&grab.id)
                    .and_then(|w|crate::winmodel::Facts::from_value(&facts).display_id_for(w.frame())));
            if let Some(display)=display {owner.offer_native_assist(&grab.id,&zone,&display,&serde_json::Value::Null,&facts);}
        } else {
            owner.queue_service_effects(vec![serde_json::json!({"kind":"windowMoveAssist","id":grab.id,"zone":zone,"display":display})]);
        }
    }
    1
}
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct EndLink {
    node: i32,
    dx: f32,
    dy: f32,
    dw: f32,
    dh: f32,
}
#[repr(C)]
#[derive(Default)]
pub struct End {
    node: i32,
    edges: i32,
    dx: f32,
    dy: f32,
    dw: f32,
    dh: f32,
    zone: i32,
    detached: i32,
    nlinks: i32,
    links: [EndLink; LINKS],
}
struct Saved {
    node: i32,
    left: Dim,
    top: Dim,
    width: Dim,
    height: Dim,
}
#[derive(Default)]
struct Member {
    node: i32,
    inset: f32,
    origin_x: f32,
    origin_y: f32,
}
struct Active {
    node: i32,
    edges: i32,
    pointer: [f32; 2],
    geometry: Grab,
    zones: Option<DragZones>,
    linked: Option<LinkedResize>,
    members: Vec<Member>,
    start: Vec<SnapRect>,
    out: Vec<SnapRect>,
}
#[derive(Default)]
struct Script {
    on: bool,
    start: f64,
    rx: f32,
    ry: f32,
    period: f32,
}
struct Controller {
    active: Option<Active>,
    saved: Vec<Saved>,
    pointer: [f32; 2],
    buttons: i32,
    shift: bool,
    last_edges: i32,
    zone: i32,
    zone_pending: bool,
    zone_rect: SnapRect,
    script: Script,
}
impl Default for Controller {
    fn default() -> Self {
        Self {
            active: None,
            saved: Vec::new(),
            pointer: [0.0; 2],
            buttons: 0,
            shift: false,
            last_edges: 0,
            zone: -1,
            zone_pending: false,
            zone_rect: SnapRect::default(),
            script: Script::default(),
        }
    }
}
#[cfg(not(test))]
mod backend {
    extern "C" {
        pub fn paint_layer_begin(node: i32, resize: i32);
        pub fn paint_layer_end();
        pub fn lbi_start(rx: f32, ry: f32, period: f32) -> i32;
        pub fn lbi_stop();
        pub fn lbi_fd() -> i32;
        pub fn lbi_take(dx: *mut f32, dy: *mut f32) -> i32;
        pub fn lbi_path(rx: f32, ry: f32, period: f32, time: f64, dx: *mut f32, dy: *mut f32);
    }
}
#[cfg(test)]
mod backend {
    pub unsafe fn paint_layer_begin(_: i32, _: i32) {}
    pub unsafe fn paint_layer_end() {}
    pub unsafe fn lbi_start(_: f32, _: f32, _: f32) -> i32 {
        -1
    }
    pub unsafe fn lbi_stop() {}
    pub unsafe fn lbi_fd() -> i32 {
        -1
    }
    pub unsafe fn lbi_take(_: *mut f32, _: *mut f32) -> i32 {
        0
    }
    pub unsafe fn lbi_path(rx: f32, ry: f32, period: f32, time: f64, dx: *mut f32, dy: *mut f32) {
        let angle = 2.0 * std::f64::consts::PI * time / period as f64;
        *dx = (rx as f64 * angle.sin()) as f32;
        *dy = (ry as f64 * (2.0 * angle).sin() / 2.0) as f32;
    }
}
fn dim_or(value: Dim, fallback: f32) -> f32 {
    if value.unit == 1 {
        value.v
    } else {
        fallback
    }
}
fn same(a: Dim, b: Dim) -> bool {
    a.unit == b.unit && a.v == b.v
}
fn px(value: f32) -> Dim {
    Dim { v: value, unit: 1 }
}
unsafe fn dirty() {
    ptr::addr_of_mut!(state::ui.dirty).write(1);
}
impl Controller {
    unsafe fn script_off(&mut self) {
        self.script.on = false;
        backend::lbi_stop();
    }
    unsafe fn save(&mut self, node: *mut Node, id: i32) {
        if node.is_null()
            || self.saved.len() > LINKS
            || self.saved.iter().any(|saved| saved.node == id)
        {
            return;
        }
        self.saved.push(Saved {
            node: id,
            left: (*node).s.pos[0],
            top: (*node).s.pos[1],
            width: (*node).s.width,
            height: (*node).s.height,
        });
    }
    unsafe fn restore(&mut self) {
        for saved in self.saved.drain(..) {
            let node = node_get(saved.node);
            if node.is_null() {
                continue;
            }
            let sized =
                !same((*node).s.width, saved.width) || !same((*node).s.height, saved.height);
            if !sized && same((*node).s.pos[0], saved.left) && same((*node).s.pos[1], saved.top) {
                continue;
            }
            (*node).s.pos[0] = saved.left;
            (*node).s.pos[1] = saved.top;
            node_moved(node);
            if sized {
                (*node).s.width = saved.width;
                (*node).s.height = saved.height;
                node_invalidate(node);
            }
            dirty();
        }
    }
    fn zone_check(&mut self, x: f32, y: f32) {
        let Some(active) = self.active.as_mut() else {
            return;
        };
        let Some(zones) = active.zones.as_mut() else {
            return;
        };
        if !zones.update(x as f64, y as f64, self.shift) {
            return;
        }
        self.zone = match zones.current() {
            Some((zone, rect)) => {
                self.zone_rect = rect;
                zone.index()
            }
            None => -1,
        };
        self.zone_pending = true;
    }
    unsafe fn member(
        &mut self,
        node: *mut Node,
        id: i32,
        inset: f32,
        min_w: f32,
        min_h: f32,
        max_w: f32,
        max_h: f32,
    ) -> (Member, SnapMember) {
        let left = dim_or((*node).s.pos[0], (*node).x);
        let top = dim_or((*node).s.pos[1], (*node).y);
        let width = dim_or((*node).s.width, (*node).w);
        let height = dim_or((*node).s.height, (*node).h);
        self.save(node, id);
        let origin_x = (*node).ax - (*node).x;
        let origin_y = (*node).ay - (*node).y;
        (
            Member {
                node: id,
                inset,
                origin_x,
                origin_y,
            },
            SnapMember {
                frame: SnapRect::new(
                    (origin_x + left + inset) as f64,
                    (origin_y + top + inset) as f64,
                    (width - 2.0 * inset) as f64,
                    (height - 2.0 * inset) as f64,
                ),
                min_w: min_w as f64,
                min_h: min_h as f64,
                max_w: max_w as f64,
                max_h: max_h as f64,
            },
        )
    }
    unsafe fn setup(&mut self, id: i32, edges: i32, limits: Limits) -> i32 {
        let node = node_get(id);
        if node.is_null() || (*node).s.absolute == 0 {
            return -1;
        }
        if self.active.is_some() || !self.saved.is_empty() {
            self.cancel();
        }
        let mut start = GrabStart {
            node: SnapRect::new(
                dim_or((*node).s.pos[0], (*node).x) as f64,
                dim_or((*node).s.pos[1], (*node).y) as f64,
                dim_or((*node).s.width, (*node).w) as f64,
                dim_or((*node).s.height, (*node).h) as f64,
            ),
            origin_x: ((*node).ax - (*node).x) as f64,
            origin_y: ((*node).ay - (*node).y) as f64,
            pointer_x: self.pointer[0] as f64,
            pointer_y: self.pointer[1] as f64,
            edges: edges & 15,
            inset: limits.inset as f64,
            min_w: limits.min_w as f64,
            min_h: limits.min_h as f64,
            max_w: limits.max_w as f64,
            max_h: limits.max_h as f64,
            min_top: limits.min_top as f64,
            detach_w: limits.detach_w as f64,
            detach_h: limits.detach_h as f64,
            ..GrabStart::default()
        };
        for i in 0..limits.nareas.clamp(0, 4) as usize {
            start.areas[i] = GrabArea {
                x: limits.ax[i] as f64,
                w: limits.aw[i] as f64,
                top: limits.ay[i] as f64,
            };
            start.nareas += 1;
        }
        let geometry = Grab::new(start);
        self.last_edges = edges & 15;
        self.save(node, id);
        let zones = if edges & 15 == 0 && limits.nsnap > 0 {
            Some(DragZones::new(&limits.snap[..limits.nsnap.min(8) as usize]))
        } else {
            None
        };
        let mut active = Active {
            node: id,
            edges: edges & 15,
            pointer: self.pointer,
            geometry,
            zones,
            linked: None,
            members: Vec::new(),
            start: Vec::new(),
            out: Vec::new(),
        };
        if edges & 15 != 0 && limits.nlinks > 0 {
            let mut members = Vec::new();
            let (member, frame) = self.member(
                node,
                id,
                limits.inset,
                limits.min_w,
                limits.min_h,
                limits.max_w,
                limits.max_h,
            );
            active.members.push(member);
            members.push(frame);
            for link in &limits.links[..limits.nlinks.min(LINKS as i32) as usize] {
                let other = if link.node == id {
                    ptr::null_mut()
                } else {
                    node_get(link.node)
                };
                if other.is_null() || (*other).s.absolute == 0 {
                    continue;
                }
                let (member, frame) = self.member(
                    other, link.node, link.inset, link.min_w, link.min_h, link.max_w, link.max_h,
                );
                active.members.push(member);
                members.push(frame);
            }
            active.linked = LinkedResize::new(active.edges, &members, limits.area);
            if active.linked.is_some() {
                active.start = members.iter().map(|member| member.frame).collect();
                active.out = active.start.clone();
            }
        }
        let layered = active.linked.is_none();
        let waiting = active.geometry.waiting();
        self.active = Some(active);
        if edges & 15 == 0 && limits.nsnap > 0 && !waiting {
            self.zone_check(self.pointer[0], self.pointer[1]);
        }
        if layered {
            backend::paint_layer_begin(id, (edges & 15 != 0) as i32);
        }
        0
    }
    unsafe fn set_frame(member: &Member, frame: SnapRect) {
        let node = node_get(member.node);
        if node.is_null() {
            return;
        }
        let inset = member.inset;
        let x = (frame.x as f32 - inset - member.origin_x).round();
        let y = (frame.y as f32 - inset - member.origin_y).round();
        let width = (frame.w as f32 + 2.0 * inset).round();
        let height = (frame.h as f32 + 2.0 * inset).round();
        let cx = dim_or((*node).s.pos[0], (*node).x);
        let cy = dim_or((*node).s.pos[1], (*node).y);
        let cw = dim_or((*node).s.width, (*node).w);
        let ch = dim_or((*node).s.height, (*node).h);
        if x == cx && y == cy && width == cw && height == ch {
            return;
        }
        (*node).s.pos[0] = px(x);
        (*node).s.pos[1] = px(y);
        node_moved(node);
        if width != cw || height != ch {
            (*node).s.width = px(width);
            (*node).s.height = px(height);
            node_invalidate(node);
        }
        dirty();
    }
    unsafe fn motion(&mut self, x: f32, y: f32) {
        let Some(active) = self.active.as_mut() else {
            return;
        };
        let node = node_get(active.node);
        if node.is_null() {
            self.cancel();
            return;
        }
        if let Some(linked) = &active.linked {
            active.out = linked.apply(
                (x - active.pointer[0]).round() as f64,
                (y - active.pointer[1]).round() as f64,
            );
            for (member, frame) in active.members.iter().zip(&active.out) {
                Self::set_frame(member, *frame);
            }
            return;
        }
        let moved = active.geometry.motion(
            x as f64,
            y as f64,
            ptr::addr_of!(state::ui.width).read() as f64,
            ptr::addr_of!(state::ui.height).read() as f64,
        );
        if active.geometry.waiting() {
            return;
        }
        let frame = active.geometry.now();
        let node_id = active.node;
        let moving = active.edges == 0;
        if moving {
            self.zone_check(x, y);
        }
        if moved & DETACHED != 0 {
            backend::paint_layer_end();
            backend::paint_layer_begin(node_id, 0);
        }
        if moved & MOVED == 0 {
            return;
        }
        (*node).s.pos[0] = px(frame.x as f32);
        (*node).s.pos[1] = px(frame.y as f32);
        node_moved(node);
        if moved & SIZED != 0 {
            (*node).s.width = px(frame.w as f32);
            (*node).s.height = px(frame.h as f32);
            node_invalidate(node);
        }
        dirty();
    }
    unsafe fn end(&mut self) {
        self.active = None;
        if self.zone >= 0 {
            self.zone = -1;
            self.zone_pending = true;
        }
        backend::paint_layer_end();
    }
    unsafe fn cancel(&mut self) {
        self.script_off();
        if self.active.is_some() {
            self.end();
        }
        self.restore();
    }
    unsafe fn finish(&mut self) -> Option<End> {
        if self.active.is_none() || self.buttons != 0 {
            return None;
        }
        if self.script.on {
            self.cancel();
            return None;
        }
        let active = self.active.as_ref().unwrap();
        let mut end = End {
            node: active.node,
            edges: active.edges,
            zone: -1,
            ..End::default()
        };
        let delta = if active.linked.is_some() {
            let a = active.start[0];
            let b = active.out[0];
            SnapRect::new(b.x - a.x, b.y - a.y, b.w - a.w, b.h - a.h)
        } else {
            end.detached = active.geometry.detached() as i32;
            active.geometry.delta()
        };
        end.dx = delta.x as f32;
        end.dy = delta.y as f32;
        end.dw = delta.w as f32;
        end.dh = delta.h as f32;
        let zones = active.zones.is_some() && !active.geometry.waiting();
        if zones {
            self.zone_check(self.pointer[0], self.pointer[1]);
            end.zone = self
                .active
                .as_ref()
                .unwrap()
                .zones
                .as_ref()
                .unwrap()
                .current()
                .map_or(-1, |(zone, _)| zone.index());
        }
        let active = self.active.as_ref().unwrap();
        if let Some(linked) = &active.linked {
            for i in 1..active.members.len() {
                if !linked.moves(i) {
                    continue;
                }
                let a = active.start[i];
                let b = active.out[i];
                end.links[end.nlinks as usize] = EndLink {
                    node: active.members[i].node,
                    dx: (b.x - a.x) as f32,
                    dy: (b.y - a.y) as f32,
                    dw: (b.w - a.w) as f32,
                    dh: (b.h - a.h) as f32,
                };
                end.nlinks += 1;
            }
        }
        self.end();
        Some(end)
    }
    unsafe fn script_tick(&mut self, now: f64) {
        if !self.script.on {
            return;
        }
        let Some(active) = self.active.as_ref() else {
            self.script_off();
            return;
        };
        let pointer = active.pointer;
        let (mut dx, mut dy) = (0.0, 0.0);
        if backend::lbi_fd() >= 0 {
            if backend::lbi_take(&mut dx, &mut dy) != 0 {
                self.motion(pointer[0] + dx, pointer[1] + dy);
            }
            return;
        }
        if self.script.start < 0.0 {
            self.script.start = now;
        }
        backend::lbi_path(
            self.script.rx,
            self.script.ry,
            self.script.period,
            now - self.script.start,
            &mut dx,
            &mut dy,
        );
        self.motion(pointer[0] + dx, pointer[1] + dy);
    }
}
thread_local! {static CONTROLLER:RefCell<Controller>=RefCell::new(Controller::default());}
#[no_mangle]
pub extern "C" fn grab_note_pointer(x: f32, y: f32, buttons: i32) {
    CONTROLLER.with(|state| {
        let mut state = state.borrow_mut();
        state.pointer = [x, y];
        state.buttons = buttons;
    });
}
#[no_mangle]
pub extern "C" fn grab_active() -> i32 {
    CONTROLLER.with(|state| state.borrow().active.is_some() as i32)
}
#[no_mangle]
pub extern "C" fn grab_cursor() -> i32 {
    CONTROLLER.with(|state| {
        let edges = state.borrow().last_edges;
        if edges != 0 {
            cursor::cursor_for_edges(edges)
        } else {
            cursor::MOVE
        }
    })
}
/// # Safety
/// UI thread only, with three writable, nonoverlapping output pointers.
#[no_mangle]
pub unsafe extern "C" fn grab_state(x: *mut f32, y: *mut f32, edges: *mut i32) -> i32 {
    CONTROLLER.with(|state| {
        let state = state.borrow();
        *x = state.pointer[0];
        *y = state.pointer[1];
        *edges = state.active.as_ref().map_or(0, |a| a.edges);
        state.active.is_some() as i32
    })
}
/// # Safety
/// UI-thread, nonreentrant call; limits points to a readable GrabLimits.
#[no_mangle]
pub unsafe extern "C" fn grab_begin(node: i32, edges: i32, limits: *const Limits) -> i32 {
    CONTROLLER.with(|state| {
        let mut state = state.borrow_mut();
        if state.buttons == 0 {
            return -1;
        }
        state.script_off();
        let result=state.setup(node, edges, limits.read());
        if result==0 {NATIVE_GRAB.with(|slot|slot.borrow_mut().take());clear_native_preview();}
        result
    })
}
#[no_mangle]
pub extern "C" fn grab_note_shift(held: i32) {
    CONTROLLER.with(|state| {
        let mut state = state.borrow_mut();
        let held = held != 0;
        if held == state.shift {
            return;
        }
        state.shift = held;
        if state.active.is_some() {
            let [x, y] = state.pointer;
            state.zone_check(x, y);
        }
    });
}
/// # Safety
/// On success, outputs point to writable zone and SnapRect storage; UI thread only.
#[no_mangle]
pub unsafe extern "C" fn grab_zone_take(zone: *mut i32, rect: *mut SnapRect) -> i32 {
    CONTROLLER.with(|state| {
        let mut state = state.borrow_mut();
        if !state.zone_pending {
            return 0;
        }
        state.zone_pending = false;
        *zone = state.zone;
        *rect = state.zone_rect;
        1
    })
}
/// # Safety
/// UI-thread, nonreentrant call with no active scene borrow.
#[no_mangle]
pub unsafe extern "C" fn grab_motion(x: f32, y: f32) {
    CONTROLLER.with(|state| state.borrow_mut().motion(x, y));
}
/// # Safety
/// UI thread, nonreentrant. On success, out points to writable GrabEnd storage.
#[no_mangle]
pub unsafe extern "C" fn grab_finish(out: *mut End) -> i32 {
    CONTROLLER.with(|state| {
        if let Some(end) = state.borrow_mut().finish() {
            out.write(end);
            1
        } else {
            0
        }
    })
}
/// # Safety
/// UI-thread, nonreentrant call with no active scene borrow.
#[no_mangle]
pub unsafe extern "C" fn grab_restore() {
    CONTROLLER.with(|state| state.borrow_mut().restore());
}
/// # Safety
/// UI-thread, nonreentrant call with no active scene borrow.
#[no_mangle]
pub unsafe extern "C" fn grab_cancel() {
    CONTROLLER.with(|state| state.borrow_mut().cancel());
    NATIVE_GRAB.with(|slot|slot.borrow_mut().take());
    clear_native_preview();
}
/// # Safety
/// Same UI-thread and readable-limits requirements as grab_begin.
#[no_mangle]
pub unsafe extern "C" fn grab_script_begin(
    node: i32,
    limits: *const Limits,
    rx: f32,
    ry: f32,
    period: f32,
) -> i32 {
    CONTROLLER.with(|state| {
        let mut state = state.borrow_mut();
        if rx < 0.0 || ry < 0.0 || period < 500.0 {
            return -1;
        }
        if state.setup(node, 0, limits.read()) != 0 {
            return -1;
        }
        NATIVE_GRAB.with(|slot|slot.borrow_mut().take());
        clear_native_preview();
        state.script = Script {
            on: true,
            start: -1.0,
            rx,
            ry,
            period,
        };
        backend::lbi_start(rx, ry, period);
        dirty();
        0
    })
}
#[no_mangle]
pub extern "C" fn grab_scripted() -> i32 {
    CONTROLLER.with(|state| {
        let state = state.borrow();
        (state.script.on && state.active.is_some()) as i32
    })
}
/// # Safety
/// UI-thread, nonreentrant call with no active scene borrow.
#[no_mangle]
pub unsafe extern "C" fn grab_script_tick(now: f64) {
    CONTROLLER.with(|state| state.borrow_mut().script_tick(now));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg_attr(miri, ignore = "uses a real settings profile on disk; exercised by native tests")]
    fn native_preview_matches_theme_geometry_order_appearance_and_cleanup() {
        use crate::runtime::native as scene;
        use serde_json::json;
        let root=scene::create(scene::VIEW);let outer=scene::create(scene::VIEW);let inner=scene::create(scene::VIEW);
        assert!(scene::insert(root,outer,0));assert!(scene::insert(outer,inner,0));
        let home=std::env::temp_dir().join(format!("axia-snap-preview-{}",std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let home=home.to_str().unwrap();
        crate::settings::with(home,|s|s.command(&json!({"cmd":"initialize","text":"{\"mode\":\"dark\",\"accent\":\"azul\"}"})));
        let mut owner=crate::winmodel::Session::default();
        owner.debug_load(&[json!({"id":"w","app":"a","x":150,"y":100,"w":300,"h":200,"desktop":1})]);
        let service=owner.desktop_service();
        let facts=json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":800,"work":{"x":0,"y":28,"w":1000,"h":772}}],
            "apps":{"a":{"minSize":[600,100]}},"snap":true,"resizeRevision":1});
        service.borrow_mut().bind_settings(home);
        service.borrow_mut().theme_facts(&facts,true);
        service.borrow_mut().set_native_preview(true);
        assert!(service.borrow_mut().frames.as_mut().unwrap().bind("w",inner,crate::window_frame::Plan::default(),false,false,false,false,false,true,true));
        let plan=json!({"node":outer,"frame":{"x":150,"y":100,"w":300,"h":200},"opts":{}});
        NATIVE_GRAB.with(|slot| *slot.borrow_mut()=Some(NativeGrab {owner:owner.downgrade(),id:"w".into(),plan,edges:0}));
        let raw=SnapRect::new(0.,28.,500.,772.);
        assert_eq!(unsafe {axia_grab_zone_session(0,&raw)},1);
        let preview=scene::first_child(root);assert_ne!(preview,outer);assert_eq!(scene::next_sibling(preview),outer);
        assert_eq!(scene::test_box_style(preview),Some((6.,34.,588.,760.)),"the app minimum adjusts the preview width");
        assert_eq!(scene::test_pointer_mode(preview),Some(1));
        let expected=scene::create(scene::VIEW);
        let style=crate::native_view::style::normalize(&json!({"position":"absolute","left":6,"top":34,"width":588,"height":760,
            "borderRadius":8,"pointerEvents":"none","backgroundColor":"rgba(255,255,255,0.10)","border":"2px solid #0a84ff"}));
        scene::set_style(expected,&crate::native_view::style::diff(&Default::default(),&style));
        unsafe {let a=(*node_get(preview)).s;let b=(*node_get(expected)).s;
            assert_eq!((a.bg,a.border_color,a.border_width,a.radius),(b.bg,b.border_color,b.border_width,b.radius));}
        let sibling=scene::create(scene::VIEW);assert!(scene::insert(root,sibling,0));assert!(scene::insert(root,outer,0));
        refresh_native_preview();assert_eq!(scene::next_sibling(preview),outer,"the preview stays immediately below its window");
        crate::settings::with(home,|s|s.command(&json!({"cmd":"patch","patch":{"mode":"light","accent":"violeta"}})));
        refresh_native_preview();
        let light=crate::native_view::style::normalize(&json!({"position":"absolute","left":6,"top":34,"width":588,"height":760,
            "borderRadius":8,"pointerEvents":"none","backgroundColor":"rgba(255,255,255,0.35)","border":"2px solid #bf5af2"}));
        scene::set_style(expected,&crate::native_view::style::diff(&style,&light));
        unsafe {let a=(*node_get(preview)).s;let b=(*node_get(expected)).s;
            assert_eq!((a.bg,a.border_color,a.border_width,a.radius),(b.bg,b.border_color,b.border_width,b.radius));}
        assert_eq!(unsafe {axia_grab_zone_session(-1,&raw)},1);assert!(!scene::exists(preview));
        assert_eq!(unsafe {axia_grab_zone_session(1,&raw)},1);
        let again=NATIVE_PREVIEW.with(|slot|slot.borrow().as_ref().unwrap().node.0);assert_ne!(again,outer);
        service.borrow_mut().set_native_preview(false);
        assert!(!scene::exists(again));assert_eq!(unsafe {axia_grab_zone_session(0,&raw)},0);
        service.borrow_mut().set_native_preview(true);
        assert_eq!(unsafe {axia_grab_zone_session(0,&raw)},1);
        let cancelled=NATIVE_PREVIEW.with(|slot|slot.borrow().as_ref().unwrap().node.0);
        unsafe {grab_cancel()};assert!(!scene::exists(cancelled));
        NATIVE_GRAB.with(|slot| *slot.borrow_mut()=Some(NativeGrab {owner:owner.downgrade(),id:"w".into(),plan:json!({"node":outer}),edges:0}));
        assert_eq!(unsafe {axia_grab_zone_session(0,&raw)},1);
        let closed=NATIVE_PREVIEW.with(|slot|slot.borrow().as_ref().unwrap().node.0);
        owner.call("close",&[json!({}),json!("w")]).unwrap();refresh_native_preview();
        assert!(!scene::exists(closed),"closing the window removes its preview");
        NATIVE_GRAB.with(|slot|*slot.borrow_mut()=None);
        scene::destroy(expected);scene::destroy(root);let _=std::fs::remove_dir_all(home);
    }
    #[test]
    #[cfg_attr(miri, ignore = "initializes session settings through the filesystem; exercised by native tests")]
    fn session_move_end_matches_legacy_for_snap_detach_and_displays() {
        use serde_json::json;
        let facts=json!({"displays":[
            {"id":1,"x":0,"y":0,"w":1000,"h":800,"work":{"x":0,"y":28,"w":1000,"h":772}},
            {"id":2,"x":1000,"y":0,"w":1000,"h":800,"work":{"x":1000,"y":40,"w":1000,"h":760}}],
            "apps":{},"snap":true});
        let cases=[
            (json!({"id":"w","app":"a","x":100,"y":100,"w":300,"h":200,"desktop":1}),-1,0,50.,30.,0.,0.,150.,130.),
            (json!({"id":"w","app":"a","x":100,"y":100,"w":300,"h":200,"desktop":1}),0,0,900.,0.,0.,0.,1001.,200.),
            (json!({"id":"w","app":"a","x":0,"y":28,"w":500,"h":772,"desktop":1,"snapped":"left","restore":{"x":100,"y":100,"w":300,"h":200}}),-1,1,450.,60.,-200.,-572.,520.,120.),
            (json!({"id":"w","app":"a","x":100,"y":100,"w":300,"h":200,"desktop":1,"maximized":true}),1,1,1100.,30.,-700.,-572.,1998.,200.),
        ];
        for (window,zone,detached,dx,dy,dw,dh,px,py) in cases {
            let start=if window["maximized"]==true {json!({"x":0,"y":28,"w":1000,"h":772})}
                else {json!({"x":window["x"],"y":window["y"],"w":window["w"],"h":window["h"]})};
            let mut native=crate::winmodel::Session::default();
            let mut legacy=crate::winmodel::Session::default();
            native.debug_load(&[window.clone()]);legacy.debug_load(&[window]);
            native.desktop_service().borrow_mut().theme_facts(&facts,true);
            let plan=json!({"node":7,"frame":start,"opts":{}});
            NATIVE_GRAB.with(|slot| *slot.borrow_mut()=Some(NativeGrab {owner:native.downgrade(),id:"w".into(),plan,edges:0}));
            grab_note_pointer(px,py,0);
            let end=End {node:7,edges:0,zone,detached,dx,dy,dw,dh,..End::default()};
            let data=json!({"id":"w","f":start,"edges":0,"zone":crate::snap::Zone::from_index(zone).map(|z|z.name()),
                "detached":detached!=0,"dx":dx,"dy":dy,"dw":dw,"dh":dh,"links":[],"pointer":{"x":px,"y":py}});
            let expected=legacy.call("grabEnd",&[facts.clone(),data]).unwrap();
            assert_eq!(unsafe {axia_grab_finish_session(&end)},1);
            assert_eq!(native.debug_window("w"),legacy.debug_window("w"));
            let effects=native.take_service_effects().unwrap();
            if let Some(assist)=expected["result"]["assist"].as_str() {
                let offer=effects.as_array().unwrap().iter().find(|effect|effect["kind"]=="windowMoveAssist").unwrap();
                assert_eq!(offer["zone"],assist);assert_eq!(offer["display"],expected["result"]["display"]);
            } else {
                assert!(!effects.as_array().unwrap().iter().any(|effect|effect["kind"]=="windowMoveAssist"));
            }
            assert_eq!(unsafe {axia_grab_finish_session(&end)},0);
        }
    }
    #[test]
    #[cfg_attr(miri, ignore = "initializes session settings through the filesystem; exercised by native tests")]
    fn session_move_end_opens_native_assist_after_publishing_window() {
        use serde_json::json;
        let facts=json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":800,"work":{"x":0,"y":28,"w":1000,"h":772}}],
            "apps":{},"snap":true});
        let mut owner=crate::winmodel::Session::default();
        owner.debug_load(&[json!({"id":"w","app":"a","x":100,"y":100,"w":300,"h":200,"desktop":1}),
            json!({"id":"other","app":"b","x":400,"y":100,"w":300,"h":200,"desktop":1})]);
        owner.desktop_service().borrow_mut().theme_facts(&facts,true);
        owner.shell_scene().borrow_mut().set_snap_facts(&facts,true,true);
        let plan=json!({"node":7,"frame":{"x":100,"y":100,"w":300,"h":200},"opts":{}});
        NATIVE_GRAB.with(|slot| *slot.borrow_mut()=Some(NativeGrab {owner:owner.downgrade(),id:"w".into(),plan,edges:0}));
        grab_note_pointer(1.,200.,0);
        let end=End {node:7,edges:0,zone:0,dx:-90.,..End::default()};
        assert_eq!(unsafe {axia_grab_finish_session(&end)},1);
        assert_eq!(owner.debug_window("w")["snapped"],"left");
        let effects=owner.take_service_effects().unwrap();
        let effects=effects.as_array().unwrap();
        assert_eq!(effects[0]["kind"],"windowModel");
        let assist=effects.iter().find(|e|e["kind"]=="snapAssistOpened").unwrap();
        assert_eq!(assist["id"],"w");assert_eq!(assist["display"],1);
        assert!(!effects.iter().any(|e|e["kind"]=="windowMoveAssist"));
    }
    #[test]
    fn session_resize_end_applies_linked_changes_once_and_publishes_state() {
        let mut owner=crate::winmodel::Session::default();
        owner.debug_load(&[serde_json::json!({"id":"left","app":"a","x":0,"y":28,"w":500,"h":700,"desktop":1,"snapped":"left"}),
            serde_json::json!({"id":"right","app":"b","x":500,"y":28,"w":500,"h":700,"desktop":1,"snapped":"right"})]);
        let facts=serde_json::json!({"displays":[{"id":1,"x":0,"y":0,"w":1000,"h":800,"work":{"x":0,"y":28,"w":1000,"h":700}}],"apps":{},"snap":true});
        owner.desktop_service().borrow_mut().theme_facts(&facts,true);
        let plan=serde_json::json!({"node":7,"frame":{"x":0,"y":28,"w":500,"h":700},"opts":{"links":[{"id":"right","node":8}]}});
        let set_owner=|| NATIVE_GRAB.with(|slot| *slot.borrow_mut()=Some(NativeGrab {owner:owner.downgrade(),id:"left".into(),plan:plan.clone(),edges:8}));
        let mut end=End {node:7,edges:8,dw:20.,nlinks:2,..End::default()};
        end.links[0]=EndLink {node:8,dx:20.,dw:-20.,..EndLink::default()};
        end.links[1]=EndLink {node:9,dx:100.,..EndLink::default()};
        set_owner();
        assert_eq!(unsafe {axia_grab_finish_session(&end)},1);
        let state=owner.reader();let state=state.read();
        let left=state.window("left").unwrap();let right=state.window("right").unwrap();
        assert_eq!(left.frame().w,520.);assert_eq!((right.frame().x,right.frame().w),(520.,480.));
        drop(state);
        let effects=owner.take_service_effects().unwrap();
        assert_eq!(effects[0]["kind"],"windowModel");
        assert_eq!(unsafe {axia_grab_finish_session(&end)},0,"completion is consumed once");
        set_owner();owner.desktop_service().borrow_mut().theme_facts(&facts,false);
        assert_eq!(unsafe {axia_grab_finish_session(&end)},0,"missing current theme facts keep the compatibility path");
        set_owner();end.node=99;
        assert_eq!(unsafe {axia_grab_finish_session(&end)},0,"unrelated completions must not use this session");
        set_owner();unsafe {grab_cancel()};
        assert!(NATIVE_GRAB.with(|slot|slot.borrow().is_none()),"cancel discards the session owner");
        let orphan=crate::winmodel::Session::default();
        let weak=orphan.downgrade();drop(orphan);
        NATIVE_GRAB.with(|slot| *slot.borrow_mut()=Some(NativeGrab {owner:weak,id:"gone".into(),plan:plan.clone(),edges:8}));
        end.node=7;assert_eq!(unsafe {axia_grab_finish_session(&end)},1,"a destroyed context must not fall through to another session");
    }
    #[test]
    fn resize_plan_limits_match_bridge_clamps_and_link_limit() {
        let links:Vec<_>=(1..=10).map(|node|serde_json::json!({"node":node,"inset":90,"minW":12,"minH":9000})).collect();
        let plan=serde_json::json!({"node":42,"opts":{"inset":6,"minW":10,"minH":9000,"minTop":-200000,
            "areas":[{"x":-10,"y":20,"w":100},{"x":100,"y":30,"w":200}],"links":links,
            "area":{"x":-0.125,"y":20,"w":100.5,"h":200}}});
        let (node,lim)=resize_limits(&plan).unwrap();
        assert_eq!(node,42);assert_eq!((lim.inset,lim.min_w,lim.min_h,lim.min_top),(6.,32.,8192.,-100000.));
        assert_eq!(lim.nareas,2);assert_eq!((lim.ax[0],lim.ay[1],lim.aw[1]),(-10.,30.,200.));
        assert_eq!(lim.nlinks,8);assert_eq!((lim.links[0].node,lim.links[0].inset,lim.links[0].min_w,lim.links[0].min_h),(1,64.,32.,8192.));
        assert_eq!(lim.area,SnapRect::new(-0.125,20.,100.5,200.));
        let mut no_area=plan.clone();no_area["opts"]["area"]["w"]=serde_json::json!(0);
        assert_eq!(resize_limits(&no_area).unwrap().1.nlinks,0);
        assert!(!begin_resize(&plan,3));assert!(!begin_resize(&plan,0));
    }
    #[test]
    fn move_plan_limits_match_bridge_snap_and_detach_bounds() {
        let display=serde_json::json!({"x":-200000,"y":2,"w":1000,"h":800,"work":{"x":-5,"y":30,"w":990,"h":770}});
        let plan=serde_json::json!({"node":42,"opts":{"snap":vec![display;10],"detach":{"w":20000,"h":300}}});
        let (_,lim)=resize_limits(&plan).unwrap();
        assert_eq!(lim.nsnap,8);
        assert_eq!(lim.snap[0].bounds,SnapRect::new(-100000.,2.,1000.,800.));
        assert_eq!(lim.snap[0].work,SnapRect::new(-5.,30.,990.,770.));
        assert_eq!((lim.detach_w,lim.detach_h),(16384.,300.));
        let mut small=plan.clone();small["opts"]["detach"]["h"]=serde_json::json!(31);
        let (_,lim)=resize_limits(&small).unwrap();
        assert_eq!((lim.detach_w,lim.detach_h),(0.,0.));
    }
    #[test]
    fn zone_release_keeps_last_rectangle_for_the_pending_hide_notification() {
        let start = GrabStart {
            node: SnapRect::new(100.0, 100.0, 320.0, 240.0),
            ..GrabStart::default()
        };
        let displays = [SnapDisplay {
            bounds: SnapRect::new(0.0, 0.0, 1280.0, 800.0),
            work: SnapRect::new(0.0, 28.0, 1280.0, 752.0),
        }];
        let mut controller = Controller::default();
        controller.active = Some(Active {
            node: 1,
            edges: 0,
            pointer: [150.0, 120.0],
            geometry: Grab::new(start),
            zones: Some(DragZones::new(&displays)),
            linked: None,
            members: Vec::new(),
            start: Vec::new(),
            out: Vec::new(),
        });
        controller.zone_check(0.0, 400.0);
        assert_eq!(controller.zone, 0);
        assert_eq!(controller.zone_rect.w, 640.0);
        controller.shift = true;
        controller.zone_check(0.0, 400.0);
        assert_eq!(controller.zone, 9);
        assert_eq!(controller.zone_rect.w, 427.0);
        let previous = controller.zone_rect;
        controller.zone_pending = false;
        unsafe {
            controller.end();
        }
        assert!(controller.active.is_none());
        assert_eq!(controller.zone, -1);
        assert!(controller.zone_pending);
        assert_eq!(controller.zone_rect, previous);
        // Style restoration uses C numeric equality, including signed zero.
        assert!(same(Dim { v: -0.0, unit: 1 }, Dim { v: 0.0, unit: 1 }));
        assert!(!same(
            Dim {
                v: f32::NAN,
                unit: 1
            },
            Dim {
                v: f32::NAN,
                unit: 1
            }
        ));
    }
    // Native ABI/scene integration uses a child because the exported UI state is
    // confined to one UI thread. The pure test above also runs under Miri.
    #[cfg(not(miri))]
    #[test]
    fn process_contract() {
        if std::env::var_os("AXIA_WINDOW_GRAB_TEST_CHILD").is_none() {
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "runtime::window_grab::tests::process_contract",
                    "--nocapture",
                ])
                .env("AXIA_WINDOW_GRAB_TEST_CHILD", "1")
                .output()
                .unwrap();
            assert!(
                child.status.success(),
                "{} {}",
                String::from_utf8_lossy(&child.stdout),
                String::from_utf8_lossy(&child.stderr)
            );
            return;
        }
        unsafe {
            ptr::addr_of_mut!(state::ui.width).write(1280.0);
            ptr::addr_of_mut!(state::ui.height).write(800.0);
            let node = crate::runtime::node_new(0);
            assert!(!node.is_null());
            let id = (*node).id;
            (*node).s.absolute = 1;
            (*node).x = 100.0;
            (*node).ax = 100.0;
            (*node).y = 100.0;
            (*node).ay = 100.0;
            (*node).w = 320.0;
            (*node).h = 240.0;
            (*node).s.pos[0] = Dim { v: 50.0, unit: 2 };
            (*node).s.pos[1] = px(100.0);
            (*node).s.width = Dim { v: 30.0, unit: 2 };
            (*node).s.height = Dim::default();
            let limits = Limits {
                inset: 6.0,
                min_w: 160.0,
                min_h: 100.0,
                min_top: 28.0,
                ..Limits::default()
            };
            grab_note_pointer(120.0, 130.0, 1);
            assert_eq!(grab_begin(id, 0, &limits), 0);
            grab_note_pointer(160.0, 180.0, 1);
            grab_motion(160.0, 180.0);
            assert_eq!((*node).s.pos[0].v, 140.0);
            assert_eq!((*node).s.pos[1].v, 150.0);
            grab_note_pointer(160.0, 180.0, 0);
            let mut end = End::default();
            assert_eq!(grab_finish(&mut end), 1);
            assert_eq!((end.dx, end.dy, end.dw, end.dh), (40.0, 50.0, 0.0, 0.0));
            grab_restore();
            assert_eq!((*node).s.pos[0].unit, 2);
            assert_eq!((*node).s.width.unit, 2);
            assert_eq!((*node).s.height.unit, 0);
            let moving=serde_json::json!({"node":id,"opts":{"inset":6,"minW":160,"minH":100,"minTop":28}});
            assert!(!begin_move(&moving),"a real button must be held");
            let mut moving_owner=crate::winmodel::Session::default();
            moving_owner.debug_load(&[serde_json::json!({"id":"window","app":"a","x":100,"y":100,"w":320,"h":240,"desktop":1})]);
            let move_facts=serde_json::json!({"displays":[{"id":1,"x":0,"y":0,"w":1280,"h":800,"work":{"x":0,"y":28,"w":1280,"h":772}}],"apps":{}});
            moving_owner.desktop_service().borrow_mut().theme_facts(&move_facts,true);
            let moving=serde_json::json!({"node":id,"frame":{"x":100,"y":100,"w":320,"h":240},"opts":{"inset":6,"minW":160,"minH":100,"minTop":28}});
            grab_note_pointer(120.,130.,1);
            assert!(begin_session_move(&moving_owner,"window",moving));
            grab_motion(150.,150.);
            grab_note_pointer(150.,150.,0);
            let mut moved=End::default();assert_eq!(grab_finish(&mut moved),1);
            assert_eq!((moved.dx,moved.dy),(30.,20.));grab_restore();
            assert_eq!(axia_grab_finish_session(&moved),1);
            let frame=moving_owner.reader().read().window("window").unwrap().frame();
            assert_eq!((frame.x,frame.y),(130.,120.));
            // Exercise the atomic ABI through a real session binding and controller.
            let inner=crate::runtime::native::create(crate::runtime::native::VIEW);
            assert!(crate::runtime::native::insert(id,inner,0));
            let service=moving_owner.desktop_service();
            let home=std::env::temp_dir().join(format!("axia-atomic-grab-{}",std::process::id()));
            std::fs::create_dir_all(&home).unwrap();
            service.borrow_mut().bind_settings(home.to_str().unwrap());
            let mut atomic_facts=move_facts.clone();atomic_facts["resizeRevision"]=serde_json::json!(1);
            service.borrow_mut().theme_facts(&atomic_facts,true);
            assert!(service.borrow_mut().frames.as_mut().unwrap().bind("window",inner,crate::window_frame::Plan::default(),false,false,false,false,false,false,true));
            let plan=service.borrow().move_plan("window",true).unwrap();
            let stamp=serde_json::json!({"node":plan["node"],"inset":plan["opts"]["inset"],"revision":plan["revision"],
                "factsRevision":plan["factsRevision"],"raw":plan["raw"],"maximized":plan["maximized"]}).to_string();
            let win=std::ffi::CString::new("window").unwrap();
            grab_note_pointer(150.,150.,1);
            let reply=crate::winmodel::axia_windows_start_frame_move(&moving_owner,win.as_ptr(),stamp.as_ptr().cast(),stamp.len(),1);
            assert!(!reply.is_null());
            let result:serde_json::Value=serde_json::from_slice(std::ffi::CStr::from_ptr(reply).to_bytes()).unwrap();
            crate::winmodel::axia_winmodel_free(reply);
            assert_eq!(result["node"],id);
            grab_motion(160.,160.);grab_note_pointer(160.,160.,0);
            let mut finished=End::default();assert_eq!(grab_finish(&mut finished),1);grab_restore();
            assert_eq!(axia_grab_finish_session(&finished),1);
            let frame=moving_owner.reader().read().window("window").unwrap().frame();
            assert_eq!((frame.x,frame.y),(140.,130.));
            assert!(service.borrow_mut().frames.as_mut().unwrap().bind("window",inner,crate::window_frame::Plan::default(),false,false,false,true,false,false,true));
            service.borrow_mut().set_atomic_resize(true);
            let plan=service.borrow_mut().prepare_resize("window").unwrap();
            let stamp=serde_json::json!({"node":plan["node"],"inset":plan["opts"]["inset"],"factsRevision":plan["factsRevision"],
                "active":plan["active"],"overview":plan["overview"],"frame":plan["frame"],"windows":plan["windows"],
                "bindings":[{"id":"window","node":plan["node"],"inset":plan["opts"]["inset"]}]}).to_string();
            grab_note_pointer(420.,200.,1);
            let reply=crate::winmodel::axia_windows_start_frame_resize(&moving_owner,win.as_ptr(),8,stamp.as_ptr().cast(),stamp.len());
            assert!(!reply.is_null());
            let result:serde_json::Value=serde_json::from_slice(std::ffi::CStr::from_ptr(reply).to_bytes()).unwrap();
            crate::winmodel::axia_winmodel_free(reply);
            assert_eq!(result["node"],id);assert_eq!(result["links"],serde_json::json!([]));
            grab_motion(430.,200.);grab_note_pointer(430.,200.,0);
            let mut resized=End::default();assert_eq!(grab_finish(&mut resized),1);grab_restore();
            assert_eq!(axia_grab_finish_session(&resized),1);
            assert_eq!(moving_owner.reader().read().window("window").unwrap().frame().w,330.);
            let _=std::fs::remove_dir_all(home);
            let resize=serde_json::json!({"node":id,"frame":{"x":100,"y":100,"w":320,"h":240},"opts":{"inset":6,"minW":160,"minH":100,"minTop":28,"areas":[]}});
            let mut owner=crate::winmodel::Session::default();
            owner.debug_load(&[serde_json::json!({"id":"window","app":"a","x":100,"y":100,"w":320,"h":240,"desktop":1})]);
            let facts=serde_json::json!({"displays":[{"id":1,"x":0,"y":0,"w":1280,"h":800,"work":{"x":0,"y":28,"w":1280,"h":772}}],"apps":{}});
            owner.desktop_service().borrow_mut().theme_facts(&facts,true);
            assert!(!begin_resize(&resize,8),"a real button must be held");
            grab_note_pointer(420.,200.,1);
            assert!(begin_session_resize(&owner,"window",resize,8));
            grab_motion(460.,200.);
            grab_note_pointer(460.,200.,0);
            let mut resized=End::default();assert_eq!(grab_finish(&mut resized),1);
            assert_eq!(resized.dw,40.);grab_restore();
            assert_eq!(axia_grab_finish_session(&resized),1);
            assert_eq!(owner.reader().read().window("window").unwrap().frame().w,360.);
            grab_note_pointer(120.0, 130.0, 1);
            assert_eq!(grab_begin(id, 0, &limits), 0);
            crate::runtime::node_destroy(node);
            grab_motion(130.0, 140.0);
            assert_eq!(grab_active(), 0);
        }
    }
}
