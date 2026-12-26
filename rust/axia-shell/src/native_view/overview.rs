//! The Overview's chrome: the strip of desktops along the top, the title above each window, the outline
//! of the window under the pointer or the keys, and what is dragged. The session mounts it above the
//! windows when the native projection is complete; compatibility hosts mount it through sdk/overview.jsx
//! and may provide the places in `args`. Window selection, desktop commands and Snap Assist actions
//! mutate the native owner; guarded closes use the shell's close effect and unbound views retain their
//! `{"kind":"overview","op":…}` effects. The arrows and Tab
//! move the outline, Enter goes to the outlined window and Escape closes the Overview.
//!
//! `args`: `windows: [{id, title, icon, x, y, w, h, ly, lh, maximized}]` (the places, in view
//! coordinates), `strip: {cards: [{id, x, y, w, h, name, active, windows: [{x, y, w, h, icon}]}],
//! add: {x, y, w, h}|null, canRemove, wallpaper}|null`.
use super::NativeApp;
use serde_json::{json, Value};
use std::rc::Rc;

/// The pointer has to travel this far from where it went down before the press is a drag.
const DRAG_START: f64 = 6.;

#[derive(Clone, PartialEq, Debug)]
enum Over {
    Desktop(i64),
    Add,
}

struct Drag {
    id: String,
    x: f64,
    y: f64,
    over: Option<Over>,
}

#[derive(Default)]
pub(super) struct Overview {
    session: Option<crate::winmodel::WeakSession>,
    appearance: Option<Rc<Value>>,
    projection: Option<(axia_state::Reader<Option<Value>>, axia_state::Subscription)>,
    native_model: bool,
    args: Value,
    /// The window under the pointer, and the card whose remove button shows.
    hover: Option<String>,
    card: Option<i64>,
    /// What the keys are on: the pointer takes the highlight back.
    focus: Option<String>,
    press: Option<(String, f64, f64)>,
    drag: Option<Drag>,
    tree: Value,
    locale: Value,
}

fn hit(r: &Value, x: f64, y: f64) -> bool {
    let (rx, ry, rw, rh) = (r["x"].as_f64().unwrap_or(0.), r["y"].as_f64().unwrap_or(0.), r["w"].as_f64().unwrap_or(0.), r["h"].as_f64().unwrap_or(0.));
    x >= rx && x < rx + rw && y >= ry && y < ry + rh
}

/// A resident view cannot fill gaps from the JavaScript window or theme mirrors.
pub(super) fn resident_ready(state: &Value) -> bool {
    if state["nativePlaces"] != true && !state["assistToken"].is_u64() { return false; }
    if !state["nativeChrome"].as_array().is_some_and(|rows|rows.iter().all(|row|row["title"].is_string() && row["icon"].is_object())) { return false; }
    if state["strip"].is_null() { return true; }
    state["strip"]["cards"].as_array().is_some_and(|cards|cards.iter().all(|card|
        card["windows"].as_array().is_some_and(|windows|windows.iter().all(|window|window["icon"].is_object()))))
}

fn effect(op: &str, extra: Value) -> Value {
    let mut out = json!({"kind":"overview","op":op});
    if let (Some(out), Some(extra)) = (out.as_object_mut(), extra.as_object()) {
        out.extend(extra.clone());
    }
    out
}

/// The default theme's catalog is native; custom themes keep supplying their own selection.
fn wallpaper(preferences: &Value) -> Value {
    static DEFAULT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let default = DEFAULT.get_or_init(|| {
        let defaults: Value = serde_json::from_str(include_str!("../../../../sdk/settings-defaults.json")).unwrap();
        defaults["wallpaper"].as_str().unwrap_or_default().to_owned()
    });
    let id = preferences["wallpaper"].as_str().unwrap_or(default);
    let catalog = crate::native_style::catalog::wallpapers().as_array().unwrap();
    let matches = |entry: &&Value| entry["id"].as_str() == Some(id);
    let selected = preferences["wallpaperUser"].as_array().and_then(|items| items.iter().find(matches))
        .or_else(||catalog.iter().find(matches))
        .or_else(||catalog.iter().find(|entry|entry["id"].as_str()==Some(default)))
        .or_else(||catalog.first());
    selected.and_then(|entry|entry["thumb"].as_str().filter(|s|!s.is_empty()).or_else(||entry["src"].as_str().filter(|s|!s.is_empty())))
        .map_or(Value::Null, |src|json!(src))
}

impl Overview {
    pub(super) fn with_session(session: crate::winmodel::Session) -> Self {
        let reader = session.desktop_service().borrow().chrome_reader();
        let changes = reader.subscribe();
        Self { session: Some(session.downgrade()), projection: Some((reader,changes)), ..Self::default() }
    }

    /// Theme-specific wallpaper remains a fact; the session owns the geometry and labels.
    fn session_args(&self, input: &Value) -> Option<Value> {
        let session = self.session.as_ref()?.upgrade()?;
        let state = self.projection.as_ref()?.0.read();
        let state = state.as_ref()?;
        let windows = state["nativeChrome"].as_array()?.clone();
        let strip = if let Some(strip) = state["strip"].as_object() {
            let cards = strip.get("cards")?.as_array()?;
            let names = input["names"].as_array();
            let active = state["activeDesktop"].as_i64().unwrap_or_else(||session.reader().read().active_desktop());
            let mut result = Vec::with_capacity(cards.len());
            for (index,card) in cards.iter().enumerate() {
                result.push(json!({"id":card["id"],"x":card["x"],"y":card["y"],"w":card["w"],"h":card["h"],
                    "name":names.and_then(|names|names.get(index)).cloned().unwrap_or_else(||json!({"key":"shell.desktops.name","params":{"n":index+1}})),"active":card["id"].as_i64()==Some(active),"windows":card["windows"]}));
            }
            json!({"canRemove":cards.len()>1,"add":strip.get("add"),"wallpaper":input["wallpaper"],"cards":result})
        } else { Value::Null };
        Some(json!({"windows":windows,"strip":strip,"assistToken":state["assistToken"]}))
    }

    /// Returns None for an unbound compatibility view.
    fn native_action(&mut self, op: &str, id: &Value, over: &Value) -> Option<Value> {
        let mut session = self.session.as_ref()?.upgrade()?;
        let reader = session.reader();
        let state = reader.read();
        let shown = |id: &str| self.args["windows"].as_array().is_some_and(|list|list.iter().any(|w|w["id"]==id))
            && state.window(id).is_some_and(|w|w.desktop()==state.active_desktop() && !w.fullscreen() && !w.pip());
        if op == "close" {
            if !state.overview() { return Some(json!({})); }
            let Some(id) = id.as_str().filter(|id|shown(id)) else { return Some(json!({})); };
            return Some(json!({"effects":[{"kind":"shellCloseWindow","id":id}]}));
        }
        if let Some(token) = self.args["assistToken"].as_u64() {
            if !matches!(op,"pick" | "backdrop") { return None; }
            if !state.overview() || state.overview_owned().is_some() { return Some(json!({})); }
            let id = id.as_str().unwrap_or_default().to_owned();
            drop(state);
            let service = session.desktop_service();
            let reply = service.borrow_mut().assist_action(&mut session,token,op,&id);
            return Some(reply);
        }
        if state.overview_owned().is_none() {
            let open = state.overview();
            drop(state);
            let service = session.desktop_service();
            return if open && service.borrow().assist_active() { Some(json!({})) } else { None };
        }
        let mut close = false;
        let action = match op {
            "pick" => {
                let Some(id) = id.as_str().filter(|id|shown(id)) else { return Some(json!({})); };
                close = true;
                Some(("overviewPick",vec![json!({}),json!(id)]))
            }
            "backdrop" => { close = true; Some(("overviewClose",vec![json!({})])) }
            "card" => {
                let Some(desk) = id.as_i64().filter(|desk|state.desktops().contains(desk)) else { return Some(json!({})); };
                if desk == state.active_desktop() { close = true; Some(("overviewClose",vec![json!({})])) }
                else { Some(("setActiveDesktop",vec![json!({}),json!(desk)])) }
            }
            "remove" => {
                let Some(desk) = id.as_i64().filter(|desk|state.desktops().contains(desk)) else { return Some(json!({})); };
                Some(("closeDesktop",vec![json!({}),json!(desk)]))
            }
            "add" => Some(("createDesktop",vec![json!({})])),
            "drop" => None,
            _ => return None,
        };
        let drop_id = if op == "drop" { id.as_str().filter(|id|shown(id)).map(str::to_owned) } else { None };
        let target = if over == "add" { Some(None) } else { over.as_i64().filter(|desk|state.desktops().contains(desk)).map(Some) };
        drop(state);
        let reply = if let Some((op,args)) = action { session.call(op,&args) }
            else if let (Some(id),Some(target)) = (drop_id,target) {
                session.app_command(crate::winmodel::AppCommand::MoveWindowToDesktop(target),&[&id])
            } else { return Some(json!({})); };
        let Ok(reply) = reply else { return Some(json!({})); };
        let mut effects = Vec::new();
        if reply["state"].is_object() { effects.push(json!({"kind":"windowModel","reply":reply})); }
        if close { effects.push(json!({"kind":"overviewState","state":null})); }
        Some(json!({"effects":effects}))
    }

    fn choose(&mut self, op: &str, extra: Value) -> Value {
        self.native_action(op,&extra["id"],&extra["over"])
            .unwrap_or_else(||json!({"effects":[effect(op,extra)]}))
    }
    fn theme(&self, input: &Value) -> Value {
        self.appearance.as_deref().cloned().unwrap_or_else(|| input["context"]["theme"].clone())
    }
    /// What the pointer is over while a window is dragged: a desktop, or the add button.
    fn over(&self, x: f64, y: f64) -> Option<Over> {
        let strip = &self.args["strip"];
        if hit(&strip["add"], x, y) {
            return Some(Over::Add);
        }
        strip["cards"].as_array()?.iter().find(|c| hit(c, x, y)).and_then(|c| c["id"].as_i64()).map(Over::Desktop)
    }
    /// The window the outline is on: the pointer's, or else the keys'.
    fn lit(&self) -> Option<&str> {
        self.hover.as_deref().or(self.focus.as_deref())
    }
    fn render(&self, theme: &Value) -> Value {
        let (bg, line, accent, text) = (&theme["windowBg"], &theme["separator"], &theme["accent"], &theme["text"]);
        let mut children = vec![
            // under everything: a click on nothing closes the Overview
            json!({"kind":"view","key":"backdrop","events":{"onClick":["backdrop"]},
                "style":{"position":"absolute","left":0,"top":0,"right":0,"bottom":0}}),
        ];
        if let Some(strip) = self.args["strip"].as_object() {
            let can_remove = strip.get("canRemove") == Some(&json!(true));
            for card in strip.get("cards").and_then(Value::as_array).into_iter().flatten() {
                children.push(self.card(card, strip.get("wallpaper"), can_remove, theme));
            }
            if let Some(add) = strip.get("add").filter(|a| a.is_object()) {
                let over = self.drag.as_ref().is_some_and(|d| d.over == Some(Over::Add));
                children.push(json!({"kind":"view","key":"add","events":{"onClick":["add"]},
                    "style":{"position":"absolute","left":add["x"],"top":add["y"],"width":add["w"],"height":add["h"],"borderRadius":8,
                        "alignItems":"center","justifyContent":"center","backgroundColor":if over {accent.clone()} else {json!("rgba(255,255,255,0.14)")},
                        "border":"1px solid rgba(255,255,255,0.25)"},
                    "children":[{"kind":"text","label":"+","style":{"fontSize":22,"color":"#ffffff"}}]}));
            }
        }
        let windows: Vec<&Value> = self.args["windows"].as_array().into_iter().flatten().collect();
        for w in &windows {
            let id = w["id"].as_str().unwrap_or("");
            let on = self.lit() == Some(id);
            let mut row = vec![
                super::icons::from_descriptor(&w["icon"], 16., w["title"].as_str().unwrap_or("")),
                json!({"kind":"text","label":w["title"],"style":{"flex":1,"fontSize":12,"color":if on {text.clone()} else {json!("#ffffff")},
                    "whiteSpace":"nowrap","textOverflow":"ellipsis","textAlign":"start"}})];
            if on {
                row.push(json!({"kind":"view","key":"close","events":{"onClick":["close", id]},
                    "style":{"width":22,"height":22,"borderRadius":4,"alignItems":"center","justifyContent":"center","backgroundColor":"rgba(196,43,28,0.9)"},
                    "children":[{"kind":"text","label":"×","style":{"fontSize":13,"color":"#ffffff","lineHeight":22}}]}));
            }
            children.push(json!({"kind":"view","key":format!("label:{id}"),"events":{"onMouseMove":["hover", id]},
                "style":{"position":"absolute","left":w["x"],"top":w["ly"],"width":w["w"],"height":w["lh"],"flexDirection":"row","alignItems":"center",
                    "gap":8,"paddingHorizontal":6,"borderRadius":6,"backgroundColor":if on {bg.clone()} else {json!("transparent")}},
                "children":row}));
        }
        for w in &windows {
            let id = w["id"].as_str().unwrap_or("");
            children.push(json!({"kind":"view","key":format!("cover:{id}"),"events":{"onMouseDown":["press", id],"onMouseMove":["hover", id]},
                "style":{"position":"absolute","left":w["x"],"top":w["y"],"width":w["w"],"height":w["h"],"borderRadius":if w["maximized"] == true {0} else {8}}}));
        }
        if let Some(w) = windows.iter().find(|w| self.lit() == w["id"].as_str()) {
            children.push(json!({"kind":"view","key":"outline",
                "style":{"position":"absolute","left":w["x"],"top":w["y"],"width":w["w"],"height":w["h"],"borderRadius":if w["maximized"] == true {0} else {8},
                    "border":format!("3px solid {}", accent.as_str().unwrap_or("#3584e4")),"pointerEvents":"none"}}));
        }
        if let Some(d) = &self.drag {
            if let Some(w) = windows.iter().find(|w| w["id"] == d.id.as_str()) {
                children.push(json!({"kind":"view","key":"ghost",
                    "style":{"position":"absolute","left":d.x + 10.,"top":d.y + 10.,"maxWidth":260,"flexDirection":"row","alignItems":"center","gap":8,
                        "paddingHorizontal":10,"height":34,"borderRadius":8,"pointerEvents":"none","backgroundColor":bg,
                        "border":format!("1px solid {}", line.as_str().unwrap_or("transparent")),"boxShadow":"0 10px 28px rgba(0,0,0,0.4)"},
                    "children":[
                        super::icons::from_descriptor(&w["icon"], 18., w["title"].as_str().unwrap_or("")),
                        {"kind":"text","label":w["title"],"style":{"fontSize":12,"color":text,"whiteSpace":"nowrap","textOverflow":"ellipsis"}}]}));
            }
        }
        json!({"kind":"view","key":"overview","events":{"onMouseMove":["hover", Value::Null]},
            "style":{"position":"absolute","left":0,"top":0,"right":0,"bottom":0},"children":children})
    }
    /// A desktop of the strip: a miniature of its windows over the wallpaper, and its name.
    fn card(&self, card: &Value, wallpaper: Option<&Value>, can_remove: bool, theme: &Value) -> Value {
        let (bg, line, accent) = (&theme["windowBg"], &theme["separator"], &theme["accent"]);
        let id = card["id"].as_i64().unwrap_or(0);
        let over = self.drag.as_ref().is_some_and(|d| d.over == Some(Over::Desktop(id)));
        let active = card["active"] == true;
        let border = if over { accent.as_str().unwrap_or("#3584e4") } else if active { "#ffffff" } else { "rgba(255,255,255,0.25)" };
        let mut inner = Vec::new();
        if let Some(src) = wallpaper.filter(|w| w.as_str().is_some_and(|s| !s.is_empty())) {
            inner.push(json!({"kind":"image","key":"wallpaper","src":src,"style":{"position":"absolute","left":0,"top":0,"right":0,"bottom":0,"objectFit":"cover"}}));
        }
        for (i, w) in card["windows"].as_array().into_iter().flatten().enumerate() {
            let (mw, mh) = (w["w"].as_f64().unwrap_or(0.), w["h"].as_f64().unwrap_or(0.));
            let icon = if mw >= 22. && mh >= 22. { vec![super::icons::from_descriptor(&w["icon"], (mh - 6.).min(20.), "")] } else { Vec::new() };
            inner.push(json!({"kind":"view","key":format!("mini:{i}"),
                "style":{"position":"absolute","left":w["x"],"top":w["y"],"width":mw,"height":mh,"borderRadius":3,"alignItems":"center","justifyContent":"center",
                    "backgroundColor":bg,"border":format!("1px solid {}", line.as_str().unwrap_or("transparent"))},"children":icon}));
        }
        let mut children = vec![
            json!({"kind":"view","key":"thumb","style":{"width":card["w"],"height":card["h"],"borderRadius":8,"overflow":"hidden","backgroundColor":bg,
                "border":format!("2px solid {border}")},"children":inner}),
            json!({"kind":"text","key":"name","label":card["name"],"style":{"marginTop":4,"fontSize":12,"fontWeight":if active {600} else {400},"color":"#ffffff","whiteSpace":"nowrap"}}),
        ];
        if can_remove && self.card == Some(id) {
            children.push(json!({"kind":"view","key":"remove","events":{"onClick":["remove", id]},
                "style":{"position":"absolute","top":4,"right":4,"width":20,"height":20,"borderRadius":10,"alignItems":"center","justifyContent":"center","backgroundColor":"rgba(0,0,0,0.65)"},
                "children":[{"kind":"text","label":"×","style":{"fontSize":13,"color":"#ffffff","lineHeight":20}}]}));
        }
        json!({"kind":"view","key":format!("card:{id}"),"events":{"onClick":["card", id],"onMouseMove":["cardHover", id]},
            "style":{"position":"absolute","left":card["x"],"top":card["y"],"width":card["w"],"height":card["h"].as_f64().unwrap_or(0.) + 24.,"alignItems":"center"},"children":children})
    }
}

impl NativeApp for Overview {
    fn key(&mut self, key: &str, _chr: &str, flags: i32) -> Option<Value> {
        // Ctrl, Alt and Super are the shell's shortcuts
        if flags & (2 | 4 | 16) != 0 {
            return None;
        }
        if key == "Escape" {
            return Some(self.choose("backdrop",json!({})));
        }
        let ids: Vec<String> = self.args["windows"].as_array()?.iter().filter_map(|w| w["id"].as_str().map(str::to_owned)).collect();
        if ids.is_empty() {
            return None;
        }
        let at = self.lit().and_then(|id| ids.iter().position(|w| w == id)).unwrap_or(0);
        let go = match key {
            "ArrowRight" | "Tab" => (at + 1) % ids.len(),
            "ArrowLeft" => (at + ids.len() - 1) % ids.len(),
            "Enter" => {
                let id = self.lit()?.to_owned();
                return Some(self.choose("pick",json!({"id":id})));
            }
            _ => return None,
        };
        self.hover = None;
        self.focus = Some(ids[go].clone());
        Some(json!({}))
    }
    fn uses_native_appearance(&self) -> bool {
        true
    }
    fn uses_shell_appearance(&self) -> bool {
        true
    }
    fn invalidated(&self) -> bool {
        self.native_model && self.projection.as_ref().is_some_and(|(_,changes)|changes.pending())
    }
    fn uses_preferences(&self) -> bool { self.session.is_some() }
    fn sync_with_preferences(&mut self, input: &Value, preferences: &Value) -> Value {
        if input["args"]["nativeModel"] == true && input["args"]["nativeWallpaper"] == true {
            let mut input = input.clone();
            input["args"]["wallpaper"] = wallpaper(preferences);
            self.request(&input)
        } else { self.request(input) }
    }
    fn set_native_appearance(&mut self, theme: Rc<Value>) {
        self.appearance = Some(theme);
    }
    fn request(&mut self, input: &Value) -> Value {
        let theme = self.theme(input);
        match input["cmd"].as_str() {
            Some("sync") => {
                if let Some((_,changes)) = &self.projection { changes.take(); }
                if input["args"].is_object() {
                    self.native_model = input["args"]["nativeModel"] == true;
                    self.args = if self.native_model {
                        self.session_args(&input["args"]).unwrap_or(Value::Null)
                    } else { input["args"].clone() };
                }
                let tree = self.render(&theme);
                let locale = json!([input["lang"],input["context"]["localeRevision"]]);
                if tree == self.tree && locale == self.locale {
                    json!({"same":true})
                } else {
                    self.tree = tree.clone();
                    self.locale = locale;
                    json!({"tree":tree})
                }
            }
            Some("hover") => {
                let next = input["key"].as_str().map(str::to_owned);
                self.card = None;
                self.hover = next;
                self.focus = None;
                json!({})
            }
            Some("cardHover") => {
                self.hover = None;
                self.card = input["key"].as_i64();
                json!({})
            }
            Some("press") => {
                if let (Some(id), Some(x), Some(y)) = (input["key"].as_str(), input["x"].as_f64(), input["y"].as_f64()) {
                    self.press = Some((id.to_owned(), x, y));
                }
                json!({"capture":self.press.is_some()})
            }
            Some("pointerMove") => {
                let (Some(x), Some(y)) = (input["x"].as_f64(), input["y"].as_f64()) else { return json!({"capture":true}) };
                if let Some((id, px, py)) = self.press.clone() {
                    if self.drag.is_some() || (x - px).abs() + (y - py).abs() >= DRAG_START {
                        let over = self.over(x, y);
                        self.drag = Some(Drag { id, x, y, over });
                    }
                }
                json!({"capture":true})
            }
            Some("dragEnd") => {
                let press = self.press.take();
                let drag = self.drag.take();
                let reply = match (drag, press) {
                    (Some(d), _) => match d.over {
                        Some(Over::Add) => Some(effect("drop", json!({"id":d.id,"over":"add"}))),
                        Some(Over::Desktop(desk)) => Some(effect("drop", json!({"id":d.id,"over":desk}))),
                        None => Some(effect("drop", json!({"id":d.id,"over":null}))),
                    },
                    (None, Some((id, _, _))) => Some(effect("pick", json!({"id":id}))),
                    _ => None,
                };
                let mut result = reply.map(|item|self.choose(item["op"].as_str().unwrap_or_default(),item.clone())).unwrap_or_else(||json!({}));
                result["capture"] = json!(false);
                result
            }
            Some("card") => self.choose("card",json!({"id":input["key"]})),
            Some("close") => self.choose("close",json!({"id":input["key"]})),
            Some("remove") => self.choose("remove",json!({"id":input["key"]})),
            Some("add") => self.choose("add",json!({})),
            Some("backdrop") => self.choose("backdrop",json!({})),
            _ => json!({}),
        }
    }
}

#[cfg(test)]
#[path = "overview_tests.rs"]
mod tests;
