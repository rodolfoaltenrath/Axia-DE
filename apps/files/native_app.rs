//! Files as a native-view app: a session of the Files service driven by the host, with no React in
//! between. `native.rs` translates the widget tree; this is the conversation.
//!
//! - `sync` creates the window's session the first time (with the window's arguments, the settings of
//!   Files, the theme and the installed apps) and polls it after: finished listings, jobs, the clock.
//! - Any other command is an action of the interface (`["select", 3]`, `["open"]`…): it goes to the
//!   session as an `event` with what the pointer or the field said (position, modifiers, value).
//! - The context menu's keyboard row and open submenu are kept here (`menuHover`, the arrows, Enter):
//!   the React `Menu` kept them in its own state.
//! - Effects (opening a file, mounting a disk…) go out to the shell as they are, with the menus and
//!   the frame the window shows, for the shell's glue to carry out.
//! - With a `dialog` in its arguments the view is a file dialog (open, save or folder) drawn in a
//!   frame of the shell, over some other window: its title, menus and frame are not that window's, so
//!   they stay here. The choice goes out as the `choose` effect, and `cancel` or `close` give up.
//! - With a `transferOwner` the view is the transfer window of that session: it attaches to it, so
//!   there is no second browser or copy worker, shows its jobs and can only cancel or dismiss them.
//!   Closing the window releases it; a session that is gone closes the window.
use super::{
    ffi,
    native::{convert, Env},
};
use crate::native_view::NativeApp;
use serde_json::{json, Map, Value};

#[derive(Default)]
pub struct FilesView {
    /// The session's id; 0 before the first sync.
    id: u64,
    appearance: Option<std::rc::Rc<Value>>,
    /// The last tree of the session as Files wrote it, to translate again when only the menu changed.
    raw: Value,
    /// A tree the host has not been given yet.
    fresh: bool,
    /// The context menu's keyboard row and open submenu; -1 for none.
    menu: (i64, i64),
    sub_active:i64,
    /// The items of the context menu being shown, for the keyboard.
    menu_items: Vec<Value>,
    menus: Value,
    chrome: Value,
    /// A listing or a job is being worked: poll faster.
    loading: bool,
    title: Value,
    capture: bool,
    catalog: Value,
    /// A file dialog rather than the browser's window.
    dialog: bool,
    /// The transfer window of the session `id`, which is another window's.
    transfers: bool,
    /// That session is gone: the window was told to close.
    gone: bool,
    lang: String,
    resources: super::native_resources::Resources,
}

fn apps(input: &Value) -> Value {
    Value::Array(
        input["catalog"]
            .as_array()
            .into_iter()
            .flatten()
            .take(512)
            .map(|a| {
                let desktop = a["desktopId"].as_str().filter(|d| !d.is_empty());
                json!({"id":a["id"],"name":a["name"],"kind":a["kind"],
                    "desktopId":match desktop { Some(d) if d.ends_with(".desktop") => d.to_owned(), Some(d) => format!("{d}.desktop"),
                        None => format!("lordos-{}.desktop", a["id"].as_str().unwrap_or("")) },
                    "mimeTypes":match &a["mimeTypes"] { Value::Array(l) => Value::Array(l.clone()),
                        Value::String(s) => Value::Array(s.split(';').filter(|m| !m.is_empty()).map(|m| json!(m)).collect()), _ => json!([]) }})
            })
            .collect(),
    )
}

fn selectable(items:&[Value],index:i64)->bool {
    usize::try_from(index).ok().and_then(|i|items.get(i)).is_some_and(|it|it.is_object() && it["header"].is_null() && it["disabled"]!=true)
}
fn advance(items:&[Value],from:i64,direction:i64)->Option<i64> {
    let count=items.len() as i64;
    (1..=count).map(|step|(from+direction*step).rem_euclid(count)).find(|i|selectable(items,*i))
}

impl FilesView {
    fn request_files(&self, args: &Value) -> Value {
        match &self.appearance {
            Some(theme) => ffi::request_with_appearance(args, theme.clone()),
            None => ffi::request(args),
        }
    }
    fn theme(&self, input: &Value, preferences: &Value) -> std::rc::Rc<Value> {
        if let Some(theme) = &self.appearance { return theme.clone(); }
        let mut theme = input["context"]["theme"].clone();
        if !theme.is_object() {
            theme = json!({});
        }
        theme["nativeAppearance"] = json!(preferences["nativeAppearance"].as_str().unwrap_or("adwaita"));
        std::rc::Rc::new(theme)
    }
    fn size(input: &Value) -> (f64, f64) {
        (input["context"]["width"].as_f64().unwrap_or(960.).max(1.), input["context"]["height"].as_f64().unwrap_or(600.).max(1.))
    }
    /// What the session answered, as the host's reply: its tree translated when there is a new one,
    /// the title, the effects, and the menus and frame when they changed.
    fn reply(&mut self, files: &Value, input: &Value, theme: &Value) -> Value {
        let mut out = Map::new();
        let effects = self.absorb(files);
        if self.fresh {
            out.insert("tree".into(), self.translate(input, theme));
            self.fresh = false;
        } else {
            out.insert("same".into(), json!(true));
        }
        if !self.title.is_null() && !self.dialog {
            out.insert("title".into(), self.title.clone());
        }
        out.insert("capture".into(),json!(self.capture));
        if !effects.is_empty() {
            out.insert("effects".into(), Value::Array(effects));
        }
        Value::Object(out)
    }
    /// Takes what the session answered: a new tree (kept until the host is given it), and the effects
    /// to carry out, with the menus and the frame when they changed and the close when it asked.
    fn absorb(&mut self, files: &Value) -> Vec<Value> {
        if self.transfers && files["error"].is_string() {
            if std::mem::replace(&mut self.gone, true) { return Vec::new(); }
            return vec![json!({"kind":"close"})];
        }
        if !files["title"].is_null() { self.title=files["title"].clone(); }
        if let Some(capture)=files["capture"].as_bool() {self.capture=capture;}
        if let Some(on) = files["loading"].as_bool() {
            self.loading = on;
        }
        if files["tree"].is_object() {
            self.raw = files["tree"].clone();
            self.fresh = true;
            self.index_menu();
        }
        let mut effects: Vec<Value> = files["effects"].as_array().cloned().unwrap_or_default();
        effects.retain(|effect| {
            if effect["kind"]=="closePreview" {self.resources.close(effect);false} else {true}
        });
        for (key, slot) in [("menus", &mut self.menus), ("chrome", &mut self.chrome)] {
            if !self.dialog && files.get(key).is_some() && files[key] != *slot {
                *slot = files[key].clone();
                effects.push(json!({"kind":key,"value":files[key]}));
            }
        }
        if files["closed"] == true {
            effects.push(json!({"kind":"close"}));
        }
        effects
    }
    fn translate(&self, input: &Value, theme: &Value) -> Value {
        let lang = input["lang"].as_str().unwrap_or("en");
        let theme = super::skin::apply(theme);
        convert(&self.raw, &Env { theme: &theme, lang, menu: self.menu, sub_active:self.sub_active })
    }
    /// The context menu of the new tree: its items (for the keyboard), and the row and submenu back to
    /// none when there is no menu or it is another one.
    fn index_menu(&mut self) {
        fn find(v: &Value) -> Option<&Value> {
            if v["type"] == "contextMenu" {
                return Some(v);
            }
            v["children"].as_array()?.iter().find_map(find)
        }
        let items = find(&self.raw).and_then(|m| m["items"].as_array().cloned()).unwrap_or_default();
        if items != self.menu_items {
            self.menu = (-1, -1);
            self.sub_active=-1;
        }
        self.menu_items = items;
    }
    fn selectable(&self, i: i64) -> bool {
        usize::try_from(i).ok().and_then(|i| self.menu_items.get(i)).is_some_and(|it| it.is_object() && it["header"].is_null() && it["disabled"] != true)
    }
    fn session(&mut self, input: &Value, theme: &Value, preferences: &Value) -> Value {
        let (width, height) = Self::size(input);
        let owner = if self.id == 0 { input["args"]["transferOwner"].as_u64() } else { None };
        if let Some(owner) = owner {
            self.transfers = true;
            self.id = owner;
        }
        if self.transfers {
            if self.gone { return Value::Null; }
            let mut request = json!({"op":if owner.is_some() {"transferAttach"} else {"transferPoll"},"id":self.id});
            if self.appearance.is_none() { request["theme"] = theme.clone(); }
            return self.request_files(&request);
        }
        let mut request = if self.id == 0 {
            let args = &input["args"];
            self.dialog = args["dialog"].is_object();
            // what the dialog was asked for; the browser has none of it
            let asked = &args["dialog"];
            let text = |key: &str| asked[key].as_str().unwrap_or("");
            let own = if self.dialog { &asked["args"] } else { args };
            json!({"op":"create","mode":args["mode"].as_str().unwrap_or("browser"),"args":own,
                "title":text("title"),"start":text("start"),"name":text("name"),"multiple":asked["multiple"] == true,
                "filter":text("filter"),"ignoreCase":asked["ignoreCase"] == true,
                "preferences":preferences["files"],"apps":apps(input),"width":width,"height":height,
                "locale":input["lang"].as_str().unwrap_or("en")})
        } else {
            json!({"op":"poll","id":self.id,"width":width,"height":height,
                "locale":input["lang"].as_str().unwrap_or("en")})
        };
        if self.appearance.is_none() { request["theme"] = theme.clone(); }
        let files = self.request_files(&request);
        if self.id == 0 {
            self.id = files["id"].as_u64().unwrap_or(0);
        }
        files
    }
    /// An action of the interface, with what the host knows of the event.
    fn event(&mut self, action: Value, extra: &Map<String, Value>) -> Value {
        if self.transfers {
            // the other window's session takes nothing else from here
            if self.gone || !matches!(action[0].as_str(), Some("jobCancel" | "jobForget")) { return Value::Null; }
            return self.request_files(&json!({"op":"transferEvent","id":self.id,"action":action}));
        }
        let mut request = json!({"op":"event","id":self.id,"action":action});
        for (k, v) in extra {
            request[k] = v.clone();
        }
        self.request_files(&request)
    }
    /// The keyboard of the open context menu: arrows move the row, Right opens a submenu, Left closes
    /// it, Enter and Space choose. None when there is no menu, or the key isn't one of these.
    fn menu_key(&mut self, key: &str) -> Option<Value> {
        if self.menu_items.is_empty() { return None; }
        let open=self.menu.1>=0;
        let items=if open {
            self.menu_items.get(self.menu.1 as usize).and_then(|it|it["submenu"].as_array()).map(Vec::as_slice).unwrap_or(&[])
        } else { &self.menu_items };
        let active=if open {self.sub_active} else {self.menu.0};
        match key {
            "ArrowDown"|"ArrowUp"|"Home"|"End" => {
                let dir=if matches!(key,"ArrowUp"|"End") {-1} else {1};
                let from=if matches!(key,"Home"|"End") || active<0 {if dir>0 {-1} else {0}} else {active};
                if let Some(next)=advance(items,from,dir) {
                    if open {self.sub_active=next;} else {self.menu=(next,-1);self.sub_active=-1;}
                }
            }
            "ArrowRight" => {
                if !open && self.selectable(self.menu.0) {
                    if let Some(sub)=self.menu_items[self.menu.0 as usize]["submenu"].as_array() {
                        self.menu.1=self.menu.0;self.sub_active=advance(sub,-1,1).unwrap_or(-1);
                    }
                }
            }
            "ArrowLeft"|"Escape" if open => {self.menu.1=-1;self.sub_active=-1;}
            "ArrowLeft" => (),
            "Escape" => {
                let files=self.event(json!(["closeContext"]),&Map::new());
                return Some(json!({"effects":self.absorb(&files)}));
            }
            "Enter"|" "|"Space" => {
                if selectable(items,active) {
                    let item=items[active as usize].clone();
                    if !open && item["submenu"].is_array() {
                        self.menu.1=self.menu.0;
                        self.sub_active=advance(item["submenu"].as_array().unwrap(),-1,1).unwrap_or(-1);
                    } else if item["action"].is_array() {
                        let files=self.event(item["action"].clone(),&Map::new());
                        return Some(json!({"effects":self.absorb(&files)}));
                    }
                }
            }
            _=>return None,
        }
        self.fresh=true;
        Some(json!({}))
    }

    /// Lets go of the session: the browser's or dialog's closes, the transfer window only detaches.
    fn release(&mut self) {
        if self.id != 0 {
            let op = if self.transfers { "transferClose" } else { "close" };
            self.request_files(&json!({"op":op,"id":self.id}));
            self.id = 0;
        }
    }

}

impl NativeApp for FilesView {
    fn uses_native_appearance(&self) -> bool { true }
    fn set_native_appearance(&mut self, theme: std::rc::Rc<Value>) {
        if self.appearance.as_ref().is_some_and(|old| std::rc::Rc::ptr_eq(old, &theme)) { return; }
        self.appearance = Some(theme);
        self.fresh |= self.raw.is_object();
    }
    fn key(&mut self, key: &str, chr: &str, flags: i32) -> Option<Value> {
        FilesView::key(self, key, chr, flags)
    }
    /// Listings and jobs come from workers: polled at 16 ms while one is being worked, 100 ms idle.
    fn refresh_ms(&self) -> Option<f64> {
        Some(if self.transfers { 200. } else if self.loading { 16. } else { 100. })
    }
    fn uses_preferences(&self) -> bool { true }
    fn sync_with_preferences(&mut self, input: &Value, preferences: &Value) -> Value {
        self.request_with_preferences(input, preferences)
    }
    fn request(&mut self, input: &Value) -> Value {
        self.request_with_preferences(input, &input["settings"])
    }
}
impl FilesView {
    fn request_with_preferences(&mut self, input: &Value, preferences: &Value) -> Value {
        let theme = self.theme(input, preferences);
        match input["cmd"].as_str().unwrap_or("") {
            "sync" => {
                let mut pending=Vec::new();
                let lang=input["lang"].as_str().unwrap_or("en");
                if lang!=self.lang {
                    self.lang=lang.to_owned();
                    self.fresh |= self.raw.is_object();
                    // Captions in the scene are translated by the host, while
                    // the window's menu labels were resolved by the shell.
                    if self.menus.is_array() {pending.push(json!({"kind":"menus","value":self.menus}));}
                }
                if input["catalog"]!=self.catalog {
                    self.catalog=input["catalog"].clone();
                    if self.id!=0 {
                        let extra=Map::from_iter([("apps".into(),apps(input))]);
                        let changed=self.event(json!(["apps"]),&extra);
                        pending.extend(self.absorb(&changed));
                    }
                }
                let files = self.session(input, &theme, preferences);
                let mut reply=self.reply(&files, input, &theme);
                if !pending.is_empty() {
                    pending.extend(reply["effects"].as_array().into_iter().flatten().cloned());
                    reply["effects"]=Value::Array(pending);
                }
                reply
            }
            "close" => {
                self.release();
                self.resources.clear(); json!({})
            }
            "icon" => crate::files::native_icon(input["size"].as_f64().unwrap_or(32.)),
            "menuHover" => {
                let i = input["key"].as_i64().unwrap_or(-1);
                // the row under the pointer; a submenu opens beside its row, any other row closes it
                let has_sub = usize::try_from(i).ok().and_then(|i| self.menu_items.get(i)).is_some_and(|it| it["submenu"].is_array());
                let next = (if self.selectable(i) { i } else { -1 }, if has_sub { i } else { -1 });
                if next != self.menu {
                    self.menu = next;
                    self.sub_active=-1;
                    self.fresh = true;
                }
                json!({})
            }
            "menuSubHover" => {
                let i=input["key"].as_i64().unwrap_or(-1);
                let sub=self.menu_items.get(self.menu.1 as usize).and_then(|item|item["submenu"].as_array()).map(Vec::as_slice).unwrap_or(&[]);
                let next=if selectable(sub,i) {i} else {-1};
                if next!=self.sub_active {self.sub_active=next;self.fresh=true;}
                json!({})
            }
            // what the shell made of an effect (kind, generation and its result): a service event
            "next" => {
                let extra = input["result"].as_object().cloned().unwrap_or_default();
                self.resources.observe(&input["result"]);
                let mut effects=Vec::new();
                if extra.get("disks").is_some() {
                    let changed=self.event(json!(["disks"]),&extra);
                    effects.extend(self.absorb(&changed));
                }
                let files = self.event(json!(["service"]), &extra);
                effects.extend(self.absorb(&files));
                json!({"effects":effects})
            }
            cmd => {
                let mut extra = input.as_object().cloned().unwrap_or_default();
                for k in ["cmd", "key"] {
                    extra.remove(k);
                }
                let action = if input["key"].is_null() { json!([cmd]) } else { json!([cmd, input["key"]]) };
                let files = self.event(action, &extra);
                // Host::send queues effects and calls sync afterwards. Keep the
                // fresh tree until that sync; consuming it here loses immediate
                // selection, renaming, menu and drop-target updates.
                let effects=self.absorb(&files);
                json!({"effects":effects,"capture":self.capture})
            }
        }
    }
    /// Keys the window has: the context menu's, and everything Files does with the keyboard. None when
    /// it did nothing with the key, so the shell keeps its shortcuts.
    fn key(&mut self, key: &str, chr: &str, flags: i32) -> Option<Value> {
        if self.id == 0 || self.transfers {
            return None;
        }
        if let Some(out) = self.menu_key(key) {
            return Some(out);
        }
        let mut extra = Map::new();
        for (k, bit) in [("shift", 1), ("ctrl", 2), ("alt", 4), ("meta", 16)] {
            extra.insert(k.into(), json!(flags & bit != 0));
        }
        extra.insert("key".into(), json!(key));
        extra.insert("char".into(), json!(chr));
        let files = self.event(json!(["key"]), &extra);
        let changed = files["tree"].is_object() || files["effects"].as_array().is_some_and(|e| !e.is_empty());
        let effects = self.absorb(&files);
        changed.then(|| json!({"effects":effects}))
    }
}

impl Drop for FilesView {
    fn drop(&mut self) {
        self.release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::Home;
    use std::time::Duration;

    fn facts(path: &std::path::Path) -> Value {
        json!({"args":{"path":path},"settings":{"files":{}},"catalog":[],"registry":[],"lang":"en","focused":true,
            "context":{"theme":{"mode":"dark","text":"#ffffff","textDim":"#aaaaaa","accent":"#0a84ff","control":"#333333","separator":"#444444"}}})
    }
    /// The listing comes from a worker: tick the host until `text` is on screen.
    #[test]
    fn actions_keep_the_new_tree_for_sync_and_services_update_the_native_window() {
        let home=Home::new();
        home.file("report.txt","x");
        let mut view=FilesView::default();
        let mut input=facts(&home.path("")); input["cmd"]=json!("sync");
        view.request(&input);
        for _ in 0..300 {
            view.request(&input);
            if view.raw.to_string().contains("report.txt") {break;}
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(view.raw.to_string().contains("report.txt"));
        let action=view.request(&json!({"cmd":"select","key":0}));
        assert!(action["tree"].is_null());
        assert!(view.fresh,"an action must not consume the unpainted tree");
        let reply=view.request(&input);
        assert!(reply["tree"].is_object(),"{reply}");
        assert!(!view.fresh);
        view.request(&json!({"cmd":"disks","disks":[{"name":"sdb","transport":"usb","fstype":"vfat","label":"USB native"}]}));
        assert!(view.request(&input)["tree"].to_string().contains("USB native"));
        view.request(&json!({"cmd":"place","key":"apps"}));
        input["catalog"]=json!([{"id":"test","name":"New native app","desktopId":"test","mimeTypes":"text/plain;video/mp4;"}]);
        view.request(&input);
        for _ in 0..300 {
            if view.raw.to_string().contains("New native app") {break;}
            std::thread::sleep(Duration::from_millis(20)); view.request(&input);
        }
        assert!(view.raw.to_string().contains("New native app"));
        assert_eq!(apps(&input)[0]["desktopId"],"test.desktop");
        assert_eq!(apps(&input)[0]["mimeTypes"],json!(["text/plain","video/mp4"]));
    }

    #[test]
    fn submenu_keyboard_skips_disabled_rows_and_hover_keeps_the_parent_open() {
        let mut view=FilesView::default();
        view.menu_items=vec![json!({"label":"Open with","submenu":["-",{"label":"Disabled","disabled":true},{"label":"Editor","action":["with","editor"]},{"label":"Player","action":["with","player"]}]})];
        view.menu=(-1,-1);
        assert!(view.menu_key("ArrowDown").is_some());
        view.menu_key("ArrowRight");
        assert_eq!((view.menu,view.sub_active),((0,0),2));
        view.menu_key("ArrowDown"); assert_eq!(view.sub_active,3);
        view.menu_key("ArrowDown"); assert_eq!(view.sub_active,2);
        view.menu_key("End"); assert_eq!(view.sub_active,3);
        view.request(&json!({"cmd":"menuSubHover","key":2}));
        assert_eq!((view.menu,view.sub_active),((0,0),2));
        view.menu_key("Escape"); assert_eq!(view.menu,(0,-1));
        view.menu_key("Enter"); assert_eq!((view.menu,view.sub_active),((0,0),2));
        view.menu_key("ArrowLeft"); assert_eq!(view.menu,(0,-1));
    }



    #[test]
    fn a_dialog_keeps_the_window_underneath_alone_and_answers_with_its_choice() {
        let home = Home::new();
        home.file("photo.png", "x");
        home.file("notes.txt", "x");
        let mut view = FilesView::default();
        let mut input = facts(&home.path(""));
        input["cmd"] = json!("sync");
        input["args"] = json!({"mode":"open","dialog":{"title":"Pick a picture","start":home.path(""),"multiple":true,
            "filter":"^(?:.*(?:\\.png))$","args":{}}});
        let mut effects = Vec::new();
        let mut seen = String::new();
        for _ in 0..300 {
            let reply = view.request(&input);
            assert!(reply["title"].is_null(), "the title is the window's underneath: {reply}");
            effects.extend(reply["effects"].as_array().into_iter().flatten().cloned());
            if reply["tree"].is_object() {
                seen = reply["tree"].to_string();
            }
            if seen.contains("photo.png") {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(seen.contains("photo.png") && !seen.contains("notes.txt"), "the filter applies: {seen}");
        assert!(seen.contains("Pick a picture"), "{seen}");
        assert!(effects.iter().all(|e| !matches!(e["kind"].as_str(), Some("menus" | "chrome" | "title"))), "{effects:?}");
        let chosen = view.request(&json!({"cmd":"openRaw","key":home.path("photo.png").to_string_lossy()}));
        let choose = chosen["effects"].as_array().unwrap().iter().find(|e| e["kind"] == "choose").expect("a choice");
        assert_eq!(choose["paths"], json!([home.path("photo.png")]));

        let mut view = FilesView::default();
        input["args"] = json!({"mode":"save","dialog":{"start":home.path(""),"name":"new.txt"}});
        view.request(&input);
        let saved = view.request(&json!({"cmd":"choose"}));
        let choose = saved["effects"].as_array().unwrap().iter().find(|e| e["kind"] == "choose").expect("a choice");
        assert_eq!(choose["paths"], json!([home.path("new.txt")]));
        // a dialog that has answered is closed: giving up is tried on another one
        let mut view = FilesView::default();
        view.request(&input);
        let cancelled = view.request(&json!({"cmd":"cancel"}));
        let kinds: Vec<&str> = cancelled["effects"].as_array().unwrap().iter().filter_map(|e| e["kind"].as_str()).collect();
        assert!(kinds.contains(&"cancel"), "{kinds:?}");
    }

    #[test]
    fn the_transfer_window_shows_another_windows_copies_and_closes_with_its_session() {
        let home = Home::new();
        home.file("report.txt", "preserved");
        let mut browser = FilesView::default();
        let mut input = facts(&home.path(""));
        input["cmd"] = json!("sync");
        for _ in 0..300 {
            browser.request(&input);
            if browser.raw.to_string().contains("report.txt") {break;}
            std::thread::sleep(Duration::from_millis(20));
        }
        browser.request(&json!({"cmd":"select","key":0}));
        let started = browser.request(&json!({"cmd":"duplicate"}));
        let open = started["effects"].as_array().unwrap().iter().find(|e| e["kind"] == "transferWindow").expect("a transfer window");
        let owner = open["owner"].as_u64().unwrap();
        assert_eq!(owner, browser.id);

        // Let the automatic window finish, then explicitly reopen its history.
        for _ in 0..300 {
            if browser.request_files(&json!({"op":"transferPoll","id":owner}))["closed"] == true { break; }
            std::thread::sleep(Duration::from_millis(20));
        }
        browser.request_files(&json!({"op":"event","id":owner,"action":["showTransfers"]}));

        let mut view = FilesView::default();
        let mut window = facts(&home.path(""));
        window["cmd"] = json!("sync");
        window["args"] = json!({"transferOwner":owner,"dialog":true,"mode":"browser"});
        let first = view.request(&window);
        assert!(first["tree"].is_object(), "{first}");
        assert!(!first["title"].is_null(), "{first}");
        assert_eq!(view.refresh_ms(), Some(200.));
        assert!(view.key("Delete", "", 0).is_none(), "the keyboard is the shell's");
        // the browser closes; its copy stays on show
        browser.request(&json!({"cmd":"close"}));
        for _ in 0..300 {
            view.request(&window);
            if view.raw.to_string().contains("100%") {break;}
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(view.raw.to_string().contains("100%"), "{}", view.raw);
        assert_eq!(std::fs::read_dir(home.path("")).unwrap().flatten()
            .filter(|e| std::fs::read(e.path()).is_ok_and(|bytes| bytes == b"preserved")).count(), 2);
        // nothing but the jobs' buttons reaches the session
        view.request(&json!({"cmd":"newFolder"}));
        view.request(&window);
        assert!(view.raw.to_string().contains("100%"), "{}", view.raw);
        fn dismiss(node: &Value) -> Option<Value> {
            if node["action"][0] == "jobForget" { return Some(node["action"][1].clone()); }
            node["children"].as_array()?.iter().find_map(dismiss)
        }
        let job = dismiss(&view.raw).expect("a dismiss button");
        view.request(&json!({"cmd":"jobForget","key":job}));
        view.request(&window);
        assert!(view.raw.to_string().contains("files.transfer.empty"), "{}", view.raw);
        drop(view);
        // the session went with its last window: attaching to it now closes the window, once
        let mut stale = FilesView::default();
        let gone = stale.request(&window);
        assert_eq!(gone["effects"], json!([{"kind":"close"}]), "{gone}");
        assert!(stale.request(&window)["effects"].is_null());
    }

    #[test]
    fn changing_language_invalidates_the_idle_native_tree_without_a_directory_rescan() {
        let home=Home::new();home.file("report.txt","x");
        let mut view=FilesView::default();
        let mut input=facts(&home.path(""));input["cmd"]=json!("sync");
        view.request(&input);
        for _ in 0..300 {
            view.request(&input);
            if view.raw.to_string().contains("report.txt") {break;}
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(view.raw.to_string().contains("report.txt"));
        assert_eq!(view.request(&input)["same"],true);
        input["lang"]=json!("pt");
        let reply=view.request(&input);
        assert!(reply["tree"].is_object(),"a language change must repaint even when the directory is idle");
        assert!(reply["effects"].as_array().unwrap().iter().any(|e|e["kind"]=="menus"),"window menu captions must be translated again");
        assert_eq!(view.request(&input)["same"],true,"a stable language must not repaint on every poll");
    }

}
