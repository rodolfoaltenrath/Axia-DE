//! Desktop persistence and theme hand-off belong to the context's window owner.
use crate::winmodel::{AppCommand, Session, WindowState};
use axia_state::{Reader, Store, Subscription};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub struct Service {
    pub(crate) animation: crate::desktop_animation::Animation,
    /// The window nodes whose frame the session paints (window_frame.rs); once the profile is known.
    pub(crate) frames: Option<crate::window_frame::Frames>,
    settings: Option<(String, Reader<Value>, Subscription)>,
    locale: Option<(Reader<crate::locale::State>, Subscription)>,
    windows: Reader<WindowState>,
    changes: Subscription,
    catalog_changes: Subscription,
    started: bool,
    saved_count: Option<usize>,
    rtl: bool,
    surfaces: BTreeMap<i64, usize>,
    /// The Overview as JS was last told, so only a change is said again.
    overview_sent: Option<Value>,
    chrome: Store<Option<Value>>,
    assist: Option<Assist>,
    assist_generation: u64,
    assist_dirty: bool,
    theme_facts: Option<(Value, crate::winmodel::Facts)>,
    geometry_facts: Store<Option<Value>>,
    theme_dirty: bool,
    pending_resize: Option<(String,Value)>,
    atomic_resize: bool,
    native_preview: bool,
    pending_move: Option<(String,bool,Value)>,
}

struct Assist {
    token: u64,
    id: String,
    zone: String,
    display: Value,
    layout: Vec<Value>,
    facts_value: Value,
    facts: crate::winmodel::Facts,
    sent: Value,
}

fn surface(value: &Value) -> Option<i64> {
    value
        .as_f64()
        .filter(|n| n.is_finite() && n.fract() == 0. && *n > 0. && *n <= i32::MAX as f64)
        .map(|n| n as i64)
}

impl Service {
    pub fn new(windows: Reader<WindowState>, catalog: Reader<Value>) -> Self {
        Self {
            animation: crate::desktop_animation::Animation::new(windows.clone()),
            frames: None,
            changes: windows.subscribe(),
            catalog_changes: catalog.subscribe(),
            settings: None,
            locale: None,
            windows,
            started: false,
            saved_count: None,
            rtl: false,
            surfaces: BTreeMap::new(),
            overview_sent: None,
            chrome: Store::default(),
            assist: None,
            assist_generation: 0,
            assist_dirty: false,
            theme_facts: None,
            geometry_facts: Store::default(),
            theme_dirty: false,
            pending_resize: None,
            atomic_resize: false,
            native_preview: false,
            pending_move: None,
        }
    }
    pub(crate) fn bind_settings(&mut self, home: &str) {
        let home = crate::settings::profile(home);
        if self.settings.as_ref().is_some_and(|(current, _, _)| current == &home) { return; }
        let reader = crate::settings::with(&home, |s| s.reader());
        let changes = reader.subscribe();
        let locale = crate::locale::reader(&home, &crate::native_view::resource_roots().0);
        let locale_changes = locale.subscribe();
        self.locale = Some((locale, locale_changes));
        self.frames = Some(crate::window_frame::Frames::new(self.windows.clone(), &home, self.chrome.reader(),self.geometry_facts.reader()));
        self.settings = Some((home, reader, changes));
    }
    /// What the Overview shows now (overview_model.rs): the windows, the apps (`metadata`: the shell's
    /// registry and catalog), the displays, the profile's Dock preferences and the reading direction.
    pub(crate) fn overview(&self, metadata: &Value, app: Option<&str>) -> Value {
        let mut prefs = self.settings.as_ref().map_or_else(|| crate::dock_layout::preferences(&Value::Null), |(_, reader, _)| crate::dock_layout::preferences(&reader.read()));
        prefs["menuBarAllDisplays"] = self.settings.as_ref().map_or(Value::Null, |(_, reader, _)| reader.read()["menuBarAllDisplays"].clone());
        let displays = crate::native_view::services::displays::reader().read().clone();
        let list = |key: &str| metadata[key].as_array().cloned().unwrap_or_default();
        let (registry, catalog) = (list("registry"), list("catalog"));
        let inputs = crate::overview_model::Inputs { registry: &registry, catalog: &catalog, displays: &displays, prefs: &prefs, rtl: self.rtl };
        crate::overview_model::compute(&self.windows.read(), &inputs, app)
    }
    /// What the Overview shows while it is the session's own (null when it isn't); `sent` remembers it.
    pub(crate) fn overview_now(&mut self, session: &mut Session, metadata: &Value) -> Value {
        let owned = self.windows.read().overview_owned().map(|app| app.map(str::to_owned));
        let mut state = match owned {
            Some(app) => self.overview(metadata, app.as_deref()),
            None => Value::Null,
        };
        if state.is_object() {
            let native = self.theme_facts.is_some();
            crate::overview_model::add_native_chrome(&mut state,&self.windows.read(),self.theme_facts.as_ref().map(|(_,facts)|facts),metadata);
            if let Some((_, facts)) = &self.theme_facts {
                session.set_overview_places(facts,&state);
            }
            state["nativePlaces"] = json!(native);
            state["nativePlaceholderResident"] = json!(self.frames.is_some());
        }
        self.overview_sent = Some(state.clone());
        self.publish_chrome();
        state
    }
    /// The Overview changed since JS was told (the windows moved, a desktop came or went): the effect
    /// that tells it, `{"kind":"overviewState","state":…}` (state null once it is closed).
    pub(crate) fn overview_effects(&mut self, session: &mut Session, metadata: &Value) -> Vec<Value> {
        self.theme_dirty = false;
        let before = self.overview_sent.clone();
        let state = self.overview_now(session,metadata);
        if before.as_ref().map_or(state.is_null(), |old| *old == state) {
            return Vec::new();
        }
        vec![json!({"kind":"overviewState","state":state})]
    }
    pub(crate) fn open_assist(&mut self, session: &mut Session, input: &Value) -> Value {
        if self.windows.read().overview_owned().is_some() { return json!({"state":null}); }
        let facts_value = input["facts"].clone();
        let facts = crate::winmodel::Facts::from_value(&facts_value);
        let id = input["id"].as_str().unwrap_or_default().to_owned();
        let zone = input["zone"].as_str().unwrap_or_default().to_owned();
        let display = input["display"].clone();
        let layout = input["layout"].as_array().cloned().unwrap_or_default();
        let mut state = crate::overview_model::compute_assist(&self.windows.read(),&facts,&id,&zone,&display,&layout);
        if state.is_null() { return json!({"state":null}); }
        crate::overview_model::add_native_chrome(&mut state,&self.windows.read(),None,&session.catalog_store().read());
        state["nativePlaceholderResident"] = json!(self.frames.is_some());
        session.set_overview_places(&facts,&state);
        let Ok(window_reply) = session.call("setOverview",&[json!({}),json!(true)]) else {
            session.clear_assist_places();
            return json!({"state":null});
        };
        self.assist_generation = (self.assist_generation % 9_007_199_254_740_991) + 1;
        let token = self.assist_generation;
        self.assist = Some(Assist { token,id,zone,display,layout,facts_value,facts,sent:state.clone() });
        self.publish_chrome();
        self.assist_dirty = false;
        json!({"state":state,"token":token,"windowReply":window_reply})
    }
    pub(crate) fn close_assist(&mut self, session: &mut Session, token: u64) -> Option<Value> {
        if !self.assist.as_ref().is_some_and(|assist|assist.token == token) { return None; }
        self.assist = None;
        self.assist_dirty = false;
        // A normal Overview can have taken ownership before the assist's close arrives.
        if self.windows.read().overview_owned().is_some() { self.publish_chrome(); return Some(Value::Null); }
        // overviewClose clears the transforms and flag in the same model revision.
        let reply = session.call("overviewClose",&[json!({})]).unwrap_or(Value::Null);
        self.publish_chrome();
        Some(reply)
    }
    pub(crate) fn assist_active(&self) -> bool { self.assist.is_some() }
    pub(crate) fn assist_token(&self) -> Option<u64> { self.assist.as_ref().map(|assist|assist.token) }
    /// The latest view projection, owned by the session rather than the JS mirror.
    pub(crate) fn overview_chrome(&self) -> Option<Value> {
        let state = self.windows.read();
        if !state.overview() { return None; }
        let mut projection = if state.overview_owned().is_some() { self.overview_sent.clone().filter(Value::is_object)? }
            else { let assist = self.assist.as_ref()?; let mut projection = assist.sent.clone();
                projection["assistToken"] = json!(assist.token); projection };
        projection["activeDesktop"] = json!(state.active_desktop());
        Some(projection)
    }
    fn publish_chrome(&self) { self.chrome.set(self.overview_chrome()); }
    pub(crate) fn chrome_reader(&self) -> Reader<Option<Value>> { self.chrome.reader() }
    /// Handles a view action against the active generation, keeping the sequence in Rust.
    pub(crate) fn assist_action(&mut self, session: &mut Session, token: u64, op: &str, id: &str) -> Value {
        let Some(assist) = self.assist.as_ref().filter(|assist|assist.token == token) else { return json!({}); };
        let mut effects = Vec::new();
        if op == "pick" {
            let args = [assist.facts_value.clone(),json!(id),json!(assist.id),json!(assist.zone),
                assist.sent["target"].clone(),assist.display.clone(),json!(assist.layout)];
            let Ok(reply) = session.call("snapAssistPick",&args) else { return json!({}); };
            if reply["result"] != true { return json!({}); }
            if reply["state"].is_object() { effects.push(json!({"kind":"windowModel","reply":reply})); }
            let assist = self.assist.as_mut().unwrap();
            let mut next = crate::overview_model::compute_assist(&self.windows.read(),&assist.facts,&assist.id,&assist.zone,&assist.display,&assist.layout);
            if !next.is_null() {
                crate::overview_model::add_native_chrome(&mut next,&self.windows.read(),None,&session.catalog_store().read());
                next["nativePlaceholderResident"] = json!(self.frames.is_some());
                session.set_overview_places(&assist.facts,&next);
                assist.sent = next.clone();
                self.assist_generation = (self.assist_generation % 9_007_199_254_740_991) + 1;
                assist.token = self.assist_generation;
                effects.push(json!({"kind":"snapAssistState","token":token,"nextToken":assist.token,"state":next}));
                self.publish_chrome();
                return json!({"effects":effects});
            }
        } else if op != "backdrop" { return json!({}); }
        if let Some(reply) = self.close_assist(session,token) {
            if reply["state"].is_object() { effects.push(json!({"kind":"windowModel","reply":reply})); }
        }
        effects.push(json!({"kind":"snapAssistState","token":token,"state":null,"nativeClosed":true}));
        json!({"effects":effects})
    }
    pub(crate) fn assist_facts(&mut self, facts: &Value) {
        if let Some(assist) = self.assist.as_mut() {
            if assist.facts_value != *facts {
                assist.facts_value = facts.clone();
                assist.facts = crate::winmodel::Facts::from_value(facts);
                self.assist_dirty = true;
            }
        }
    }
    pub(crate) fn theme_facts(&mut self, facts: &Value, enabled: bool) {
        let geometry_valid=facts["displays"].as_array().is_some_and(|displays|!displays.is_empty() && displays.len()<=16
            && displays.iter().all(|d|crate::winmodel::Rect::from_value(d).is_some() && crate::winmodel::Rect::from_value(&d["work"]).is_some()));
        self.geometry_facts.set(geometry_valid.then(||json!({"displays":facts["displays"]})));
        let valid = enabled && facts["displays"].as_array().is_some_and(|v| !v.is_empty() && v.len() <= 16)
            && facts["apps"].as_object().is_some_and(|v| v.len() <= 4096);
        let changed = if valid { self.theme_facts.as_ref().is_none_or(|(old,_)| old != facts) }
            else { self.theme_facts.is_some() };
        if changed {
            self.theme_facts = valid.then(||(facts.clone(),crate::winmodel::Facts::from_value(facts)));
            self.theme_dirty = true;
        }
        self.assist_facts(facts);
    }
    pub(crate) fn has_frame_geometry(&self) -> bool { self.frames.is_some() && self.geometry_facts.read().is_some() }
    /// The theme's work areas are safe to reuse only while their display topology
    /// still matches the compositor's physical source.
    pub(crate) fn current_display_facts(&self) -> Option<Value> {
        let cached=self.geometry_facts.read();
        let facts=cached.as_ref()?;
        let displays=facts["displays"].as_array()?;
        let source=crate::native_view::services::displays::reader();
        let physical=source.read();
        if physical.is_empty() || physical.len()!=displays.len() { return None; }
        for (a,b) in displays.iter().zip(physical.iter()) {
            if a["id"]!=b["id"] || (a["main"]==true)!=(b["main"]==true) ||
                ["x","y","w","h"].into_iter().any(|key|a[key].as_f64()!=b[key].as_f64()) { return None; }
        }
        Some(facts.clone())
    }
    pub(crate) fn resize_plan(&self, id:&str) -> Option<Value> {
        let (source,facts)=self.theme_facts.as_ref()?;
        if source["displays"].as_array()?.len()!=facts.grab_areas().len() { return None; }
        let revision=source["resizeRevision"].as_u64()?;
        let mut plan=self.frames.as_ref()?.resize_plan(id,facts)?;
        plan["factsRevision"]=json!(revision);
        Some(plan)
    }
    pub(crate) fn move_plan(&self, id:&str, allow_snap:bool) -> Option<Value> {
        let (source,facts)=self.theme_facts.as_ref()?;
        if source["displays"].as_array()?.len()!=facts.grab_areas().len() {return None;}
        let mut plan=self.frames.as_ref()?.move_plan(id,facts,allow_snap)?;
        plan["factsRevision"]=source["resizeRevision"].as_u64()?.into();
        Some(plan)
    }
    /// Validate the compatibility mirror without sending the full plan to it.
    pub(crate) fn checked_move(&self, id:&str, allow_snap:bool, stamp:&Value) -> Option<Value> {
        let plan=self.move_plan(id,allow_snap)?;
        for key in ["node","revision","factsRevision"] {
            if stamp[key].as_u64().is_none() || stamp[key].as_u64()!=plan[key].as_u64() {return None;}
        }
        if stamp["inset"].as_i64().is_none() || stamp["inset"].as_i64()!=plan["opts"]["inset"].as_i64()
            || stamp["maximized"].as_bool().is_none() || stamp["maximized"].as_bool()!=plan["maximized"].as_bool() {return None;}
        for key in ["x","y","w","h"] {
            if stamp["raw"][key].as_f64().is_none() || stamp["raw"][key].as_f64()!=plan["raw"][key].as_f64() {return None;}
        }
        Some(plan)
    }
    pub(crate) fn prepare_move(&mut self, id:&str, allow_snap:bool) -> Option<Value> {
        let plan=self.move_plan(id,allow_snap);
        self.pending_move=plan.as_ref().map(|plan|(id.to_owned(),allow_snap,plan.clone()));
        plan
    }
    pub(crate) fn take_move(&mut self, id:&str) -> Option<Value> {
        let (planned_id,allow_snap,plan)=self.pending_move.take()?;
        (planned_id==id && self.move_plan(id,allow_snap).as_ref()==Some(&plan)).then_some(plan)
    }
    pub(crate) fn discard_move(&mut self) { self.pending_move=None; }
    pub(crate) fn prepare_resize(&mut self, id:&str) -> Option<Value> {
        let plan=self.resize_plan(id);
        self.pending_resize=plan.as_ref().map(|plan|(id.to_owned(),plan.clone()));
        plan
    }
    pub(crate) fn take_resize(&mut self, id:&str) -> Option<Value> {
        let (planned_id,plan)=self.pending_resize.take()?;
        (planned_id==id && self.resize_plan(id).as_ref()==Some(&plan)).then_some(plan)
    }
    pub(crate) fn set_atomic_resize(&mut self, enabled:bool) { self.atomic_resize=enabled; }
    pub(crate) fn set_native_preview(&mut self, enabled:bool) {
        self.native_preview=enabled;
        if !enabled {crate::runtime::window_grab::clear_native_preview();}
    }
    pub(crate) fn preview_home(&self, id:&str, node:i32) -> Option<&str> {
        if !self.native_preview || !self.frames.as_ref()?.owns_geometry(id,node) {return None;}
        self.settings.as_ref().map(|(home,_,_)|home.as_str())
    }
    pub(crate) fn atomic_resize(&self) -> bool { self.atomic_resize }
    /// Consume and revalidate a press after focus has reached the compatibility mirror.
    pub(crate) fn take_checked_resize(&mut self, id:&str, stamp:&Value) -> Option<Value> {
        let plan=self.take_resize(id)?;
        if !self.atomic_resize {return None;}
        for key in ["node","factsRevision","active"] {
            if stamp[key].as_u64().is_none() || stamp[key].as_u64()!=plan[key].as_u64() {return None;}
        }
        if stamp["inset"].as_i64().is_none() || stamp["inset"].as_i64()!=plan["opts"]["inset"].as_i64()
            || stamp["overview"].as_bool().is_none() || stamp["overview"].as_bool()!=plan["overview"].as_bool()
            || !stamp["windows"].is_array() || stamp["windows"]!=plan["windows"] {return None;}
        for key in ["x","y","w","h"] {
            if stamp["frame"][key].as_f64().is_none() || stamp["frame"][key].as_f64()!=plan["frame"][key].as_f64() {return None;}
        }
        let bindings=stamp["bindings"].as_array()?;
        for link in plan["opts"]["links"].as_array().into_iter().flatten() {
            let binding=bindings.iter().find(|binding|binding["id"]==link["id"])?;
            if binding["node"].as_u64().is_none() || binding["node"].as_u64()!=link["node"].as_u64()
                || binding["inset"].as_i64().is_none() || binding["inset"].as_i64()!=link["inset"].as_i64() {return None;}
        }
        Some(plan)
    }
    pub(crate) fn resize_facts(&self) -> Option<Value> { self.theme_facts.as_ref().map(|(facts,_)|facts.clone()) }
    pub(crate) fn assist_effects(&mut self, session: &mut Session, metadata: &Value) -> Vec<Value> {
        self.assist_dirty = false;
        let Some(assist) = self.assist.as_mut() else { return Vec::new() };
        let (normal_open, overview_open) = {
            let windows = self.windows.read();
            (windows.overview_owned().is_some(),windows.overview())
        };
        let closed = !overview_open;
        let mut state = if normal_open || closed { Value::Null } else {
            crate::overview_model::compute_assist(&self.windows.read(),&assist.facts,&assist.id,&assist.zone,&assist.display,&assist.layout)
        };
        if !state.is_null() {
            crate::overview_model::add_native_chrome(&mut state,&self.windows.read(),None,metadata);
            state["nativePlaceholderResident"] = json!(self.frames.is_some());
        }
        if state == assist.sent { return Vec::new(); }
        let token = assist.token;
        assist.sent = state.clone();
        if !state.is_null() { session.set_overview_places(&assist.facts,&state); }
        if !state.is_null() { self.publish_chrome(); return vec![json!({"kind":"snapAssistState","token":token,"state":state})]; }
        self.assist = None;
        if normal_open {
            let normal = self.overview_now(session,metadata);
            return vec![json!({"kind":"snapAssistState","token":token,"state":null,"nativeClosed":true}),
                json!({"kind":"overviewState","state":normal})];
        }
        let reply = session.call("overviewClose",&[json!({})]).unwrap_or(Value::Null);
        self.publish_chrome();
        vec![json!({"kind":"snapAssistState","token":token,"state":null,"nativeClosed":true,"windowReply":reply})]
    }
    fn persist(&self, key: &str, value: &Value) -> Vec<Value> {
        if let Some((home, _, _)) = &self.settings {
            crate::settings::with(home, |s| {
                if s.set(key, value) { vec![json!({"kind":"settingsState","reply":s.snapshot()})] }
                else { Vec::new() }
            })
        } else { vec![json!({"kind":"settings","patch":{key:value}})] }
    }
    pub fn invalidated(&self) -> bool {
        self.theme_dirty || self.assist_dirty || self.changes.pending() || self.catalog_changes.pending() || self.frames.as_ref().is_some_and(|frames| frames.pending()) || self.settings.as_ref().is_some_and(|(_, _, changes)| changes.pending())
            || self.locale.as_ref().is_some_and(|(_, changes)| changes.pending())
    }
    fn index(&self, id: Option<i64>) -> usize {
        let state = self.windows.read();
        state
            .desktops()
            .iter()
            .position(|d| *d == id.unwrap_or(state.active_desktop()))
            .unwrap_or(0)
    }
    pub fn effects(&mut self) -> Vec<Value> {
        self.catalog_changes.take();
        if self.changes.take().is_some() {
            if let Some(frames) = &mut self.frames { frames.touch(); }
        }
        if let Some((reader, changes)) = &self.locale { changes.take(); self.rtl = reader.read().dir == "rtl"; }
        if let Some((_, reader, changes)) = &self.settings {
            changes.take();
            self.animation.configure(reader.read()["reduceMotion"]==true, self.rtl);
        }
        self.animation.sync(crate::native_view::now_ms());
        if let Some(frames) = &mut self.frames { frames.paint(); }
        crate::runtime::window_grab::refresh_native_preview();
        if !self.started {
            return Vec::new();
        }
        let count = self.windows.read().desktops().len();
        if self.saved_count == Some(count) {
            return Vec::new();
        }
        self.saved_count = Some(count);
        self.persist("desktopCount", &json!(count))
    }
    fn at(&self, session: &mut Session, index: usize) -> Value {
        if let Some(id) = self.windows.read().desktops().get(index) {
            return json!({"result":id});
        }
        let mut reply = session
            .app_command(AppCommand::PrepareDesktops(index, None), &[])
            .unwrap_or_else(|e| json!({"error":e}));
        reply["result"] = json!(self.windows.read().desktops().get(index).copied());
        reply
    }
    pub(crate) fn arrow(&self, session: &mut Session, left: bool) -> Value {
        let rtl = self.locale.as_ref().is_some_and(|(reader, _)| reader.read().dir=="rtl");
        let step = if left != rtl { -1 } else { 1 };
        session.app_command(AppCommand::StepDesktop(step), &[]).unwrap_or_else(|error|json!({"error":error}))
    }
    pub(crate) fn swipe(&self, session: &mut Session, left: bool) -> Value {
        let rtl = self.locale.as_ref().is_some_and(|(reader, _)| reader.read().dir=="rtl");
        session.app_command(AppCommand::SwipeDesktop { left,rtl }, &[]).unwrap_or_else(|error|json!({"error":error}))
    }
    pub fn command(&mut self, session: &mut Session, input: &Value) -> Value {
        let mut reply = match input["action"].as_str() {
            Some(action @ ("move" | "moveNew")) => {
                let Some(id) = input["id"].as_str().filter(|id| !id.is_empty()) else {
                    return json!({"error":"app.invalidRequest"});
                };
                let target = if action == "move" {
                    let Some(target) = input["desktop"].as_i64() else { return json!({"error":"app.invalidRequest"}); };
                    Some(target)
                } else { None };
                session.app_command(AppCommand::MoveWindowToDesktop(target), &[id])
                    .unwrap_or_else(|error| json!({"error":error}))
            }
            Some("arrowsEnabled") => {
                let enabled = self.settings.as_ref().map_or(true, |(_, reader, _)| reader.read()["desktopArrows"] != false);
                json!({"result":enabled})
            }
            Some(action @ ("arrow" | "swipe")) => {
                let Some(direction @ ("left" | "right")) = input["direction"].as_str() else {
                    return json!({"error":"app.invalidRequest"});
                };
                if action=="arrow" { self.arrow(session,direction=="left") }
                else { self.swipe(session,direction=="left") }
            }
            Some("start") if !self.started => {
                let reader = self.settings.as_ref().map(|(_, reader, _)| reader.clone());
                let borrowed = reader.as_ref().map(Reader::read);
                let settings = borrowed.as_deref().unwrap_or(&input["settings"]);
                let count =
                    crate::winmodel::desktops::clean_count(&settings["desktopCount"]) as usize;
                let was = &settings["themeDesktops"];
                let active = (crate::winmodel::desktops::clean_index(&was["active"]) as usize)
                    .min(count - 1);
                if let Some(surfaces) = was["surfaces"].as_object() {
                    for (sid, index) in surfaces {
                        let Some(sid) = sid
                            .parse::<i64>()
                            .ok()
                            .filter(|s| *s > 0 && *s <= i32::MAX as i64)
                        else {
                            continue;
                        };
                        let Some(index) = index.as_f64().filter(|i| {
                            i.fract() == 0.
                                && (0. ..crate::winmodel::desktops::MAX_DESKTOPS as f64).contains(i)
                        }) else {
                            continue;
                        };
                        self.surfaces.insert(sid, index as usize);
                    }
                }
                self.started = true;
                // Start does not rewrite an absent/invalid count until the desktop list changes.
                self.saved_count = Some(count);
                let mut reply = session
                    .app_command(AppCommand::InitializeDesktops(count, active), &[])
                    .unwrap_or_else(|e| json!({"error":e}));
                self.animation.initialize();
                let consume_handoff = !was.is_null();
                drop(borrowed);
                if consume_handoff { reply["effects"] = json!(self.persist("themeDesktops", &Value::Null)); }
                reply
            }
            Some("start") => json!({"result":null}),
            Some("at") => self.at(
                session,
                crate::winmodel::desktops::clean_index(&input["index"]) as usize,
            ),
            Some("active") => json!({"result":self.index(None)}),
            Some("index") => {
                json!({"result":input["id"].as_i64().map(|id|self.index(Some(id))).unwrap_or(0)})
            }
            Some("surface") => {
                match surface(&input["surface"]).and_then(|id| self.surfaces.get(&id).copied()) {
                    Some(index) => self.at(session, index),
                    None => json!({"result":null}),
                }
            }
            Some("theme") => {
                let state = self.windows.read();
                let mut surfaces = BTreeMap::new();
                for w in state.windows() {
                    if let Some(sid) = surface(&w.args()["surface"]) {
                        let index = state
                            .desktops()
                            .iter()
                            .position(|d| *d == w.desktop())
                            .unwrap_or(0);
                        surfaces.insert(sid.to_string(), index);
                    }
                }
                let value = json!({"active":self.index(None),"surfaces":surfaces});
                drop(state);
                let effects = if self.settings.is_some() { self.persist("themeDesktops", &value) } else { Vec::new() };
                json!({"result":value,"effects":effects})
            }
            _ => return json!({"error":"app.invalidRequest"}),
        };
        let effects = self.effects();
        if !effects.is_empty() {
            if !reply["effects"].is_array() {
                reply["effects"] = json!([]);
            }
            reply["effects"].as_array_mut().unwrap().extend(effects);
        }
        reply
    }
}

#[cfg(test)]
#[path = "desktop_session_tests.rs"]
mod tests;
