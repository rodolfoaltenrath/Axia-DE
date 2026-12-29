//! The session's windows (docs/WINDOWS.md, docs/DESKTOPS.md): the list in stacking order (bottom to
//! top), the desktops and the one showing, and every rule that changes them. sdk/windows.js keeps a
//! mirror for React and sends the facts each rule needs (the displays and their work areas, the apps'
//! sizes); the views it draws from (what shows, what is mounted, who is in front) are computed here
//! once per change.
//!
//! A window is a JSON object with the fields themes read (id, app, title, args, desktop, x, y, w, h,
//! minimized, maximized, snapped, restore, fullscreen, pip, oskFrame, windowMenu, protected). Each one
//! has a revision: the mirror replaces only the objects that changed, so React keeps the others.
use super::{get, js_round, num, number, same, truthy, Rect};
use crate::snap::{self, Dir, Next, Zone};
use serde_json::{json, Map, Value};
use axia_state::{Reader, Store};

pub const FIRST_DESKTOP: i64 = 1;
const MAX_DESKTOPS: usize = super::desktops::MAX_DESKTOPS;
/// More windows than this are refused (an app opening windows in a loop).
pub const MAX_WINDOWS: usize = 512;

#[derive(Clone, Debug)]
struct Win {
    rev: u64,
    data: Map<String, Value>,
}

impl Win {
    fn id(&self) -> &str {
        self.data.get("id").and_then(Value::as_str).unwrap_or("")
    }
    fn f(&self, k: &str) -> f64 {
        self.data.get(k).map_or(f64::NAN, number)
    }
    fn on(&self, k: &str) -> bool {
        self.data.get(k).is_some_and(truthy)
    }
    fn set(&mut self, k: &str, v: Value) {
        self.data.insert(k.to_owned(), v);
    }
    fn rect(&self) -> Rect {
        Rect::new(self.f("x"), self.f("y"), self.f("w"), self.f("h"))
    }
    fn set_rect(&mut self, r: Rect) {
        self.set("x", num(r.x));
        self.set("y", num(r.y));
        self.set("w", num(r.w));
        self.set("h", num(r.h));
    }
    fn desktop(&self) -> i64 {
        self.data.get("desktop").and_then(Value::as_f64).map_or(FIRST_DESKTOP, |d| d as i64)
    }
    fn surface(&self) -> bool {
        self.data.get("args").is_some_and(|a| truthy(get(a, "surface")))
    }
    fn app(&self) -> &str {
        self.data.get("app").and_then(Value::as_str).unwrap_or("")
    }
    fn zone(&self) -> Option<Zone> {
        self.data.get("snapped").and_then(Value::as_str).and_then(Zone::from_name)
    }
    /// Merges `p` into the window (JavaScript's { ...w, ...p }).
    fn patch(&mut self, p: Value) {
        if let Value::Object(p) = p {
            for (k, v) in p {
                self.data.insert(k, v);
            }
        }
    }
    fn unsnapped() -> Value {
        json!({ "maximized": false, "snapped": null, "restore": null })
    }
}

/// One display: its id, bounds, work area and whether it is the main one.
#[derive(Clone, Debug)]
struct Display {
    id: Value,
    b: Rect,
    work: Rect,
    main: bool,
}

/// What a rule needs from the session that only JS knows: the displays (in lord.screen's order, with
/// the theme's work areas), the apps' sizes, and whether the theme snaps windows.
#[derive(Debug, Default)]
pub struct Facts {
    displays: Vec<Display>,
    apps: Map<String, Value>,
    snap: bool,
}

impl Facts {
    pub fn from_value(v: &Value) -> Facts {
        let displays = get(v, "displays")
            .as_array()
            .map(|l| {
                l.iter()
                    .filter_map(|d| {
                        let b = Rect::from_value(d)?;
                        Some(Display { id: get(d, "id").clone(), b, work: Rect::from_value(get(d, "work")).unwrap_or(b), main: truthy(get(d, "main")) })
                    })
                    .take(16)
                    .collect()
            })
            .unwrap_or_default();
        let apps = get(v, "apps").as_object().cloned().unwrap_or_default();
        Facts { displays, apps, snap: truthy(get(v, "snap")) }
    }

    fn main(&self) -> Option<usize> {
        if self.displays.is_empty() {
            return None;
        }
        Some(self.displays.iter().position(|d| d.main).unwrap_or(0))
    }

    /// The display containing a point, else the nearest one (runtime/index.js displayAt).
    pub(crate) fn display_at(&self, x: f64, y: f64) -> Option<usize> {
        let mut best = None;
        let mut dist = f64::INFINITY;
        for (i, d) in self.displays.iter().enumerate() {
            let dx = (d.b.x - x).max(0.0).max(x - (d.b.x + d.b.w - 1.0));
            let dy = (d.b.y - y).max(0.0).max(y - (d.b.y + d.b.h - 1.0));
            let k = dx * dx + dy * dy;
            if k < dist {
                dist = k;
                best = Some(i);
            }
        }
        best.or_else(|| self.main())
    }

    /// The display with most of a rectangle, else the one at its center (runtime/index.js displayFor).
    pub(crate) fn display_for(&self, r: Rect) -> Option<usize> {
        let mut best = None;
        let mut area = 0.0;
        for (i, d) in self.displays.iter().enumerate() {
            let w = (r.x + r.w).min(d.b.x + d.b.w) - r.x.max(d.b.x);
            let h = (r.y + r.h).min(d.b.y + d.b.h) - r.y.max(d.b.y);
            if w > 0.0 && h > 0.0 && w * h > area {
                area = w * h;
                best = Some(i);
            }
        }
        best.or_else(|| self.display_at(r.x + r.w / 2.0, r.y + r.h / 2.0))
    }

    pub(crate) fn work(&self, i: Option<usize>) -> Option<Rect> {
        i.and_then(|i| self.displays.get(i)).map(|d| d.work)
    }
    pub(crate) fn main_bounds(&self) -> Option<Rect> { self.main().map(|i|self.displays[i].b) }

    /// Data already synchronized by the theme for a resize. Refuse unusual
    /// minimum-size values rather than guessing how the JS adapter treats them.
    pub(crate) fn grab_min_size(&self, app:&str) -> Option<(f64,f64)> {
        match self.apps.get(app).and_then(|app|app.get("minSize")) {
            None => Some((160.,100.)),
            Some(value) if !truthy(value) => Some((160.,100.)),
            Some(Value::Array(values)) => {
                let (w,h)=(values.first()?.as_f64()?,values.get(1)?.as_f64()?);
                (w.is_finite() && h.is_finite()).then_some((w,h))
            }
            _ => None,
        }
    }
    pub(crate) fn grab_areas(&self) -> Vec<Value> {
        self.displays.iter().map(|d|json!({"x":d.b.x,"w":d.b.w,"y":d.work.y})).collect()
    }
    pub(crate) fn grab_displays(&self) -> Vec<Value> {
        self.displays.iter().map(|d|json!({"x":d.b.x,"y":d.b.y,"w":d.b.w,"h":d.b.h,"work":d.work.to_value()})).collect()
    }
    pub(crate) fn grab_snap(&self) -> bool { self.snap }
    pub(crate) fn same_display(&self, a:Rect, b:Rect) -> bool {
        self.display_for(a).zip(self.display_for(b)).is_some_and(|(a,b)|self.displays[a].id==self.displays[b].id)
    }

    pub(crate) fn display_index(&self, id: &Value) -> Option<usize> {
        self.displays.iter().position(|display| &display.id == id)
    }
    pub(crate) fn display_id_for(&self, frame: Rect) -> Option<Value> {
        self.display_for(frame).map(|index| self.displays[index].id.clone())
    }
    fn display_id_at(&self, index: usize) -> Option<Value> { self.displays.get(index).map(|d|d.id.clone()) }
    pub(crate) fn builtin(&self, id: &str) -> bool {
        self.apps.get(id).is_some_and(|app| app["builtin"] == true)
    }

    /// `r` with its top no higher than the work area of the display under the middle of that top:
    /// a title bar under the menu bar can't be grabbed again.
    fn under_bar(&self, r: Rect) -> Rect {
        let top = self.work(self.display_at(r.x + r.w / 2.0, r.y)).map_or(f64::NEG_INFINITY, |a| a.y);
        Rect { y: r.y.max(top), ..r }
    }

    fn app_pair(&self, app: &str, key: &str, default: (f64, f64)) -> (f64, f64) {
        self.apps
            .get(app)
            .and_then(|a| a.get(key))
            .and_then(Value::as_array)
            .and_then(|s| Some((s.first()?.as_f64()?, s.get(1)?.as_f64()?)))
            .unwrap_or(default)
    }
    fn min_size(&self, app: &str) -> (f64, f64) {
        self.app_pair(app, "minSize", (160.0, 100.0))
    }
}

/// A window drawn smaller in the Overview: (dx, dy) moves its frame there and scale shrinks it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Place {
    pub dx: f64,
    pub dy: f64,
    pub scale: f64,
}

#[derive(Debug)]
pub struct WindowState {
    wins: Vec<Win>,
    desktops: Vec<i64>,
    active: i64,
    overview: bool,
    /// The normal Overview and its app filter. Snap Assist's lifecycle is held by the desktop
    /// service, while `overview` still provides its compatibility presentation flag.
    overview_owned: Option<Option<String>>,
    /// Where the Overview draws each window smaller: the translation from its frame and the scale.
    places: std::collections::BTreeMap<String, Place>,
    seq: u64,
    clock: u64,
    sent: u64,
    recent: Vec<String>,
    hidden_by_desktop: std::collections::BTreeMap<i64, Vec<String>>,
}

impl Default for WindowState {
    fn default() -> Self {
        WindowState { wins: Vec::new(), desktops: vec![FIRST_DESKTOP], active: FIRST_DESKTOP, overview: false, overview_owned: None, places: Default::default(), seq: 2, clock: 0, sent: 0, recent: Vec::new(), hidden_by_desktop: Default::default() }
    }
}

fn rect_value(r: Rect) -> Value {
    r.to_value()
}

impl WindowState {
    fn find(&self, id: &str) -> Option<usize> {
        self.wins.iter().position(|w| w.id() == id)
    }
    fn here(&self, w: &Win) -> bool {
        w.on("pip") || w.desktop() == self.active
    }

    // ---- stacking ----

    /// To the top, and shown.
    fn raise(&mut self, i: usize) {
        let mut w = self.wins.remove(i);
        w.set("minimized", Value::Bool(false));
        self.wins.push(w);
    }
    fn raise_unless_top(&mut self, id: &str) {
        let Some(i) = self.find(id) else { return };
        if i + 1 == self.wins.len() && !self.wins[i].on("minimized") {
            return;
        }
        self.raise(i);
    }
    /// Bringing a window forward shows its desktop, except picture-in-picture (on all of them).
    fn show_desktop_of(&mut self, id: &str) {
        if let Some(i) = self.find(id) {
            let d = self.wins[i].desktop();
            if !self.here(&self.wins[i]) && self.desktops.contains(&d) {
                self.active = d;
            }
        }
    }
    fn focus(&mut self, id: &str) {
        self.show_desktop_of(id);
        self.raise_unless_top(id);
    }

    // ---- opening ----

    /// Where a new window goes: the frame asked for, the place it was left in, or centered and
    /// cascaded inside the work area where it opens (`area`).
    fn place(count: usize, o: &Value) -> Value {
        if let Some(f) = get(o, "frame").as_object() {
            let mut f = f.clone();
            f.insert("minimized".into(), Value::Bool(false));
            f.insert("maximized".into(), Value::Bool(false));
            return Value::Object(f);
        }
        if let Some(k) = get(o, "memory").as_object() {
            let mut k = k.clone();
            k.insert("minimized".into(), Value::Bool(false));
            return Value::Object(k);
        }
        let size = get(o, "size").as_array().and_then(|s| Some((s.first()?.as_f64()?, s.get(1)?.as_f64()?)));
        let (sw, sh) = size.unwrap_or((640.0, 420.0));
        let a = Rect::from_value(get(o, "area")).unwrap_or(Rect::new(0.0, 0.0, sw, sh));
        let offset = (count % 6) as f64 * 30.0;
        // the whole window stays inside the work area: a cascaded window must not slide under the Dock
        let (w, h) = (sw.min(a.w), sh.min(a.h));
        let x = js_round(a.x + (a.w - w) / 2.0 - 60.0 + offset);
        let y = js_round((a.y + 16.0).max(a.y + (a.h - h) / 2.0 - 40.0 + offset));
        json!({
            "w": num(w), "h": num(h), "minimized": false, "maximized": false,
            "x": num(a.x.max(x.min(a.x + a.w - w))),
            "y": num(a.y.max(y.min(a.y + a.h - h))),
        })
    }

    /// o: { app, instance, new, args, desktop, frame, memory, size, area } → the window's id.
    fn open(&mut self, o: &Value) -> Result<Value, String> {
        let app = get(o, "app").as_str().filter(|a| !a.is_empty()).ok_or("open: no app")?.to_owned();
        // a named window: any truthy instance, as JavaScript's template string writes it
        let inst = match get(o, "instance") {
            Value::String(s) if !s.is_empty() => Some(s.clone()),
            Value::Number(n) if truthy(&Value::Number(n.clone())) => Some(n.to_string()),
            _ => None,
        };
        let id = if let Some(inst) = inst {
            format!("{app}#{inst}")
        } else if truthy(get(o, "new")) {
            let id = format!("{app}#{}", self.seq);
            self.seq += 1;
            id
        } else {
            app.clone()
        };
        let args = match get(o, "args") {
            Value::Object(a) => {
                let mut a = a.clone();
                a.insert("nonce".into(), Value::from(self.seq));
                self.seq += 1;
                Value::Object(a)
            }
            _ => Value::Null,
        };
        let asked = get(o, "desktop").as_f64().map(|d| d as i64);
        let desktop = asked.filter(|d| self.desktops.contains(d)).unwrap_or(self.active);
        self.show_desktop_of(&id);
        if let Some(i) = self.find(&id) {
            self.raise(i);
            if !args.is_null() {
                self.wins.last_mut().unwrap().set("args", args);
            }
        } else {
            if self.wins.len() >= MAX_WINDOWS {
                return Err(format!("open: more than {MAX_WINDOWS} windows"));
            }
            let mut w = Win { rev: 0, data: Map::new() };
            w.set("id", Value::String(id.clone()));
            w.set("app", Value::String(app));
            w.set("title", Value::Null);
            w.set("args", args);
            w.set("desktop", Value::from(desktop));
            w.patch(Self::place(self.wins.len(), o));
            self.wins.push(w);
        }
        Ok(Value::String(id))
    }

    // ---- snapping (docs/WINDOWS.md "Snapping") ----

    fn snap_frame(&self, f: &Facts, i: usize, zone: Zone, display: Option<usize>) -> Option<Rect> {
        let w = &self.wins[i];
        let display = display.or_else(|| f.display_for(w.rect()));
        let a = f.work(display)?;
        let (min_w, min_h) = f.min_size(w.app());
        let neighbors: Vec<_> = self.wins.iter().enumerate().filter_map(|(j, other)| {
            if j == i || other.desktop() != w.desktop() || other.on("minimized") || other.on("fullscreen")
                || other.on("pip") || other.on("maximized") || f.display_for(other.rect()) != display { return None; }
            let r = other.rect();
            Some((other.zone()?, snap::SnapRect::new(r.x, r.y, r.w, r.h)))
        }).collect();
        let r = snap::zone_rect_with_neighbors(zone, snap::SnapRect::new(a.x, a.y, a.w, a.h), &neighbors, min_w.min(a.w), min_h.min(a.h));
        Some(Rect::new(r.x, r.y, r.w.max(min_w.min(a.w)), r.h.max(min_h.min(a.h))))
    }

    fn snap_to(&mut self, f: &Facts, i: usize, zone: Zone, display: Option<usize>) {
        self.snap_to_layout(f, i, zone, display, true);
    }

    fn snap_to_layout(&mut self, f: &Facts, i: usize, zone: Zone, display: Option<usize>, follow_neighbors: bool) {
        let w = &self.wins[i];
        let restore = if w.zone().is_some() { get_value(w, "restore") } else { rect_value(w.rect()) };
        if zone == Zone::Max {
            let mut p = json!({ "maximized": true, "minimized": false, "snapped": null, "restore": null });
            if w.zone().is_some() {
                if let Value::Object(r) = &restore {
                    for (k, v) in r {
                        p[k.as_str()] = v.clone();
                    }
                }
            }
            self.wins[i].patch(p);
            return;
        }
        let r = if follow_neighbors {
            self.snap_frame(f, i, zone, display)
        } else {
            let a = f.work(display.or_else(|| f.display_for(w.rect())));
            a.map(|a| {
                let r = snap::zone_rect(zone, snap::SnapRect::new(a.x, a.y, a.w, a.h));
                let (min_w, min_h) = f.min_size(w.app());
                Rect::new(r.x, r.y, r.w.max(min_w.min(a.w)), r.h.max(min_h.min(a.h)))
            })
        };
        let Some(r) = r else { return };
        let w = &mut self.wins[i];
        w.set_rect(r);
        w.patch(json!({ "maximized": false, "minimized": false, "snapped": zone.name(), "restore": restore }));
    }

    fn unsnap(&mut self, i: usize) {
        let w = &mut self.wins[i];
        if w.on("maximized") {
            w.set("maximized", Value::Bool(false));
            return;
        }
        if w.zone().is_none() {
            return;
        }
        let r = get_value(w, "restore");
        w.patch(r);
        w.patch(json!({ "snapped": null, "restore": null }));
    }

    fn toggle_maximize(&mut self, i: usize) {
        let w = &mut self.wins[i];
        if w.on("snapped") && w.on("restore") {
            let r = get_value(w, "restore");
            w.patch(r);
            w.patch(json!({ "snapped": null, "restore": null, "maximized": true }));
        } else {
            let m = !w.on("maximized");
            w.set("maximized", Value::Bool(m));
        }
    }

    /// Super+arrows. The zone to offer Snap Assist for, when the window was free.
    fn snap_key(&mut self, f: &Facts, i: usize, dir: Dir) -> Value {
        let w = &self.wins[i];
        if w.on("fullscreen") || w.on("pip") {
            return Value::Null;
        }
        let at = if w.on("maximized") { Some(Zone::Max) } else { w.zone() };
        let was_free = w.zone().is_none() && !w.on("maximized");
        match snap::snap_next(at, dir) {
            Some(Next::Minimize) => self.wins[i].set("minimized", Value::Bool(true)),
            Some(Next::Restore) => self.unsnap(i),
            Some(Next::Zone(z)) => {
                self.snap_to(f, i, z, None);
                if was_free && z != Zone::Max {
                    return Value::String(z.name().into());
                }
            }
            None => {}
        }
        Value::Null
    }

    fn arrange(&mut self, f: &Facts, ids: &[Value], layout: &str) {
        use Zone::*;
        let zones: &[Zone] = match layout {
            "left-right" => &[Left, Right],
            "right-left" => &[Right, Left],
            "top-bottom" => &[Top, Bottom],
            "bottom-top" => &[Bottom, Top],
            "quarters" => &[TopLeft, TopRight, BottomLeft, BottomRight],
            _ => return,
        };
        let ids: Vec<String> = ids.iter().filter_map(|v| v.as_str().map(str::to_owned)).take(zones.len()).collect();
        let Some(first) = ids.first().and_then(|id| self.find(id)) else { return };
        let d = f.display_for(self.wins[first].rect());
        for (id, z) in ids.iter().zip(zones) {
            if let Some(i) = self.find(id) {
                self.snap_to_layout(f, i, *z, d, false);
            }
        }
        for id in ids.iter().rev() {
            self.focus(id);
        }
    }

    // ---- geometry ----

    fn center(&mut self, f: &Facts, i: usize) {
        let w = &self.wins[i];
        let Some(a) = f.work(f.display_for(w.rect())) else { return };
        let r = if w.on("snapped") && w.on("restore") { w.data.get("restore").and_then(Rect::from_value).unwrap_or(w.rect()) } else { w.rect() };
        let (ww, hh) = (r.w.min(a.w), r.h.min(a.h));
        let w = &mut self.wins[i];
        w.set_rect(Rect::new(js_round(a.x + (a.w - ww) / 2.0), js_round(a.y + (a.h - hh) / 2.0), ww, hh));
        w.patch(Win::unsnapped());
    }

    fn move_to_display(&mut self, f: &Facts, i: usize, display: &Value) {
        let Some(d) = f.displays.iter().position(|x| same(&x.id, display)) else { return };
        if let Some(z) = self.wins[i].zone() {
            self.snap_to(f, i, z, Some(d));
            return;
        }
        let w = self.wins[i].rect();
        let (Some(from), Some(to)) = (f.work(f.display_for(w)), f.work(Some(d))) else { return };
        let (ww, hh) = (w.w.min(to.w), w.h.min(to.h));
        let fx = if from.w > w.w { (w.x - from.x) / (from.w - w.w) } else { 0.0 };
        let fy = if from.h > w.h { (w.y - from.y) / (from.h - w.h) } else { 0.0 };
        let clamp = |v: f64| v.clamp(0.0, 1.0);
        self.wins[i].set_rect(Rect::new(js_round(to.x + clamp(fx) * (to.w - ww)), js_round(to.y + clamp(fy) * (to.h - hh)), ww, hh));
    }

    fn move_to(&mut self, f: &Facts, i: usize, x: f64, y: f64) {
        let top = f.work(f.display_at(x, y)).map_or(f64::NEG_INFINITY, |a| a.y);
        let w = &mut self.wins[i];
        w.set("x", num(js_round(x)));
        w.set("y", num(js_round(top.max(y))));
        w.patch(json!({ "maximized": false, "snapped": null, "restore": null, "oskFrame": null }));
    }

    fn set_frame(&mut self, i: usize, frame: &Value) {
        let w = &mut self.wins[i];
        w.patch(frame.clone());
        w.patch(json!({ "maximized": false, "snapped": null, "restore": null, "oskFrame": null }));
    }

    /// The on-screen keyboard moves the window with the field out of its way (sdk/osk.js), and puts
    /// it back as it was. A window the person moves meanwhile stays where they left it.
    fn lift_for_keyboard(&mut self, i: usize, frame: &Value) {
        let w = &mut self.wins[i];
        let osk = match w.data.get("oskFrame") {
            Some(v) if truthy(v) => v.clone(),
            _ => {
                let mut o = Map::new();
                for k in ["x", "y", "w", "h", "maximized", "snapped", "restore"] {
                    if let Some(v) = w.data.get(k) {
                        o.insert(k.into(), v.clone());
                    }
                }
                Value::Object(o)
            }
        };
        w.patch(frame.clone());
        w.patch(json!({ "maximized": false, "snapped": null, "restore": null, "oskFrame": osk }));
    }

    fn drop_from_keyboard(&mut self, i: usize) {
        let w = &mut self.wins[i];
        let osk = get_value(w, "oskFrame");
        if truthy(&osk) {
            w.patch(osk);
            w.set("oskFrame", Value::Null);
        }
    }

    /// The display arrangement changed: a window left on a display that is gone (or outside every
    /// display) moves to the main one; the others stay on theirs, inside its work area.
    fn screen_changed(&mut self, f: &Facts) {
        let main = f.work(f.main());
        for i in 0..self.wins.len() {
            let w = self.wins[i].rect();
            let on_some = f.displays.iter().any(|d| {
                w.x < d.b.x + d.b.w - 48.0 && w.x + w.w > d.b.x + 48.0 && w.y < d.b.y + d.b.h - 24.0 && w.y + 24.0 > d.b.y
            });
            let Some(a) = (if on_some { f.work(f.display_for(w)) } else { main }) else { continue };
            let (ww, hh) = (w.w.min(a.w), w.h.min(a.h));
            let keep = on_some && w.x + ww > a.x && w.x < a.x + a.w;
            let x = if keep { w.x.max(a.x - ww + 96.0).min(a.x + a.w - 96.0) } else { a.x + (a.w - ww) / 2.0 };
            let y = if keep { w.y.max(a.y).min(a.y + a.h - hh.min(48.0)) } else { a.y + ((a.h - hh) / 2.0).max(0.0) };
            self.wins[i].set_rect(Rect::new(js_round(x), js_round(y), ww, hh));
        }
    }

    /// A drag in C ended (__lordWm('end')). g: { id, f: the frame at the start, edges, dx, dy, dw, dh,
    /// pointer: { x, y }, zone, links: [{ id, dx, dy, dw, dh }] }. Returns { assist, display } when the
    /// window snapped by being dropped (Snap Assist follows), else null.
    fn grab_end(&mut self, f: &Facts, g: &Value) -> Value {
        let id = get(g, "id").as_str().unwrap_or_default().to_owned();
        let d = |k: &str| get(g, k).as_f64().filter(|v| v.is_finite()).unwrap_or(0.0);
        let (dx, dy, dw, dh) = (d("dx"), d("dy"), d("dw"), d("dh"));
        if dx == 0.0 && dy == 0.0 && dw == 0.0 && dh == 0.0 {
            return Value::Null; // a click on the bar
        }
        let Some(start) = Rect::from_value(get(g, "f")) else { return Value::Null };
        let edges = get(g, "edges").as_i64().unwrap_or(0);
        let (nx, ny) = (js_round(start.x + dx), js_round(start.y + dy));
        let Some(i) = self.find(&id) else { return Value::Null };
        let links = get(g, "links").as_array().cloned().unwrap_or_default();
        if edges != 0 && !links.is_empty() {
            // a linked resize: the windows along the line keep their snapped places, at their new sizes
            self.wins[i].set_rect(Rect::new(nx, ny, js_round(start.w + dw), js_round(start.h + dh)));
            for l in &links {
                let Some(j) = get(l, "id").as_str().and_then(|lid| self.find(lid)) else { continue };
                let r = self.wins[j].rect();
                let ld = |k: &str| number(get(l, k));
                self.wins[j].set_rect(Rect::new(js_round(r.x + ld("dx")), js_round(r.y + ld("dy")), js_round(r.w + ld("dw")), js_round(r.h + ld("dh"))));
            }
            return Value::Null;
        }
        let pointer = (number(get(get(g, "pointer"), "x")), number(get(get(g, "pointer"), "y")));
        if edges == 0 && get(g, "detached").as_bool() == Some(true) {
            // a maximized or snapped window that came loose at its own size while it was moved (grab.c):
            // where it was dropped is its frame, unless that is a zone. Its size to go back to stays.
            let zone = get(g, "zone").as_str().and_then(Zone::from_name);
            if let Some(zone) = zone.filter(|_| f.snap && pointer.0.is_finite() && pointer.1.is_finite()) {
                let display = f.display_at(pointer.0, pointer.1);
                self.snap_to(f, i, zone, display);
                return json!({ "assist": zone.name(), "display": display });
            }
            let w = &mut self.wins[i];
            w.set_rect(f.under_bar(Rect::new(nx, ny, js_round(start.w + dw), js_round(start.h + dh))));
            w.patch(json!({ "maximized": false, "snapped": null, "restore": null }));
            return Value::Null;
        }
        if f.snap && edges == 0 && pointer.0.is_finite() && pointer.1.is_finite() {
            if let Some(zone) = get(g, "zone").as_str().and_then(Zone::from_name) {
                let display = f.display_at(pointer.0, pointer.1);
                if self.wins[i].zone().is_none() {
                    // the size to go back to: from before the first snap
                    self.wins[i].set_rect(Rect::new(nx, ny, start.w, start.h));
                }
                self.snap_to(f, i, zone, display);
                return json!({ "assist": zone.name(), "display": display });
            }
            let w = &self.wins[i];
            if w.zone().is_some() && w.on("restore") {
                // dragged out of a snapped place: back to its size, under the pointer where it was grabbed
                let r = w.data.get("restore").and_then(Rect::from_value).unwrap_or(start);
                let rel = if start.w != 0.0 { ((pointer.0 - nx) / start.w).clamp(0.0, 1.0) } else { 0.5 };
                let w = &mut self.wins[i];
                w.set_rect(f.under_bar(Rect::new(js_round(pointer.0 - rel * r.w), ny, r.w, r.h)));
                w.patch(Win::unsnapped());
                return Value::Null;
            }
        }
        let w = &mut self.wins[i];
        w.set_rect(f.under_bar(Rect::new(nx, ny, js_round(start.w + dw), js_round(start.h + dh))));
        w.set("maximized", Value::Bool(false));
        if edges != 0 {
            w.patch(json!({ "snapped": null, "restore": null }));
        }
        Value::Null
    }

    // ---- desktops (docs/DESKTOPS.md) ----

    fn create_desktop(&mut self) -> Value {
        if self.desktops.len() >= MAX_DESKTOPS {
            return Value::Null;
        }
        let Some(id) = self.desktops.iter().copied().max().unwrap_or(0).max(0).checked_add(1) else { return Value::Null; };
        self.desktops.push(id);
        Value::from(id)
    }

    /// Closes a desktop: its windows move to the next one (the previous for the last). false for the
    /// last desktop.
    fn close_desktop(&mut self, id: i64) -> Value {
        let Some(i) = self.desktops.iter().position(|d| *d == id) else { return Value::Bool(false) };
        let target = if i + 1 < self.desktops.len() {
            self.desktops[i + 1]
        } else if i > 0 {
            self.desktops[i - 1]
        } else {
            return Value::Bool(false);
        };
        for w in &mut self.wins {
            if w.desktop() == id {
                w.set("desktop", Value::from(target));
            }
        }
        self.desktops.remove(i);
        if self.active == id {
            self.active = target;
        }
        Value::Bool(true)
    }

    // ---- what the theme draws ----

    fn views(&self) -> Value {
        let here = |w: &Win| self.here(w);
        let ids = |p: &dyn Fn(&Win) -> bool| -> Vec<Value> { self.wins.iter().filter(|w| p(w)).map(|w| Value::String(w.id().into())).collect() };
        let visible = ids(&|w| !w.on("minimized") && !w.on("fullscreen") && !w.on("pip") && here(w));
        // A LordOS app minimized or on a hidden desktop stays mounted (display: none) and keeps its
        // state; a Linux window has its state in its own process and no node then. In the Overview,
        // the minimized windows of this desktop are shown too.
        let mounted = ids(&|w| !w.on("fullscreen") && !w.on("pip") && (!w.surface() || (here(w) && (self.overview || !w.on("minimized")))));
        // the front window of this desktop: never another desktop's, never picture-in-picture
        let front = self.focused_window().map(str::to_owned);
        let hidden = ids(&|w| w.on("minimized") || !here(w));
        let parked = ids(&|w| !here(w));
        // a minimized Linux window in the Overview may have nothing to draw: a placeholder goes behind it
        let placeholder = if self.overview { ids(&|w| w.on("minimized") && w.surface()) } else { Vec::new() };
        let mut desk = Map::new();
        for d in &self.desktops {
            desk.insert(d.to_string(), Value::Array(ids(&|w| w.on("pip") || w.desktop() == *d)));
        }
        json!({
            "visible": visible, "mounted": mounted, "front": front, "top": visible.last(),
            "hidden": hidden, "parked": parked, "placeholder": placeholder, "desk": desk,
        })
    }

    /// The state for the mirror: every window as { id, rev } plus, for those changed since the last
    /// snapshot, `w` (the window).
    fn snapshot(&mut self) -> Value {
        let wins: Vec<Value> = self
            .wins
            .iter()
            .map(|w| {
                if w.rev > self.sent {
                    json!({ "id": w.id(), "rev": w.rev, "w": Value::Object(w.data.clone()) })
                } else {
                    json!({ "id": w.id(), "rev": w.rev })
                }
            })
            .collect();
        self.sent = self.clock;
        json!({ "windows": wins, "desktops": self.desktops, "active": self.active, "overview": self.overview, "views": self.views() })
    }

    /// The window that changed gets a new revision.
    fn stamp(&mut self, before: &[Win]) {
        for w in &mut self.wins {
            let old = before.iter().find(|b| b.id() == w.id());
            if old.map_or(true, |b| b.data != w.data) {
                self.clock += 1;
                w.rev = self.clock;
            }
        }
    }

    /// Runs one rule: `args` [facts, op arguments…]. Returns { result, state } (state: the snapshot,
    /// only when something changed or was asked for).
    fn call(&mut self, op: &str, args: &[Value], control: Option<(AppCommand, &[&str])>) -> Result<(Value, bool), String> {
        let facts = Facts::from_value(args.first().unwrap_or(&Value::Null));
        self.call_prepared(op, args, control, &facts)
    }

    fn call_prepared(&mut self, op: &str, args: &[Value], control: Option<(AppCommand, &[&str])>, facts: &Facts) -> Result<(Value, bool), String> {
        let a = |i: usize| args.get(i + 1).unwrap_or(&Value::Null);
        let before = self.wins.clone();
        let (desktops, active, overview) = (self.desktops.clone(), self.active, self.overview);
        let places = self.places.clone();
        let owned = self.overview_owned.clone();
        let win = |s: &Self| a(0).as_str().and_then(|id| s.find(id));
        let mut result = Value::Null;
        match op {
            "appControl" => {
                let (command, ids) = control.ok_or("appControl requires a native owner")?;
                result = self.app_command(command, ids, &facts);
            }
            "state" => {}
            // the mirror lost track: everything again, in full
            "resync" => self.sent = 0,
            "open" => result = self.open(a(0))?,
            "close" => {
                if let Some(i) = win(self) {
                    self.wins.remove(i);
                    result = Value::Bool(true);
                }
            }
            "focus" => self.focus(a(0).as_str().unwrap_or_default()),
            "raise" => self.raise_unless_top(a(0).as_str().unwrap_or_default()),
            "toBack" => {
                if let Some(i) = win(self) {
                    let w = self.wins.remove(i);
                    self.wins.insert(0, w);
                }
            }
            "cycle" => {
                self.cycle_windows(a(0).as_str() == Some("left"));
            }
            "pick" => {
                // the window an app comes back with: on this desktop if it has one, a visible one before
                // a minimized one, else the top one of any desktop
                let ids: Vec<&str> = a(0).as_array().map(|l| l.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
                result = self.pick_window(&ids).map_or(Value::Null, |w| Value::String(w.id().into()));
            }
            "moveToDesktop" => {
                let d = a(1).as_f64().map(|d| d as i64);
                if let (Some(i), Some(d)) = (win(self), d.filter(|d| self.desktops.contains(d))) {
                    self.wins[i].set("desktop", Value::from(d));
                }
            }
            "minimize" => {
                if let Some(i) = win(self) {
                    self.wins[i].set("minimized", Value::Bool(true));
                }
            }
            "toggleMaximize" => {
                if let Some(i) = win(self) {
                    self.toggle_maximize(i);
                }
            }
            "snap" => {
                if let Some(i) = win(self) {
                    let display = a(2).as_u64().map(|d| d as usize).filter(|&d| d < facts.displays.len());
                    match a(1).as_str() {
                        Some("restore") => self.unsnap(i),
                        Some(z) => {
                            if let Some(z) = Zone::from_name(z) {
                                self.snap_to(&facts, i, z, display);
                            }
                        }
                        None => {}
                    }
                }
            }
            "snapPreview" => {
                if let (Some(i), Some(zone)) = (win(self), a(1).as_str().and_then(Zone::from_name)) {
                    let display = a(2).as_u64().map(|d| d as usize).filter(|&d| d < facts.displays.len());
                    if let Some(r) = self.snap_frame(&facts, i, zone, display) { result = rect_value(r); }
                }
            }
            "snapKey" => {
                let dir = match a(1).as_str() {
                    Some("left") => Some(Dir::Left),
                    Some("right") => Some(Dir::Right),
                    Some("up") => Some(Dir::Up),
                    Some("down") => Some(Dir::Down),
                    _ => None,
                };
                if let (Some(i), Some(dir)) = (win(self), dir) {
                    result = self.snap_key(&facts, i, dir);
                }
            }
            "snapAssistPick" => {
                let id = a(0).as_str().unwrap_or_default();
                let anchor = a(1).as_str().unwrap_or_default();
                let zone = a(2).as_str().unwrap_or_default();
                let target = a(3).as_str().and_then(Zone::from_name);
                let display = facts.display_index(a(4));
                let layout = a(5).as_array().map(Vec::as_slice).unwrap_or(&[]);
                let plan = crate::overview_model::compute_assist(self, facts, anchor, zone, a(4), layout);
                if let (Some(target),Some(display),Some(index)) = (target,display,self.find(id)) {
                    if plan["target"] == target.name() && plan["list"].as_array().is_some_and(|list|list.iter().any(|v|v.as_str()==Some(id))) {
                        self.snap_to(facts,index,target,Some(display));
                        self.focus(id);
                        result = json!(true);
                    }
                }
            }
            "arrange" => self.arrange(&facts, a(0).as_array().map_or(&[], Vec::as_slice), a(1).as_str().unwrap_or_default()),
            "center" => {
                if let Some(i) = win(self) {
                    self.center(&facts, i);
                }
            }
            "moveToDisplay" => {
                if let Some(i) = win(self) {
                    self.move_to_display(&facts, i, a(1));
                }
            }
            "move" => {
                if let (Some(i), Some(x), Some(y)) = (win(self), a(1).as_f64(), a(2).as_f64()) {
                    self.move_to(&facts, i, x, y);
                }
            }
            "resize" => {
                if let (Some(i), Some(w), Some(h)) = (win(self), a(1).as_f64(), a(2).as_f64()) {
                    self.wins[i].set("w", num(js_round(w)));
                    self.wins[i].set("h", num(js_round(h)));
                }
            }
            "setFrame" => {
                if let Some(i) = win(self) {
                    self.set_frame(i, a(1));
                }
            }
            "liftForKeyboard" => {
                if let Some(i) = win(self) {
                    self.lift_for_keyboard(i, a(1));
                }
            }
            "dropFromKeyboard" => {
                if let Some(i) = win(self) {
                    self.drop_from_keyboard(i);
                }
            }
            "patch" => {
                // the fields the window manager sets as they are: title, protected, windowMenu
                if let Some(i) = win(self) {
                    let mut p = Map::new();
                    for (k, v) in a(1).as_object().into_iter().flatten() {
                        if matches!(k.as_str(), "title" | "protected" | "windowMenu") {
                            p.insert(k.clone(), v.clone());
                        }
                    }
                    self.wins[i].patch(Value::Object(p));
                }
            }
            "setArgs" => {
                if let Some(i) = win(self) {
                    let mut args = self.wins[i].data.get("args").and_then(Value::as_object).cloned().unwrap_or_default();
                    for (k, v) in a(1).as_object().into_iter().flatten() {
                        args.insert(k.clone(), v.clone());
                    }
                    self.wins[i].set("args", Value::Object(args));
                }
            }
            "setFullscreen" => {
                if let Some(i) = win(self) {
                    self.wins[i].set("fullscreen", Value::Bool(truthy(a(1))));
                    self.wins[i].set("minimized", Value::Bool(false));
                }
            }
            "exitFullscreen" => {
                // Escape: the top fullscreen window of this desktop goes back
                let top = (0..self.wins.len()).rev().find(|&i| self.wins[i].on("fullscreen") && self.here(&self.wins[i]));
                if let Some(i) = top {
                    self.wins[i].set("fullscreen", Value::Bool(false));
                    result = Value::Bool(true);
                }
            }
            "setPip" => {
                // a small frameless window on top and on every desktop; back from it, on the one in view
                if let Some(i) = win(self) {
                    let frame = a(1).as_object().map(|f| Value::Object(f.clone())).unwrap_or(Value::Null);
                    let back = frame.is_null();
                    self.wins[i].set("pip", frame);
                    self.wins[i].set("fullscreen", Value::Bool(false));
                    if back {
                        self.wins[i].set("desktop", Value::from(self.active));
                    }
                }
            }
            "grabEnd" => result = self.grab_end(&facts, a(0)),
            "screen" => self.screen_changed(&facts),
            "createDesktop" => result = self.create_desktop(),
            "closeDesktop" => result = a(0).as_f64().map_or(Value::Bool(false), |d| self.close_desktop(d as i64)),
            "setDesktops" => {
                let list: Vec<i64> = a(0).as_array().map(|l| l.iter().filter_map(Value::as_f64).map(|d| d as i64).take(MAX_DESKTOPS).collect()).unwrap_or_default();
                if !list.is_empty() {
                    self.desktops = list;
                    self.active = a(1).as_f64().map_or(self.desktops[0], |d| d as i64);
                }
            }
            "setActiveDesktop" => {
                if let Some(d) = a(0).as_f64().map(|d| d as i64).filter(|d| self.desktops.contains(d)) {
                    self.active = d;
                }
            }
            "setOverview" => {
                self.overview = truthy(a(0));
                if !self.overview {
                    self.overview_owned = None;
                }
            }
            // [app or null]: the Overview of the desktop in view, or of one app, which the session lays out
            "overviewOpen" => {
                self.overview = true;
                self.overview_owned = Some(a(0).as_str().map(str::to_owned));
            }
            "overviewClose" => {
                self.overview = false;
                self.overview_owned = None;
                self.places.clear();
            }
            "overviewPick" => {
                if self.overview_owned.is_some() {
                    if let Some(id) = a(0).as_str() {
                        if self.find(id).is_some_and(|i| self.here(&self.wins[i]) && !self.wins[i].on("fullscreen") && !self.wins[i].on("pip")) {
                            self.overview = false;
                            self.overview_owned = None;
                            self.places.clear();
                            self.focus(id);
                            result = json!(true);
                        }
                    }
                }
            }
            // { id: { dx, dy, scale } }: the whole set, so an empty one clears it
            "setPlaces" => {
                self.places = a(0).as_object().into_iter().flatten().filter_map(|(id, p)| {
                    let (dx, dy, scale) = (p["dx"].as_f64()?, p["dy"].as_f64()?, p["scale"].as_f64()?);
                    (dx.is_finite() && dy.is_finite() && scale.is_finite() && scale > 0.).then(|| (id.clone(), Place { dx, dy, scale }))
                }).collect();
            }
            _ => return Err(format!("unknown window op '{op}'")),
        }
        self.stamp(&before);
        self.hidden_by_desktop.retain(|desktop, _| self.desktops.contains(desktop));
        let changed = self.wins.len() != before.len()
            || self.wins.iter().zip(&before).any(|(w, b)| w.id() != b.id() || w.rev != b.rev)
            || self.desktops != desktops || self.active != active || self.overview != overview || self.places != places || self.overview_owned != owned;
        // Keep MRU in the owner, including focus changes caused by minimizing,
        // closing or moving between desktops. No JS window subscription is needed.
        if changed {
            let wins = &self.wins;
            self.recent.retain(|id| wins.iter().any(|w| w.id() == id));
            if let Some(id) = self.focused_window().map(str::to_owned) {
                if self.recent.first() != Some(&id) {
                    self.recent.retain(|old| old != &id);
                    self.recent.insert(0, id);
                    self.recent.truncate(MAX_WINDOWS);
                }
            }
        }
        let state = if changed || self.clock > self.sent || op == "state" || op == "resync" { self.snapshot() } else { Value::Null };
        Ok((json!({ "result": result, "state": state }), changed))
    }
}

/// Object-safe borrowed access for app crates, which do not depend on the compositor.
pub struct WindowReader(pub Reader<WindowState>);
impl axia_native::windows::WindowSource for WindowReader {
    fn revision(&self) -> u64 { self.0.revision() }
    fn visit(&self, visitor: &mut dyn FnMut(axia_native::windows::WindowRef<'_>)) {
        let state = self.0.read();
        for window in state.windows() {
            visitor(axia_native::windows::WindowRef {
                id: window.id(), app: window.app(), title: window.title(), args: window.args(),
            });
        }
    }
}

/// The authoritative model lives in a typed observable store. The JSON response
/// below remains the transitional JS/LPK adapter; native consumers use `reader`.
#[derive(Clone, Default)]
pub struct Session {
    core: std::rc::Rc<SessionCore>,
}
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct SwitcherOpening {
    pub nonce: u64,
    pub hold: i32,
    pub back: bool,
    pub origin: String,
}
#[derive(Default)]
struct SessionCore {
    state: Store<WindowState>,
    catalog: Store<Value>,
    switcher_generation: std::cell::Cell<u64>,
    active_switcher: std::cell::Cell<Option<u64>>,
    switcher_nonce: std::cell::Cell<u64>,
    switcher_opening: Store<Option<SwitcherOpening>>,
    shell_scene: std::cell::RefCell<Option<std::rc::Rc<std::cell::RefCell<crate::native_view::shell_scene::Service>>>>,
    restore: std::cell::RefCell<Option<std::rc::Rc<std::cell::RefCell<crate::session_restore::Service>>>>,
    desktops: std::cell::RefCell<Option<std::rc::Rc<std::cell::RefCell<crate::desktop_session::Service>>>>,
    notifications: std::rc::Rc<std::cell::RefCell<crate::notifications::Service>>,
    capture: std::rc::Rc<std::cell::RefCell<crate::capture::Service>>,
    display_confirm: std::cell::RefCell<crate::display_confirm::Service>,
    preference_publications: std::cell::RefCell<Option<crate::native_view::services::preferences::Service>>,
    disk_watch: std::cell::RefCell<Option<crate::native_view::services::disk_watch::Service>>,
    night_profile: std::cell::RefCell<Option<String>>,
    memory: std::cell::RefCell<Option<std::rc::Rc<std::cell::RefCell<crate::window_memory::Memory>>>>,
    clock: std::cell::RefCell<Option<crate::native_view::services::clock::Scheduler>>,
    trash: std::cell::RefCell<Option<crate::native_view::services::trash::Watcher>>,
    osk_fields: std::cell::RefCell<crate::osk_fields::Fields>,
    osk_lift: std::cell::RefCell<crate::osk_fields::Lift>,
    resident: std::cell::Cell<bool>,
    effects: std::cell::RefCell<Vec<Value>>,
}
#[derive(Clone)]
pub(crate) struct WeakSession(std::rc::Weak<SessionCore>);
impl WeakSession {
    pub(crate) fn upgrade(&self) -> Option<Session> { self.0.upgrade().map(|core| Session { core }) }
    pub(crate) fn ptr_eq(&self, other: &Self) -> bool { self.0.ptr_eq(&other.0) }
}

impl Session {
    pub(crate) fn physical_swipe(&mut self, phase: i32, fingers: i32, dx: f64, dy: f64) -> bool {
        let scene = self.core.shell_scene.borrow().clone();
        scene.is_some_and(|scene|scene.borrow_mut().swipe(self,phase,fingers,dx,dy))
    }
    pub(crate) fn physical_key(&mut self, code: i32, value: i32, key: &str, flags: i32, enabled: bool) -> i32 {
        let scene = self.core.shell_scene.borrow().clone();
        scene.map_or(0,|scene|scene.borrow_mut().key(self,code,value,key,flags,enabled))
    }
    pub(crate) fn sync_key_grabs(&self) {
        if let Some(scene) = self.core.shell_scene.borrow().as_ref() { scene.borrow().sync_grabs(); }
    }
    pub(crate) fn shell_scene(&self) -> std::rc::Rc<std::cell::RefCell<crate::native_view::shell_scene::Service>> {
        self.core.shell_scene.borrow_mut().get_or_insert_with(|| std::rc::Rc::new(std::cell::RefCell::new(
            crate::native_view::shell_scene::Service::new(self)))).clone()
    }
    pub(crate) fn switcher_status(&self) -> Value {
        if let Some(scene) = self.core.shell_scene.borrow().as_ref() { return scene.borrow().status(); }
        let opening = self.core.switcher_opening.read();
        json!({"opened":opening.is_some(),"nonce":opening.as_ref().map(|opening|opening.nonce),"handle":0,"node":0})
    }
    fn switcher_keyboard_changed(&self) {
        if self.core.shell_scene.borrow().is_some() { self.queue_service_effects(vec![json!({"kind":"shellKeyboard"})]); }
    }
    pub(crate) fn switcher_action(&mut self, nonce: u64, action: Value) {
        let scene = self.core.shell_scene.borrow().clone();
        if let Some(scene) = scene { scene.borrow_mut().action(self,nonce,action); }
    }
    pub(crate) fn switcher_reader(&self) -> Reader<Option<SwitcherOpening>> { self.core.switcher_opening.reader() }
    // The adapter mirrors only identity; held modifiers, origin and direction stay here.
    pub(crate) fn prepare_switcher(&mut self, fullscreen: bool, surface: i64, hold: i32, back: bool) -> Result<Value,String> {
        if self.core.switcher_opening.read().is_some() { return Ok(json!({"result":{"opened":false}})); }
        // Never reuse an identity or round it when it crosses the JS boundary.
        let Some(nonce) = self.core.switcher_nonce.get().checked_add(1).filter(|nonce| *nonce <= 9_007_199_254_740_991) else {
            return Ok(json!({"result":{"opened":false}}));
        };
        let mut reply = self.app_command(AppCommand::PrepareSwitcher { fullscreen, surface }, &[])?;
        if reply["result"]["opened"] != true { return Ok(reply); }
        let origin = reply["result"]["origin"].as_str().unwrap_or("").to_owned();
        self.core.switcher_nonce.set(nonce);
        self.core.active_switcher.set(None);
        self.core.switcher_opening.set(Some(SwitcherOpening { nonce,hold,back,origin }));
        self.switcher_keyboard_changed();
        reply["result"] = json!({"opened":true,"nonce":nonce});
        Ok(reply)
    }
    pub(crate) fn switcher_key(&self, nonce: u64, key: &str, mods: i32, down: bool, shift: bool) -> Value {
        let opening = self.core.switcher_opening.read();
        let Some(opening) = opening.as_ref().filter(|opening| opening.nonce == nonce) else {
            return json!({"consumed":false});
        };
        // A release may arrive before the scene mounts. The adapter queues this
        // native intent, just like moves; it never decides against a local hold.
        let action = if mods & opening.hold == 0 { json!(["commit"]) }
            else if !down { Value::Null }
            else { match key {
                "Tab" => json!(["move",if shift { -1 } else { 1 }]),
                "ArrowRight" => json!(["move",1]),
                "ArrowLeft" => json!(["move",-1]),
                "Enter" => json!(["commit"]),
                "Escape" => json!(["cancel"]),
                _ => Value::Null,
            }};
        json!({"consumed":true,"action":action})
    }
    pub(crate) fn close_switcher_opening(&self, nonce: u64) -> Option<SwitcherOpening> {
        let closed = self.core.switcher_opening.update(|opening| {
            if opening.as_ref().is_some_and(|opening| opening.nonce == nonce) { (opening.take(),true) }
            else { (None,false) }
        });
        if closed.is_some() { self.switcher_keyboard_changed(); }
        closed
    }
    pub(crate) fn cancel_switcher(&mut self, nonce: u64) -> Result<Value,String> {
        let Some(opening) = self.close_switcher_opening(nonce) else { return Ok(json!({"result":false})); };
        self.core.active_switcher.set(None);
        if opening.origin.is_empty() { return Ok(json!({"result":true})); }
        self.app_command(AppCommand::WindowAction(WindowMenuAction::Focus), &[&opening.origin])
    }
    pub(crate) fn begin_switcher(&self) -> Option<u64> {
        self.core.active_switcher.set(None);
        let generation = self.core.switcher_generation.get().checked_add(1)?;
        self.core.switcher_generation.set(generation);
        self.core.active_switcher.set(Some(generation));
        Some(generation)
    }
    pub(crate) fn end_switcher(&self, generation: Option<u64>) -> bool {
        if generation.is_none() || self.core.active_switcher.get() != generation { return false; }
        self.core.active_switcher.set(None);
        true
    }
    pub(crate) fn catalog_store(&self) -> Store<Value> { self.core.catalog.clone() }
    pub(crate) fn catalog_reader(&self) -> Reader<Value> { self.core.catalog.reader() }
    pub(crate) fn activate_services(&self) {
        self.core.resident.set(true);
        crate::native_view::services::register(self.downgrade());
    }
    pub(crate) fn activate_clock_and_notifications(&self) {
        self.core.notifications.borrow_mut().resident = true;
        self.core.clock.borrow_mut().get_or_insert_with(||
            crate::native_view::services::clock::Scheduler::new(self.notification_service()));
    }
    /// Starts watching the Trash for the Dock's icon (the compositor's session, not the model tests).
    pub(crate) fn activate_trash(&self) {
        self.core.trash.borrow_mut().get_or_insert_with(Default::default);
    }
    pub(crate) fn bind_preference_publications(&self, home: &str, assets: &str) {
        *self.core.night_profile.borrow_mut() = Some(crate::settings::profile(home));
        let mut service = self.core.preference_publications.borrow_mut();
        if service.as_ref().is_none_or(|service| !service.matches(home, assets)) {
            *service = Some(crate::native_view::services::preferences::Service::new(home, assets));
        }
    }
    pub(crate) fn bind_disk_watch(&self, home: &str) {
        let mut disk_watch = self.core.disk_watch.borrow_mut();
        if disk_watch.as_ref().is_none_or(|service| !service.matches(home)) {
            *disk_watch = Some(crate::native_view::services::disk_watch::Service::new(home));
        }
    }
    #[cfg(feature = "disk-watch-test")]
    pub(crate) fn inject_disk_health(&self, input: &Value) -> Value {
        if !self.resident() { return json!({"error":"app.invalidRequest"}); }
        let result = self.core.disk_watch.borrow_mut().as_mut().map(|service| service.health(input));
        match result {
            Some(Ok(alert)) => {
                let effects = alert.map(|alert| self.core.notifications.borrow_mut().disk_health_alert(&alert, std::time::Instant::now())).unwrap_or_default();
                json!({"ok":true,"effects":effects})
            }
            _ => json!({"error":"app.invalidRequest"}),
        }
    }
    #[cfg(feature = "disk-watch-test")]
    pub(crate) fn inject_disk_watch(&self, input: &Value) -> Value {
        if !self.resident() { return json!({"error":"app.invalidRequest"}); }
        let ok = self.core.disk_watch.borrow_mut().as_mut()
            .is_some_and(|service| service.inject(input["disks"].clone(), std::time::Instant::now()));
        json!({"ok":ok})
    }
    pub(crate) fn downgrade(&self) -> WeakSession { WeakSession(std::rc::Rc::downgrade(&self.core)) }
    pub(crate) fn resident(&self) -> bool { self.core.resident.get() }
    pub(crate) fn service_tick(&mut self, now: std::time::Instant) {
        if let Some(service) = self.core.disk_watch.borrow_mut().as_mut() {
            if service.wait(now).is_some_and(|wait| wait <= 0.) {
                let alerts = service.tick(now, axia_clock::now());
                if !alerts.is_empty() {
                    let effects = self.core.notifications.borrow_mut().disk_alerts(&alerts, now);
                    self.queue_service_effects(effects);
                }
                if let Some((disk, summary, alert)) = service.take_health(now) {
                    axia_app_monitor::publish_disk_health(&disk, &summary);
                    if let Some(alert) = alert {
                        let effects = self.core.notifications.borrow_mut().disk_health_alert(&alert, now);
                        self.queue_service_effects(effects);
                    }
                    self.queue_service_effects(vec![json!({"kind":"diskHealthNative","disk":disk,"summary":summary})]);
                }
                if service.health_due(now) {
                    service.start_health_scan(now);
                }
            }
        }
        let held_display = self.core.display_confirm.borrow().needs_owner();
        if let Some(state) = self.core.display_confirm.borrow_mut().tick_platform(now) {
            if state.is_null() { self.queue_service_effects(vec![json!({"kind":"shellKeyboard"})]); }
            self.queue_service_effects(vec![json!({"kind":"displayConfirmState","state":state})]);
        }
        if held_display && !self.core.display_confirm.borrow().needs_owner() { crate::native_view::services::release_display(self); }
        let capture = self.core.capture.borrow_mut().tick(self, axia_clock::now(), now);
        self.queue_service_effects(capture);
        let scene = self.core.shell_scene.borrow().clone();
        if let Some(scene) = scene { scene.borrow_mut().tick(self); }
        let desktops = self.core.desktops.borrow().clone();
        if let Some(service) = desktops {
            let mut service = service.borrow_mut();
            if service.invalidated() {
                self.queue_service_effects(service.effects());
                let metadata = self.catalog_store().read().clone();
                let overview = service.overview_effects(self,&metadata);
                self.queue_service_effects(overview);
                let assist = service.assist_effects(self,&metadata);
                self.queue_service_effects(assist);
            }
        }
        let restore = self.core.restore.borrow().clone();
        if let Some(service) = restore {
            let mut service = service.borrow_mut();
            if service.background_wait(now).is_some_and(|wait| wait <= 0.) {
                let effects = service.background_tick(self, now);
                self.queue_service_effects(effects);
            }
        }
        if let Some(memory) = self.core.memory.borrow().as_ref() {
            let mut memory = memory.borrow_mut();
            if memory.wait_ms(now).is_some_and(|wait| wait <= 0.) {
                let mut reply = memory.tick(now);
                if let Some(Value::Array(effects)) = reply.get_mut("effects").map(Value::take) {
                    self.queue_service_effects(effects);
                }
            }
        }
        if let Some(clock) = self.core.clock.borrow_mut().as_mut() {
            if clock.wait_ms(now).is_some_and(|wait| wait <= 0.) {
                self.queue_service_effects(clock.tick_at(axia_clock::now(), now));
            }
        }
        if let Some(trash) = self.core.trash.borrow_mut().as_mut() {
            if trash.wait_ms(now).is_some_and(|wait| wait <= 0.) {
                self.queue_service_effects(trash.tick(now));
            }
        }
        let mut notifications = self.core.notifications.borrow_mut();
        if notifications.background_wait(now).is_some_and(|wait| wait <= 0.) {
            self.queue_service_effects(notifications.background_tick(now));
        }
        drop(notifications);
        if let Some(service) = self.core.preference_publications.borrow_mut().as_mut() {
            if service.invalidated() { self.queue_service_effects(service.tick()); }
        }
    }
    pub(crate) fn shutdown_display(&self) -> bool {
        let needed = self.core.display_confirm.borrow().needs_owner();
        if self.display_confirm_open() && self.display_confirm_command(&json!({"action":"revert"}))["ok"] != true {
            eprintln!("displays: could not request every shutdown rollback");
        }
        self.core.resident.set(false);
        self.core.disk_watch.borrow_mut().take();
        needed
    }
    pub(crate) fn night_command(&self, input: &Value) -> Value {
        if !self.resident() { return json!({"available":false}); }
        let profile = self.core.night_profile.borrow();
        profile.as_ref().map_or_else(||json!({"available":false}), |profile|crate::native_view::services::night::command(profile,input))
    }
    pub(crate) fn display_confirm_state(&self) -> Value { self.core.display_confirm.borrow().state() }
    pub(crate) fn display_confirm_open(&self) -> bool { self.core.display_confirm.borrow().active() }
    pub(crate) fn display_confirm_command(&self, input: &Value) -> Value {
        if !self.resident() { return json!({"error":"app.invalidRequest"}); }
        if input["action"] == "apply" && !crate::native_view::services::display_available(self) {
            return json!({"ok":false,"state":self.display_confirm_state()});
        }
        let was_open = self.display_confirm_open();
        let reply = self.core.display_confirm.borrow_mut().command(input, std::time::Instant::now());
        if self.core.display_confirm.borrow().needs_owner() { crate::native_view::services::retain_display(self); }
        else { crate::native_view::services::release_display(self); }
        if was_open != self.display_confirm_open() {
            self.queue_service_effects(vec![json!({"kind":"shellKeyboard"})]);
        }
        if input["action"] != "status" && reply.get("state").is_some() {
            self.queue_service_effects(vec![json!({"kind":"displayConfirmState","state":reply["state"]})]);
        }
        reply
    }
    pub(crate) fn queue_service_effects(&self, effects: Vec<Value>) {
        let mut queued = self.core.effects.borrow_mut();
        for effect in effects {
            // Compatibility preferences are complete revisioned snapshots: keep the latest.
            if matches!(effect["kind"].as_str(), Some("settingsState" | "localeState" | "notificationState" | "shellKeyboard" | "displayConfirmState")) { queued.retain(|old| old["kind"] != effect["kind"]); }
            // Apply the native transaction before keyboard observers inspect
            // their compatibility windows (notably a fullscreen origin).
            if effect["reply"]["state"].is_object() && matches!(effect["kind"].as_str(),Some("switcher" | "windowModel")) {
                let position = queued.iter().position(|old|old["kind"]=="shellKeyboard").unwrap_or(queued.len());
                queued.insert(position,effect);
            } else { queued.push(effect); }
        }
    }
    pub(crate) fn service_wait(&self, now: std::time::Instant) -> Option<f64> {
        if self.core.shell_scene.borrow().as_ref().is_some_and(|scene|scene.borrow().pending()) { return Some(0.); }
        if self.core.preference_publications.borrow().as_ref().is_some_and(|service| service.invalidated()) { return Some(0.); }
        if self.core.desktops.borrow().as_ref().is_some_and(|service| service.borrow().invalidated()) { return Some(0.); }
        [self.core.capture.borrow().wait_ms(now),
         self.core.display_confirm.borrow().wait_ms(now),
         self.core.restore.borrow().as_ref().and_then(|service| service.borrow().background_wait(now)),
         self.core.clock.borrow().as_ref().and_then(|clock| clock.wait_ms(now)),
         self.core.trash.borrow().as_ref().and_then(|trash| trash.wait_ms(now)),
         self.core.disk_watch.borrow().as_ref().and_then(|service| service.wait(now)),
         self.core.notifications.borrow().background_wait(now),
         self.core.memory.borrow().as_ref().and_then(|memory| memory.borrow().wait_ms(now))]
            .into_iter().flatten().reduce(f64::min)
    }
    pub(crate) fn service_pending(&self) -> bool { !self.core.effects.borrow().is_empty() }
    pub(crate) fn update_theme_facts(&self, facts: &Value, enabled: bool) {
        self.desktop_service().borrow_mut().theme_facts(facts,enabled);
    }
    pub(crate) fn take_service_effects(&self) -> Option<Value> {
        let mut effects = self.core.effects.borrow_mut();
        effects.retain(|effect|effect["kind"]!="powerSend" || self.core.shell_scene.borrow().as_ref().is_some_and(|scene|scene.borrow().power_allows(effect)));
        effects.retain(|effect|effect["kind"]!="capturePipeline" || self.core.capture.borrow().allows(effect));
        // A completion can wait in the bridge while another opening starts.
        // Identity validation belongs here, before JS can apply its snapshot.
        let nonce = self.core.switcher_nonce.get();
        let generation = self.core.shell_scene.borrow().as_ref().and_then(|scene|scene.borrow().generation());
        let assist_visible = { let state = self.core.state.read(); state.overview() && state.overview_owned().is_none() };
        let assist_token = assist_visible.then(|| self.core.desktops.borrow().as_ref().and_then(|service|service.borrow().assist_token())).flatten();
        effects.retain(|effect| !matches!(effect["kind"].as_str(),Some("shellGesture" | "shellLaunch" | "shellSnapAssist"))
            || generation.is_some() && effect["scene"].as_u64()==generation);
        effects.retain(|effect| !matches!(effect["kind"].as_str(),Some("switcher" | "windowModel"))
            || effect.get("nonce").is_none() || effect["nonce"].as_u64() == Some(nonce));
        effects.retain(|effect| effect["kind"] != "snapAssistOpened" || effect["token"].as_u64().is_some_and(|token| Some(token) == assist_token));
        (!effects.is_empty()).then(|| Value::Array(std::mem::take(&mut *effects)))
    }
    pub(crate) fn memory_service(&self) -> std::rc::Rc<std::cell::RefCell<crate::window_memory::Memory>> {
        self.core.memory.borrow_mut().get_or_insert_with(|| std::rc::Rc::new(std::cell::RefCell::new(
            crate::window_memory::Memory::new(self.reader(), crate::native_view::services::displays::reader())))).clone()
    }
    pub(crate) fn notification_service(&self) -> std::rc::Rc<std::cell::RefCell<crate::notifications::Service>> {
        self.core.notifications.clone()
    }
    pub(crate) fn capture_service(&self) -> std::rc::Rc<std::cell::RefCell<crate::capture::Service>> { self.core.capture.clone() }
    pub(crate) fn desktop_service(&self) -> std::rc::Rc<std::cell::RefCell<crate::desktop_session::Service>> {
        self.core.desktops.borrow_mut().get_or_insert_with(|| std::rc::Rc::new(std::cell::RefCell::new(crate::desktop_session::Service::new(self.reader(),self.core.catalog.reader())))).clone()
    }
    pub(crate) fn power_checkpoint(&self) -> bool {
        let (acquired,effects) = self.restore_service().borrow_mut().power_checkpoint(std::time::Instant::now());
        self.queue_service_effects(effects);
        acquired
    }
    pub(crate) fn power_resume(&self) {
        let effects = self.restore_service().borrow_mut().power_resume(std::time::Instant::now());
        self.queue_service_effects(effects);
    }
    pub(crate) fn restore_service(&self) -> std::rc::Rc<std::cell::RefCell<crate::session_restore::Service>> {
        self.core.restore.borrow_mut().get_or_insert_with(|| std::rc::Rc::new(std::cell::RefCell::new(crate::session_restore::Service::new(self.reader())))).clone()
    }
    pub fn reader(&self) -> Reader<WindowState> { self.core.state.reader() }

    /// Decide and apply keyboard avoidance using the current window model. Theme
    /// display areas, chrome and local caret still come from the session adapter.
    fn osk_place(&mut self, facts_value: &Value, input: &Value) -> Result<Value, String> {
        if input["cmd"]=="capabilities" { return Ok(json!({"result":{"supported":true,"residentDisplayFacts":true}})); }
        let resident=if facts_value["displays"].as_array().is_none_or(Vec::is_empty) {
            self.core.desktops.borrow().as_ref().and_then(|service|service.borrow().current_display_facts())
        } else {None};
        let facts_value=resident.as_ref().unwrap_or(facts_value);
        let facts=Facts::from_value(facts_value);
        if facts.main().is_none() { return Ok(json!({"result":{"needDisplayFacts":true}})); }
        let focused=self.reader().read().focused_window().map(str::to_owned);
        let target=if input["shellKeyboard"]==true { None } else { focused.as_deref() };
        let mut reply=self.osk_lift(facts_value,&json!({"cmd":"reconcile","window":target,"localActive":input["localActive"]}))?;
        let owned=reply["result"].clone();
        let cleared=self.core.osk_fields.borrow_mut().request(&json!({"cmd":"focus","focused":focused}))?["cleared"].as_u64().unwrap_or(0);
        let remote=self.core.osk_fields.borrow_mut().request(&json!({"cmd":"status"}))?["remote"].clone();
        let reader=self.reader(); let state=reader.read();
        let window=target.and_then(|id|state.window(id));
        let frame=window.as_ref().map(|window| {
            let frame=window.frame();
            if window.maximized() { facts.work(facts.display_for(frame)).unwrap_or(frame) } else {frame}
        });
        let display=frame.and_then(|frame|facts.display_for(frame)).or_else(||facts.main()).unwrap();
        let bounds=facts.displays[display].b;
        let area=frame.map(|_|facts.displays[display].work.to_value());
        let id=window.as_ref().map(|window|window.id().to_owned());
        let menu=id.as_ref().is_some_and(|id|input["menuWindows"].as_array().is_some_and(|ids|ids.iter().any(|value|value.as_str()==Some(id))));
        let content_top=window.as_ref().map_or(0.,|window| {
            if truthy(&window.args()["csd"]) {0.} else {
                input["chrome"]["h"].as_f64().unwrap_or(0.) + if menu {input["chrome"]["menu"].as_f64().unwrap_or(0.)} else {0.}
            }
        });
        let plan=crate::launcher::osk_model::avoid_placement(&json!({"box":bounds.to_value(),"frame":frame.map(Rect::to_value),
            "area":area,"remote":remote,"caret":input["caret"],"contentTop":content_top,
            "fieldActive":input["localActive"]==true || remote.is_object(),"windowId":id,
            "lifted":owned["window"],"liftAsked":owned["asked"]})).map_err(str::to_owned)?;
        drop(state);
        let mut moved=false;
        if let (Some(id),Some(frame),Some(y))=(id,frame,plan["frameY"].as_f64()) {
            let desired=Rect {y,h:plan["frameH"].as_f64().unwrap_or(frame.h),..frame};
            let applied=self.osk_lift(facts_value,&json!({"cmd":"apply","window":id,"frame":frame.to_value(),"desired":desired.to_value()}))?;
            moved=applied["result"]["moved"]==true;
            if applied["state"].is_object() {
                if reply["state"].is_object() { reply=self.call("resync",&[facts_value.clone()])?; }
                else { reply=applied; }
            }
        }
        reply["result"]=json!({"dock":plan["dock"],"box":bounds.to_value(),"moved":moved,"cleared":cleared,"residentDisplays":resident.is_some()});
        Ok(reply)
    }

    fn osk_lift(&mut self, facts_value: &Value, input: &Value) -> Result<Value, String> {
        let command=input["cmd"].as_str().unwrap_or("");
        if command=="state" {
            let lift=self.core.osk_lift.borrow();
            return Ok(json!({"result":{"window":lift.window,"asked":lift.asked}}));
        }
        if command=="drop" || command=="reconcile" {
            let current=self.core.osk_lift.borrow().window.clone();
            let focused=self.reader().read().focused_window().map(str::to_owned);
            let target=input["window"].as_str().filter(|id|Some(*id)==focused.as_deref());
            let remote=self.core.osk_fields.borrow_mut().request(&json!({"cmd":"status"}))?["remote"].is_object();
            let drop=command=="drop" || current.as_deref().is_some_and(|id|
                Some(id)!=target || (!remote && input["localActive"]!=true && !id.starts_with("linux#")));
            let mut reply=json!({});
            if drop {
                *self.core.osk_lift.borrow_mut()=Default::default();
                if let Some(id)=current { reply=self.call("dropFromKeyboard",&[facts_value.clone(),json!(id)])?; }
            }
            let lift=self.core.osk_lift.borrow();
            reply["result"]=json!({"window":lift.window,"asked":lift.asked});
            return Ok(reply);
        }
        if command=="apply" {
            let id=input["window"].as_str().ok_or("missing keyboard window")?;
            let expected=Rect::from_value(&input["frame"]).ok_or("invalid keyboard frame")?;
            let desired=Rect::from_value(&input["desired"]).ok_or("invalid keyboard target")?;
            let facts=Facts::from_value(facts_value);
            let reader=self.reader(); let state=reader.read();
            let window=state.focused_window().filter(|focused|*focused==id).and_then(|id|state.window(id));
            let actual=window.as_ref().map(|window| {
                let frame=window.frame();
                if window.maximized() { facts.work(facts.display_for(frame)).unwrap_or(frame) } else {frame}
            });
            if actual!=Some(expected) || desired.x!=expected.x || desired.w!=expected.w {
                return Ok(json!({"result":{"stale":true}}));
            }
            drop(state);
            let mut lift=self.core.osk_lift.borrow_mut();
            lift.window=Some(id.to_owned()); lift.asked=desired.h;
            drop(lift);
            let moved=desired.y!=expected.y || desired.h!=expected.h;
            let mut reply=if moved {self.call("liftForKeyboard",&[facts_value.clone(),json!(id),desired.to_value()])?} else {json!({})};
            reply["result"]=json!({"stale":false,"moved":moved});
            return Ok(reply);
        }
        Err("unknown keyboard window command".into())
    }

    pub fn call(&mut self, op: &str, args: &[Value]) -> Result<Value, String> {
        if op == "oskPlaceNative" { return self.osk_place(args.first().unwrap_or(&Value::Null),args.get(1).unwrap_or(&Value::Null)); }
        if op == "oskLiftNative" { return self.osk_lift(args.first().unwrap_or(&Value::Null),args.get(1).unwrap_or(&Value::Null)); }
        if op == "oskFieldsNative" {
            let mut input=args.get(1).cloned().filter(Value::is_object).ok_or("invalid keyboard field request")?;
            let reader=self.reader();
            let state=reader.read();
            let focused=state.focused_window();
            let window=focused.and_then(|id|state.window(id));
            let supplied=args.first().unwrap_or(&Value::Null);
            let needs_area=input["on"]==true && window.as_ref().is_some_and(|window|window.maximized());
            let resident=if needs_area && supplied["displays"].as_array().is_none_or(Vec::is_empty) {
                self.core.desktops.borrow().as_ref().and_then(|service|service.borrow().current_display_facts())
            } else {None};
            if needs_area && supplied["displays"].as_array().is_none_or(Vec::is_empty) && resident.is_none() {
                return Ok(json!({"result":{"needDisplayFacts":true}}));
            }
            let focused_app=window.as_ref().map(|window| {
                if truthy(&window.args()["pkg"]) { window.args()["appId"].clone() }
                else { json!(window.id().split('#').next().unwrap_or("")) }
            }).unwrap_or(Value::Null);
            let frame=window.as_ref().map(|window| {
                let frame=window.frame();
                if window.maximized() {
                    let facts=Facts::from_value(resident.as_ref().unwrap_or(supplied));
                    facts.work(facts.display_for(frame)).unwrap_or(frame)
                } else {frame}
            });
            input["focused"]=json!(focused);
            input["focusedApp"]=focused_app;
            input["fw"]=frame.map_or(Value::Null,|frame|num(frame.w));
            input["fh"]=frame.map_or(Value::Null,|frame|num(frame.h));
            return self.core.osk_fields.borrow_mut().request(&input).map(|mut result|{
                if input["cmd"]=="status" { result["residentDisplayFacts"]=json!(true); }
                json!({"result":result})
            });
        }
        if op == "oskFields" {
            return self.core.osk_fields.borrow_mut().request(args.get(1).unwrap_or(&Value::Null)).map(|result|json!({"result":result}));
        }
        let mut reply = self.core.state.update(|state| match state.call(op, args, None) {
            Ok((reply, changed)) => (Ok(reply), changed),
            Err(error) => (Err(error), false),
        })?;
        let options = match op { "snap" => args.get(4), "snapKey" => args.get(3), "grabEnd" => args.get(2), _ => None };
        if self.resident() && options.is_some_and(|o| o["nativeAssist"] == true) {
            let facts_value = args.first().cloned().unwrap_or(Value::Null);
            let facts = Facts::from_value(&facts_value);
            let (id,zone,index) = match op {
                "snap" => (args.get(1).and_then(Value::as_str),args.get(2).and_then(Value::as_str),args.get(3).and_then(Value::as_u64)),
                "snapKey" => (args.get(1).and_then(Value::as_str),reply["result"].as_str(),None),
                "grabEnd" => (args.get(1).and_then(|g|g["id"].as_str()),reply["result"]["assist"].as_str(),reply["result"]["display"].as_u64()),
                _ => (None,None,None),
            };
            if let (true,Some(id),Some(zone)) = (facts.snap,id,zone) {
                let display = index.and_then(|i|usize::try_from(i).ok()).and_then(|i|facts.display_id_at(i)).or_else(|| {
                    self.reader().read().window(id).and_then(|w|facts.display_id_for(w.frame()))
                });
                if let Some(display) = display {
                    self.offer_native_assist(id,zone,&display,&options.unwrap()["layout"],&facts_value);
                }
            }
            reply["nativeAssist"] = json!(true);
        }
        Ok(reply)
    }

    pub(crate) fn offer_native_assist(&mut self, id: &str, zone: &str, display: &Value, layout: &Value, facts: &Value) {
        if zone == "max" || self.reader().read().overview() || crate::app_control::switcher_source::current().0 { return; }
        let layout = layout.as_array().cloned().unwrap_or_default();
        let service = self.desktop_service();
        let opened = service.borrow_mut().open_assist(self,&json!({"id":id,"zone":zone,"display":display,"layout":layout,"facts":facts}));
        if opened["state"].is_object() {
            self.queue_service_effects(vec![json!({"kind":"snapAssistOpened","id":id,"zone":zone,"display":display,"layout":layout,
                "token":opened["token"],"state":opened["state"],"windowReply":opened["windowReply"]})]);
        }
    }

    /// Physical Overview shortcuts operate on the session, then publish only the view state.
    pub(crate) fn toggle_native_overview(&mut self, app_only: bool) {
        if self.reader().read().overview() { self.close_native_overview(); }
        else { self.open_native_overview(app_only); }
    }
    pub(crate) fn close_native_overview(&mut self) {
        if !self.reader().read().overview() { return; }
        let service = self.desktop_service();
        let token = service.borrow().assist_token();
        if let Some(token) = token {
            let reply = service.borrow_mut().close_assist(self,token).unwrap_or(Value::Null);
            self.queue_service_effects(vec![json!({"kind":"snapAssistState","token":token,"state":null,"nativeClosed":true,"windowReply":reply})]);
        }
        if self.reader().read().overview() {
            if let Ok(reply) = self.call("overviewClose",&[json!({})]) {
                self.queue_service_effects(vec![json!({"kind":"windowModel","reply":reply}),json!({"kind":"overviewState","state":null})]);
            }
        }
    }
    pub(crate) fn open_native_overview(&mut self, app_only: bool) {
        self.open_native_overview_target(if app_only { None } else { Some(Value::Null) });
    }
    /// An explicit app filter from the SDK; None below means derive the focused app instead.
    pub(crate) fn open_native_overview_app(&mut self, app: Value) {
        self.open_native_overview_target(Some(app));
    }
    fn open_native_overview_target(&mut self, target: Option<Value>) {
        if crate::app_control::switcher_source::current().0 { return; }
        let service = self.desktop_service();
        if self.reader().read().overview() && service.borrow().assist_active() { self.close_native_overview(); }
        let metadata = self.catalog_store().read().clone();
        let app = if let Some(app) = target { app } else {
            let reader = self.reader(); let windows = reader.read();
            let Some(window) = windows.focused_window().and_then(|id|windows.window(id)) else { return; };
            let at = axia_native::windows::WindowRef { id: window.id(), app: window.app(), title: window.title(), args: window.args() };
            let registry = metadata["registry"].as_array().map(Vec::as_slice).unwrap_or(&[]);
            let catalog = metadata["catalog"].as_array().map(Vec::as_slice).unwrap_or(&[]);
            json!(axia_native::windows::launcher_identity(&at,registry,catalog))
        };
        let Ok(reply) = self.call("overviewOpen",&[json!({}),app]) else { return; };
        let state = service.borrow_mut().overview_now(self,&metadata);
        if state.is_null() {
            if let Ok(reply) = self.call("overviewClose",&[json!({})]) { self.queue_service_effects(vec![json!({"kind":"windowModel","reply":reply})]); }
        } else {
            self.queue_service_effects(vec![json!({"kind":"windowModel","reply":reply}),json!({"kind":"overviewState","state":state,"focus":true})]);
        }
    }

    /// Execute the physical shortcut using the already parsed theme facts.
    pub(crate) fn snap_key(&mut self, facts: &Facts, id: &str, direction: &str) -> Result<Value, String> {
        let args = [Value::Null, json!(id), json!(direction)];
        self.core.state.update(|state| match state.call_prepared("snapKey", &args, None, facts) {
            Ok((reply, changed)) => (Ok(reply), changed),
            Err(error) => (Err(error), false),
        })
    }

    pub(crate) fn set_overview_places(&mut self, facts: &Facts, layout: &Value) {
        self.core.state.update(|state| {
            let next = layout["places"].as_object().into_iter().flatten().filter_map(|(id,p)| {
                let window = state.find(id).map(|index| &state.wins[index])?;
                let original = window.rect();
                let drawn = if window.on("maximized") { facts.work(facts.display_for(original)).unwrap_or(original) } else { original };
                let (x,y,scale) = (p["x"].as_f64()?,p["y"].as_f64()?,p["scale"].as_f64()?);
                let (dx,dy) = (x-drawn.x,y-drawn.y);
                (dx.is_finite() && dy.is_finite() && scale.is_finite() && scale > 0.).then(||(id.clone(),Place { dx,dy,scale }))
            }).collect();
            let changed = state.places != next;
            if changed { state.places = next; }
            ((),changed)
        });
    }

    /// A stale assist must never remove a newer, session-owned Overview's layout.
    pub(crate) fn clear_assist_places(&mut self) {
        self.core.state.update(|state| {
            let changed = state.overview_owned.is_none() && !state.places.is_empty();
            if changed { state.places.clear(); }
            ((),changed)
        });
    }

    /// Typed native mutation. The response only updates the transitional SDK mirror;
    /// selection and grouping do not travel through JavaScript.
    pub fn app_command(&mut self, command: AppCommand, ids: &[&str]) -> Result<Value, String> {
        self.app_command_with_facts(command, ids, &Value::Null)
    }
    pub fn app_command_with_facts(&mut self, command: AppCommand, ids: &[&str], facts: &Value) -> Result<Value, String> {
        self.core.state.update(|state| match state.call("appControl", std::slice::from_ref(facts), Some((command, ids))) {
            Ok((reply, changed)) => (Ok(reply), changed),
            Err(error) => (Err(error), false),
        })
    }
}

#[derive(Clone, Copy)]
pub enum WindowMenuAction { Dismiss, Minimize, Zoom, Focus, MoveDesktop(Option<i64>) }

#[derive(Clone, Copy)]
pub enum AppCommand { Cycle(bool), Hide, HideOthers, ShowAll, ToggleDesktop, BringAll, Arrange(&'static str), StepDesktop(i64), SwipeDesktop { left: bool, rtl: bool }, AddDesktopAndShow, PrepareSwitcher { fullscreen: bool, surface: i64 }, WindowAction(WindowMenuAction), WindowMenu(WindowMenuAction), MoveWindowToDesktop(Option<i64>), CloseActiveDesktop, PrepareDesktops(usize, Option<usize>), InitializeDesktops(usize,usize) }

impl WindowState {
    // Both the isolated-host API and native desktop gestures use the same selection rule.
    fn cycle_windows(&mut self, left: bool) {
        let visible: Vec<usize> = (0..self.wins.len()).filter(|&i| {
            let w = &self.wins[i];
            !w.on("minimized") && !w.on("fullscreen") && !w.on("pip") && self.here(w)
        }).collect();
        if visible.len() < 2 { return; }
        let index = if left { visible[0] } else { *visible.last().unwrap() };
        let window = self.wins.remove(index);
        if left { self.wins.push(window); } else { self.wins.insert(0, window); }
    }

    fn app_command(&mut self, command: AppCommand, ids: &[&str], facts: &Facts) -> Value {
        match command {
            AppCommand::PrepareSwitcher { fullscreen, surface } => {
                if !fullscreen { return json!({"opened":true,"origin":""}); }
                if surface <= 0 { return json!({"opened":false}); }
                let Some(index) = self.wins.iter().position(|window| window.id().starts_with("linux#") && self.here(window) && !window.on("minimized")
                    && window.data.get("args").is_some_and(|args| args["surface"].as_i64() == Some(surface))) else {
                    return json!({"opened":false});
                };
                self.wins[index].set("minimized",json!(true));
                return json!({"opened":true,"origin":self.wins[index].id()});
            }
            AppCommand::SwipeDesktop { left, rtl } => {
                if self.desktops.len() > 1 {
                    return self.app_command(AppCommand::StepDesktop(if left != rtl { 1 } else { -1 }), ids, facts);
                }
                self.cycle_windows(left);
                return json!({"boundary":false});
            }
            AppCommand::InitializeDesktops(count, active) => {
                self.desktops=(1..=count.clamp(1,MAX_DESKTOPS) as i64).collect();
                self.active=self.desktops[active.min(self.desktops.len()-1)];
            }
            AppCommand::PrepareDesktops(index, active) => {
                while self.desktops.len() <= index.min(MAX_DESKTOPS-1) { self.create_desktop(); }
                if let Some(active) = active { if let Some(id) = self.desktops.get(active.min(MAX_DESKTOPS-1)) { self.active = *id; } }
            }
            AppCommand::StepDesktop(step) => {
                let target = self.desktops.iter().position(|id| *id == self.active)
                    .and_then(|i| (i as i64).checked_add(step))
                    .and_then(|i| usize::try_from(i).ok()).and_then(|i| self.desktops.get(i)).copied();
                if let Some(id) = target { self.active = id; }
                return json!({"boundary":target.is_none()});
            }
            AppCommand::AddDesktopAndShow => {
                let id = self.create_desktop();
                if let Some(id) = id.as_i64() { self.active = id; }
                return id;
            }
            AppCommand::WindowMenu(action) | AppCommand::WindowAction(action) => {
                let Some(index) = ids.first().and_then(|id| self.find(id)) else { return Value::Null; };
                let dismiss = matches!(command, AppCommand::WindowMenu(_));
                if dismiss && Window(&self.wins[index]).window_menu().is_none() { return Value::Null; }
                let result = match action {
                    WindowMenuAction::Dismiss => json!(true),
                    WindowMenuAction::Minimize => { self.wins[index].set("minimized",json!(true)); json!(true) }
                    WindowMenuAction::Zoom => { self.toggle_maximize(index); json!(true) }
                    WindowMenuAction::Focus => { self.focus(ids[0]); json!(true) }
                    WindowMenuAction::MoveDesktop(target) => self.app_command(AppCommand::MoveWindowToDesktop(target),ids,facts),
                };
                if dismiss { if let Some(index) = self.find(ids[0]) { self.wins[index].set("windowMenu", Value::Null); } }
                return result;
            }
            AppCommand::MoveWindowToDesktop(target) => {
                let Some(index) = ids.first().and_then(|id| self.find(id)) else { return Value::Null; };
                let target = match target {
                    Some(target) if self.desktops.contains(&target) => target,
                    Some(_) => return Value::Null,
                    None => match self.create_desktop().as_i64() {
                        Some(target) => target,
                        None => return Value::Null,
                    },
                };
                self.wins[index].set("desktop", json!(target));
                return json!(target);
            }
            AppCommand::CloseActiveDesktop => return self.close_desktop(self.active),
            AppCommand::BringAll => {
                for id in ids { self.raise_unless_top(id); }
            }
            AppCommand::Arrange(layout) => {
                self.arrange(facts, &ids.iter().map(|id| json!(id)).collect::<Vec<_>>(), layout);
            }
            AppCommand::Cycle(back) => {
                let mine: Vec<_> = self.wins.iter().filter(|w| ids.contains(&w.id()) && !w.on("minimized") && self.here(w))
                    .map(|w| w.id().to_owned()).collect();
                if mine.len() < 2 { return Value::Null; }
                if back {
                    if let Some(top) = self.focused_window().and_then(|id| self.find(id)) {
                        let window = self.wins.remove(top);self.wins.insert(0, window);
                    }
                    self.focus(&mine[mine.len()-2]);
                } else { self.focus(&mine[0]); }
            }
            AppCommand::Hide | AppCommand::HideOthers => {
                let active = self.active;
                for w in &mut self.wins {
                    if ids.contains(&w.id()) && (!matches!(command, AppCommand::HideOthers) || w.on("pip") || w.desktop() == active) {
                        w.set("minimized", Value::Bool(true));
                    }
                }
            }
            AppCommand::ShowAll => {
                let ids: Vec<_> = self.wins.iter().filter(|w| w.on("minimized")).map(|w| w.id().to_owned()).collect();
                for id in ids { self.raise_unless_top(&id); }
            }
            AppCommand::ToggleDesktop => {
                let visible: Vec<_> = self.wins.iter().filter(|w| ids.contains(&w.id()) && !w.on("minimized") && !w.on("pip") && self.here(w))
                    .map(|w| w.id().to_owned()).collect();
                if visible.is_empty() {
                    for id in self.hidden_by_desktop.remove(&self.active).unwrap_or_default() {
                        if self.find(&id).is_some_and(|i| self.wins[i].desktop() == self.active) { self.raise_unless_top(&id); }
                    }
                } else {
                    for id in &visible { if let Some(i) = self.find(id) { self.wins[i].set("minimized", Value::Bool(true)); } }
                    self.hidden_by_desktop.insert(self.active, visible);
                }
            }
        }
        Value::Null
    }
}

#[cfg(test)]
mod recent_tests {
    use super::*;
    #[test]
    fn recent_focus_lives_in_the_model_and_reads_are_silent() {
        let mut session = Session::default();
        for app in ["files","notes","calculator"] {
            session.call("open", &[json!({}),json!({"app":app})]).unwrap();
        }
        let reader = session.reader();
        assert_eq!(reader.read().recent_windows(), &["calculator","notes","files"]);
        session.call("minimize", &[json!({}),json!("calculator")]).unwrap();
        assert_eq!(reader.read().recent_windows(), &["notes","calculator","files"]);
        session.call("close", &[json!({}),json!("notes")]).unwrap();
        assert_eq!(reader.read().recent_windows(), &["files","calculator"]);
        let revision = reader.revision();
        session.call("state", &[json!({})]).unwrap();session.call("resync", &[json!({})]).unwrap();
        assert_eq!(reader.revision(), revision);
        assert_eq!(reader.read().recent_windows(), &["files","calculator"]);
    }
}

/// Borrowed window data for native readers. App arguments retain their existing
/// dynamic representation; geometry and window identity need no JSON transport.
pub struct Window<'a>(&'a Win);
impl Window<'_> {
    pub fn id(&self) -> &str { self.0.id() }
    pub fn app(&self) -> &str { self.0.app() }
    pub fn title(&self) -> &str { self.0.data.get("title").and_then(Value::as_str).unwrap_or("") }
    pub fn frame(&self) -> Rect { self.0.rect() }
    pub fn desktop(&self) -> i64 { self.0.desktop() }
    pub fn window_menu(&self) -> Option<(f64,f64)> {
        let menu = self.0.data.get("windowMenu")?;
        let (x,y) = (menu["x"].as_f64()?,menu["y"].as_f64()?);
        (x.is_finite() && y.is_finite()).then_some((x,y))
    }
    pub fn minimized(&self) -> bool { self.0.on("minimized") }
    pub fn surface(&self) -> bool { self.0.surface() }
    pub fn pip(&self) -> bool { self.0.on("pip") }
    pub fn maximized(&self) -> bool { self.0.on("maximized") }
    pub fn fullscreen(&self) -> bool { self.0.on("fullscreen") }
    pub fn snapped(&self) -> Option<&str> { self.0.data.get("snapped").and_then(Value::as_str) }
    pub(crate) fn grab_snapped(&self) -> Option<bool> {
        match self.0.data.get("snapped") {
            None => Some(false),
            Some(value) if !truthy(value) => Some(false),
            Some(Value::String(_)) => Some(true),
            _ => None,
        }
    }
    pub(crate) fn grab_detach_size(&self) -> Option<Option<(f64,f64)>> {
        if self.maximized() {
            let r=self.frame();
            return (r.w.is_finite() && r.h.is_finite()).then_some((r.w>0. && r.h>0.).then_some((r.w,r.h)));
        }
        if !self.grab_snapped()? {return Some(None);}
        let restore=self.0.data.get("restore").unwrap_or(&Value::Null);
        if !truthy(restore) {return Some(None);}
        let (w,h)=(restore.get("w")?.as_f64()?,restore.get("h")?.as_f64()?);
        (w.is_finite() && h.is_finite()).then_some((w>0. && h>0.).then_some((w,h)))
    }
    pub fn revision(&self) -> u64 { self.0.rev }
    pub fn args(&self) -> &Value { self.0.data.get("args").unwrap_or(&Value::Null) }
    pub fn session_geometry(&self) -> Option<(Rect, bool, Option<&str>)> {
        let osk=self.0.data.get("oskFrame").and_then(Value::as_object);
        let field=|key:&str|osk.and_then(|o|o.get(key)).or_else(||self.0.data.get(key)).unwrap_or(&Value::Null);
        let snapped=field("snapped").as_str().filter(|s|!s.is_empty());
        let frame=if snapped.is_some() && truthy(field("restore")) {Rect::from_value(field("restore"))?}
            else {Rect::new(field("x").as_f64()?,field("y").as_f64()?,field("w").as_f64()?,field("h").as_f64()?)};
        Some((frame,truthy(field("maximized")),snapped))
    }
    pub fn place_on(&self, display: &Value) -> Value { super::place::place_fields(|key|self.0.data.get(key).unwrap_or(&Value::Null),display) }
    pub fn placement_frame(&self) -> Rect {
        if self.snapped().is_some() { self.0.data.get("restore").and_then(Rect::from_value).unwrap_or_else(||self.frame()) }
        else { self.frame() }
    }
}
impl WindowState {
    pub fn recent_windows(&self) -> &[String] { &self.recent }
    pub fn visible_windows(&self) -> impl Iterator<Item=Window<'_>> {
        self.wins.iter().filter(|w|!w.on("minimized") && !w.on("fullscreen") && !w.on("pip") && self.here(w)).map(Window)
    }
    /// The front visible member on this desktop, else its minimized member,
    /// else the front visible member of any desktop. Same rule as wm.pick.
    pub fn pick_window(&self, ids: &[&str]) -> Option<Window<'_>> {
        let group: Vec<&Win> = ids.iter().filter_map(|id| self.find(id).map(|i| &self.wins[i])).collect();
        let here: Vec<&Win> = group.iter().copied().filter(|w| self.here(w)).collect();
        let from = if here.is_empty() { &group } else { &here };
        from.iter().rev().find(|w| !w.on("minimized")).or(from.last()).map(|w| Window(w))
    }
    pub fn focused_window(&self) -> Option<&str> {
        self.wins.iter().rev().find(|w| !w.on("minimized") && !w.on("pip") && self.here(w)).map(Win::id)
    }
    pub fn windows(&self) -> impl DoubleEndedIterator<Item = Window<'_>> { self.wins.iter().map(Window) }
    pub fn window(&self, id: &str) -> Option<Window<'_>> { self.find(id).map(|i| Window(&self.wins[i])) }
    pub fn desktops(&self) -> &[i64] { &self.desktops }
    pub fn active_desktop(&self) -> i64 { self.active }
    pub fn overview(&self) -> bool { self.overview }
    /// `Some(app)` while the Overview is the session's own (`app`: only that app's windows).
    pub fn overview_owned(&self) -> Option<Option<&str>> { self.overview_owned.as_ref().map(Option::as_deref) }
    /// Where the Overview draws a window, while it does.
    pub fn overview_place(&self, id: &str) -> Option<Place> { self.places.get(id).copied() }
}

fn get_value(w: &Win, k: &str) -> Value {
    w.data.get(k).cloned().unwrap_or(Value::Null)
}

#[cfg(test)]
impl Session {
    /// Tests: windows as they are (bottom to top), appended.
    pub fn debug_load(&mut self, list: &[Value]) {
        self.core.state.update(|state| { state.debug_load(list); ((), !list.is_empty()) });
    }
    pub fn debug_window(&self, id: &str) -> Value {
        let state = self.core.state.read();
        state.find(id).map_or(Value::Null, |i| Value::Object(state.wins[i].data.clone()))
    }
}

#[cfg(test)]
impl WindowState {
    fn debug_load(&mut self, list: &[Value]) {
        for w in list {
            if let Value::Object(data) = w {
                self.clock += 1;
                self.wins.push(Win { rev: self.clock, data: data.clone() });
            }
        }
    }
}
