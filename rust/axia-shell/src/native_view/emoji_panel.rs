//! The emoji picker (❖. or Ctrl+❖Space): a small panel where the text cursor is, with a search field, the
//! groups, the recents, the skin tone and the grid. A scene view of the session (see `shell_scene.rs`) like
//! the bar panels: it fills the display, so a click outside closes it, and it takes the keyboard while it
//! is open. What the emoji are, how they are searched and named is the Characters app's (`characters::App`:
//! one source of data for the picker and the window); this draws the compact picker over that state.
//! What only JS can do (typing the choice where the focus was before) comes back as an effect:
//! `{"kind":"emojiPanel","action":"pick"|"more"|"state"}`.
use super::NativeApp;
use crate::characters::{bare, App};
use serde_json::{json, Value};
use std::{cell::Cell, rc::Rc};

const COLS: usize = 9;
const CELL: f64 = 36.;
const WIDTH: f64 = COLS as f64 * CELL + 24.;
const HEIGHT: f64 = 404.;
const MARGIN: f64 = 8.;
const GROUPS: [(&str, &str); 10] = [
    ("recent", "🕘"),
    ("smileys", "😀"),
    ("people", "👋"),
    ("animals", "🐻"),
    ("food", "🍔"),
    ("travel", "🚗"),
    ("activities", "⚽"),
    ("objects", "💡"),
    ("symbols", "❤️"),
    ("flags", "🏁"),
];

/// What the picker asks of the session: effects for JS, and the settings it keeps (recents and tone).
pub(super) trait Backend {
    fn effect(&self, effect: Value);
    fn set_settings(&self, patch: Value);
}

/// The session's own: effects go to JS, settings to the settings store.
pub(super) struct Live {
    owner: crate::winmodel::WeakSession,
    home: String,
}
impl Live {
    pub(super) fn new(owner: crate::winmodel::WeakSession, home: &str) -> Self {
        Self { owner, home: home.to_owned() }
    }
}
impl Backend for Live {
    fn effect(&self, effect: Value) {
        if let Some(owner) = self.owner.upgrade() {
            owner.queue_service_effects(vec![effect]);
        }
    }
    fn set_settings(&self, patch: Value) {
        let Some(fields) = patch.as_object() else { return };
        let fields: Vec<(&str, &Value)> = fields.iter().map(|(key, value)| (key.as_str(), value)).collect();
        crate::settings::with(&self.home, |s| s.set_many(&fields));
    }
}

pub(super) struct View {
    backend: Box<dyn Backend>,
    app: App,
    /// The display's size, and where the text cursor is in it: `[x, y, height]`.
    area: (f64, f64),
    caret: Option<[f64; 3]>,
    open: Rc<Cell<bool>>,
    appearance: Option<Rc<Value>>,
    /// The cell the keys are on, and the one under the pointer (only the label follows that).
    sel: usize,
    hover: Option<usize>,
    /// What the settings said last: a change from outside replaces what the picker holds.
    seen_recent: Value,
    seen_tone: Value,
    started: bool,
    tree: Value,
}

impl View {
    pub(super) fn new(backend: Box<dyn Backend>, area: (f64, f64), caret: Option<[f64; 3]>, open: Rc<Cell<bool>>) -> Self {
        Self {
            backend, app: App::default(), area, caret, open, appearance: None, sel: 0, hover: None,
            seen_recent: Value::Null, seen_tone: Value::Null, started: false, tree: Value::Null,
        }
    }
    fn theme(&self, input: &Value) -> Value {
        self.appearance.as_deref().cloned().unwrap_or_else(|| input["context"]["theme"].clone())
    }
    /// The recents and the tone the settings hold; the first time also picks the group to open on.
    fn preferences(&mut self, prefs: &Value) {
        if prefs["emojiRecent"] != self.seen_recent {
            self.seen_recent = prefs["emojiRecent"].clone();
            self.app.recent = prefs["emojiRecent"].as_array().into_iter().flatten().filter_map(Value::as_str).take(32).map(str::to_owned).collect();
        }
        if prefs["emojiTone"] != self.seen_tone {
            self.seen_tone = prefs["emojiTone"].clone();
            self.app.tone = prefs["emojiTone"].as_u64().unwrap_or(0).min(5) as u8;
        }
        if !self.started {
            self.started = true;
            self.app.group = if self.app.recent.is_empty() { "smileys" } else { "recent" }.into();
        }
    }
    fn searching(&self) -> bool {
        !self.app.query.trim().is_empty()
    }
    /// Where the panel sits: at the cursor when there is one (below it, or above when it would not fit),
    /// else in the middle of the display.
    fn place(&self) -> (f64, f64) {
        let (w, h) = self.area;
        match self.caret {
            Some([x, y, ch]) => {
                let left = (x - 20.).clamp(MARGIN, (w - WIDTH - MARGIN).max(MARGIN));
                let top = if y + ch + HEIGHT + MARGIN < h { y + ch + 6. } else { (y - HEIGHT - 6.).max(MARGIN) };
                (left, top)
            }
            None => ((w / 2. - WIDTH / 2.).clamp(MARGIN, (w - WIDTH - MARGIN).max(MARGIN)), (h / 2. - HEIGHT / 2.).max(40.)),
        }
    }
    fn dark(theme: &Value) -> bool {
        theme["mode"] == "dark"
    }
    fn render(&mut self, theme: &Value) -> Value {
        let (bg, line, accent, dim) = (&theme["windowBg"], &theme["separator"], &theme["accent"], &theme["textDim"]);
        let list = self.app.list();
        self.sel = self.sel.min(list.len().saturating_sub(1));
        let searching = self.searching();
        let (left, top) = self.place();
        let mut children = vec![json!({"kind":"view","key":"search","style":{"height":30,"flexDirection":"row"},"children":[
            {"kind":"input","key":"query","value":self.app.query,"placeholder":{"key":"emoji.search"},"autoFocus":true,
             "change":["query",""],"submit":["submit"],"cancel":["cancel"],
             "keys":["ArrowRight","ArrowLeft","ArrowDown","ArrowUp","Tab"],"onKey":["key"],"style":{"flex":1}}]})];
        if !searching {
            let on_bg = if Self::dark(theme) { "rgba(255,255,255,0.12)" } else { "rgba(0,0,0,0.08)" };
            let tabs: Vec<Value> = GROUPS.iter().map(|(id, icon)| {
                json!({"kind":"view","key":format!("group:{id}"),"events":{"onClick":["group", id]},
                    "style":{"width":30,"height":28,"borderRadius":6,"alignItems":"center","justifyContent":"center",
                        "backgroundColor":if self.app.group == *id {on_bg} else {"transparent"}},
                    "children":[{"kind":"text","label":icon,"style":{"fontSize":15}}]})
            }).collect();
            children.push(json!({"kind":"view","key":"groups","style":{"flexDirection":"row","justifyContent":"space-between","direction":"ltr"},"children":tabs}));
        }
        let heading = if searching {
            json!({"key":"emoji.results","params":{"count":list.len()}})
        } else {
            json!({"key":format!("emoji.group.{}", self.app.group)})
        };
        children.push(json!({"kind":"text","key":"heading","label":heading,
            "style":{"fontSize":11,"fontWeight":600,"color":dim,"marginTop":2,"paddingHorizontal":2}}));
        let shown = self.hover.and_then(|i| list.get(i)).or_else(|| list.get(self.sel)).cloned();
        if list.is_empty() {
            let none = if self.app.group == "recent" && !searching { "emoji.noRecent" } else { "emoji.none" };
            children.push(json!({"kind":"view","key":"empty","style":{"flex":1,"direction":"ltr"},"children":[
                {"kind":"text","label":{"key":none},"style":{"margin":16,"fontSize":12,"color":dim,"textAlign":"center"}}]}));
        } else {
            let accent_fill = format!("{}55", accent.as_str().unwrap_or("#0a84ff"));
            let rows: Vec<Value> = list.chunks(COLS).enumerate().map(|(r, row)| {
                let cells: Vec<Value> = row.iter().enumerate().map(|(c, ch)| {
                    let i = r * COLS + c;
                    json!({"kind":"view","key":format!("cell:{i}"),"events":{"onClick":["pick", ch],"onMouseEnter":["hover", i]},
                        "style":{"width":CELL,"height":CELL,"borderRadius":8,"alignItems":"center","justifyContent":"center",
                            "backgroundColor":if i == self.sel {json!(accent_fill)} else {json!("transparent")}},
                        "children":[{"kind":"text","label":ch,"style":{"fontSize":(CELL * 0.62).round(),"lineHeight":CELL}}]})
                }).collect();
                json!({"kind":"view","key":format!("row:{r}"),"style":{"flexDirection":"row"},"children":cells})
            }).collect();
            // a new list starts at the top: a new key is a new scroll
            children.push(json!({"kind":"view","key":"list","style":{"flex":1,"direction":"ltr"},"children":[
                {"kind":"scroll","key":format!("grid:{}:{}", self.app.group, self.app.query),"style":{"flex":1},
                 "children":[{"kind":"view","key":"cells","style":{"gap":0},"children":rows}]}]}));
        }
        children.push(json!({"kind":"view","key":"rule","style":{"height":1,"backgroundColor":line}}));
        let name = shown.as_deref().map(|ch| self.app.name(ch)).unwrap_or_default();
        let swatches: Vec<Value> = (0..=5u8).map(|n| {
            let face = if n == 0 { "✋".to_owned() } else { format!("✋{}", char::from_u32(0x1f3fa + n as u32).unwrap_or(' ')) };
            json!({"kind":"view","key":format!("tone:{n}"),"events":{"onClick":["tone", n.to_string()]},
                "style":{"width":20,"height":20,"borderRadius":10,"alignItems":"center","justifyContent":"center",
                    "border":format!("2px solid {}", if self.app.tone == n { accent.as_str().unwrap_or("#0a84ff") } else { "transparent" })},
                "children":[{"kind":"text","label":face,"style":{"fontSize":12}}]})
        }).collect();
        children.push(json!({"kind":"view","key":"footer","style":{"height":30,"flexDirection":"row","alignItems":"center","gap":8},"children":[
            {"kind":"text","key":"shown","label":shown.unwrap_or_default(),"style":{"fontSize":20,"width":24,"textAlign":"center"}},
            {"kind":"view","key":"name","style":{"flex":1,"minWidth":0,"overflow":"hidden"},"children":[
                {"kind":"text","label":name,"style":{"fontSize":12,"color":dim,"whiteSpace":"nowrap"}}]},
            {"kind":"view","key":"tones","style":{"flexDirection":"row","gap":2},"children":swatches},
            {"kind":"view","key":"more","events":{"onClick":["more"]},"style":{"paddingHorizontal":4},"children":[
                {"kind":"text","label":{"key":"emoji.more"},"style":{"fontSize":12,"color":accent,"whiteSpace":"nowrap"}}]}]}));
        json!({"kind":"view","key":"emoji","events":{"onMouseDown":["close"]},
            "style":{"position":"absolute","left":0,"top":0,"right":0,"bottom":0},
            "children":[{"kind":"view","key":"panel","events":{"onMouseDown":["keep"]},
                "style":{"position":"absolute","left":left,"top":top,"width":WIDTH,"height":HEIGHT,"borderRadius":12,"backgroundColor":bg,
                    "border":format!("1px solid {}", line.as_str().unwrap_or("#444444")),"boxShadow":"0 14px 40px rgba(0,0,0,0.45)","padding":12,"gap":8},
                "children":children}]})
    }
    /// Closes the picker and hands the choice to JS.
    fn choose(&mut self, shown: &str) {
        let ch = bare(shown);
        self.app.recent.retain(|x| x != &ch);
        self.app.recent.insert(0, ch);
        self.app.recent.truncate(32);
        self.backend.set_settings(json!({"emojiRecent":self.app.recent}));
        self.seen_recent = json!(self.app.recent);
        self.backend.effect(json!({"kind":"emojiPanel","action":"pick","text":shown}));
        self.open.set(false);
    }
    fn go_to(&mut self, sel: usize) -> Value {
        self.sel = sel;
        self.hover = None;
        json!({"effects":[{"kind":"scrollTo","host":true,"key":format!("grid:{}:{}", self.app.group, self.app.query),"target":format!("cell:{sel}")}]})
    }
    fn arrow(&mut self, key: &str, shift: bool) -> Value {
        let len = self.app.list().len();
        match key {
            "ArrowRight" if len > 0 => self.go_to((self.sel + 1).min(len - 1)),
            "ArrowLeft" => self.go_to(self.sel.saturating_sub(1)),
            "ArrowDown" if len > 0 => self.go_to((self.sel + COLS).min(len - 1)),
            "ArrowUp" => self.go_to(self.sel.saturating_sub(COLS)),
            "Tab" => {
                let at = GROUPS.iter().position(|(id, _)| *id == self.app.group).unwrap_or(0);
                let next = (at + if shift { GROUPS.len() - 1 } else { 1 }) % GROUPS.len();
                self.app.query.clear();
                self.app.group = GROUPS[next].0.into();
                self.sel = 0;
                self.hover = None;
                json!({})
            }
            _ => json!({}),
        }
    }
}

impl NativeApp for View {
    fn uses_native_appearance(&self) -> bool {
        true
    }
    fn uses_shell_appearance(&self) -> bool {
        true
    }
    fn set_native_appearance(&mut self, theme: Rc<Value>) {
        self.appearance = Some(theme);
    }
    fn resources(&mut self, assets: &str, home: Option<&str>) {
        NativeApp::resources(&mut self.app, assets, home);
    }
    fn uses_preferences(&self) -> bool {
        true
    }
    fn sync_with_preferences(&mut self, input: &Value, preferences: &Value) -> Value {
        self.preferences(preferences);
        self.request(input)
    }
    fn request(&mut self, input: &Value) -> Value {
        let theme = self.theme(input);
        let key = input["key"].as_str().unwrap_or("");
        match input["cmd"].as_str() {
            Some("sync") => {
                if let Some(lang) = input["lang"].as_str() {
                    self.app.set_language(lang);
                }
                let tree = self.render(&theme);
                if tree == self.tree {
                    json!({"same":true})
                } else {
                    self.tree = tree.clone();
                    json!({"tree":tree})
                }
            }
            Some("query") => {
                self.app.query = input["value"].as_str().unwrap_or(key).chars().take(512).collect();
                self.sel = 0;
                self.hover = None;
                json!({})
            }
            Some("group") if GROUPS.iter().any(|(id, _)| *id == key) => {
                self.app.group = key.into();
                self.app.query.clear();
                self.sel = 0;
                self.hover = None;
                json!({})
            }
            Some("tone") => match key.parse::<u8>() {
                Ok(n) if n <= 5 => {
                    self.app.tone = n;
                    self.seen_tone = json!(n);
                    self.backend.set_settings(json!({"emojiTone":n}));
                    json!({})
                }
                _ => json!({}),
            },
            Some("hover") => {
                self.hover = input["key"].as_u64().map(|i| i as usize);
                json!({})
            }
            Some("pick") => {
                // only a cell of the list on show can be picked
                if key.len() <= 128 && self.app.list().iter().any(|ch| ch == key) {
                    self.choose(key);
                }
                json!({})
            }
            Some("submit") => {
                if let Some(ch) = self.app.list().get(self.sel).cloned() {
                    self.choose(&ch);
                }
                json!({})
            }
            Some("key") => self.arrow(key, input["shift"] == true),
            Some("more") => {
                self.backend.effect(json!({"kind":"emojiPanel","action":"more"}));
                self.open.set(false);
                json!({})
            }
            Some("close" | "cancel") => {
                self.open.set(false);
                json!({})
            }
            _ => json!({}),
        }
    }
}

#[cfg(test)]
#[path = "emoji_panel_tests.rs"]
mod tests;
