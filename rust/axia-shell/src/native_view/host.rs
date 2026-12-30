//! One mounted native view: the mirror of the app's widget tree in the scene,
//! keyed reconciliation, the shared widgets (button, scroll view, text field) and
//! their interaction, the refresh timer and the queue of shell effects.
use super::{
    i18n::I18n,
    style::{self, Props},
    NativeApp,
};
use crate::runtime::native as scene;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, VecDeque};
#[path = "locale_source.rs"]
mod locale_source;
const CARET_BLINK: f64 = 530.;
const BAR_SHOWN: f64 = 1000.;
const WHEEL_STEP: f64 = 48.;
/// How long the pointer rests on a view with a "tooltip" before the bubble shows.
const TIP_DELAY: f64 = 550.;
pub fn now_ms() -> f64 {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) };
    t.tv_sec as f64 * 1e3 + t.tv_nsec as f64 / 1e6
}
/// The facts a sync request carries (lent from `Host::facts`). `lang`: for strings the app picks
/// itself (localized package manifests).
const SYNC_FACTS: [&str; 7] = ["args", "settings", "services", "catalog", "windows", "registry", "lang"];
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Kind {
    View,
    Text,
    Image,
    Media,
    /// A terminal session of the compositor's terminal renderer, by session id.
    Terminal,
    DocumentImage,
    MailImage,
    Raster,
    Icon,
    Button,
    Scroll,
    Input,
    /// App and window icons, unknown kinds and nulls render nothing (as in React).
    Empty,
}
fn kind_of(v: &Value) -> Kind {
    match v["kind"].as_str() {
        Some("view") => Kind::View,
        Some("text") => Kind::Text,
        Some("image") => Kind::Image,
        Some("media") => Kind::Media,
        Some("terminal") => Kind::Terminal,
        Some("documentImage") => Kind::DocumentImage,
        Some("mailImage") => Kind::MailImage,
        Some("raster") => Kind::Raster,
        Some("appIcon" | "windowIcon") => Kind::Icon,
        Some("button") => Kind::Button,
        Some("scroll") => Kind::Scroll,
        Some("input") => Kind::Input,
        _ => Kind::Empty,
    }
}
/// A widget as it is mounted: its nodes, the inputs they were built from and the
/// state that outlives rebuilds (a scroll offset).
struct Mounted {
    kind: Kind,
    key: String,
    node: i32,
    /// Button label; scroll content and thumb; field text, caret and placeholder.
    parts: [i32; 7],
    raw: [Value; 8],
    props: [Props; 8],
    label: String,
    /// A field's placeholder as shown.
    aux: Option<String>,
    image: (String, u64),
    bound: i32,
    drop: (u32, Value, bool),
    drag_base: Option<Value>,
    spec: Value,
    /// A view's `onClick` action.
    click: Option<Value>,
    /// The shell layer's node a `"layer"` view lives in (menus, popovers: above the windows); 0 in place.
    layer: i32,
    /// A view with a `hoverStyle`: its style without it.
    base: Value,
    /// Its "tooltip" as text (a view or a text).
    tip: Option<String>,
    /// A field's texts as shown: before the selection, the selection, after it.
    parts_text: [String; 4],
    offset: f64,
    children: Vec<Mounted>,
    revision: Option<u64>,
    epoch: u64,
}
impl Mounted {
    fn new(kind: Kind, key: String) -> Self {
        Self {
            kind,
            key,
            node: 0,
            parts: [0; 7],
            raw: Default::default(),
            props: Default::default(),
            label: String::new(),
            aux: None,
            image: (String::new(), u64::MAX),
            bound: -1,
            drop: (0,Value::Null,false),
            drag_base: None,
            spec: Value::Null,
            click: None,
            layer: 0,
            base: Value::Null,
            tip: None,
            parts_text: Default::default(),
            offset: 0.,
            children: Vec::new(),
            revision: None,
            epoch: 0,
        }
    }
    /// Sets the style of `node` (0) or a part (1-3), only when its source changed.
    fn style(&mut self, slot: usize, raw: Value) {
        if self.raw[slot] == raw {
            return;
        }
        let node = if slot == 0 {
            self.node
        } else {
            self.parts[slot - 1]
        };
        let next = style::normalize(&raw);
        scene::set_style(node, &style::diff(&self.props[slot], &next));
        self.props[slot] = next;
        self.raw[slot] = raw;
    }
    /// Logical ownership includes portals, which are scene children of a shell
    /// layer rather than of their owning widget.
    fn contains(&self, node: i32) -> bool {
        node != 0 && (self.node == node || self.parts.contains(&node)
            || self.children.iter().any(|child| child.contains(node)))
    }
    fn destroy(self) {
        // Children and parts are inside `node`, except the layered ones: they hang from a shell layer.
        fn layered(list: &[Mounted]) {
            for m in list {
                if m.layer != 0 {
                    scene::destroy(m.node);
                } else {
                    layered(&m.children);
                }
            }
        }
        layered(&self.children);
        scene::destroy(self.node);
    }
}
fn find(list: &mut [Mounted], node: i32) -> Option<&mut Mounted> {
    for m in list {
        if m.node == node {
            return Some(m);
        }
        if let Some(found) = find(&mut m.children, node) {
            return Some(found);
        }
    }
    None
}
/// What a node does under the pointer, collected after each reconciliation.
#[derive(Clone)]
enum Target {
    Click(Value, Value),
    Field,
    Scroll,
    Thumb(i32),
}
/// The texts under a hovered view (or not any more) with a `hoverStyle` take it (or leave it).
fn lit_children(list: &mut [Mounted], lit: bool) {
    for c in list {
        if c.kind == Kind::Text && c.spec["hover"].is_object() {
            let shown = if lit { json!([c.base, c.spec["hover"]]) } else { c.base.clone() };
            c.style(0, shown);
        } else if c.kind == Kind::View && c.layer == 0 && !c.spec["hover"].is_object() {
            lit_children(&mut c.children, lit);
        }
    }
}
/// `style` (an object, or arrays of them) with the window's origin added to its left and top.
/// The window positions of the views a new tree anchors pop-ups to ("anchorKey"), as laid out now.
fn anchor_frames(root: &[Mounted], tree: &Value, mount: i32) -> HashMap<String, (f64, f64)> {
    fn wanted(v: &Value, out: &mut Vec<String>) {
        if let Some(k) = v["anchorKey"].as_str() {
            out.push(k.to_string());
        }
        for c in v["children"].as_array().into_iter().flatten() {
            wanted(c, out);
        }
    }
    fn named(list: &[Mounted], key: &str) -> Option<i32> {
        list.iter().find_map(|m| if m.key == key { Some(m.node) } else { named(&m.children, key) })
    }
    let mut keys = vec![];
    wanted(tree, &mut keys);
    let Some((fx, fy, _, _)) = (!keys.is_empty()).then(|| scene::frame(mount)).flatten() else { return HashMap::new() };
    keys.into_iter()
        .filter_map(|k| {
            let (x, y, _, _) = scene::frame(named(root, &k)?)?;
            Some((k, (x as f64 - fx as f64, y as f64 - fy as f64)))
        })
        .collect()
}
fn offset_origin(style: Value, dx: f64, dy: f64) -> Value {
    match style {
        Value::Object(mut o) => {
            for (key, d) in [("left", dx), ("top", dy)] {
                if let Some(v) = o.get(key).and_then(Value::as_f64) {
                    o.insert(key.into(), json!(v + d));
                }
            }
            Value::Object(o)
        }
        Value::Array(list) => Value::Array(list.into_iter().map(|v| offset_origin(v, dx, dy)).collect()),
        other => other,
    }
}
enum SessionOp { Copy(String), Paste, DragEnd }
#[cfg(test)]
thread_local! { static TEST_FILE_DRAG:std::cell::Cell<Option<bool>>=const { std::cell::Cell::new(None) }; }
#[cfg(test)]
pub(super) fn test_file_drag(result:Option<bool>) { TEST_FILE_DRAG.with(|state|state.set(result)); }
fn start_file_drag(paths:&Value,origin:i32,internal_move:bool)->bool {
    let Some(paths)=paths.as_array().filter(|paths|!paths.is_empty()) else { return false; };
    let Ok(json)=serde_json::to_vec(paths) else { return false; };
    if json.len()>1024*1024 { return false; }
    let Ok(json)=std::ffi::CString::new(json) else { return false; };
    #[cfg(test)] if let Some(result)=TEST_FILE_DRAG.with(|state|state.get()) { return result; }
    unsafe { crate::wayland::dnd_protocol::dnd_start_files(json.as_ptr(),origin,i32::from(internal_move))!=0 }
}
pub struct Host {
    mount: i32,
    mount_generation: Option<u64>,
    app: Box<dyn NativeApp>,
    i18n: I18n,
    locale: Option<locale_source::Source>,
    appearance: Option<crate::native_style::appearance::Source>,
    appearance_theme: Option<std::rc::Rc<Value>>,
    preferences: Option<(axia_state::Reader<Value>, axia_state::Subscription)>,
    assets: String,
    facts: Value,
    render_epoch: u64,
    root: Vec<Mounted>,
    preview_bindings: bool,
    preview_images: HashMap<(u32, String), (i32, u64)>,
    targets: HashMap<i32, Target>,
    buttons: HashMap<i32, i32>,
    /// The nodes of the layered views (see `Mounted::layer`), for `owns`.
    portals: Vec<i32>,
    fit_popovers: bool,
    /// While a view that is hovered is being updated: its texts with a `hoverStyle` take it.
    lit: bool,
    /// When the bubble of the hovered view shows, and the bubble while it does.
    tip_due: Option<f64>,
    tip_view: Vec<Mounted>,
    /// The focused field's caret and the other end of its selection (in characters), and the value
    /// they were set for: another value (the app's own change) puts the caret at its end.
    /// The events of the views (node → their `events`), for the ones that bubble up to an ancestor.
    events: HashMap<i32, Value>,
    drops: HashMap<u32, (Value,bool)>,
    /// While a pointer event is handled: where, which button and the modifiers, sent with its actions.
    pointer_info: Option<Map<String, Value>>,
    /// Where the views named by an "anchorKey" were (window coordinates), for the popups placed by them.
    anchors: HashMap<String, (f64, f64)>,
    /// The view and time of the last left click, for `onDoubleClick`.
    last_click: (i32, f64),
    double_press: i32,
    /// The app asked for the pointer (a drag in progress).
    capture: bool,
    capture_button: Option<i32>,
    caret: usize,
    anchor: usize,
    caret_value: String,
    /// A field that asked for the focus (autoFocus) when it was mounted.
    pending_focus: Option<i32>,
    effects: VecDeque<Value>,
    native_clipboard: bool,
    session_ops: VecDeque<SessionOp>,
    title: String,
    window_focused: bool,
    window_source: Option<(axia_state::Reader<crate::winmodel::WindowState>, axia_state::Subscription)>,
    input_allowed: bool,
    width: f32,
    height: f32,
    next_sync: Option<f64>,
    /// What a fine scroll has not yet added up to a whole notch.
    wheel_rest: f64,
    hover: i32,
    pressed: i32,
    field: i32,
    composition: Option<Box<crate::input_method::NativeComposition>>,
    preedit: String,
    ime_popup: i32,
    ime_popup_style: Props,
    /// A shell overlay (emoji picker, clipboard history) will type here: its focus and clicks leave
    /// the text alone.
    held: bool,
    caret_on: bool,
    next_blink: Option<f64>,
    bars: HashMap<i32, f64>,
    drag: Option<(i32, f64)>,
}
impl Drop for Host {
    fn drop(&mut self) {
        for ((handle,window),(node,generation)) in self.preview_images.drain() {
            crate::dock_preview::native_image(handle,&window,node,generation,false);
        }
        let live = self.mount_alive();
        if live { crate::wayland::dnd_protocol::cancel_native_origin(self.mount); }
        let _ = self.app.request(&json!({"cmd":"close"}));
        if !live {
            return;
        }
        scene::set_capture_protected(self.mount, false);
        if self.ime_popup != 0 && scene::within(self.ime_popup, self.mount) {
            scene::destroy(self.ime_popup);
        }
        for m in self.tip_view.drain(..) {
            m.destroy();
        }
        for m in self.root.drain(..) {
            // React may have destroyed the mount node (and these) first; the scene reuses
            // freed ids, so only nodes still under the mount are ours to destroy.
            if m.layer != 0 || (scene::within(m.node, self.mount) && m.node != self.mount) {
                m.destroy();
            }
        }
    }
}
impl Host {
    pub fn new(mount: i32, mut app: Box<dyn NativeApp>, assets: &str, home: Option<&str>) -> Self {
        super::install_services();
        app.resources(assets, home);
        Self {
            mount,
            mount_generation: scene::generation(mount),
            app,
            i18n: I18n::new(assets, home),
            locale: None,
            appearance: None,
            appearance_theme: None,
            preferences: None,
            assets: assets.into(),
            facts: Value::Null,
            render_epoch: 0,
            root: Vec::new(),
            preview_bindings: false,
            preview_images: HashMap::new(),
            targets: HashMap::new(),
            buttons: HashMap::new(),
            portals: Vec::new(),
            fit_popovers: false,
            lit: false,
            tip_due: None,
            tip_view: Vec::new(),
            events: HashMap::new(),
            drops: HashMap::new(),
            pointer_info: None,
            anchors: HashMap::new(),
            last_click: (0, 0.),
            double_press: 0,
            capture: false,
            capture_button: None,
            caret: 0,
            anchor: 0,
            caret_value: String::new(),
            pending_focus: None,
            effects: VecDeque::new(),
            native_clipboard: false,
            session_ops: VecDeque::new(),
            title: String::new(),
            window_focused: true,
            window_source: None,
            input_allowed: true,
            width: 0.,
            height: 0.,
            next_sync: None,
            wheel_rest: 0.,
            hover: 0,
            pressed: 0,
            field: 0,
            composition: None,
            preedit: String::new(),
            ime_popup: 0,
            ime_popup_style: Props::default(),
            held: false,
            caret_on: true,
            next_blink: None,
            bars: HashMap::new(),
            drag: None,
        }
    }
    pub(super) fn mount_alive(&self) -> bool {
        scene::alive() && self.mount_generation.is_some() && scene::generation(self.mount) == self.mount_generation
    }
    /// Only session-owned views may bypass the isolated-app clipboard broker.
    pub(super) fn bind_session_clipboard(&mut self) {
        if self.native_clipboard { return; }
        self.native_clipboard = true;
        let effects = std::mem::take(&mut self.effects);
        for effect in effects { self.enqueue_effect(&effect); }
    }
    pub(super) fn flush_session_ops(&mut self) {
        // App callbacks may themselves request more work. Bound it
        // before returning to the compositor, even for a misbehaving view.
        let mut remaining = 64;
        while let Some(op) = self.session_ops.pop_front() {
            if remaining == 0 { break; }
            remaining -= 1;
            match op {
                SessionOp::Copy(text) => { crate::clipboard::copy_session_text(&text); },
                SessionOp::Paste => { let text = crate::clipboard::session_text(); self.paste_text(&text); },
                SessionOp::DragEnd => self.dispatch(&json!(["dragEnd"]),Map::new()),
            }
        }
        self.session_ops.clear();
    }
    fn enqueue_effect(&mut self, effect: &Value) {
        if self.native_clipboard && effect["kind"]=="dragFiles" {
            if self.mount_alive() && self.session_ops.len()<64 && start_file_drag(&effect["paths"],self.mount,effect["copy"]!=true) {
                self.session_ops.push_back(SessionOp::DragEnd);
            }
            return;
        }
        if self.native_clipboard && effect["host"] == true {
            match effect["kind"].as_str() {
                Some("copy") => {
                    if self.session_ops.len() < 64 { self.session_ops.push_back(SessionOp::Copy(effect["text"].as_str().unwrap_or("").to_owned())); }
                    return;
                },
                Some("paste") => {
                    if self.session_ops.len() < 64 { self.session_ops.push_back(SessionOp::Paste); }
                    return;
                },
                _ => {},
            }
        }
        self.effects.push_back(effect.clone());
    }
    fn theme(&self, key: &str, fallback: &str) -> Value {
        let v = &self.theme_values()[key];
        if v.is_null() {
            json!(fallback)
        } else {
            v.clone()
        }
    }
    fn dark(&self) -> bool {
        self.theme_values()["mode"] != "light"
    }
    fn theme_values(&self) -> &Value {
        self.appearance_theme.as_deref().unwrap_or(&self.facts["context"]["theme"])
    }
    fn refresh_appearance(&mut self) -> bool {
        let Some(source) = &mut self.appearance else { return false; };
        let theme = source.current();
        if self.appearance_theme.as_ref().is_some_and(|old| std::rc::Rc::ptr_eq(old, &theme)) { return false; }
        self.app.set_native_appearance(theme.clone());
        self.appearance_theme = Some(theme);
        true
    }
    fn icon_mode(&self) -> Option<f64> {
        self.facts["icon"].as_f64()
    }
    fn refresh_ms(&self) -> Option<f64> {
        if self.icon_mode().is_some() {
            return None;
        }
        let ms = self
            .app
            .refresh_ms()
            .or_else(|| self.facts["refreshMs"].as_f64())
            .filter(|ms| *ms > 0.)?;
        let ms = ms.max(if self.app.refresh_ms().is_some() {
            16.
        } else {
            250.
        });
        Some(if self.window_focused {
            ms
        } else {
            self.app.background_refresh_ms().filter(|n| n.is_finite() && *n > 0.)
                .map(|n| n.max(16.)).unwrap_or_else(|| (ms * 2.).max(2000.))
        })
    }
    pub fn bind_locale(&mut self, home: &str, assets: &str) {
        self.locale = Some(locale_source::Source::new(home, assets));
        if self.app.uses_native_appearance() {
            self.app.set_native_appearance_catalogs(crate::native_style::catalog::wallpapers(), crate::native_style::catalog::accents());
            self.appearance = Some(if self.app.uses_shell_appearance() {
                crate::native_style::appearance::Source::new_shell(home)
            } else { crate::native_style::appearance::Source::new(home) });
        }
        if self.app.uses_preferences() {
            let reader = crate::settings::with(home, |settings| settings.reader());
            let changes = reader.subscribe();
            self.preferences = Some((reader, changes));
        }
    }
    pub fn facts(&mut self, mut facts: Value) {
        let appearance_changed = self.refresh_appearance();
        if self.appearance.is_some() {
            if let Some(context) = facts["context"].as_object_mut() {
                context.remove("theme"); context.remove("scale");
            }
        }
        if let Some(source) = &mut self.locale {
            source.apply(&mut self.i18n, &mut facts);
            if let Some(object) = facts.as_object_mut() { object.remove("settings"); }
            if let Some(context) = facts["context"].as_object_mut() {
                context.remove("preferenceRevision");
                if let Some((reader, _)) = &self.preferences {
                    context.insert("preferenceRevision".into(), json!(reader.revision()));
                }
            }
        }

        if self.locale.is_none() && facts["context"]["localeRevision"] != self.facts["context"]["localeRevision"] {
            self.i18n.invalidate();
        }
        if facts == self.facts && !appearance_changed {
            return;
        }
        self.render_epoch = self.render_epoch.wrapping_add(1);
        self.facts = facts;
        self.i18n.lang = self.facts["lang"].as_str().unwrap_or("en").to_owned();
        self.i18n.group = self.facts["context"]["group"].as_str().unwrap_or(",").to_owned();
        self.i18n.decimal = self.facts["context"]["decimal"]
            .as_str()
            .unwrap_or(".")
            .to_owned();
        if self.window_source.is_some() {
            self.input_allowed = self.facts["inputAllowed"].as_bool().unwrap_or(true);
            self.update_model_focus();
        } else if let Some(focused) = self.facts["focused"].as_bool() {
            self.change_window_focus(focused);
        }
        self.sync();
    }
    pub fn window_focus(&mut self, focused: bool) {
        let focused = if self.window_source.is_some() {
            self.input_allowed = focused;
            self.effective_focus()
        } else { focused };
        let changed = self.window_focused != focused;
        self.change_window_focus(focused);
        if changed {
            self.sync();
        }
    }
    /// The source belongs to this JS context; retain its reader, never its FFI pointer.
    pub(crate) fn bind_display_identify(&mut self, owner: &crate::winmodel::Session) {
        let weak = owner.downgrade();
        self.app.set_display_identify(std::rc::Rc::new(move |ids| {
            let Some(session) = weak.upgrade() else { return false; };
            let scene = session.shell_scene();
            let shown = scene.borrow_mut().identify_displays(&session, ids);
            shown
        }));
    }
    pub(crate) fn bind_display_apply(&mut self, owner: &crate::winmodel::Session) {
        let weak = owner.downgrade();
        self.app.set_display_apply(std::rc::Rc::new(move |current, mode| {
            let Some(session) = weak.upgrade() else { return false; };
            session.display_confirm_command(&json!({"action":"apply","current":current,"mode":mode}))["ok"] == true
        }));
    }
    pub(crate) fn bind_night_action(&mut self, owner: &crate::winmodel::Session) {
        let weak = owner.downgrade();
        self.app.set_night_action(std::rc::Rc::new(move |name, args| {
            let Some(session) = weak.upgrade() else { return false; };
            let command = match name {
                "night.manual" => json!({"action":"manual","on":args[0]}),
                "night.preview" => json!({"action":"preview","kelvin":args[0]}),
                "night.tick" => json!({"action":"tick"}),
                _ => return false,
            };
            session.night_command(&command)["ok"] == true
        }));
    }
    /// The built-in apps can open the session modal without an async JS job.
    pub(crate) fn bind_print_action(&mut self, owner: &crate::winmodel::Session) {
        let weak=owner.downgrade();
        self.app.set_print_action(std::rc::Rc::new(move |source| {
            let Some(session)=weak.upgrade() else {return false;};
            let scene=session.shell_scene();
            let Ok(mut scene)=scene.try_borrow_mut() else {return false;};
            scene.print_open(&session,source,false)["supported"]==true
        }));
    }
    pub fn bind_window(&mut self, reader: axia_state::Reader<crate::winmodel::WindowState>) {
        let changes = reader.subscribe();
        self.window_source = Some((reader, changes));
    }
    fn effective_focus(&self) -> bool {
        self.window_source.as_ref().map_or(self.window_focused, |(reader, _)| {
            self.input_allowed && self.facts["windowId"].as_str()
                .is_some_and(|id| reader.read().focused_window() == Some(id))
        })
    }
    fn update_model_focus(&mut self) -> bool {
        if let Some((_, changes)) = &self.window_source { changes.take(); }
        let focused = self.effective_focus();
        let changed = focused != self.window_focused;
        self.change_window_focus(focused);
        changed
    }
    /// Apply focus cleanup without an intermediate tree. facts() will sync
    /// once after both the cleanup and the new context have reached the app.
    fn change_window_focus(&mut self, focused: bool) -> bool {
        if self.window_focused == focused {
            return false;
        }
        self.window_focused = focused;
        self.render_epoch = self.render_epoch.wrapping_add(1);
        let mut changed = false;
        if !focused {
            self.reset_composition();
            if !self.held { self.app.blur(); }
            self.double_press = 0;
            self.last_click = (0, 0.);
            if !self.held { self.blur(); }
            let pressed = std::mem::take(&mut self.pressed);
            changed |= self.pointer_action(pressed, "onMouseUp");
            changed |= self.update_hover(0);
        }
        // The refresh period depends on focus.
        self.next_sync = self.refresh_ms().map(|ms| now_ms() + ms);
        changed
    }
    pub fn pending(&self) -> bool {
        !self.effects.is_empty()
    }
    pub fn take(&mut self) -> Option<Value> {
        (!self.effects.is_empty()).then(|| Value::Array(self.effects.drain(..).collect()))
    }
    fn queue(&mut self, reply: &Value) {
        if !reply["effect"].is_null() {
            self.enqueue_effect(&reply["effect"]);
        }
        for effect in reply["effects"].as_array().into_iter().flatten() {
            if effect["kind"] == "scrollTo" && effect["host"] == true {
                fn named(list: &[Mounted], key: &str) -> Option<i32> {
                    for m in list {
                        if m.key == key { return Some(m.node); }
                        if let Some(node) = named(&m.children, key) { return Some(node); }
                    }
                    None
                }
                let scroll = effect["key"].as_str().and_then(|k| named(&self.root, k));
                let target = effect["target"].as_str().and_then(|k| named(&self.root, k));
                if let (Some(scroll), Some(target)) = (scroll, target) {
                    if let (Some(s), Some(t)) = (scene::frame(scroll), scene::frame(target)) {
                        self.scroll_by(scroll, (t.1 - s.1) as f64 - 4.);
                    }
                }
            } else {
                self.enqueue_effect(effect);
            }
        }
        // "capture": the app follows the pointer wherever it goes (a drag): pointerMove on each move and
        // dragEnd when the button is released, as the React host did with global listeners.
        if let Some(on) = reply["capture"].as_bool() {
            self.capture = on;
        }
        if !reply["title"].is_null() {
            let title = self.i18n.caption(&reply["title"]);
            if title != self.title {
                self.title = title.clone();
                self.effects
                    .push_back(json!({"kind":"title","title":title,"host":true}));
            }
        }
    }
    /// An action from the shell's glue (a window menu item, the end of a drag): `{action, extra}`.
    pub fn action(&mut self, spec: &Value) {
        if spec["action"][0].is_string() {
            let extra = spec["extra"].as_object().cloned().unwrap_or_default();
            self.dispatch(&spec["action"], extra);
        }
    }
    pub fn result(&mut self, result: Value) {
        let reply = self.app.request(&json!({"cmd":"next","result":result}));
        self.queue(&reply);
        self.sync();
    }
    /// Read-only caption lookup for accessibility and compositor integration probes.
    pub fn find_text(&self, label: &str) -> i32 {
        fn walk(list: &[Mounted], label: &str) -> Option<i32> {
            for m in list {
                if matches!(m.kind,Kind::Text|Kind::Button) && m.label == label {
                    return Some(m.node);
                }
                if m.kind == Kind::Input && (m.label == label || (m.label.is_empty() && m.aux.as_deref() == Some(label))) { return Some(m.node); }
                if let Some(node)=walk(&m.children,label) { return Some(node); }
            }
            None
        }
        if label.is_empty() { 0 } else { walk(&self.root,label).unwrap_or(0) }
    }
    pub fn text(&self) -> String {
        scene::gather_text(self.mount)
    }
    fn context(&mut self) -> Value {
        let width = scene::frame(self.mount)
            .map(|f| f.2)
            .filter(|w| *w > 1.)
            .unwrap_or_else(|| self.facts["width"].as_f64().unwrap_or(1000.) as f32);
        let height = scene::frame(self.mount).map_or(0., |f| f.3);
        if width != self.width || height != self.height {
            self.render_epoch = self.render_epoch.wrapping_add(1);
        }
        self.width = width;
        self.height = height;
        let mut context = self.facts["context"].clone();
        if !context.is_object() {
            context = json!({});
        }
        context["width"] = json!(width);
        context["height"] = json!(self.height);
        context["focused"] = json!(self.window_focused);
        context["renderEpoch"] = json!(self.render_epoch);
        if let Some((reader, _)) = &self.preferences { context["preferenceRevision"] = json!(reader.revision()); }
        context
    }
    /// Asks the app for its tree and reconciles it into the scene.
    fn sync(&mut self) {
        let now = now_ms();
        let reply = if let Some(size) = self.icon_mode() {
            json!({"tree": self.app.request(&json!({"cmd":"icon","size":size,"args":self.facts["args"]}))})
        } else {
            let mut context = self.context();
            let keys = self.app.localized_strings();
            if !keys.is_empty() {
                let mut strings = Map::new();
                for key in keys { strings.insert((*key).to_owned(), json!(self.i18n.caption(&json!({"key":key})))); }
                context["nativeStrings"] = Value::Object(strings);
            }
            // The facts are lent to the request, not copied: the catalog, the registry and the window
            // list were cloned whole on every sync (every second for Monitor or Clock, every event),
            // and given back after. A fact the shell didn't give stays absent (null to the app).
            let mut input = Map::new();
            input.insert("cmd".into(), json!("sync"));
            if let Value::Object(facts) = &mut self.facts {
                for k in SYNC_FACTS {
                    if let Some(v) = facts.get_mut(k) {
                        input.insert(k.into(), std::mem::take(v));
                    }
                }
            }
            input.insert("context".into(), context);
            let mut input = Value::Object(input);
            let reply = if let Some((reader, changes)) = &self.preferences {
                changes.take();
                let preferences = reader.read();
                self.app.sync_with_preferences(&input, &preferences)
            } else { self.app.request(&input) };
            if let (Value::Object(facts), Value::Object(lent)) = (&mut self.facts, &mut input) {
                for k in SYNC_FACTS {
                    if let (Some(v), Some(slot)) = (lent.remove(k), facts.get_mut(k)) {
                        *slot = v;
                    }
                }
            }
            reply
        };
        self.next_sync = self.refresh_ms().map(|ms| now + ms);
        scene::set_capture_protected(self.mount, self.icon_mode().is_none() && self.app.capture_protected());
        self.queue(&reply);
        if reply["same"] == true || reply["tree"].is_null() {
            return;
        }
        self.anchors = anchor_frames(&self.root, &reply["tree"], self.mount);
        let old = std::mem::take(&mut self.root);
        let tree = std::slice::from_ref(&reply["tree"]);
        self.root = self.reconcile(self.mount, old, tree);
        if self.preview_bindings { self.bind_preview_images(); }
        self.index();
        let invalid_composition = if self.field != 0 {
            find(&mut self.root, self.field).is_none_or(|m| m.spec["secure"] == true)
        } else { !self.app.native_ime() || !self.app.text_input() };
        if self.composition.is_some() && invalid_composition {
            self.clear_composition();
            self.restyle(self.field);
        }
        if let Some(node) = self.pending_focus.take() {
            self.focus(node);
        }
        if self.ime_popup != 0 && scene::parent(self.ime_popup) == self.mount && scene::next_sibling(self.ime_popup) != 0 {
            scene::insert(self.mount, self.ime_popup, 0);
        }
    }
    fn bind_preview_images(&mut self) {
        fn collect(nodes: &[Mounted], out: &mut HashMap<(u32,String),(i32,u64)>) {
            for node in nodes {
                if node.kind == Kind::Image {
                    if let (Some(handle),Some(window),Some(generation)) = (
                        node.spec["previewImage"]["handle"].as_u64().and_then(|v|u32::try_from(v).ok()).filter(|v|*v>0),
                        node.spec["previewImage"]["window"].as_str().filter(|s|!s.is_empty() && s.len()<=512),
                        scene::generation(node.node)) {
                        out.insert((handle,window.to_owned()),(node.node,generation));
                    }
                }
                collect(&node.children,out);
            }
        }
        let mut next=HashMap::new();
        collect(&self.root,&mut next);
        for ((handle,window),&(node,generation)) in &self.preview_images {
            if next.get(&(*handle,window.clone())) != Some(&(node,generation)) {
                crate::dock_preview::native_image(*handle,window,node,generation,false);
            }
        }
        for ((handle,window),&(node,generation)) in &next {
            if self.preview_images.get(&(*handle,window.clone())) != Some(&(node,generation)) {
                crate::dock_preview::native_image(*handle,window,node,generation,true);
            }
        }
        self.preview_images=next;
    }
    pub(super) fn enable_preview_bindings(&mut self) { self.preview_bindings=true; }
    fn key_of(v: &Value, i: usize) -> String {
        match &v["key"] {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => format!("#{i}"),
        }
    }
    fn reconcile(&mut self, parent: i32, old: Vec<Mounted>, new: &[Value]) -> Vec<Mounted> {
        let mut old: Vec<Option<Mounted>> = old.into_iter().map(Some).collect();
        let mut out = Vec::with_capacity(new.len());
        let mut cursor = 0;
        // Ordered siblings need no hash table. On the first insertion/reorder,
        // index the remaining slots once; reverse vectors preserve the original
        // first-match rule even for duplicate keys of the same widget kind.
        let mut keyed: Option<HashMap<(Kind, String), Vec<usize>>> = None;
        for (i, spec) in new.iter().enumerate() {
            // a "menu" is drawn by views (native_view/menu.rs)
            let expanded;
            let spec = if spec["kind"] == "menu" {
                expanded = self.expand_menu(spec);
                &expanded
            } else {
                spec
            };
            let kind = kind_of(spec);
            if kind == Kind::Empty {
                continue;
            }
            let key = Self::key_of(spec, i);
            while cursor < old.len() && old[cursor].is_none() { cursor += 1; }
            let position = if old.get(cursor).and_then(Option::as_ref)
                .is_some_and(|m| m.kind == kind && m.key == key) {
                Some(cursor)
            } else {
                let index = keyed.get_or_insert_with(|| {
                    let mut index: HashMap<(Kind, String), Vec<usize>> = HashMap::with_capacity(old.len() - cursor);
                    for i in (cursor..old.len()).rev() {
                        if let Some(m) = &old[i] {
                            index.entry((m.kind, m.key.clone())).or_default().push(i);
                        }
                    }
                    index
                });
                index.get_mut(&(kind, key.clone())).and_then(|positions| {
                    while let Some(i) = positions.pop() {
                        if old[i].is_some() { return Some(i); }
                    }
                    None
                })
            };
            let reuse = position.and_then(|p| old[p].take());
            let mut m = match reuse {
                Some(m) => m,
                None => match self.create(kind, key) {
                    Some(m) => m,
                    None => continue,
                },
            };
            let revision = spec["revision"].as_u64();
            if revision.is_some() && m.revision == revision && m.epoch == self.render_epoch {
                out.push(m);
                continue;
            }
            let retained;
            let spec = if spec["retained"] == true {
                retained = self.app.retained_tree(&m.key).cloned();
                match retained.as_ref().filter(|tree| tree["kind"] == spec["kind"] && tree["revision"] == spec["revision"]) {
                    Some(tree) => tree,
                    // Invalid markers cannot replace an existing widget with
                    // an empty/incomplete specification.
                    None => { out.push(m); continue; }
                }
            } else { spec };
            self.update(&mut m, spec);
            m.revision = revision;
            m.epoch = self.render_epoch;
            out.push(m);
        }
        for m in old.into_iter().flatten() {
            // Descendants disappear too. Clear IDs before destroying them: the
            // scene may reuse those IDs for an unrelated widget in this sync.
            if m.contains(self.field) { self.blur(); }
            if m.contains(self.hover) {
                self.hover = 0;
                self.hide_tip();
            }
            if m.contains(self.pressed) { self.pressed = 0; }
            if m.contains(self.double_press) { self.double_press = 0; }
            if m.contains(self.last_click.0) { self.last_click = (0, 0.); }
            m.destroy();
        }
        // Order the nodes like the specs, moving only those out of place.
        let mut next = 0;
        for m in out.iter().rev() {
            if m.layer != 0 {
                if scene::parent(m.node) != m.layer {
                    scene::insert(m.layer, m.node, 0);
                }
                continue;
            }
            if scene::parent(m.node) != parent || scene::next_sibling(m.node) != next {
                scene::insert(parent, m.node, next);
            }
            next = m.node;
        }
        out
    }
    fn create(&mut self, kind: Kind, key: String) -> Option<Mounted> {
        let mut m = Mounted::new(kind, key);
        let node_kind = match kind {
            Kind::Text => scene::TEXT,
            Kind::Image | Kind::Raster | Kind::DocumentImage | Kind::MailImage => scene::IMAGE,
            Kind::Media => scene::MEDIA,
            Kind::Terminal => scene::TERM,
            _ => scene::VIEW,
        };
        m.node = scene::create(node_kind);
        if m.node == 0 {
            return None;
        }
        let parts: &[i32] = match kind {
            Kind::Button => &[scene::TEXT],
            Kind::Scroll => &[scene::VIEW, scene::VIEW],
            // before, composition, caret, selection, caret, after, placeholder
            Kind::Input => &[scene::TEXT, scene::TEXT, scene::VIEW, scene::TEXT, scene::VIEW, scene::TEXT, scene::TEXT],
            _ => &[],
        };
        for (i, k) in parts.iter().enumerate() {
            let part = scene::create(*k);
            if part == 0 {
                m.destroy();
                return None;
            }
            scene::insert(m.node, part, 0);
            m.parts[i] = part;
        }
        Some(m)
    }
    fn update(&mut self, m: &mut Mounted, spec: &Value) {
        let style = spec["style"].clone();
        let blocked=spec["blockFileDrop"] == true;
        let drop=if blocked { json!(["blockFileDrop"]) } else { spec.get("dropAction").filter(|a|a.as_array().is_some_and(|a|!a.is_empty())).cloned().unwrap_or(Value::Null) };
        let native_only=spec["nativeMoveOnly"]==true;
        if drop!=m.drop.1 || native_only!=m.drop.2 {
            let token=if drop.is_null() || blocked { 0 } else { super::next_drop_token() };
            m.drop=(token,drop,native_only);
            unsafe { crate::runtime::node_set_file_drop(m.node,if blocked { u32::MAX } else if token!=0 && native_only { token|0x8000_0000 } else { token }); }
        }
        m.tip = match m.kind {
            Kind::View | Kind::Text if !spec["tooltip"].is_null() => Some(self.i18n.caption(&spec["tooltip"])).filter(|t| !t.is_empty()),
            _ => None,
        };
        match m.kind {
            Kind::View => {
                // "layer": "popover" puts the view in that shell layer when the shell named its node
                // (facts.layers); without one it stays where it is, an absolute view of the window.
                m.layer = spec["layer"]
                    .as_str()
                    .and_then(|name| self.facts["layers"][name].as_i64())
                    .map_or(0, |n| n as i32);
                if m.layer != 0 && !scene::exists(m.layer) {
                    m.layer = 0;
                }
                // "anchor": "mount": left and top are the window's, not the screen's (a menu opened at
                // a point of the view, in a layer that covers the screen).
                let style = match (m.layer, spec["anchor"].as_str(), scene::frame(self.mount)) {
                    (l, Some("mount"), Some((fx, fy, _, _))) if l != 0 => offset_origin(style, fx as f64, fy as f64),
                    _ => style,
                };
                // "anchorKey": left and top count from where the view with that key is (a pop-up list
                // under its button, drawn at the window's root so no scroll or sheet clips it)
                let style = match spec["anchorKey"].as_str().filter(|_| spec["fitPopover"] != true).and_then(|k| self.anchors.get(k)) {
                    Some(&(ax, ay)) if m.layer == 0 => offset_origin(style, ax, ay),
                    _ => style,
                };
                // "hoverStyle": merged over the style while the pointer is on the view.
                let hover = spec.get("hoverStyle").filter(|h| h.is_object()).cloned();
                let popover_style = (spec["fitPopover"] == true).then(|| style.clone());
                m.base = if hover.is_some() { style.clone() } else { Value::Null };
                let painted = match &hover {
                    Some(h) if self.hover == m.node => json!([style, h]),
                    _ => style,
                };
                if m.drag_base.is_some() {
                    m.drag_base = Some(painted.clone());
                    m.style(0, json!([painted, {"backgroundColor":"rgba(53,132,228,0.25)","border":"1px solid #62a8fa"}]));
                } else { m.style(0, painted); }
                // Views only need their event map (and hover style) after reconciliation. Avoid
                // retaining another copy of the entire descendant tree.
                let mut keep = Map::new();
                if let Some(style) = popover_style {
                    keep.insert("popoverStyle".into(), style);
                    keep.insert("anchorKey".into(), spec["anchorKey"].clone());
                }
                if let Some(events) = spec.get("events") {
                    keep.insert("events".into(), events.clone());
                }
                if let Some(h) = hover {
                    keep.insert("hover".into(), h);
                }
                m.spec = if keep.is_empty() { Value::Null } else { Value::Object(keep) };
                m.click = spec["events"]["onClick"]
                    .as_array()
                    .filter(|a| !a.is_empty())
                    .map(|a| Value::Array(a.clone()));
                let old = std::mem::take(&mut m.children);
                let children = spec["children"]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                let was = self.lit;
                self.lit |= self.hover == m.node && m.spec["hover"].is_object();
                m.children = self.reconcile(m.node, old, children);
                self.lit = was;
            }
            Kind::Text => {
                // "hoverStyle": taken while the view it is in is hovered (a menu row's text turns white)
                let hover = spec.get("hoverStyle").filter(|h| h.is_object()).cloned();
                m.base = if hover.is_some() { style.clone() } else { Value::Null };
                m.spec = hover.as_ref().map_or(Value::Null, |h| json!({"hover": h}));
                m.style(0, match &hover {
                    Some(h) if self.lit => json!([style, h]),
                    _ => style,
                });
                let label = self.i18n.caption(&spec["label"]);
                if label != m.label {
                    scene::set_label(m.node, &label);
                    m.label = label;
                }
            }
            Kind::Image => {
                m.style(0, style);
                if self.preview_bindings { m.spec = json!({"previewImage":spec["previewImage"]}); }
                let src = spec["src"].as_str().unwrap_or("").to_owned();
                if src != m.image.0 {
                    if let Some(path) = self.resolve(&src) {
                        scene::set_image_path(m.node, &path);
                    }
                    m.image = (src, 0);
                }
            }
            Kind::Raster => {
                m.style(0, style);
                let id = spec["image"].as_str().unwrap_or("").to_owned();
                let generation = spec["generation"].as_u64().unwrap_or(0);
                if (id.as_str(), generation) != (m.image.0.as_str(), m.image.1) {
                    if let Some((w, h, pixels)) = self.app.take_raster(&id) {
                        scene::set_owned_image(m.node, w, h, pixels);
                    } else if let Some((w, h, data)) = self.app.pixels(&id) {
                        scene::set_image_pixels(m.node, w, h, data);
                    }
                    m.image = (id, generation);
                }
            }
            Kind::Terminal => {
                m.style(0, style);
                let session = spec["session"].as_i64().and_then(|id| i32::try_from(id).ok()).unwrap_or(0).max(0);
                if session != m.bound {
                    scene::set_terminal_session(m.node, session);
                    m.bound = session;
                }
            }
            Kind::Media | Kind::DocumentImage => {
                m.style(0,style);
                let key=if m.kind==Kind::Media {"media"} else {"image"};
                let handle=spec[key].as_i64().and_then(|id|i32::try_from(id).ok()).unwrap_or(0).max(0);
                if handle!=m.bound {
                    if m.kind==Kind::Media { scene::set_media_source(m.node,handle); }
                    else { scene::set_document_image(m.node,handle); }
                    m.bound=handle;
                }
            }
            Kind::MailImage => {
                m.style(0, style);
                let handle=spec["image"].as_i64().and_then(|id|i32::try_from(id).ok()).unwrap_or(0).max(0);
                if handle!=m.bound {
                    self.effects.push_back(json!({"host":true,"kind":"mailImage","node":m.node,"image":handle}));
                    m.bound=handle;
                }
            }
            Kind::Icon => {
                let tree = super::icons::tree(spec, &self.facts);
                m.style(0, json!({"width":tree["style"]["width"],"height":tree["style"]["height"],"flexShrink":0}));
                let old = std::mem::take(&mut m.children);
                m.children = self.reconcile(m.node, old, std::slice::from_ref(&tree));
            }
            Kind::Button => {
                m.spec = spec.clone();
                self.button_style(m);
                let label = self.i18n.caption(&spec["label"]);
                if label != m.label {
                    scene::set_label(m.parts[0], &label);
                    m.label = label;
                }
            }
            Kind::Scroll => {
                if m.spec.is_null() {
                    m.offset = spec["initialOffset"].as_f64().filter(|v| v.is_finite()).unwrap_or(0.).max(0.);
                    m.spec = json!({"initialized":true});
                }
                m.spec["onScroll"] = spec["onScroll"].clone();
                if let Some(offset) = spec["offset"].as_f64().filter(|v| v.is_finite()) {
                    m.offset = offset.max(0.);
                }
                m.style(
                    0,
                    json!([{"overflow":"hidden","flex":1,"position":"relative"}, style]),
                );
                m.style(1, json!({"translateY": -m.offset}));
                let old = std::mem::take(&mut m.children);
                let children = spec["children"]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                // Children go into the content; the thumb, created after it, stays on top.
                m.children = self.reconcile(m.parts[0], old, children);
                self.thumb(m);
            }
            Kind::Input => {
                let first = m.aux.is_none();
                m.spec = spec.clone();
                self.field_style(m);
                if first && spec["autoFocus"] == true {
                    self.pending_focus = Some(m.node);
                }
            }
            Kind::Empty => {}
        }
    }
    fn resolve(&self, src: &str) -> Option<String> {
        if src.starts_with('/') {
            Some(src.into())
        } else if let Some(rest) = src.strip_prefix("asset:") {
            (!rest.contains("..")).then(|| format!("{}/{}", self.assets, rest))
        } else {
            None
        }
    }
    fn button_style(&mut self, m: &mut Mounted) {
        let spec = &m.spec;
        let disabled = spec["disabled"] == true;
        let hover = self.hover == m.node && !disabled;
        let pressed = self.pressed == m.node && hover;
        let accented = !disabled && (spec["selected"] == true || (pressed && spec["accentOnPress"] == true));
        let small = spec["small"] == true;
        let base = json!({
            "height":if small {22} else {28},"paddingHorizontal":if small {10} else {14},
            "borderRadius":self.theme(if small {"controlRadiusSmall"} else {"controlRadius"},"6"),
            "borderWidth":if self.theme_values()["buttonBorder"] == true {1} else {0},
            "borderColor":self.theme("separator","#555555"),
            "flexDirection":"row","gap":6,"justifyContent":"center","alignItems":"center",
            "backgroundColor":self.theme("control","#3a3a3f"),
            "opacity": if disabled {0.4} else if pressed {0.7} else if hover {0.85} else {1.},
        });
        let color = if accented {
            json!("#ffffff")
        } else if spec["destructive"] == true {
            json!("#ff453a")
        } else {
            self.theme("text", "#ffffff")
        };
        let accent_style = if accented { json!({"backgroundColor":self.theme("accent", "#0a84ff"),"opacity":1}) } else { json!({}) };
        m.style(0, json!([base, spec["style"], accent_style]));
        m.style(
            1,
            json!({"fontSize":if small {12} else {13},"fontWeight":500,"color":color,"whiteSpace":"nowrap"}),
        );
    }
    fn field_style(&mut self, m: &mut Mounted) {
        let focused = self.field == m.node && m.node != 0;
        let value = self.i18n.caption(&m.spec["value"]);
        if focused && value != self.caret_value {
            // another value than the one the caret is for (the app changed it): at its end
            self.clear_composition();
            self.caret = value.chars().count();
            self.anchor = self.caret;
            self.caret_value = value.clone();
        }
        let chars: Vec<char> = if m.spec["secure"] == true {
            value.chars().map(|_| '•').collect()
        } else { value.chars().collect() };
        let n = chars.len();
        let (caret, anchor) = if focused { (self.caret.min(n), self.anchor.min(n)) } else { (n, n) };
        let (a, b) = (caret.min(anchor), caret.max(anchor));
        let (before, sel, after): (String, String, String) = if focused {
            (chars[..a].iter().collect(), chars[a..b].iter().collect(), chars[b..].iter().collect())
        } else {
            (chars.iter().collect(), String::new(), String::new())
        };
        let accent = self.theme("accent", "#0a84ff");
        let border = if focused { accent.clone() } else { self.theme("separator", "#555555") };
        let size = m.spec["size"].as_f64().filter(|s| s.is_finite()).unwrap_or(13.).clamp(1.,256.);
        let base = json!({
            "height":(size+15.).max(28.),"paddingHorizontal":10,"borderRadius":self.theme("controlRadius","6"),
            "flexDirection":"row","alignItems":"center","overflow":"hidden","cursor":"text",
            "backgroundColor":self.theme("inputBg", if self.dark() {"#1e1e22"} else {"#ffffff"}),
            "borderWidth":1,"borderColor":border,
        });
        m.style(0, json!([base, m.spec["style"]]));
        let text = self.theme("text", "#ffffff");
        let shown = |on: bool| if on { "flex" } else { "none" };
        let plain = |on: bool| json!({"fontSize":size,"color":text,"whiteSpace":"nowrap","display":shown(on)});
        let blink = if self.caret_on { accent.clone() } else { json!("transparent") };
        let caret_node = |on: bool| json!({"width":1.5,"height":size+3.,"marginLeft":1,"backgroundColor":blink,"display":shown(on)});
        let composing = focused && !self.preedit.is_empty() && m.spec["secure"] != true;
        m.style(1, plain(!before.is_empty()));
        m.style(2, json!({"fontSize":size,"color":text,"whiteSpace":"nowrap","borderBottomWidth":1,"borderBottomColor":accent,"display":shown(composing)}));
        m.style(3, caret_node(focused && (composing || caret == a)));
        m.style(4, json!({"fontSize":size,"color":"#ffffff","backgroundColor":accent,"whiteSpace":"nowrap","display":shown(!composing && !sel.is_empty())}));
        m.style(5, caret_node(focused && !composing && b > a && caret == b));
        m.style(6, plain(!after.is_empty()));
        m.style(7, json!({"fontSize":size,"color":self.theme("textDim","#999999"),"whiteSpace":"nowrap","display":shown(value.is_empty() && !composing)}));
        for (slot, part, text) in [(0, 0, before), (1, 1, if composing {self.preedit.clone()} else {String::new()}), (2, 3, sel), (3, 5, after)] {
            if m.parts_text[slot] != text {
                scene::set_label(m.parts[part], &text);
                m.parts_text[slot] = text;
            }
        }
        m.label = value;
        let placeholder = self.i18n.caption(&m.spec["placeholder"]);
        if m.aux.as_deref() != Some(placeholder.as_str()) {
            scene::set_label(m.parts[6], &placeholder);
            m.aux = Some(placeholder);
        }
    }
    /// Thumb size and position from the last layout; hidden without overflow.
    fn thumb(&mut self, m: &mut Mounted) {
        let view = scene::frame(m.node).map_or(0., |f| f.3 as f64);
        let content = scene::frame(m.parts[0]).map_or(0., |f| f.3 as f64);
        let shown = self.bars.contains_key(&m.node) || self.drag.is_some_and(|d| d.0 == m.node);
        let style = if content > view + 0.5 && view > 0. {
            let size = (view * view / content).max(28.).min(view);
            let top = m.offset / (content - view) * (view - size);
            let color = if self.dark() {
                "rgba(255,255,255,0.32)"
            } else {
                "rgba(0,0,0,0.3)"
            };
            json!({"position":"absolute","right":2,"top":top,"width":7,"height":size,
                "borderRadius":3.5,"backgroundColor":color,"opacity": if shown {1} else {0}})
        } else {
            json!({"position":"absolute","display":"none"})
        };
        m.style(2, style);
    }
    /// `targets`: what each interactive node does; `buttons`: hover owners.
    /// The captions of a menu's items (and their submenus') as text.
    fn resolve_items(&mut self, items: &mut Value) {
        let Some(list) = items.as_array_mut() else { return };
        for item in list {
            for key in ["label", "hint", "header"] {
                if !item[key].is_null() {
                    item[key] = Value::String(self.i18n.caption(&item[key]));
                }
            }
            if item["submenu"].is_array() {
                self.resolve_items(&mut item["submenu"]);
            }
        }
    }
    fn expand_menu(&mut self, spec: &Value) -> Value {
        let mut spec = spec.clone();
        self.resolve_items(&mut spec["items"]);
        let origin = scene::frame(self.mount).map_or((0., 0.), |f| (f64::from(f.0), f64::from(f.1)));
        // the layer covers the screen
        let screen = self.facts["layers"]["popover"]
            .as_i64()
            .and_then(|n| scene::frame(n as i32))
            .filter(|f| f.2 > 0. && f.3 > 0.)
            .map_or((1920., 1080.), |f| (f64::from(f.2), f64::from(f.3)));
        let caption = |v: &Value| v.as_str().unwrap_or("").to_owned();
        let theme = |k: &str| Some(self.theme_values()[k].clone()).filter(|v| !v.is_null());
        let measure = |t: &str, size: f64, weight: f64| super::menu::measure(t, size, weight);
        super::menu::expand(
            &spec,
            &super::menu::Env {
                caption: &caption,
                theme: &theme,
                measure: &measure,
                screen,
                origin,
                rtl: matches!(self.i18n.lang.as_str(), "ar" | "he" | "fa" | "ur"),
                dark: self.dark(),
            },
        )
    }
    /// The pointer came to `node` (0: left every view): the old bubble goes, and the new view's shows
    /// after `TIP_DELAY` if it has a tooltip.
    fn tip_hover(&mut self, node: i32) {
        self.hide_tip();
        if node != 0 && self.window_focused && find(&mut self.root, node).is_some_and(|m| m.tip.is_some()) {
            self.tip_due = Some(now_ms() + TIP_DELAY);
        }
    }
    fn hide_tip(&mut self) {
        self.tip_due = None;
        for m in std::mem::take(&mut self.tip_view) {
            m.destroy();
        }
    }
    /// The bubble of the hovered view, in the tooltip layer: under it, or above if the screen's bottom
    /// is near, as wide as its text (at most 440) and kept inside the screen.
    fn show_tip(&mut self) {
        let node = self.hover;
        let Some(text) = find(&mut self.root, node).and_then(|m| m.tip.clone()) else { return };
        self.show_tip_at(node, text);
    }
    fn show_tip_at(&mut self, node:i32, text:String) {
        let Some(layer) = self.facts["layers"]["tooltip"].as_i64().filter(|n| scene::exists(*n as i32)) else { return };
        let Some((x, y, _, h)) = scene::frame(node) else { return };
        let screen = scene::frame(layer as i32).filter(|f| f.2 > 0. && f.3 > 0.).map_or((1920., 1080.), |f| (f64::from(f.2), f64::from(f.3)));
        let measured = super::menu::measure(&text, 12., 400.);
        let width = 440f64.min(screen.0 - 16.).min(measured.ceil() + 20.).max(100.);
        let lines = (measured / (width - 20.)).ceil().max(1.);
        let height = (lines * 17. + 16.).min(screen.1 - 16.);
        let (x, y, h) = (f64::from(x), f64::from(y), f64::from(h));
        let left = x.min(screen.0 - width - 8.).max(8.);
        let top = if y + h + height + 8. < screen.1 { y + h + 6. } else { (y - height - 6.).max(8.) };
        let spec = json!({"kind":"view","layer":"tooltip","key":"tip","style":{"position":"absolute","left":left,"top":top,"width":width,
            "paddingHorizontal":10,"paddingVertical":8,"borderRadius":7,"pointerEvents":"none",
            "backgroundColor":self.theme("popupBg", if self.dark() { "#34343a" } else { "#fafafa" }),
            "border":format!("1px solid {}", self.theme("separator", "rgba(128,128,128,0.3)").as_str().unwrap_or("")),
            "boxShadow":"0 4px 14px rgba(0,0,0,0.25)"},
            "children":[{"kind":"text","label":text,"style":{"fontSize":12,"lineHeight":1.4,"color":self.theme("text", if self.dark() { "#ffffff" } else { "#1d1d1f" })}}]});
        let old = std::mem::take(&mut self.tip_view);
        self.tip_view = self.reconcile(self.mount, old, std::slice::from_ref(&spec));
    }
    /// A press at `target`: the layered views it is outside of (a menu, a popover) get their
    /// `onDismiss`. True if one was sent (the caller syncs).
    fn dismiss(&mut self, target: i32) -> bool {
        let mut actions = Vec::new();
        // A layered view inside another (a menu's submenu) is part of it.
        fn reaches(m: &Mounted, target: i32) -> bool {
            scene::within(target, m.node) || m.children.iter().any(|c| reaches(c, target))
        }
        for p in self.portals.clone() {
            let Some(m) = find(&mut self.root, p) else { continue };
            if reaches(m, target) {
                continue;
            }
            let action = m.spec["events"]["onDismiss"].clone();
            if action.is_array() {
                actions.push(action);
            }
        }
        for action in &actions {
            self.send(action, Map::new());
        }
        !actions.is_empty()
    }
    /// Is `target` in this view: under its mount, or in one of its layered views.
    fn owns(&self, target: i32) -> bool {
        scene::within(target, self.mount) || self.portals.iter().any(|p| scene::within(target, *p))
    }
    fn index(&mut self) {
        fn layered(list: &[Mounted], out: &mut Vec<i32>) {
            for m in list {
                if m.layer != 0 {
                    out.push(m.node);
                }
                layered(&m.children, out);
            }
        }
        self.portals.clear();
        layered(&self.root, &mut self.portals);
        fn fitted(list: &[Mounted]) -> bool {
            list.iter().any(|m| m.spec["popoverStyle"].is_object() || fitted(&m.children))
        }
        self.fit_popovers = fitted(&self.root);
        fn walk(list: &[Mounted], t: &mut HashMap<i32, Target>, b: &mut HashMap<i32, i32>, ev: &mut HashMap<i32, Value>, drops: &mut HashMap<u32,(Value,bool)>) {
            for m in list {
                if m.drop.0!=0 { drops.insert(m.drop.0,(m.drop.1.clone(),m.drop.2)); }
                if m.kind == Kind::View && m.spec["events"].is_object() {
                    ev.insert(m.node, m.spec["events"].clone());
                }
                if m.tip.is_some() {
                    b.entry(m.node).or_insert(m.node);
                }
                match m.kind {
                    Kind::View => {
                        if let Some(action) = &m.click {
                            t.insert(m.node, Target::Click(action.clone(), Value::Null));
                        }
                        if m.spec["hover"].is_object()
                            || ["onMouseEnter", "onMouseLeave", "onMouseDown", "onMouseUp"]
                                .iter()
                                .any(|event| m.spec["events"][*event].is_array())
                        {
                            b.insert(m.node, m.node);
                        }
                    }
                    Kind::Button if m.spec["disabled"] != true => {
                        let value = m.spec.get("value").cloned().unwrap_or(Value::Null);
                        t.insert(m.node, Target::Click(m.spec["action"].clone(), value));
                        b.insert(m.node, m.node);
                    }
                    Kind::Input => {
                        t.insert(m.node, Target::Field);
                    }
                    Kind::Scroll => {
                        t.insert(m.node, Target::Scroll);
                        t.insert(m.parts[1], Target::Thumb(m.node));
                    }
                    _ => {}
                }
                walk(&m.children, t, b, ev, drops);
            }
        }
        // Keep the buckets across reconciliations: Calculator has the same
        // keys on every hover/press, and Monitor repeatedly rebuilds its tabs.
        self.targets.clear();
        self.buttons.clear();
        self.events.clear();
        self.drops.clear();
        walk(&self.root, &mut self.targets, &mut self.buttons, &mut self.events, &mut self.drops);
    }
}
/// Interaction: pointer, wheel, keys, the refresh timer and caret/scroll-bar timers.
impl Host {
    /// The nearest interactive ancestor of `node` inside this view.
    fn target(&self, mut node: i32, want: impl Fn(&Target) -> bool) -> Option<(i32, Target)> {
        for _ in 0..4096 {
            if node <= 0 || node == self.mount {
                return None;
            }
            if let Some(t) = self.targets.get(&node).filter(|t| want(t)) {
                return Some((node, t.clone()));
            }
            node = scene::parent(node);
        }
        None
    }
    /// Runs `f` on the widget mounted at `node`, lent out of the tree so `f` can
    /// use the host (theme, focus) while it restyles the widget.
    fn with_mounted(&mut self, node: i32, f: impl FnOnce(&mut Self, &mut Mounted)) {
        let Some(slot) = find(&mut self.root, node) else {
            return;
        };
        let mut m = std::mem::replace(slot, Mounted::new(Kind::Empty, String::new()));
        f(self, &mut m);
        // The lent slot still holds the placeholder (node 0) until it is put back.
        if let Some(slot) = find(&mut self.root, 0) {
            *slot = m;
        }
    }
    fn restyle(&mut self, node: i32) {
        self.with_mounted(node, |host, m| match m.kind {
            Kind::Button => host.button_style(m),
            Kind::Input => host.field_style(m),
            Kind::Scroll => host.thumb(m),
            Kind::View if m.spec["hover"].is_object() => {
                let lit = host.hover == m.node;
                let shown = if lit { json!([m.base, m.spec["hover"]]) } else { m.base.clone() };
                m.style(0, shown);
                lit_children(&mut m.children, lit);
            }
            _ => {}
        });
    }
    fn set_hover(&mut self, node: i32) {
        if self.update_hover(node) {
            self.sync();
        }
    }
    fn update_hover(&mut self, node: i32) -> bool {
        if node == self.hover {
            return false;
        }
        let old = std::mem::replace(&mut self.hover, node);
        self.tip_hover(node);
        let mut changed = self.pointer_action(old, "onMouseLeave");
        changed |= self.pointer_action(node, "onMouseEnter");
        for n in [old, node] {
            if n != 0 {
                self.restyle(n);
            }
        }
        changed
    }
    /// Send the action, but reconcile only after all actions of this event.
    fn pointer_action(&mut self, node: i32, event: &str) -> bool {
        if node == 0 {
            return false;
        }
        let action = find(&mut self.root, node)
            .map(|m| m.spec["events"][event].clone())
            .filter(Value::is_array);
        if let Some(action) = action {
            // where the view is (window coordinates): a slider turns the pointer into its value
            let mut extra = Map::new();
            if let (Some((x, y, w, h)), Some((fx, fy, _, _))) = (scene::frame(node), scene::frame(self.mount)) {
                extra.insert("frame".into(), json!([x - fx, y - fy, w, h]));
            }
            self.send(&action, extra);
            true
        } else {
            false
        }
    }
    /// "onMouseDown" bubbles from the node under the pointer: the first view that listens gets
    /// it (a drag surface, the backdrop of a dialog), and nothing above the nearest clickable
    /// node does — what is pressed there belongs to it.
    fn press_action(&mut self, mut node: i32) -> bool {
        for _ in 0..4096 {
            if node <= 0 || node == self.mount {
                break;
            }
            if self.events.get(&node).is_some_and(|e| e["onMouseDown"].is_array()) {
                return self.pointer_action(node, "onMouseDown");
            }
            if matches!(self.targets.get(&node), Some(Target::Click(..))) {
                break;
            }
            node = scene::parent(node);
        }
        false
    }
    fn focus(&mut self, node: i32) {
        if node == self.field {
            return;
        }
        self.clear_composition();
        let old = std::mem::replace(&mut self.field, node);
        if node != 0 {
            // the caret at the end, or the selection the field asked for (select: [from, to], selectAll)
            if let Some(m) = find(&mut self.root, node) {
                let n = m.label.chars().count();
                let (from, to) = match m.spec["select"].as_array() {
                    Some(r) if r.len() == 2 => (r[0].as_u64().unwrap_or(0) as usize, r[1].as_u64().unwrap_or(0) as usize),
                    _ if m.spec["selectAll"] == true => (0, n),
                    _ => (n, n),
                };
                self.anchor = from.min(n);
                self.caret = to.min(n);
                self.caret_value = m.label.clone();
            }
        }
        self.caret_on = true;
        self.next_blink = (node != 0).then(|| now_ms() + CARET_BLINK);
        for n in [old, node] {
            if n != 0 {
                self.restyle(n);
            }
        }
    }
    fn blur(&mut self) {
        self.focus(0);
    }
    /// Pointer focus changes may commit an inline editor. Submit/cancel retain
    /// their own actions and do not also commit the cancelled field.
    fn pointer_focus(&mut self, node: i32) -> bool {
        let action = (node != self.field).then(|| find(&mut self.root, self.field)
            .map(|m| m.spec["blur"].clone()).filter(Value::is_array)).flatten();
        self.focus(node);
        if let Some(action) = action { self.send(&action, Map::new()); true } else { false }
    }
    /// Runs a widget action like the React host's `send([cmd, key], extra)`.
    fn dispatch(&mut self, action: &Value, extra: Map<String, Value>) {
        // Model changes may arrive in the same task as a click, before tick().
        // Revalidate selection and actions against the current native source.
        if self.app.invalidated() { self.sync(); }
        self.send(action, extra);
        self.sync();
    }
    /// Completed URI data only. Tokens belong to the destination/action lifetime,
    /// so navigation or closing a window invalidates a pending drop safely.
    pub(crate) fn file_drop(&mut self, token:u32, paths:&Value, internal_move:bool)->bool {
        let Some((action,native_only))=self.drops.get(&token).cloned() else { return false; };
        if native_only && !internal_move {return true;}
        let Some(paths)=paths.as_array().filter(|p| !p.is_empty() && p.len()<=4096 && p.iter().all(Value::is_string)) else { return true; };
        let mut extra=Map::new();
        extra.insert("paths".into(),Value::Array(paths.clone()));
        extra.insert("internalMove".into(),json!(internal_move));
        self.dispatch(&action,extra); true
    }
    pub(crate) fn file_drop_destination(&self, token:u32) -> Option<Value> {
        self.drops.get(&token).map(|(action, _)| action.clone())
    }
    pub(crate) fn file_drag_hover(&mut self, token:u32, copy:bool) {
        let motion_allowed = |settings:&Value| settings["reduceMotion"] != true && settings["effects"] != false;
        let animate = self.preferences.as_ref().map_or_else(|| motion_allowed(&self.facts["settings"]),
            |(reader, _)| motion_allowed(&reader.read()));
        fn apply(nodes: &mut [Mounted], token:u32, animate:bool) {
            for node in nodes {
                let hovered = token != 0 && node.drop.0 == token && node.kind == Kind::View;
                if hovered && node.drag_base.is_none() {
                    let base = node.raw[0].clone();
                    node.drag_base = Some(base.clone());
                    node.style(0, json!([base, {"backgroundColor":"rgba(53,132,228,0.25)","border":"1px solid #62a8fa"}]));
                    if animate && node.key.starts_with("entry:") {
                        if let Some(base) = scene::animation_props(node.node) {
                            let from = crate::anim::AnimProps { scale_x: base.scale_x * 0.97, scale_y: base.scale_y * 0.97, ..base };
                            scene::apply_animation(node.node, from);
                            unsafe { crate::anim::axia_anim_start(node.node, now_ms(), 120., 2, &from, &base, &base); }
                        }
                    }
                } else if !hovered {
                    if let Some(base) = node.drag_base.take() {
                        let mut animation = crate::anim::AnimProps::default();
                        if unsafe { crate::anim::axia_anim_clear(node.node, &mut animation) } != 0 {
                            scene::apply_animation(node.node, animation);
                        }
                        node.style(0, base);
                    }
                }
                apply(&mut node.children, token, animate);
            }
        }
        apply(&mut self.root, token, animate);
        self.hide_tip();
        fn target(nodes:&[Mounted], token:u32) -> Option<(i32, String)> {
            for node in nodes {
                if token != 0 && node.drop.0 == token && node.key.starts_with("entry:") {
                    if let Some(name) = &node.tip { return Some((node.node, name.clone())); }
                }
                if let Some(found) = target(&node.children, token) { return Some(found); }
            }
            None
        }
        if let Some((node, name)) = target(&self.root, token) {
            let text = self.i18n.caption(&json!({"key":if copy {"files.drag.copyTo"} else {"files.drag.moveTo"},"params":{"name":name}}));
            self.show_tip_at(node, text);
        }
    }
    fn send(&mut self, action: &Value, extra: Map<String, Value>) {
        let mut input = Map::new();
        input.insert("cmd".into(), action[0].clone());
        input.insert("key".into(), action[1].clone());
        // what an action says after its command and key (a menu row: ["menuEvent", item, id])
        if let Some(rest) = action.as_array().filter(|a| a.len() > 2) {
            input.insert("rest".into(), Value::Array(rest[2..].to_vec()));
        }
        input.extend(extra);
        if let Some(info) = &self.pointer_info {
            for (k, v) in info {
                input.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }
        let reply = self.app.request(&Value::Object(input));
        self.queue(&reply);
    }
    fn scroll_by(&mut self, node: i32, delta: f64) {
        let Some(m) = find(&mut self.root, node) else {
            return;
        };
        let view = scene::frame(m.node).map_or(0., |f| f.3 as f64);
        let content = scene::frame(m.parts[0]).map_or(0., |f| f.3 as f64);
        let max = (content - view).max(0.);
        let offset = (m.offset.min(max) + delta).clamp(0., max);
        if max <= 0. {
            return;
        }
        let changed = offset != m.offset;
        m.offset = offset;
        m.style(1, json!({"translateY": -offset}));
        let action = m.spec["onScroll"].clone();
        self.bars.insert(node, now_ms() + BAR_SHOWN);
        self.restyle(node);
        if changed && action.is_array() {
            self.dispatch(&action, Map::from_iter([
                ("offset".into(), json!(offset)), ("height".into(), json!(view)),
            ]));
        }
    }
    /// The scroll offset that puts the thumb's top at `top` (drag).
    fn scroll_to_thumb(&mut self, node: i32, y: f64) {
        let Some(m) = find(&mut self.root, node) else {
            return;
        };
        let Some((_, oy, _, view)) = scene::frame(m.node) else {
            return;
        };
        let content = scene::frame(m.parts[0]).map_or(0., |f| f.3 as f64);
        let view = view as f64;
        if content <= view {
            return;
        }
        let size = (view * view / content).max(28.).min(view);
        let grab = self.drag.map_or(0., |d| d.1);
        let top = (y - oy as f64 - grab).clamp(0., view - size);
        let target = top / (view - size).max(1.) * (content - view);
        let current = m.offset;
        self.scroll_by(node, target - current);
    }
    /// Some(mount) when the event is this view's: JS then sees it on the mount node.
    /// The nearest ancestor of `node` (itself first) with an `events` entry `name`, and its action.
    fn ancestor_event(&self, mut node: i32, name: &str) -> Option<(i32, Value)> {
        for _ in 0..4096 {
            if node <= 0 || node == self.mount {
                return None;
            }
            if let Some(action) = self.events.get(&node).map(|e| &e[name]).filter(|a| a.is_array()) {
                return Some((node, action.clone()));
            }
            node = scene::parent(node);
        }
        None
    }
    /// What the app is told about a pointer event: where (in the view), the button and the modifiers.
    fn pointer_data(&self, x: f32, y: f32, button: i32) -> Map<String, Value> {
        let (fx, fy) = scene::frame(self.mount).map_or((0., 0.), |f| (f.0, f.1));
        let m = super::modifiers();
        Map::from_iter([
            ("x".into(), json!(x - fx)),
            ("y".into(), json!(y - fy)),
            ("screenX".into(), json!(x)),
            ("screenY".into(), json!(y)),
            ("button".into(), json!(button)),
            ("shift".into(), json!(m & 1 != 0)),
            ("ctrl".into(), json!(m & 2 != 0)),
            ("alt".into(), json!(m & 4 != 0)),
            ("meta".into(), json!(m & 16 != 0)),
        ])
    }
    /// Some(mount) when the event is this view's: JS then sees it on the mount node.
    pub fn pointer(&mut self, kind: &str, target: i32, x: f32, y: f32, button: i32) -> Option<i32> {
        if kind == "move" {
            let inside = self.owns(target);
            if self.app.pointer_moved(inside) { self.sync(); }
        }
        // A pointer press can move a custom editor's caret without changing the
        // host's field id. Discard the old composition before moving it, but
        // keep the hit target alive until the pointer event has been delivered.
        let cancel_ime = kind == "down" && self.field == 0 && self.composition.is_some();
        if cancel_ime { self.clear_composition(); }
        self.pointer_info = Some(self.pointer_data(x, y, button));
        if self.capture && kind == "move" {
            self.dispatch(&json!(["pointerMove"]), Map::new());
        }
        let was_captured = self.capture;
        let out = self.pointer_event(kind, target, x, y, button);
        if kind == "down" && !was_captured && self.capture {
            self.capture_button = Some(button);
        }
        if self.capture && kind == "up" && button == self.capture_button.unwrap_or(0) {
            self.dispatch(&json!(["dragEnd"]), Map::new());
            self.capture_button = None;
        }
        self.pointer_info = None;
        if cancel_ime { self.sync(); }
        out
    }
    #[cfg(test)]
    pub(super) fn captured_button(&self) -> Option<i32> {
        self.capture.then_some(self.capture_button.unwrap_or(0))
    }
    fn pointer_event(&mut self, kind: &str, target: i32, x: f32, y: f32, button: i32) -> Option<i32> {
        let _ = x;
        let inside = self.owns(target);
        if self.icon_mode().is_some() {
            return inside.then_some(self.mount);
        }
        match kind {
            "move" => {
                if let Some((node, _)) = self.drag {
                    self.scroll_to_thumb(node, y as f64);
                }
                let hover = if inside {
                    let mut node = target;
                    while node != 0 && node != self.mount && !self.buttons.contains_key(&node) {
                        node = scene::parent(node);
                    }
                    if self.buttons.contains_key(&node) {
                        node
                    } else {
                        0
                    }
                } else {
                    0
                };
                self.set_hover(hover);
                if inside {
                    if let Some((_, action)) = self.ancestor_event(target, "onMouseMove") {
                        self.dispatch(&action, Map::new());
                    }
                }
            }
            "down" => {
                if self.held {
                    // a click on the overlay that holds the text is not a click away from it
                    if !inside { return None; }
                    self.held = false;
                }
                if !inside && self.app.text_input() {
                    self.app.blur();
                    self.sync();
                }
                self.hide_tip();
                if !self.portals.is_empty() && self.dismiss(target) {
                    self.sync();
                }
                if button != 0 {
                    if button == 1 && inside {
                        if let Some((_, action)) = self.ancestor_event(target, "onMiddleMouseDown") {
                            self.dispatch(&action, Map::new());
                        }
                    }
                    let field = if inside {
                        self.target(target, |t| matches!(t, Target::Field))
                            .map_or(0, |(n, _)| n)
                    } else {
                        0
                    };
                    if self.pointer_focus(field) { self.sync(); }
                    return inside.then_some(self.mount);
                }
                self.double_press = if inside {
                    self.ancestor_event(target, "onDoubleClick").map_or(0, |(node, _)| node)
                } else { 0 };
                let old = std::mem::take(&mut self.pressed);
                if old != 0 {
                    self.restyle(old);
                }
                let mut changed = self.pointer_action(old, "onMouseUp");
                if !inside {
                    changed |= self.pointer_focus(0);
                    if changed {
                        self.sync();
                    }
                    return None;
                }
                if let Some((thumb, Target::Thumb(scroll))) =
                    self.target(target, |t| matches!(t, Target::Thumb(_)))
                {
                    let top = scene::frame(thumb).map_or(0., |f| f.1 as f64);
                    self.drag = Some((scroll, y as f64 - top));
                    self.bars.insert(scroll, f64::INFINITY);
                    if changed {
                        self.sync();
                    }
                    return Some(self.mount);
                }
                self.pressed = self
                    .target(target, |t| matches!(t, Target::Click(..)))
                    .map_or(0, |(n, _)| n);
                if self.pressed != 0 {
                    self.restyle(self.pressed);
                }
                changed |= self.press_action(target);
                let field = self
                    .target(target, |t| matches!(t, Target::Field))
                    .map_or(0, |(n, _)| n);
                let editor_blurred = field != 0 && self.app.text_input();
                if editor_blurred { self.app.blur(); }
                changed |= self.pointer_focus(field);
                if changed || editor_blurred {
                    self.sync();
                }
            }
            "up" => {
                if button != 0 {
                    if button == 2 && inside {
                        if let Some((_, action)) = self.ancestor_event(target, "onContextMenu") {
                            self.dispatch(&action, Map::new());
                        }
                    }
                    return inside.then_some(self.mount);
                }
                if let Some((node, _)) = self.drag.take() {
                    self.bars.insert(node, now_ms() + BAR_SHOWN);
                    self.restyle(node);
                }
                let pressed = std::mem::take(&mut self.pressed);
                if pressed != 0 {
                    self.restyle(pressed);
                }
                let mut changed = self.pointer_action(pressed, "onMouseUp");
                if inside && pressed != 0 {
                    if let Some((node, Target::Click(action, value))) =
                        self.target(target, |t| matches!(t, Target::Click(..)))
                    {
                        if node == pressed {
                            let mut extra = Map::new();
                            if !value.is_null() {
                                extra.insert("value".into(), value);
                            }
                            self.send(&action, extra);
                            changed = true;
                        }
                    }
                }
                // Only a complete press/release on this view counts as a click.
                // A release after dragging in from elsewhere must never open a file.
                let origin = std::mem::take(&mut self.double_press);
                if let Some((node, action)) = inside.then(|| self.ancestor_event(target, "onDoubleClick")).flatten()
                    .filter(|(node, _)| *node == origin) {
                    let now = now_ms();
                    if self.last_click.0 == node && now - self.last_click.1 < 450. {
                        self.last_click = (0, 0.);
                        self.send(&action, Map::new());
                        changed = true;
                    } else {
                        self.last_click = (node, now);
                    }
                } else {
                    self.last_click = (0, 0.);
                }
                if changed {
                    self.sync();
                }
            }
            "wheel" if inside => {
                self.hide_tip();
                if self.wheel_at(target, 0., -(button as f64) * WHEEL_STEP, i64::from(button)) {
                    self.sync();
                }
            }
            _ => {}
        }
        inside.then_some(self.mount)
    }
    pub fn gesture(
        &mut self,
        kind: &str,
        phase: &str,
        target: i32,
        dx: f64,
        dy: f64,
    ) -> Option<i32> {
        if !self.owns(target) {
            return None;
        }
        if let Some((_, action)) = self.ancestor_event(target, "onGesture") {
            self.dispatch(&action, Map::from_iter([
                ("kind".into(), json!(kind)), ("phase".into(), json!(phase)),
                ("dx".into(), json!(dx)), ("dy".into(), json!(dy)),
            ]));
            return Some(self.mount);
        }
        if kind == "scroll" && self.icon_mode().is_none() {
            if phase == "begin" {
                self.wheel_rest = 0.;
            } else if (dx != 0. || dy != 0.) && dx.is_finite() && dy.is_finite() {
                self.hide_tip();
                // whole notches for the views that move line by line, as the shell counts them
                self.wheel_rest += dy;
                let steps = (self.wheel_rest / WHEEL_STEP).trunc();
                self.wheel_rest -= steps * WHEEL_STEP;
                if self.wheel_at(target, dx, dy, -steps as i64) {
                    // touchpads and fine wheels send many events a frame: draw once for them all
                    self.next_sync = Some(now_ms());
                }
            }
        }
        Some(self.mount)
    }
    /// The nearest scrolling list under `node` that has something to scroll: one that shows all
    /// its content lets the wheel through to the one around it.
    fn scrollable(&mut self, mut node: i32) -> Option<i32> {
        for _ in 0..4096 {
            let (found, _) = self.target(node, |t| matches!(t, Target::Scroll))?;
            if let Some(m) = find(&mut self.root, found) {
                let view = scene::frame(m.node).map_or(0., |f| f.3);
                if scene::frame(m.parts[0]).map_or(0., |f| f.3) > view {
                    return Some(found);
                }
            }
            node = scene::parent(found);
        }
        None
    }
    /// A scroll over `target`, from a wheel or a touchpad: the view that listens to the wheel takes
    /// it (always with Ctrl or Cmd, which zooms; otherwise where nothing scrolls), or else the
    /// scrolling list moves. True when the app was told and has to be drawn again.
    fn wheel_at(&mut self, target: i32, delta_x: f64, delta_y: f64, notches: i64) -> bool {
        let mods = super::modifiers();
        let wheel = self.ancestor_event(target, "onWheel");
        let scroll = self.scrollable(target);
        match (wheel, scroll) {
            (Some((_, action)), scroll) if mods & (2 | 16) != 0 || scroll.is_none() => {
                let extra = Map::from_iter([
                    ("deltaX".into(), json!(delta_x)),
                    ("deltaY".into(), json!(delta_y)),
                    ("notches".into(), json!(notches)),
                ]);
                self.send(&action, extra);
                true
            }
            (_, Some(node)) => {
                self.scroll_by(node, delta_y);
                // an app that follows the offset (onScroll) draws at the next frame too
                self.next_sync = Some(now_ms());
                false
            }
            _ => false,
        }
    }
    fn edit(&mut self, text: String) {
        let Some(m) = find(&mut self.root, self.field) else {
            return;
        };
        let change = m.spec["change"].clone();
        let (action, extra) = if change.is_array() {
            (change, Map::from_iter([("value".into(), json!(text))]))
        } else {
            (json!(["query", text]), Map::new())
        };
        self.caret_on = true;
        self.next_blink = Some(now_ms() + CARET_BLINK);
        self.dispatch(&action, extra);
    }
    /// A field's new text and where its caret and selection are after it.
    fn edit_to(&mut self, text: String, caret: usize, anchor: usize) {
        self.caret = caret;
        self.anchor = anchor;
        self.caret_value = text.clone();
        self.edit(text);
    }
    fn field_key(&mut self, key: &str, flags: i32) -> Option<(Value, Map<String, Value>)> {
        let m = find(&mut self.root, self.field)?;
        if !m.spec["keys"].as_array()?.iter().any(|k| k == key) {
            return None;
        }
        let name = m.spec["onKey"].as_array()?.first()?.clone();
        let mut extra = Map::new();
        for (k, bit) in [("shift", 1), ("ctrl", 2), ("alt", 4), ("meta", 16)] {
            extra.insert(k.into(), json!(flags & bit != 0));
        }
        Some((json!([name, key]), extra))
    }
    fn field_value(&mut self) -> Option<String> {
        let m = find(&mut self.root, self.field)?;
        Some(m.label.clone())
    }
    fn clear_composition(&mut self) {
        if self.field == 0 && self.composition.is_some() && self.app.native_ime() {
            self.app.set_composition(axia_native::ImeComposition::default());
        }
        self.composition = None;
        self.preedit.clear();
        if self.ime_popup != 0 {
            if self.mount_alive() && scene::within(self.ime_popup, self.mount) {
                scene::destroy(self.ime_popup);
            }
            self.ime_popup = 0;
            self.ime_popup_style = Props::default();
        }
    }
    pub(super) fn reset_composition(&mut self) {
        if self.composition.is_some() || !self.preedit.is_empty() || self.ime_popup != 0 {
            self.clear_composition();
            if self.field == 0 { self.sync(); } else { self.restyle(self.field); }
        }
    }
    /// Returns None without a native field; Some(false) lets a shortcut continue.
    pub(super) fn ime_key(&mut self, key: &crate::keyboard::KeyInfo) -> Option<bool> {
        if self.update_model_focus() { self.sync(); }
        if !self.owns_text_input() { return None; }
        let editor = self.field == 0;
        if editor && !self.app.native_ime() { return None; }
        if !editor && find(&mut self.root, self.field).is_none_or(|m| m.spec["secure"] == true) {
            self.clear_composition();
            return Some(false);
        }
        if self.composition.is_none() && !crate::input_method::enabled() { return Some(false); }
        let update = self.composition.get_or_insert_with(Default::default).key(key);
        if !update.committed.is_empty() { self.paste_text(&update.committed); }
        if editor {
            self.app.set_composition(axia_native::ImeComposition {
                preedit: update.preedit, candidates: update.candidates, selected: update.selected,
            });
            self.sync();
        } else {
            self.preedit = update.preedit;
            self.restyle(self.field);
            self.show_ime_candidates(&update.candidates, update.selected);
        }
        Some(update.consumed)
    }
    fn show_ime_candidates(&mut self, candidates: &[String], selected: usize) {
        if candidates.is_empty() {
            if self.ime_popup != 0 {
                scene::destroy(self.ime_popup);
                self.ime_popup = 0;
                self.ime_popup_style = Props::default();
            }
            return;
        }
        let (Some((x, y, _, h)), Some((mx, my, mw, mh))) = (scene::frame(self.field), scene::frame(self.mount)) else { return; };
        if self.ime_popup == 0 {
            self.ime_popup = scene::create(scene::TEXT);
            if self.ime_popup == 0 { return; }
            scene::insert(self.mount, self.ime_popup, 0);
        }
        if scene::next_sibling(self.ime_popup) != 0 { scene::insert(self.mount, self.ime_popup, 0); }
        let first = selected / 9 * 9;
        let label = candidates.iter().enumerate().skip(first).take(9).map(|(i, s)| {
            if i == selected { format!("[{} {}]", i - first + 1, s) } else { format!("{} {}", i - first + 1, s) }
        }).collect::<Vec<_>>().join("   ");
        scene::set_label(self.ime_popup, &label);
        let available = (mw as f64 - 8.).max(32.);
        let measured = super::measure_text(&label, 15., 400.) + 20.;
        let width = measured.clamp(32., available);
        let left = ((x-mx) as f64).clamp(4., (mw as f64-width-4.).max(4.));
        let height = (measured / width).ceil() * 21. + 10.;
        let below = (y-my+h+4.) as f64;
        let top = if below + height <= mh as f64 - 4. { below } else { (y-my) as f64 - height - 4. };
        let style = style::normalize(&json!({"position":"absolute","left":left,
            "top":top.max(4.), "width":width, "maxWidth":available,
            "paddingHorizontal":8,"paddingVertical":5,"borderRadius":6,"borderWidth":1,
            "borderColor":self.theme("separator","#555555"),"backgroundColor":self.theme("windowBg","#222222"),
            "color":self.theme("text","#ffffff"),"fontSize":15,"whiteSpace":"normal","pointerEvents":"none"}));
        scene::set_style(self.ime_popup, &style::diff(&self.ime_popup_style, &style));
        self.ime_popup_style = style;
    }
    pub fn owns_text_input(&self) -> bool {
        (self.field != 0 || self.app.text_input()) && self.effective_focus() && self.icon_mode().is_none()
    }
    /// A shell overlay is about to take the keyboard and type here: until `insert_held` or
    /// `release_text`, losing the focus and clicks outside leave the field or editor as it is.
    pub fn hold_text(&mut self) -> bool {
        // A view already held for another overlay has no focus now and stays held for that one.
        let owns = self.owns_text_input();
        self.held |= owns;
        owns
    }
    /// Types `text` where the text was held, once the view has the focus again. False if it cannot.
    pub fn insert_held(&mut self, text: &str) -> bool {
        if self.update_model_focus() { self.sync(); }
        if !self.held || !self.window_focused || (self.field == 0 && !self.app.text_input()) {
            self.release_text();
            return false;
        }
        self.held = false;
        self.paste_text(text)
    }
    /// The overlay typed nothing. A view that did not get the focus back lets go of its text now.
    pub fn release_text(&mut self) {
        if std::mem::take(&mut self.held) && !self.window_focused {
            self.app.blur();
            self.blur();
            self.sync();
        }
    }
    /// Keys for the focused field. Shortcuts with Ctrl, Alt or Super pass, except paste.
    pub fn key(&mut self, key: &str, chr: &str, flags: i32) -> bool {
        self.key_event(key, chr, flags, &axia_native::KeyFacts::default())
    }
    /// The same, with the physical key code, the base key, the repeat flag and Shift for apps that use them.
    pub fn key_event(&mut self, key: &str, chr: &str, flags: i32, facts: &axia_native::KeyFacts) -> bool {
        if self.update_model_focus() { self.sync(); }
        self.hide_tip();
        if !self.window_focused || self.icon_mode().is_some() {
            return false;
        }
        if self.field == 0 {
            let Some(reply) = self.app.key_event(key, chr, flags, facts) else {
                return false;
            };
            self.queue(&reply);
            self.sync();
            return true;
        }
        // "keys": ["ArrowDown", …] with "onKey": ["key"]: the keys a field passes on to the app
        // (the arrows and Enter of a search that lists results) as `["key", name]` with the modifiers.
        // Shift is not among `flags` (the field reads the shifted name), but a key hook reports it.
        if let Some((action, extra)) = self.field_key(key, flags | i32::from(facts.shift)) {
            self.dispatch(&action, extra);
            return true;
        }
        let (ctrl, alt, meta) = (flags & 2 != 0, flags & 4 != 0, flags & 16 != 0);
        let Some(value) = self.field_value() else {
            self.field = 0;
            return false;
        };
        let altgr = flags & 8 != 0;
        let plain_alt = alt && !altgr;
        let secure = find(&mut self.root, self.field).is_some_and(|m| m.spec["secure"] == true);
        let mut field = crate::text_edit::Field::new(&value, self.caret, self.anchor);
        // Alt is for the shell's shortcuts (and word moves), not a typed character; AltGr types.
        let out = field.key(
            crate::text_edit::Key {
                key,
                chr: if plain_alt { "" } else { chr },
                command: ctrl || meta,
                alt: plain_alt,
                shift: flags & 1 != 0,
                base: key,
            },
            secure,
        );
        if !out.handled {
            if let Some(reply) = self.app.key_event(key, chr, flags, facts) {
                // A shortcut can transfer focus from a search field to a custom editor.
                if self.app.text_input() { self.blur(); }
                self.queue(&reply);
                self.sync();
                return true;
            }
            return false;
        }
        if out.paste {
            self.enqueue_effect(&json!({"kind":"paste","host":true}));
            return true;
        }
        if let Some(text) = out.copy {
            self.enqueue_effect(&json!({"kind":"copy","text":text,"host":true}));
        }
        if out.cancel {
            let cancel = find(&mut self.root, self.field).map(|m| m.spec["cancel"].clone()).filter(Value::is_array);
            self.blur();
            if let Some(action) = cancel {
                self.dispatch(&action, Map::new());
            }
        } else if out.submit {
            let keep = find(&mut self.root, self.field).is_some_and(|m| m.spec["keepFocus"] == true);
            let submit = find(&mut self.root, self.field).map(|m| m.spec["submit"].clone()).filter(Value::is_array);
            if let Some(action) = submit {
                if !keep { self.blur(); }
                self.dispatch(&action, Map::new());
            }
        } else if out.changed {
            let text = field.value();
            if text.chars().count() <= 2048 {
                self.edit_to(text, field.caret, field.anchor);
            }
        } else {
            // only the caret or the selection moved
            self.caret = field.caret;
            self.anchor = field.anchor;
            self.caret_on = true;
            self.next_blink = Some(now_ms() + CARET_BLINK);
            self.restyle(self.field);
        }
        true
    }
    pub fn paste(&mut self, text: &str) {
        self.paste_text(text);
    }
    /// False when nothing took the text: no field or editor, or one it does not fit in.
    fn paste_text(&mut self, text: &str) -> bool {
        if self.field == 0 {
            let Some(reply) = self.app.paste(text) else { return false };
            self.queue(&reply);
            self.sync();
            return true;
        }
        let Some(value) = self.field_value() else { return false };
        let mut field = crate::text_edit::Field::new(&value, self.caret, self.anchor);
        if !field.insert(text) || field.value().chars().count() > 2048 {
            return false;
        }
        self.edit_to(field.value(), field.caret, field.anchor);
        true
    }
    /// Use measured geometry after layout, as PopBox did: keep a dropdown in
    /// the window, align its trailing edge in RTL and flip it above its anchor.
    fn position_popovers(&mut self) {
        if !self.fit_popovers { return; }
        fn collect(list: &[Mounted], out: &mut Vec<(i32, String, Value)>) {
            for m in list {
                if m.spec["popoverStyle"].is_object() {
                    out.push((m.node, m.spec["anchorKey"].as_str().unwrap_or("").into(), m.spec["popoverStyle"].clone()));
                }
                collect(&m.children, out);
            }
        }
        fn named(list: &[Mounted], key: &str) -> Option<i32> {
            list.iter().find_map(|m| if m.key == key { Some(m.node) } else { named(&m.children, key) })
        }
        let Some((fx, fy, fw, fh)) = scene::frame(self.mount).filter(|f| f.2 > 16. && f.3 > 0.) else { return; };
        let mut popovers = vec![];
        collect(&self.root, &mut popovers);
        if popovers.is_empty() { return; }
        let lang = self.i18n.lang.clone();
        let rtl = self.facts["context"]["direction"].as_str().map(|d|d=="rtl")
            .unwrap_or_else(||self.i18n.entry(&lang,"meta","direction")==Some(json!("rtl")));
        for (node, anchor, style) in popovers {
            let Some((ax, ay, aw, ah)) = named(&self.root, &anchor).and_then(scene::frame) else { continue; };
            let w = style["width"].as_f64().unwrap_or(240.).min(fw as f64 - 16.);
            let h = scene::frame(node).map_or(0., |f| f.3 as f64);
            let x = (ax-fx) as f64 + if rtl { aw as f64-w } else { 0. };
            let below = (ay-fy+ah) as f64 + 4.;
            let above = (ay-fy) as f64 - h - 4.;
            let top = if below+h > fh as f64-6. && above>6. { above } else { below };
            if let Some(m) = find(&mut self.root,node) {
                m.style(0,json!([style,{"left":x.clamp(8.,(fw as f64-w-8.).max(8.)),"top":top,"width":w}]));
            }
        }
    }
    pub fn tick(&mut self, now: f64) {
        // Icons depend on the explicit size in facts(), not the mount's
        // layout. Their sync path never measures context/width; checking it
        // here would rebuild every icon on every compositor frame.
        if self.icon_mode().is_some() {
            return;
        }
        let appearance_changed = self.appearance.as_ref().is_some_and(|source| source.pending())
            && self.refresh_appearance();
        if self.locale.as_ref().is_some_and(|source| source.pending())
            || self.preferences.as_ref().is_some_and(|(_, changes)| changes.pending()) {
            let facts = std::mem::take(&mut self.facts);
            self.facts(facts);
        } else if appearance_changed {
            self.render_epoch = self.render_epoch.wrapping_add(1);
            self.sync();
        }
        // The window was resized: update either viewport dimension, even for idle apps.
        let (width, height) = scene::frame(self.mount).map_or((0., 0.), |f| (f.2, f.3));
        let resized = width > 1. && (width - self.width).abs() >= 1.
            || height > 1. && (height - self.height).abs() >= 1.;
        let focus_changed = self.update_model_focus();
        if resized || focus_changed || self.app.invalidated() || self.next_sync.is_some_and(|t| now >= t) {
            self.sync();
        }
        self.position_popovers();
        if self.tip_due.is_some_and(|t| now >= t) {
            self.tip_due = None;
            self.show_tip();
        }
        if self.next_blink.is_some_and(|t| now >= t) && self.field != 0 {
            self.caret_on = !self.caret_on;
            self.next_blink = Some(now + CARET_BLINK);
            self.restyle(self.field);
        }
        let hidden: Vec<i32> = self
            .bars
            .iter()
            .filter(|(_, until)| now >= **until)
            .map(|(n, _)| *n)
            .collect();
        for node in hidden {
            self.bars.remove(&node);
            self.restyle(node);
        }
    }
    pub fn deadline(&self) -> Option<f64> {
        // tick() leaves icons alone, so nothing would ever consume their pending changes: a wake-up
        // for one would be asked for again at once, forever.
        if self.icon_mode().is_some() { return None; }
        if self.appearance.as_ref().is_some_and(|source| source.pending()) || self.preferences.as_ref().is_some_and(|(_, changes)| changes.pending()) || self.locale.as_ref().is_some_and(|source| source.pending()) || self.app.invalidated() || self.window_source.as_ref().is_some_and(|(_, changes)| changes.pending()) { return Some(0.); }
        [
            self.next_sync,
            self.next_blink.filter(|_| self.field != 0),
            self.tip_due,
            self.bars
                .values()
                .copied()
                .filter(|t| t.is_finite())
                .reduce(f64::min),
        ]
        .into_iter()
        .flatten()
        .reduce(f64::min)
    }
}

#[cfg(test)]
#[path = "scroll_tests.rs"]
mod scroll_tests;

#[cfg(test)]
mod ime_tests {
    use super::*;

    struct Field;
    impl NativeApp for Field {
        fn request(&mut self, input: &Value) -> Value {
            if input["cmd"] == "sync" {
                json!({"tree":{"kind":"input","value":"","autoFocus":true}})
            } else { json!({}) }
        }
    }

    #[test]
    fn candidate_popup_follows_selection_pages_and_is_destroyed_on_focus_loss() {
        let mount = scene::create(scene::VIEW);
        unsafe { let node = crate::runtime::node_get(mount); (*node).w = 640.; (*node).h = 400.; }
        let mut host = Host::new(mount, Box::new(Field), "", None);
        host.facts(json!({}));
        unsafe { let field = crate::runtime::node_get(host.field); (*field).ax = 610.; (*field).ay = 380.; (*field).w = 30.; (*field).h = 20.; }
        let candidates: Vec<_> = (0..12).map(|i| format!("候補{i}")).collect();
        host.show_ime_candidates(&candidates, 10);
        assert_ne!(host.ime_popup, 0);
        let text = scene::gather_text(host.ime_popup);
        assert!(text.contains("1 候補9"));
        assert!(text.contains("[2 候補10]"));
        assert!(!text.contains("候補0"));
        let popup = host.ime_popup;
        unsafe {
            let style = (*crate::runtime::node_get(popup)).s;
            assert!(style.pos[0].v + style.width.v <= 636., "candidate popup fits to the left of the screen edge");
            assert!(style.pos[1].v < 380., "candidate popup flips above a field near the bottom");
        }
        host.facts(json!({"changed":true}));
        assert_eq!(scene::next_sibling(popup), 0, "a redraw keeps the candidates above the app");
        host.window_focus(false);
        assert_eq!(host.ime_popup, 0);
        assert!(!scene::exists(popup));
        drop(host); scene::destroy(mount);
    }
}
