//! What a window's frame looks like: its border, radius, shadow and background. The theme used to
//! compute this in React (`themes/default/components/Window.jsx`) and hand it to `<WindowShell>`; now
//! the session paints it on the window's node, the one `bindFx` already gives it, and again whenever the
//! window or the profile changes. The look is the same, rule for rule:
//!   - a window drawn by the theme: its radius (the native style's, 12 if it has none), the palette's
//!     background and border, and a shadow that is deeper while the window has the focus;
//!   - an application that is transparent (the Terminal): nothing behind its border, so the border is
//!     laid over the title bar's colour and drawn opaque;
//!   - a client that draws its own frame (`args.csd`) has only the shadow, and one that the theme
//!     frames itself (`ownFrame`) also gets the radius and the clipping;
//!   - a maximized window that is not fullscreen has square top corners and a 12 px bottom ones.
use crate::{native_view::style, runtime::native as scene, winmodel::WindowState};
use axia_state::{Reader, Subscription};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::cell::RefCell;

#[derive(Clone)]
struct GripTarget { generation:u64, id:String, edges:i32, owner:crate::winmodel::WeakSession }
thread_local! { static GRIPS:RefCell<BTreeMap<i32,GripTarget>> = RefCell::new(BTreeMap::new()); }

/// Handle a press on a session-owned resize zone before it reaches React. The
/// adapter starts the grab using these limits or its compatibility fallback.
pub(crate) fn grip_pointer(kind:&str, target:i32) -> bool {
    let grip = GRIPS.with(|grips|grips.borrow().get(&target).cloned());
    let Some(grip) = grip.filter(|g|scene::generation(target)==Some(g.generation)) else { return false; };
    if kind == "down" {
        if let Some(mut owner) = grip.owner.upgrade() {
            let reader = owner.reader();
            let state = reader.read();
            let valid = state.window(&grip.id).is_some_and(|w|!w.maximized()) && state.overview_place(&grip.id).is_none();
            drop(state);
            if valid {
                if let Ok(reply) = owner.call("focus",&[json!({}),json!(grip.id)]) {
                    let mut effects=Vec::new();
                    if reply["state"].is_object() { effects.push(json!({"kind":"windowModel","reply":reply})); }
                    let service=owner.desktop_service();
                    let (plan,atomic)={let mut service=service.borrow_mut();
                        let plan=service.prepare_resize(&grip.id);let atomic=service.atomic_resize() && plan.is_some();(plan,atomic)};
                    let mut effect=json!({"kind":"shellResize","id":grip.id,"edges":grip.edges});
                    if atomic {effect["atomic"]=json!(true);}
                    else if let Some(plan)=plan { effect["plan"]=plan; }
                    effects.push(effect);
                    owner.queue_service_effects(effects);
                }
            }
        }
    }
    true
}

struct Grips { nodes:Vec<Binding> }
impl Drop for Grips {
    fn drop(&mut self) {
        for binding in self.nodes.drain(..) {
            let _ = GRIPS.try_with(|grips| { let mut grips=grips.borrow_mut();
                if grips.get(&binding.node).is_some_and(|g|g.generation==binding.generation) { grips.remove(&binding.node); }
            });
            if scene::alive() && Frames::valid(binding) { scene::destroy(binding.node); }
        }
    }
}
fn create_grips(parent:i32, id:&str, owner:crate::winmodel::WeakSession) -> Option<Grips> {
    let definitions = [
        (1,"ns-resize",json!({"left":16,"right":16,"top":0,"height":9})),
        (2,"ns-resize",json!({"left":16,"right":16,"bottom":0,"height":9})),
        (4,"ew-resize",json!({"top":16,"bottom":16,"left":0,"width":9})),
        (8,"ew-resize",json!({"top":16,"bottom":16,"right":0,"width":9})),
        (5,"nwse-resize",json!({"left":0,"top":0,"width":16,"height":16})),
        (10,"nwse-resize",json!({"right":0,"bottom":0,"width":16,"height":16})),
        (9,"nesw-resize",json!({"right":0,"top":0,"width":16,"height":16})),
        (6,"nesw-resize",json!({"left":0,"bottom":0,"width":16,"height":16})),
    ];
    let mut grips = Grips {nodes:Vec::new()};
    for (edges,cursor,mut look) in definitions {
        let node = scene::create(scene::VIEW);
        let Some(generation) = scene::generation(node) else { if node>0 {scene::destroy(node);} return None; };
        let binding = Binding {node,generation};
        grips.nodes.push(binding);
        look["position"] = json!("absolute"); look["cursor"] = json!(cursor);
        let props=style::normalize(&look);
        scene::set_style(node,&style::diff(&style::Props::new(),&props));
        if !scene::insert(parent,node,0) {return None;}
        GRIPS.with(|grips|grips.borrow_mut().insert(node,GripTarget {generation,id:id.to_owned(),edges,owner:owner.clone()}));
    }
    Some(grips)
}

/// How the theme frames this window, told once when its node is bound.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Plan {
    /// The application draws no frame of its own that the theme should leave alone: the theme frames it.
    pub own: bool,
    /// The application's background is transparent.
    pub transparent: bool,
}

/// A colour laid over an opaque one, as one opaque colour (`solidOver` of sdk/theme.js).
pub(crate) fn solid_over(rgba: &str, hex: &str) -> String {
    let inner = rgba.trim().strip_prefix("rgba(").or_else(|| rgba.trim().strip_prefix("rgb(")).and_then(|s| s.strip_suffix(')'));
    let parts: Option<Vec<f64>> = inner.map(|s| s.split(',').map(|p| p.trim().parse::<f64>()).collect::<Result<_, _>>().ok()).unwrap_or(None);
    let hex = hex.strip_prefix('#').filter(|h| h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()));
    let (Some(parts), Some(hex)) = (parts, hex) else { return rgba.to_owned() };
    if parts.len() < 3 || parts.len() > 4 {
        return rgba.to_owned();
    }
    let alpha = parts.get(3).copied().unwrap_or(1.);
    let channel = |i: usize| {
        let under = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap_or(0) as f64;
        (parts[i] * alpha + under * (1. - alpha)).round()
    };
    format!("rgb({}, {}, {})", channel(0), channel(1), channel(2))
}

/// The frame's style, from the window's state and the palettes: `shell` is the theme's, `app` the native
/// application style's (its `nativeStyle` says whether the profile uses it).
pub(crate) fn style_of(plan: Plan, csd: bool, focused: bool, maximized: bool, fullscreen: bool, shell: &Value, app: &Value, files_chrome: &Value) -> Value {
    let mut out = serde_json::Map::new();
    let shadow = |deep: &str, shallow: &str| if focused { deep.to_owned() } else { shallow.to_owned() };
    if csd || plan.own {
        out.insert("boxShadow".into(), json!(shadow("0 24px 56px rgba(0,0,0,0.5)", "0 10px 28px rgba(0,0,0,0.3)")));
        if plan.own {
            out.insert("borderRadius".into(), json!(if maximized { 0 } else { 12 }));
            out.insert("overflow".into(), json!("hidden"));
        }
    } else {
        // the frame the native style asks for: a files dialog brings its own, otherwise the profile's
        let (chrome, tokens) = if files_chrome["schema"] == 1 && files_chrome["buttons"].is_array() {
            (Some(files_chrome.clone()), files_chrome["tokens"].is_object().then(|| &files_chrome["tokens"]))
        } else if app["nativeStyle"] == "adwaita" {
            (Some(crate::native_style::frame_layout(app)), Some(app))
        } else {
            (None, None)
        };
        let chrome = chrome.filter(|c| c["schema"] == 1 && c["buttons"].is_array());
        // the palette: the shell's, over which the native style's own colours go
        let colour = |key: &str| tokens.and_then(|t| t[key].as_str()).or_else(|| shell[key].as_str()).unwrap_or("").to_owned();
        let border = colour("windowBorder");
        let radius = if maximized { json!(0) } else { chrome.as_ref().map_or(json!(12), |c| if c["radius"].is_null() { json!(12) } else { c["radius"].clone() }) };
        let deep = chrome.as_ref().and_then(|c| c["shadowFocused"].as_str().filter(|s| !s.is_empty())).unwrap_or("0 24px 56px rgba(0,0,0,0.55)");
        let shallow = chrome.as_ref().and_then(|c| c["shadowInactive"].as_str().filter(|s| !s.is_empty())).unwrap_or("0 10px 28px rgba(0,0,0,0.32)");
        out.insert("borderRadius".into(), radius);
        out.insert("backgroundColor".into(), json!(if plan.transparent { "transparent".to_owned() } else { colour("windowBg") }));
        out.insert("overflow".into(), json!("hidden"));
        out.insert("border".into(), json!(format!("1px solid {}", if plan.transparent { solid_over(&border, &colour("titleBg")) } else { border })));
        out.insert("boxShadow".into(), json!(shadow(deep, shallow)));
    }
    if maximized && !fullscreen {
        for (key, value) in [("borderRadius", 0), ("borderTopLeftRadius", 0), ("borderTopRightRadius", 0), ("borderBottomLeftRadius", 12), ("borderBottomRightRadius", 12)] {
            out.insert(key.into(), json!(value));
        }
        out.insert("overflow".into(), json!("hidden"));
    }
    Value::Object(out)
}

#[derive(Clone, Copy)]
struct Binding {
    node: i32,
    generation: u64,
}
struct Frame {
    binding: Binding,
    plan: Plan,
    native_placeholder: bool,
    native_visibility: bool,
    leaving: bool,
    native_grips: bool,
    native_overview_input: bool,
    native_geometry: bool,
    resizable: bool,
    grips: Option<Grips>,
    outer: Option<Binding>,
    visible: Option<bool>,
    overview_input: Option<bool>,
    outer_geometry: Option<(f64,f64,f64,f64)>,
    placeholder: Option<PlaceholderMount>,
    applied: style::Props,
}

struct PlaceholderMount { binding: Binding, handle: u32 }
impl Drop for PlaceholderMount {
    fn drop(&mut self) {
        crate::native_view::unmount_if_alive(self.handle);
        if scene::alive() && Frames::valid(self.binding) { scene::destroy(self.binding.node); }
    }
}

/// The window nodes whose frame the session paints.
pub struct Frames {
    windows: Reader<WindowState>,
    shell: crate::native_style::appearance::Source,
    app: crate::native_style::appearance::Source,
    home: String,
    grip_owner: Option<crate::winmodel::WeakSession>,
    projection: Reader<Option<Value>>,
    projection_changes: Subscription,
    geometry: Reader<Option<Value>>,
    geometry_changes: Subscription,
    geometry_cache: Option<crate::winmodel::Facts>,
    frames: BTreeMap<String, Frame>,
    /// What changed since the frames were last painted: a window, the focus, the profile.
    dirty: bool,
}

impl Frames {
    pub fn new(windows: Reader<WindowState>, home: &str, projection: Reader<Option<Value>>, geometry: Reader<Option<Value>>) -> Self {
        let projection_changes = projection.subscribe();
        let geometry_changes = geometry.subscribe();
        let geometry_cache=geometry.read().as_ref().map(crate::winmodel::Facts::from_value);
        Self {
            windows,
            shell: crate::native_style::appearance::Source::new_shell(home),
            app: crate::native_style::appearance::Source::new(home),
            home: home.to_owned(), grip_owner:None, projection, projection_changes, geometry, geometry_changes, geometry_cache,
            frames: BTreeMap::new(),
            dirty: true,
        }
    }
    fn valid(binding: Binding) -> bool {
        scene::generation(binding.node) == Some(binding.generation)
    }
    pub(crate) fn set_grip_owner(&mut self, owner:crate::winmodel::WeakSession) { self.grip_owner=Some(owner); }
    pub(crate) fn owns_grips(&self) -> bool { self.grip_owner.as_ref().and_then(|owner|owner.upgrade()).is_some() }
    pub(crate) fn owns_geometry(&self, id:&str, outer:i32) -> bool {
        self.frames.get(id).is_some_and(|frame| frame.native_geometry && Self::valid(frame.binding)
            && scene::parent(frame.binding.node)==outer && scene::generation(outer).is_some())
    }
    /// Prepare the same limits as the SDK, only when every linked frame is
    /// bound here. The adapter can fall back for external or stale bindings.
    pub(crate) fn resize_plan(&self, id:&str, facts:&crate::winmodel::Facts) -> Option<Value> {
        let state=self.windows.read();
        let window=state.window(id)?;
        if window.maximized() || window.fullscreen() || state.overview_place(id).is_some() { return None; }
        let frame=self.frames.get(id)?;
        if !frame.native_grips { return None; }
        let binding=Self::grab_binding(frame,&window,&state)?;
        let rect=window.frame();
        if ![rect.x,rect.y,rect.w,rect.h].iter().all(|n|n.is_finite()) { return None; }
        let area=facts.work(facts.display_for(rect))?;
        let (min_w,min_h)=facts.grab_min_size(window.app())?;
        let mut options=json!({"inset":binding.1,"minW":min_w,"minH":min_h,"minTop":area.y,"areas":facts.grab_areas()});
        let mut links=Vec::new();
        if facts.grab_snap() && window.grab_snapped()? {
            for other in state.windows().filter(|w|w.id()!=id && !w.minimized() && !w.fullscreen() && !w.pip()
                && w.desktop()==state.active_desktop()) {
                if !other.grab_snapped()? { continue; }
                if !facts.same_display(rect,other.frame()) { continue; }
                let (node,inset)=Self::grab_binding(self.frames.get(other.id())?,&other,&state)?;
                let (min_w,min_h)=facts.grab_min_size(other.app())?;
                links.push(json!({"id":other.id(),"node":node,"inset":inset,"minW":min_w,"minH":min_h}));
            }
            if links.len()>8 { links.drain(..links.len()-8); }
        }
        if !links.is_empty() { options["links"]=json!(links); options["area"]=area.to_value(); }
        let windows:Vec<_>=state.windows().map(|w|json!({"id":w.id(),"rev":w.revision()})).collect();
        Some(json!({"node":binding.0,"opts":options,"frame":rect.to_value(),
            "windows":windows,"active":state.active_desktop(),"overview":state.overview()}))
    }
    /// Prepare the title-bar move from synchronized facts. The JS adapter
    /// validates its live node before handing these limits to the grabber.
    pub(crate) fn move_plan(&self, id:&str, facts:&crate::winmodel::Facts, allow_snap:bool) -> Option<Value> {
        let state=self.windows.read();let window=state.window(id)?;
        if window.fullscreen() || state.overview_place(id).is_some() {return None;}
        let frame=self.frames.get(id)?;
        let (node,inset)=Self::grab_binding(frame,&window,&state)?;
        let raw=window.frame();
        if ![raw.x,raw.y,raw.w,raw.h].iter().all(|v|v.is_finite()) {return None;}
        let area=facts.work(facts.display_for(raw))?;
        let (min_w,min_h)=facts.grab_min_size(window.app())?;
        let mut opts=json!({"inset":inset,"minW":min_w,"minH":min_h,"minTop":area.y,"areas":facts.grab_areas()});
        if facts.grab_snap() && allow_snap {opts["snap"]=json!(facts.grab_displays());}
        if let Some((w,h))=window.grab_detach_size()? {opts["detach"]=json!({"w":w+2.*inset as f64,"h":h+2.*inset as f64});}
        let visible=if window.maximized() {area} else {raw};
        Some(json!({"node":node,"opts":opts,"raw":raw.to_value(),"frame":visible.to_value(),"maximized":window.maximized(),"revision":window.revision()}))
    }
    fn grab_binding(frame:&Frame, window:&crate::winmodel::Window<'_>, state:&WindowState) -> Option<(i32,i32)> {
        if !Self::valid(frame.binding) { return None; }
        let node=scene::parent(frame.binding.node);
        scene::generation(node)?;
        let inset=if (frame.resizable || frame.native_grips) && !window.maximized() && state.overview_place(window.id()).is_none() {6} else {0};
        Some((node,inset))
    }
    /// Binds a window's node (0 unbinds it) and paints it.
    pub fn bind(&mut self, id: &str, node: i32, plan: Plan, native_placeholder: bool, native_visibility: bool, leaving: bool, native_grips: bool, native_overview_input: bool, native_geometry: bool, resizable: bool) -> bool {
        if let Some(old)=self.frames.remove(id) {
            let new_parent=if node>0 {scene::parent(node)} else {0};
            if old.native_overview_input && old.overview_input==Some(true) {
                if let Some(outer)=old.outer.filter(|outer|outer.node!=new_parent && Self::valid(*outer)) {
                    scene::set_style(outer.node,&[("pointerEvents",None)]);
                }
            }
        }
        if node == 0 {
            return true;
        }
        let Some(generation) = scene::generation(node) else { return false };
        if !self.windows.read().windows().any(|w| w.id() == id) {
            return false;
        }
        let parent = scene::parent(node);
        let outer = scene::generation(parent).map(|generation|Binding {node:parent,generation});
        self.frames.insert(id.to_owned(), Frame { binding: Binding { node, generation }, plan, native_placeholder, native_visibility, leaving, native_grips, native_overview_input, native_geometry, resizable, grips:None, outer, visible: None, overview_input: None, outer_geometry:None, placeholder: None, applied: style::Props::new() });
        self.dirty = true;
        self.paint();
        true
    }
    /// Paints again what changed since the last time.
    pub fn paint(&mut self) {
        let (shell_changed, app_changed) = (self.shell.pending(), self.app.pending());
        let projection_changed = self.projection_changes.take().is_some();
        let geometry_changed=self.geometry_changes.take().is_some();
        if geometry_changed {self.geometry_cache=self.geometry.read().as_ref().map(crate::winmodel::Facts::from_value);}
        self.dirty |= shell_changed || app_changed || projection_changed || geometry_changed;
        if !self.dirty || self.frames.is_empty() {
            return;
        }
        self.dirty = false;
        let (shell, app) = (self.shell.current(), self.app.current());
        let state = self.windows.read();
        let projection = self.projection.read();
        let geometry = self.geometry_cache.as_ref();
        let focused = state.focused_window().map(str::to_owned);
        self.frames.retain(|id, frame| Self::valid(frame.binding) && state.windows().any(|w| w.id() == id));
        for (id, frame) in &mut self.frames {
            let Some(window) = state.window(id) else { continue };
            let outer_node = scene::parent(frame.binding.node);
            let wants_grips = frame.native_grips && !window.maximized() && state.overview_place(id).is_none() && self.grip_owner.is_some() && scene::exists(outer_node);
            if frame.grips.as_ref().is_some_and(|grips|!wants_grips || grips.nodes.iter().any(|binding|!Self::valid(*binding) || scene::parent(binding.node)!=outer_node)) { frame.grips=None; }
            if wants_grips && frame.grips.is_none() {
                frame.grips = create_grips(outer_node,id,self.grip_owner.as_ref().unwrap().clone());
            }
            if frame.native_visibility || frame.native_overview_input || frame.native_geometry {
                let parent = scene::parent(frame.binding.node);
                let outer = scene::generation(parent).map(|generation|Binding {node:parent,generation});
                if frame.outer.map(|binding|(binding.node,binding.generation)) != outer.map(|binding|(binding.node,binding.generation)) {
                    if frame.native_overview_input && frame.overview_input==Some(true) {
                        if let Some(old)=frame.outer.filter(|binding|Self::valid(*binding)) {
                            scene::set_style(old.node,&[("pointerEvents",None)]);
                        }
                    }
                    frame.outer = outer;
                    frame.visible = None;
                    frame.overview_input = None;
                    frame.outer_geometry = None;
                }
            }
            if frame.native_visibility {
                let visible = (window.pip() || window.desktop() == state.active_desktop())
                    && (!window.minimized() || state.overview_place(id).is_some() || frame.leaving);
                if frame.visible != Some(visible) {
                    if let Some(outer) = frame.outer {
                        scene::set_style(outer.node,&[("display",Some(&scene::Prop::Str(if visible {"flex"} else {"none"}.into())))]);
                        frame.visible = Some(visible);
                    }
                }
            }
            if frame.native_overview_input {
                let overview = state.overview_place(id).is_some();
                if frame.overview_input != Some(overview) {
                    if let Some(outer) = frame.outer {
                        let pass=scene::Prop::Str("box-none".into());
                        scene::set_style(outer.node,&[("pointerEvents",overview.then_some(&pass))]);
                        frame.overview_input=Some(overview);
                    }
                }
            }
            let args = window.args();
            let files_chrome = if window.app() == "files" { &args["nativeChrome"] } else { &Value::Null };
            let mut look = style_of(frame.plan, truthy(&args["csd"]), focused.as_deref() == Some(id.as_str()),
                window.maximized(), window.fullscreen(), &shell, &app, files_chrome);
            if frame.native_geometry {
                let margin=if frame.resizable && !window.maximized() && state.overview_place(id).is_none() {6.} else {0.};
                look["left"]=json!(margin);look["top"]=json!(margin);look["right"]=json!(margin);look["bottom"]=json!(margin);
                if let Some(facts)=geometry {
                    let mut rect=window.frame();
                    if window.maximized() { if let Some(work)=facts.work(facts.display_for(rect)) {rect=work;} }
                    let outer=(rect.x-margin,rect.y-margin,rect.w+2.*margin,rect.h+2.*margin);
                    if frame.outer_geometry!=Some(outer) {
                        if let Some(binding)=frame.outer {
                            let vals=[scene::Prop::Num(outer.0),scene::Prop::Num(outer.1),scene::Prop::Num(outer.2),scene::Prop::Num(outer.3)];
                            scene::set_style(binding.node,&[("left",Some(&vals[0])),("top",Some(&vals[1])),("width",Some(&vals[2])),("height",Some(&vals[3]))]);
                            frame.outer_geometry=Some(outer);
                        }
                    }
                }
            }
            // the Overview draws the window smaller, from its top left corner
            if let Some(place) = state.overview_place(id) {
                look["transform"] = json!(format!("translate({}px, {}px) scale({})", place.dx, place.dy, place.scale));
                look["transformOrigin"] = json!("left top");
            }
            let next = style::normalize(&look);
            let changes = style::diff(&frame.applied, &next);
            scene::set_style(frame.binding.node, &changes);
            frame.applied = next;
            let wanted = frame.native_placeholder && state.overview() && window.minimized() && window.surface()
                && projection.as_ref().and_then(|state|crate::native_view::overview_placeholder::eligible(state,id)).is_some();
            if frame.placeholder.as_ref().is_some_and(|mount|!wanted || !Self::valid(mount.binding) || scene::parent(mount.binding.node)!=frame.binding.node) {
                frame.placeholder = None;
            }
            if wanted && frame.placeholder.is_none() {
                let node = scene::create(scene::VIEW);
                if let Some(generation) = scene::generation(node) {
                    use scene::Prop::{Num,Str};
                    let props = [("position",Str("absolute".into())),("left",Num(0.)),("top",Num(0.)),
                        ("width",Str("100%".into())),("height",Str("100%".into())),("pointerEvents",Str("none".into()))];
                    scene::set_style(node,&props.iter().map(|(key,value)|(*key,Some(value))).collect::<Vec<_>>());
                    if scene::insert(frame.binding.node,node,scene::first_child(frame.binding.node)) {
                        let (assets,_) = crate::native_view::resource_roots();
                        let view = crate::native_view::overview_placeholder::Placeholder::from_readers(self.windows.clone(),self.projection.clone());
                        let mut host = crate::native_view::Host::new(node,Box::new(view),&assets,Some(&self.home));
                        host.bind_locale(&self.home,&assets);
                        host.facts(json!({"args":{"id":id}}));
                        let handle = crate::native_view::register_host(host,None);
                        frame.placeholder = Some(PlaceholderMount {binding:Binding {node,generation},handle});
                    } else { scene::destroy(node); }
                } else { scene::destroy(node); }
            }
            if let Some(mount) = &frame.placeholder {
                let first = scene::first_child(frame.binding.node);
                if first != mount.binding.node { scene::insert(frame.binding.node,mount.binding.node,first); }
            }
        }
    }
    /// Whether the windows or the profile moved since the frames were painted.
    pub fn pending(&self) -> bool {
        !self.frames.is_empty() && (self.dirty || self.projection_changes.pending() || self.geometry_changes.pending() || self.shell.pending() || self.app.pending())
    }
    /// A window or the focus changed.
    pub fn touch(&mut self) {
        self.dirty = true;
    }
    pub(crate) fn placeholder_status(&self, id: &str) -> Value {
        let mount = self.frames.get(id).and_then(|frame|frame.placeholder.as_ref())
            .filter(|mount|Self::valid(mount.binding));
        json!({"handle":mount.map_or(0,|mount|mount.handle),"node":mount.map_or(0,|mount|mount.binding.node)})
    }
}

fn truthy(value: &Value) -> bool {
    crate::native_style::shell_theme::truthy(value)
}

#[cfg(test)]
#[path = "window_frame_tests.rs"]
mod tests;
