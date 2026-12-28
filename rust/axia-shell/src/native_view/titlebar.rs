//! A window's title bar (title, close/minimize/zoom lights) as a native view: the shell mounts one
//! per framed window (`shell:titlebar`, sdk/nativetitlebar.jsx) in place of the React header of
//! themes/default/components/Window.jsx. The shell binds its context-owned window reader for title
//! and focus. The session borrows native appearance and derives its frame/controls locally;
//! facts carry only the window identity, localized fallback title and mount geometry.
//! Session controls minimize/zoom through the owner; the reply updates only the JS mirror.
//! Unbound controllers retain explicit local styling facts. Remaining effects go to the shell:
//! `{"kind":"winDrag"|"winMax"|"winAct","id","key","x","y"}`.
use super::NativeApp;
use serde_json::{json, Value};
use axia_state::{Reader, Subscription};
use crate::winmodel::{AppCommand, Session, WindowMenuAction, WindowState};

const TITLE_H: f64 = 40.;

#[derive(Default)]
pub struct TitleBar {
    session: Option<Session>,
    windows: Option<(Reader<WindowState>, Subscription)>,
    appearance: Option<std::rc::Rc<Value>>,
    chrome: Value,
    /// The light under the pointer, "*" over the group between them, "" elsewhere.
    hot: String,
    last: Value,
    /// The window's id, from the last sync (an event carries only its action and pointer).
    id: Value,
    fallback: Option<FallbackDrag>,
}
struct FallbackDrag { id:String, dx:f64, dy:f64 }

fn merge(base: Value, over: &Value) -> Value {
    let mut out = base;
    if let (Some(a), Some(b)) = (out.as_object_mut(), over.as_object()) {
        for (k, v) in b {
            a.insert(k.clone(), v.clone());
        }
    }
    out
}

impl TitleBar {
    pub fn with_session(session: Session) -> Self {
        Self { session: Some(session.clone()), ..Self::with_windows(session.reader()) }
    }
    pub fn with_windows(windows: Reader<WindowState>) -> Self {
        let changes = windows.subscribe();
        Self { windows: Some((windows, changes)), ..Self::default() }
    }
    fn tree(&self, args: &Value, title_text: &str, focused: bool) -> Value {
        let tokens = self.appearance.as_deref().unwrap_or(&args["tokens"]);
        let native = self.appearance.is_some();
        let plan = if native { &self.chrome } else { &args["chrome"] };
        let chrome = plan.is_object().then_some(plan);
        let height = if native { TITLE_H } else { args["height"].as_f64().unwrap_or(TITLE_H) };
        let header = chrome.map(|c| c["header"].clone()).filter(Value::is_object).unwrap_or_else(|| {
            json!({"height":TITLE_H,"flexDirection":"row","alignItems":"center","paddingLeft":14,"backgroundColor":tokens["titleBg"]})
        });
        let title = merge(
            json!({"position":"absolute","left":0,"right":0,"top":0,"lineHeight":height,"textAlign":"center","fontSize":13,
                "fontWeight":600,"color":if focused {&tokens["text"]} else {&tokens["textDim"]},
                "pointerEvents":"none","whiteSpace":"nowrap","paddingHorizontal":100}),
            &chrome.map_or(Value::Null, |c| c["title"].clone()),
        );
        static LIGHTS: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
        let controls = if native {
            chrome.map(|plan| &plan["buttons"]).unwrap_or_else(|| LIGHTS.get_or_init(|| json!([
                {"key":"min","color":"#febc2e","glyph":"−"},
                {"key":"max","color":"#28c840","glyph":"□"},
                {"key":"close","color":"#ff5f57","glyph":"×"}
            ])))
        } else { &args["controls"] };
        let lights: Vec<Value> = controls
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[])
            .iter()
            .map(|c| {
                let key = c["key"].as_str().unwrap_or("");
                let hot = self.hot == key;
                let hover_color = c["color"].as_str().unwrap_or(match key {
                    "close" => "#ff5f57", "min" => "#febc2e", "max" => "#28c840", _ => "transparent",
                });
                let (style, glyph) = match chrome {
                    Some(plan) => {
                        let style = if hot { merge(plan["button"].clone(), &json!({"backgroundColor":hover_color})) } else { plan["button"].clone() };
                        let glyph = merge(plan["glyph"].clone(), &json!({"color":if hot {json!("#1d1d1f")} else if focused {tokens["text"].clone()} else {tokens["textDim"].clone()}}));
                        (style, Some(glyph))
                    }
                    None => (
                        json!({"width":24,"height":24,"borderRadius":6,"alignItems":"center","justifyContent":"center",
                            "backgroundColor":if hot {hover_color} else {"transparent"}}),
                        Some(json!({"fontSize":16,"fontWeight":500,"lineHeight":22,"color":if hot {json!("#1d1d1f")} else if focused {tokens["text"].clone()} else {tokens["textDim"].clone()}})),
                    ),
                };
                json!({"kind":"view","key":key,"style":style,
                    // a press on a light is not the start of a window drag
                    "events":{"onMouseDown":["noop"],"onDoubleClick":["noop"],"onClick":["act",key],"onMouseEnter":["hot",key],"onMouseLeave":["hot",""]},
                    "children":glyph.map(|g| vec![json!({"kind":"text","label":c["glyph"],"style":g})]).unwrap_or_default()})
            })
            .collect();
        let controls_style = chrome
            .map(|c| c["controls"].clone())
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({"position":"absolute","right":8,"top":8,"flexDirection":"row","gap":4,"alignItems":"center"}));
        json!({"kind":"view","key":"titlebar","style":header,
            // onClick only so the host sends the press (it goes to the nearest view that takes clicks)
            "events":{"onClick":["noop"],"onMouseDown":["drag"],"onDoubleClick":["max"]},
            "children":[
                {"kind":"text","key":"title","label":title_text,"style":title},
                {"kind":"view","key":"lights","style":controls_style,
                    "events":{"onMouseEnter":["hot","*"],"onMouseLeave":["hot",""]},"children":lights}]})
    }
}

impl NativeApp for TitleBar {
    fn uses_native_appearance(&self) -> bool { true }
    fn set_native_appearance(&mut self, theme: std::rc::Rc<Value>) {
        if self.appearance.as_ref().is_some_and(|old| std::rc::Rc::ptr_eq(old, &theme)) { return; }
        self.chrome = crate::native_style::frame_layout(&theme);
        self.appearance = Some(theme);
    }
    fn invalidated(&self) -> bool {
        self.windows.as_ref().is_some_and(|(_, changes)| changes.pending())
    }
    fn request(&mut self, input: &Value) -> Value {
        if input["cmd"]=="fallbackDrag" {
            let x=input["screenX"].as_f64().filter(|x|x.is_finite());
            let y=input["screenY"].as_f64().filter(|y|y.is_finite());
            let id=self.id.as_str().map(str::to_owned);
            let ready=match (&self.session,id.as_deref(),x,y) {
                (Some(session),Some(id),Some(x),Some(y)) => {
                    let service=session.desktop_service();let service=service.borrow();
                    service.move_plan(id,false).filter(|plan|plan["node"].as_i64().is_some_and(|node|
                        service.frames.as_ref().is_some_and(|frames|frames.owns_geometry(id,node as i32))))
                        .and_then(|plan|crate::winmodel::Rect::from_value(&plan["frame"]))
                        .map(|frame|FallbackDrag {id:id.to_owned(),dx:x-frame.x,dy:y-frame.y})
                }
                _ => None,
            };
            let ok=ready.is_some();self.fallback=ready;
            return json!({"capture":ok,"effects":[{"kind":"winFallback","ok":ok,"x":x,"y":y}]});
        }
        if input["cmd"]=="pointerMove" {
            let Some(drag)=self.fallback.as_ref() else {return json!({"capture":false})};
            if self.id.as_str()!=Some(drag.id.as_str()) {self.fallback=None;return json!({"capture":false});}
            let Some(session)=self.session.as_mut() else {self.fallback=None;return json!({"capture":false})};
            if session.reader().read().window(&drag.id).is_none() {self.fallback=None;return json!({"capture":false});}
            let Some(x)=input["screenX"].as_f64().filter(|x|x.is_finite()) else {return json!({"capture":true})};
            let Some(y)=input["screenY"].as_f64().filter(|y|y.is_finite()) else {return json!({"capture":true})};
            let facts=session.desktop_service().borrow().resize_facts();
            if let Some(facts)=facts {
                if let Ok(reply)=session.call("move",&[facts,json!(drag.id),json!(x-drag.dx),json!(y-drag.dy)]) {
                    return json!({"capture":true,"effects":[{"kind":"windowModel","reply":reply}]});
                }
            }
            let (dx,dy)=(drag.dx,drag.dy);self.fallback=None;
            return json!({"capture":false,"effects":[{"kind":"winFallback","ok":false,"dx":dx,"dy":dy,"currentX":x,"currentY":y}]});
        }
        if input["cmd"]=="dragEnd" {self.fallback=None;return json!({"capture":false});}
        if let Some(session) = &mut self.session {
            let action = match (input["cmd"].as_str(), input["key"].as_str()) {
                (Some("max"), _) | (Some("act"), Some("max")) => Some(WindowMenuAction::Zoom),
                (Some("act"), Some("min")) => Some(WindowMenuAction::Minimize),
                _ => None,
            };
            if let Some(action) = action {
                let Some(id) = self.id.as_str() else { return json!({}); };
                if session.reader().read().window(id).is_none() { return json!({}); }
                return session.app_command(AppCommand::WindowAction(action), &[id])
                    .map(|reply| json!({"effects":[{"kind":"windowModel","reply":reply}]}))
                    .unwrap_or_else(|_| json!({}));
            }
        }
        match input["cmd"].as_str().unwrap_or("") {
            "sync" => {
                self.id = input["args"]["id"].clone();
                let args = &input["args"];
                let fallback = args["fallbackTitle"].as_str().unwrap_or("");
                let (title, focused) = if let Some((windows, changes)) = &self.windows {
                    changes.take();
                    let state = windows.read();
                    let id = self.id.as_str().unwrap_or("");
                    let title = state.window(id).map(|w| w.title().to_owned()).filter(|s| !s.is_empty()).unwrap_or_else(|| fallback.to_owned());
                    (title, state.focused_window() == Some(id))
                } else {
                    // Pure controller/ABI users without a window model retain
                    // explicit facts. The session binds its own typed reader.
                    (args["title"].as_str().unwrap_or(fallback).to_owned(), args["focused"] == true)
                };
                let tree = self.tree(args, &title, focused);
                if tree == self.last {
                    return json!({"same":true});
                }
                self.last = tree.clone();
                json!({"tree":tree})
            }
            "hot" => {
                self.hot = input["key"].as_str().unwrap_or("").to_owned();
                json!({})
            }
            "drag" => json!({"effects":[{"kind":"winDrag","id":self.id,"x":input["x"],"y":input["y"]}]}),
            "max" => json!({"effects":[{"kind":"winMax","id":self.id}]}),
            "act" => json!({"effects":[{"kind":"winAct","id":self.id,"key":input["key"]}]}),
            _ => json!({}),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(chrome: Value, focused: bool) -> Value {
        json!({"id":"files","title":"Files","focused":focused,"height":40,"chrome":chrome,
            "controls":[{"key":"close","color":"#ff5f57","glyph":"×"},{"key":"min","color":"#febc2e","glyph":"−"}],
            "tokens":{"titleBg":"#222","text":"#fff","textDim":"#888","lightOff":"#555"}})
    }
    fn sync(app: &mut TitleBar, a: Value) -> Value {
        app.request(&json!({"cmd":"sync","args":a}))
    }
    fn act(app: &mut TitleBar, cmd: &str, key: Value) -> Value {
        app.request(&json!({"cmd":cmd,"key":key,"x":12.,"y":8.}))
    }

    #[test]
    fn bound_title_and_focus_come_from_the_model_even_when_explicit_facts_disagree() {
        let mut model = crate::winmodel::Session::default();
        for name in ["files", "other"] {
            model.call("open", &[json!({}), json!({"app":name})]).unwrap();
        }
        model.call("patch", &[json!({}),json!("files"),json!({"title":"Native title"})]).unwrap();
        let mut app = TitleBar::with_windows(model.reader());
        let tree = sync(&mut app, args(Value::Null, true))["tree"].clone();
        assert_eq!(tree["children"][0]["label"], "Native title");
        assert_eq!(tree["children"][0]["style"]["color"], "#888", "the other window is focused");
        assert!(!app.invalidated());
        model.call("focus", &[json!({}),json!("files")]).unwrap();
        assert!(app.invalidated());
        let tree = sync(&mut app, args(Value::Null, false))["tree"].clone();
        assert_eq!(tree["children"][0]["style"]["color"], "#fff", "stale JS focus does not override the model");
        assert!(!app.invalidated());
        model.call("patch", &[json!({}),json!("files"),json!({"title":null})]).unwrap();
        let mut input = args(Value::Null, false); input["fallbackTitle"] = json!("Localized Files");
        let tree = sync(&mut app, input)["tree"].clone();
        assert_eq!(tree["children"][0]["label"], "Localized Files");
    }

    #[test]
    fn session_controls_mutate_the_owner_and_ignore_closed_windows() {
        let mut session = Session::default();
        session.call("open", &[json!({}), json!({"app":"files"})]).unwrap();
        let mut app = TitleBar::with_session(session.clone());
        sync(&mut app, args(Value::Null, true));
        for cmd in ["max", "act"] {
            let revision = session.reader().revision();
            let reply = act(&mut app, cmd, json!("max"));
            assert_eq!(reply["effects"][0]["kind"], "windowModel");
            assert_eq!(session.reader().revision(), revision + 1);
        }
        assert!(!session.reader().read().window("files").unwrap().maximized());
        let reply = act(&mut app, "act", json!("min"));
        assert_eq!(reply["effects"][0]["kind"], "windowModel");
        assert!(session.reader().read().window("files").unwrap().minimized());
        assert_eq!(act(&mut app, "act", json!("close"))["effects"][0]["kind"], "winAct", "close guards stay in the adapter");
        session.call("close", &[json!({}), json!("files")]).unwrap();
        let revision = session.reader().revision();
        assert_eq!(act(&mut app, "max", Value::Null), json!({}));
        assert_eq!(act(&mut app, "act", json!("min")), json!({}));
        assert_eq!(session.reader().revision(), revision);
    }

    #[test]
    fn draws_the_default_header_with_the_title_and_lights() {
        let mut app = TitleBar::default();
        let tree = sync(&mut app, args(Value::Null, true))["tree"].clone();
        assert_eq!(tree["style"]["height"].as_f64(), Some(40.));
        assert_eq!(tree["style"]["backgroundColor"], "#222");
        let title = &tree["children"][0];
        assert_eq!(title["label"], "Files");
        assert_eq!(title["style"]["color"], "#fff");
        let lights = tree["children"][1]["children"].as_array().unwrap();
        assert_eq!(lights.len(), 2);
        assert_eq!(lights[0]["style"]["backgroundColor"], "transparent");
        assert_eq!(lights[0]["children"][0]["label"], "×");
        assert_eq!(sync(&mut app, args(Value::Null, true))["same"], true);
    }
    #[test]
    fn an_unfocused_window_dims_its_lights_and_title_until_hovered() {
        let mut app = TitleBar::default();
        let tree = sync(&mut app, args(Value::Null, false))["tree"].clone();
        assert_eq!(tree["children"][0]["style"]["color"], "#888");
        assert_eq!(tree["children"][1]["children"][0]["style"]["backgroundColor"], "transparent");
        act(&mut app, "hot", json!("close"));
        let tree = sync(&mut app, args(Value::Null, false))["tree"].clone();
        let light = &tree["children"][1]["children"][0];
        assert_eq!(light["style"]["backgroundColor"], "#ff5f57", "only the hovered control receives its color");
        assert_eq!(light["children"][0]["label"], "×");
        act(&mut app, "hot", json!(""));
        let tree = sync(&mut app, args(Value::Null, false))["tree"].clone();
        assert_eq!(tree["children"][1]["children"][0]["children"][0]["label"], "×");
    }
    #[test]
    fn a_chrome_plan_styles_the_header_and_hovers_one_button() {
        let chrome = json!({"header":{"height":36,"flexDirection":"row"},"controls":{"flexDirection":"row","gap":4},
            "button":{"width":24},"buttonHover":{"backgroundColor":"#333"},"glyph":{"fontSize":12},"title":{"left":40}});
        let mut app = TitleBar::default();
        let tree = sync(&mut app, args(chrome.clone(), true))["tree"].clone();
        assert_eq!(tree["style"]["height"], 36);
        assert_eq!(tree["children"][0]["style"]["left"], 40, "the plan overrides the title's style");
        let first = &tree["children"][1]["children"][0];
        assert_eq!(first["style"], json!({"width":24}));
        assert_eq!(first["children"][0]["style"]["fontSize"], 12, "with a plan the glyph is always there");
        act(&mut app, "hot", json!("close"));
        let tree = sync(&mut app, args(chrome, true))["tree"].clone();
        assert_eq!(tree["children"][1]["children"][0]["style"]["backgroundColor"], "#ff5f57");
        assert_eq!(tree["children"][1]["children"][1]["style"], json!({"width":24}), "only the hovered one");
    }
    #[test]
    fn native_palette_replaces_stale_frame_facts_without_resetting_hover() {
        let mut app = TitleBar::default();
        let stale = args(json!({"header":{"backgroundColor":"#ff0000"},"buttons":[]}), true);
        for mode in ["dark", "light"] {
            for appearance in ["axia", "adwaita"] {
                let theme = std::rc::Rc::new(crate::native_style::files_theme(&json!({
                    "mode":mode,"nativeAppearance":appearance,"titleBg":"#112233","text":"#223344","textDim":"#334455"
                })));
                app.set_native_appearance(theme.clone());
                act(&mut app, "hot", json!("close"));
                let tree = sync(&mut app, stale.clone())["tree"].clone();
                assert!(std::rc::Rc::ptr_eq(app.appearance.as_ref().unwrap(), &theme));
                assert!(app.chrome.get("tokens").is_none(), "the frame must not copy the palette");
                assert_eq!(tree["children"][0]["style"]["color"], theme["text"]);
                let lights = tree["children"][1]["children"].as_array().unwrap();
                assert_eq!(lights.len(), 3, "controls come from Rust rather than the supplied JSON");
                let close = lights.iter().find(|light| light["key"] == "close").unwrap();
                assert_eq!(close["children"][0]["label"], "×");
                if appearance == "adwaita" {
                    assert_eq!(lights[0]["key"], "min");
                    assert_eq!(close["style"]["backgroundColor"], "#ff5f57");
                } else {
                    assert_eq!(lights[0]["key"], "min");
                    assert_eq!(tree["style"]["backgroundColor"], "#112233");
                    assert_eq!(close["style"]["backgroundColor"], "#ff5f57");
                }
                assert_eq!(lights.iter().map(|light| light["key"].as_str().unwrap()).collect::<Vec<_>>(), vec!["min", "max", "close"]);
                assert_eq!(tree["children"][1]["style"]["right"], 8);
                app.set_native_appearance(theme);
                assert_eq!(sync(&mut app, stale.clone())["same"], true);
                assert_eq!(app.hot, "close");
                assert_eq!(act(&mut app, "act", json!("close"))["effects"][0]["key"], "close");
            }
        }
    }
    #[test]
    fn each_control_has_a_visible_symbol_and_its_own_hover_color() {
        for appearance in ["axia", "adwaita"] {
            let theme = std::rc::Rc::new(crate::native_style::files_theme(&json!({
                "mode":"dark","nativeAppearance":appearance,"text":"#ffffff","textDim":"#aaaaaa"
            })));
            let mut app = TitleBar::default();
            app.set_native_appearance(theme);
            for (key, glyph, color) in [("close", "×", "#ff5f57"), ("min", "−", "#febc2e"), ("max", "□", "#28c840")] {
                act(&mut app, "hot", json!(key));
                let tree = sync(&mut app, args(Value::Null, true))["tree"].clone();
                let controls = tree["children"][1]["children"].as_array().unwrap();
                for control in controls {
                    assert!(control["children"][0]["label"].is_string());
                    if control["key"] == key {
                        assert_eq!(control["children"][0]["label"], glyph);
                        assert_eq!(control["style"]["backgroundColor"], color);
                    } else {
                        assert_eq!(control["style"]["backgroundColor"], "transparent");
                    }
                }
            }
        }
    }
    #[test]
    fn the_effects_carry_the_window_and_the_pointer() {
        let mut app = TitleBar::default();
        sync(&mut app, args(Value::Null, true));
        assert_eq!(act(&mut app, "drag", Value::Null)["effects"][0], json!({"kind":"winDrag","id":"files","x":12.,"y":8.}));
        assert_eq!(act(&mut app, "max", Value::Null)["effects"][0], json!({"kind":"winMax","id":"files"}));
        assert_eq!(act(&mut app, "act", json!("min"))["effects"][0], json!({"kind":"winAct","id":"files","key":"min"}));
        assert_eq!(act(&mut app, "noop", Value::Null), json!({}));
    }
    #[test]
    fn a_light_stops_the_press_from_starting_a_drag() {
        let mut app = TitleBar::default();
        let tree = sync(&mut app, args(Value::Null, true))["tree"].clone();
        let light = &tree["children"][1]["children"][0];
        assert_eq!(light["events"]["onMouseDown"], json!(["noop"]));
        assert_eq!(tree["events"]["onMouseDown"], json!(["drag"]));
    }
}
