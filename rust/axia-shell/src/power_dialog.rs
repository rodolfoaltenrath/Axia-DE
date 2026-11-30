//! Restart… and Shut Down… from the session (docs/SESSIONS.md): the sheet, its countdown, its keys
//! and what each answer of the host means. Sending the request needs the shell, which owns the
//! session and the D-Bus transport, so the view asks it with effects:
//!
//! - `powerSend {action}`: save the session and ask logind. The shell answers with the `sent`
//!   command (`ok`: false when it could not even ask).
//! - `powerRefused`: the host said no after the request was sent; the session goes on.
//! - `powerClose`: the sheet is done.
//!
//! The host's later refusal arrives as the `refused` command (`why`).
use crate::{native_view::NativeApp, winmodel::{Session, WindowState}};
use axia_state::{Reader, Subscription};
use serde_json::{json, Value};
use std::rc::Rc;
use std::time::{Duration, Instant};

const SECONDS: u64 = 60;
const DANGER: &str = "#e5483f";
/// How often the countdown is looked at.
const TICK_MS: f64 = 250.;
const FADE: Duration = Duration::from_millis(280);

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    Ask,
    /// The shell has been asked to send the request.
    Sent,
    Denied,
    Inhibited,
    Unavailable,
}

#[derive(Default)]
pub struct View {
    /// None until the first sync says what was asked, and after the sheet closed.
    ask: Option<Ask>,
    started: bool,
    appearance: Option<Rc<Value>>,
    effects: Vec<Value>,
    last: Value,
    sources: Option<Sources>,
    fade_started: Option<Instant>,
}

struct Sources {
    windows: Reader<WindowState>,
    window_changes: Subscription,
    catalog: Reader<Value>,
    catalog_changes: Subscription,
    displays: Reader<Vec<Value>>,
    display_changes: Subscription,
}
impl Sources {
    fn pending(&self) -> bool {
        self.window_changes.pending() || self.catalog_changes.pending() || self.display_changes.pending()
    }
    fn take(&self) {
        self.window_changes.take();
        self.catalog_changes.take();
        self.display_changes.take();
    }
}

// Include builtins and minimized/off-desktop windows: this is everything that
// will be closed, rather than the switcher's selectable groups. Never use titles.
fn app_names(windows: &WindowState, metadata: &Value) -> Vec<String> {
    let registry = metadata["registry"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let catalog = metadata["catalog"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let mut names = Vec::new();
    for window in windows.windows() {
        let app = registry.iter().find(|app| app["id"] == window.app());
        let name = if window.id().starts_with("linux#") {
            let id = window.args()["appId"].as_str().unwrap_or("");
            let package = registry.iter().find(|app| app["id"] == id && (app["package"] == true || app["isolated"] == true));
            let desktop = catalog.iter().find(|app| app["kind"] == "linux" && axia_native::windows::matches_desktop(id,
                app["desktopId"].as_str().unwrap_or(""),app["wmClass"].as_str().unwrap_or("")));
            package.and_then(|app| app["name"].as_str()).filter(|name| !name.is_empty()).map(str::to_owned)
                .or_else(|| desktop.and_then(|app| app["shortName"].as_str().filter(|name| !name.is_empty()).or_else(|| app["name"].as_str())).map(str::to_owned))
                .unwrap_or_else(|| {
                    let tail = id.rsplit('.').find(|part| !part.is_empty()).unwrap_or("").replace(['-','_'], " ");
                    let mut chars = tail.trim().chars();
                    chars.next().map_or_else(|| app.and_then(|app| app["name"].as_str()).unwrap_or("").to_owned(),
                        |first| first.to_uppercase().chain(chars).collect())
                })
        } else { app.and_then(|app| app["name"].as_str()).unwrap_or("").to_owned() };
        if !name.is_empty() && !names.contains(&name) { names.push(name); }
        if names.len() == 64 { break; }
    }
    names
}

struct Ask {
    reboot: bool,
    state: State,
    deadline: Instant,
}

impl View {
    pub(crate) fn open(session: &Session, action: &str) -> Self {
        let mut view = Self::with_displays(session, crate::native_view::services::displays::reader());
        view.start(&json!({"action":action}), Instant::now());
        view
    }
    pub(crate) fn sent(&self) -> bool { self.ask.as_ref().is_some_and(|ask| ask.state == State::Sent) }
    pub(crate) fn closed(&self) -> bool { self.ask.is_none() }
    pub(crate) fn reset_tree(&mut self) { self.last = Value::Null; }
    pub(crate) fn with_displays(session: &Session, displays: Reader<Vec<Value>>) -> Self {
        let windows = session.reader();
        let catalog = session.catalog_reader();
        let sources = Sources { window_changes: windows.subscribe(), catalog_changes: catalog.subscribe(),
            display_changes: displays.subscribe(), windows, catalog, displays };
        Self { sources: Some(sources), ..Self::default() }
    }

    fn start(&mut self, args: &Value, now: Instant) {
        self.started = true;
        self.fade_started = Some(now);
        let reboot = match args["action"].as_str() {
            Some("reboot") => true,
            Some("poweroff") => false,
            _ => return,
        };
        self.ask = Some(Ask { reboot, state: State::Ask, deadline: now + Duration::from_secs(SECONDS) });
    }
    fn confirm(&mut self) {
        if let Some(ask) = self.ask.as_mut().filter(|ask| ask.state == State::Ask) {
            ask.state = State::Sent;
            self.effects.push(json!({"kind":"powerSend","action":if ask.reboot {"reboot"} else {"poweroff"}}));
        }
    }
    /// Once sent, the request is the host's: there is nothing left to cancel.
    fn cancel(&mut self) {
        if self.ask.as_ref().is_some_and(|ask| ask.state != State::Sent) {
            self.ask = None;
            self.effects.push(json!({"kind":"powerClose"}));
        }
    }
    /// Doing nothing for the whole countdown does it.
    fn tick(&mut self, now: Instant) {
        if self.ask.as_ref().is_some_and(|ask| ask.state == State::Ask && now >= ask.deadline) {
            self.confirm();
        }
    }
    fn refused(&mut self, why: &str) {
        let Some(ask) = self.ask.as_mut().filter(|ask| ask.state == State::Sent) else { return };
        ask.state = match why {
            "denied" => State::Denied,
            "inhibited" => State::Inhibited,
            _ => State::Unavailable,
        };
        self.effects.push(json!({"kind":"powerRefused"}));
    }
    fn backdrop(&self, dark: bool, now: Instant) -> String {
        let progress = self.fade_started.map_or(1.,|start| now.saturating_duration_since(start).as_secs_f64() / FADE.as_secs_f64()).clamp(0.,1.);
        let eased = progress * progress * (3. - 2. * progress);
        let opacity = if dark { 0.38 } else { 0.24 } * eased;
        if dark { format!("rgba(0,0,0,{opacity:.4})") } else { format!("rgba(15,20,30,{opacity:.4})") }
    }
    fn tree(&self, args: &Value, theme: &Value, now: Instant) -> Value {
        let Some(ask) = &self.ask else {
            return json!({"kind":"view","key":"power","style":{"pointerEvents":"none"}});
        };
        let physical = self.sources.as_ref().map(|sources| sources.displays.read());
        let display = if let Some(displays) = &physical {
            let Some(display) = displays.iter().find(|display| display["main"] == true).or_else(|| displays.first()) else {
                return json!({"kind":"view","key":"power","style":{"pointerEvents":"none"}});
            };
            display
        } else { &args["display"] };
        let word = |restart: &str, shutdown: &str| format!("shell.power.{}", if ask.reboot { restart } else { shutdown });
        let dark = theme["mode"] == "dark";
        let panel = if dark { "#24262b" } else { "#f8f9fb" };
        let muted = if dark { "#bdc1ca" } else { "#5c606b" };
        let inset = if dark { "#2e3138" } else { "#eceef2" };
        let accent = if ask.reboot { theme["accent"].as_str().unwrap_or("#1671e8") } else { DANGER };
        let line = |label: Value, color: &str, size: u32| json!({"kind":"text","label":label,
            "style":{"fontSize":size,"color":color,"lineHeight":1.5,"textAlign":"center"}});
        // A power symbol built from scene primitives, independent of icon fonts.
        let symbol = json!({"kind":"view","style":{"width":56,"height":56,"borderRadius":16,"backgroundColor":inset,
            "alignSelf":"center","marginBottom":4},"children":[
            {"kind":"view","style":{"position":"absolute","left":15,"top":16,"width":26,"height":26,"borderRadius":13,"border":format!("2.5px solid {accent}")}},
            {"kind":"view","style":{"position":"absolute","left":22,"top":12,"width":12,"height":12,"backgroundColor":inset}},
            {"kind":"view","style":{"position":"absolute","left":26.5,"top":11,"width":3,"height":18,"borderRadius":1.5,"backgroundColor":accent}}
        ]});
        let mut children = vec![symbol,json!({"kind":"text","label":{"key":word("restartTitle", "shutdownTitle")},
            "style":{"fontSize":21,"fontWeight":600,"color":theme["text"],"textAlign":"center","lineHeight":1.25}})];
        match ask.state {
            State::Sent => children.push(line(json!({"key":word("restarting", "shuttingDown")}), muted,14)),
            State::Denied => children.push(line(json!({"key":"shell.power.denied"}), muted,14)),
            State::Inhibited => children.push(line(json!({"key":"shell.power.inhibited"}), muted,14)),
            State::Unavailable => children.push(line(json!({"key":"shell.power.unavailable"}), muted,14)),
            State::Ask => {
                children.push(line(json!({"key":"shell.power.saveWork"}),muted,14));
                let native_names = self.sources.as_ref().map(|sources| app_names(&sources.windows.read(), &sources.catalog.read()));
                let apps: Vec<&str> = native_names.as_ref().map(|names| names.iter().map(String::as_str).collect())
                    .unwrap_or_else(|| args["apps"].as_array().into_iter().flatten().filter_map(Value::as_str).take(64).collect());
                if !apps.is_empty() {
                    children.push(json!({"kind":"view","style":{"backgroundColor":inset,"borderRadius":10,"padding":12},
                        "children":[line(json!({"key":"shell.power.apps","params":{"list":apps.join(", ")}}),muted,13)]}));
                }
                let left = ask.deadline.saturating_duration_since(now).as_millis().div_ceil(1000);
                children.push(line(json!({"key":word("restartCountdown", "shutdownCountdown"),"params":{"count":left as u64}}),muted,13));
            }
        }
        if ask.state != State::Sent {
            let button = |name: &str, label: String, primary: bool| json!({"kind":"view","key":name,"events":{"onClick":[name]},
                "hoverStyle":{"opacity":0.88},
                "style":{"height":42,"flexGrow":1,"flexBasis":0,"paddingHorizontal":18,"borderRadius":10,
                    "justifyContent":"center","alignItems":"center","backgroundColor":if primary {accent} else {inset},
                    "border":if primary {"1px solid transparent".to_owned()} else {format!("1px solid {}",theme["separator"].as_str().unwrap_or("#777"))}},
                "children":[{"kind":"text","label":{"key":label},
                    "style":{"fontSize":14,"fontWeight":600,"color":if primary {json!("#fff")} else {theme["text"].clone()},"whiteSpace":"nowrap"}}]});
            let mut buttons = vec![button("cancel", "shell.power.cancel".into(), false)];
            if ask.state == State::Ask {
                buttons.push(button("confirm", word("restart", "shutdown"), true));
            }
            children.push(json!({"kind":"view","style":{"flexDirection":"row","gap":12,"marginTop":6},"children":buttons}));
        }
        // A click on the sheet stays there; outside it cancels.
        let sheet = json!({"kind":"view","key":"sheet","events":{"onClick":["keep"]},
            "style":{"width":440_f64.min((display["w"].as_f64().unwrap_or(640.) - 32.).max(0.)),"padding":28,"gap":14,
                "borderRadius":20,"backgroundColor":panel,
                "border":format!("1px solid {}",if dark {"rgba(255,255,255,0.10)"} else {"rgba(255,255,255,0.8)"}),
                "boxShadow":"0 20px 64px rgba(0,0,0,0.28)"},"children":children});
        let mut root = json!({"kind":"view","key":"power","style":{"position":"absolute","left":display["x"],"top":display["y"],
            "width":display["w"],"height":display["h"],"backgroundColor":self.backdrop(dark,now),
            "alignItems":"center","justifyContent":"center"},"children":[sheet]});
        root["events"] = json!({"onClick":["cancel"]});
        root
    }
    fn effects_reply(&mut self) -> Value {
        json!({"effects":std::mem::take(&mut self.effects)})
    }
}

impl NativeApp for View {
    fn uses_native_appearance(&self) -> bool { true }
    fn uses_shell_appearance(&self) -> bool { true }
    fn set_native_appearance(&mut self, theme: Rc<Value>) { self.appearance = Some(theme); }
    fn invalidated(&self) -> bool {
        self.ask.is_some() && self.sources.as_ref().is_some_and(Sources::pending)
    }
    fn refresh_ms(&self) -> Option<f64> {
        let ask = self.ask.as_ref()?;
        if self.fade_started.is_some_and(|start| start.elapsed() < FADE) { Some(16.) }
        else { (ask.state == State::Ask).then_some(TICK_MS) }
    }
    fn background_refresh_ms(&self) -> Option<f64> {
        self.refresh_ms()
    }
    /// The open sheet has the keyboard: nothing reaches what is under it.
    fn key(&mut self, key: &str, _chr: &str, _flags: i32) -> Option<Value> {
        self.ask.as_ref()?;
        match key {
            "Escape" => self.cancel(),
            "Enter" => self.confirm(),
            _ => {}
        }
        Some(self.effects_reply())
    }
    fn request(&mut self, input: &Value) -> Value {
        let now = Instant::now();
        match input["cmd"].as_str() {
            Some("sync") => {
                if let Some(sources) = &self.sources { sources.take(); }
                if !self.started {
                    self.start(&input["args"], now);
                }
                self.tick(now);
                let theme = self.appearance.clone().unwrap_or_else(|| Rc::new(input["context"]["theme"].clone()));
                let tree = self.tree(&input["args"], &theme, now);
                let mut reply = self.effects_reply();
                if self.last == tree {
                    reply["same"] = json!(true);
                } else {
                    self.last = tree.clone();
                    reply["tree"] = tree;
                }
                reply
            }
            Some("confirm") => { self.confirm(); self.effects_reply() }
            Some("cancel") => { self.cancel(); self.effects_reply() }
            Some("sent") => {
                if input["ok"] != true {
                    self.refused("unavailable");
                }
                self.effects_reply()
            }
            Some("refused") => {
                self.refused(input["why"].as_str().unwrap_or(""));
                self.effects_reply()
            }
            _ => json!({}),
        }
    }
    fn pixels(&self, _: &str) -> Option<(usize, usize, &[u8])> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened(action: &str, now: Instant) -> View {
        let mut view = View::default();
        view.start(&json!({"action":action}), now);
        view.fade_started = now.checked_sub(FADE);
        view
    }
    fn text(view: &View, now: Instant) -> String {
        view.tree(&json!({"apps":["Notes","Files"],"display":{"x":0,"y":0,"w":1000,"h":700}}), &json!({}), now).to_string()
    }
    fn kinds(view: &mut View) -> Vec<String> {
        std::mem::take(&mut view.effects).iter().filter_map(|e| e["kind"].as_str().map(str::to_owned)).collect()
    }

    #[test]
    fn doing_nothing_for_the_countdown_sends_the_request_once() {
        let now = Instant::now();
        let mut view = opened("reboot", now);
        let shown = text(&view, now);
        assert!(shown.contains("shell.power.restartTitle") && shown.contains("\"count\":60") && shown.contains("Notes, Files"), "{shown}");
        view.tick(now + Duration::from_millis(59_001));
        assert!(text(&view, now + Duration::from_millis(59_001)).contains("\"count\":1"));
        assert!(view.effects.is_empty());
        view.tick(now + Duration::from_secs(60));
        view.tick(now + Duration::from_secs(61));
        assert_eq!(view.effects, [json!({"kind":"powerSend","action":"reboot"})]);
        assert!(view.refresh_ms().is_none(), "the countdown is over");
        let sent = text(&view, now);
        assert!(sent.contains("shell.power.restarting") && !sent.contains("onClick\":[\"confirm"), "{sent}");
    }

    #[test]
    fn escape_cancels_and_a_sent_request_cannot_be_cancelled() {
        let now = Instant::now();
        let mut view = opened("poweroff", now);
        assert!(text(&view, now).contains("shell.power.shutdownTitle"));
        assert!(view.key("a", "a", 0).is_some(), "no key goes under the sheet");
        assert!(view.effects.is_empty());
        let reply = view.key("Escape", "", 0).unwrap();
        assert_eq!(reply["effects"], json!([{"kind":"powerClose"}]));
        assert!(view.key("Enter", "", 0).is_none(), "a closed sheet takes no keys");

        let mut view = opened("poweroff", now);
        let reply = view.key("Enter", "", 0).unwrap();
        assert_eq!(reply["effects"], json!([{"kind":"powerSend","action":"poweroff"}]));
        view.cancel();
        view.key("Escape", "", 0);
        assert!(view.effects.is_empty());
    }

    #[test]
    fn a_refusal_says_why_resumes_the_session_and_leaves_only_cancel() {
        let now = Instant::now();
        for (why, caption) in [("denied", "shell.power.denied"), ("inhibited", "shell.power.inhibited"), ("x", "shell.power.unavailable")] {
            let mut view = opened("reboot", now);
            view.refused(why);
            assert_eq!(view.ask.as_ref().unwrap().state, State::Ask, "nothing was sent yet");
            view.confirm();
            kinds(&mut view);
            view.refused(why);
            assert_eq!(kinds(&mut view), ["powerRefused"]);
            let shown = text(&view, now);
            assert!(shown.contains(caption) && shown.contains("shell.power.cancel") && !shown.contains("[\"confirm\"]"), "{shown}");
            view.confirm();
            view.tick(now + Duration::from_secs(120));
            assert!(view.effects.is_empty(), "a refusal is not retried by itself");
            view.cancel();
            assert_eq!(kinds(&mut view), ["powerClose"]);
        }
        // the shell could not even ask
        let mut view = opened("reboot", now);
        view.confirm();
        view.request(&json!({"cmd":"sent","ok":false}));
        assert!(text(&view, now).contains("shell.power.unavailable"));
    }

    #[test]
    fn only_the_two_actions_open_a_sheet() {
        for action in ["suspend", "", "Reboot"] {
            let view = opened(action, Instant::now());
            assert!(view.ask.is_none() && text(&view, Instant::now()).contains("pointerEvents"));
        }
    }

    #[test]
    fn native_sources_ignore_facts_follow_revisions_and_stop_after_close() {
        let mut session = Session::default();
        let call = |session: &mut Session, op, args: Value| session.call(op,&[json!({}),args]).unwrap();
        call(&mut session,"open",json!({"app":"notes"}));
        call(&mut session,"open",json!({"app":"notes","instance":"second"}));
        call(&mut session,"open",json!({"app":"settings"}));
        call(&mut session,"minimize",json!("notes"));
        let mut control = crate::app_control::Controller::new(session.clone());
        let metadata = |name| json!({"cmd":"metadata","registry":[{"id":"notes","name":name},{"id":"settings","name":"Settings","builtin":true}],"catalog":[]});
        control.request(&metadata("Notes"));
        let displays = axia_state::Store::new(vec![json!({"x":-640,"y":20,"w":640,"h":700,"main":true})]);
        let mut view = View::with_displays(&session,displays.reader());
        let facts = json!({"cmd":"sync","args":{"action":"reboot","apps":["Forged"],"display":{"x":9000,"y":9000,"w":9999,"h":1}}});
        let tree = view.request(&facts)["tree"].clone();
        assert_eq!(tree["style"]["left"],-640);
        assert_eq!(tree["style"]["width"],640);
        assert!(tree.to_string().contains("Notes, Settings"));
        assert!(!tree.to_string().contains("Forged"));
        let deadline = view.ask.as_ref().unwrap().deadline;
        control.request(&metadata("Native Notes"));
        assert!(view.invalidated());
        let tree = view.request(&facts)["tree"].clone();
        assert!(tree.to_string().contains("Native Notes, Settings"));
        assert_eq!(view.ask.as_ref().unwrap().deadline,deadline);
        call(&mut session,"close",json!("settings"));
        assert!(view.invalidated());
        assert!(!view.request(&facts)["tree"].to_string().contains("Settings"));
        displays.set(Vec::new());
        assert!(view.invalidated());
        let tree = view.request(&facts)["tree"].clone();
        assert_eq!(tree["style"]["pointerEvents"],"none");
        assert!(tree.get("children").is_none());
        displays.set(vec![json!({"x":-300,"y":0,"w":300,"h":700}),json!({"x":0,"y":10,"w":1000,"h":700,"main":true})]);
        let tree = view.request(&facts)["tree"].clone();
        assert_eq!(tree["style"]["width"],1000);
        assert_eq!(tree["style"]["top"],10);
        displays.set(vec![json!({"x":-300,"y":0,"w":300,"h":700})]);
        let tree = view.request(&facts)["tree"].clone();
        assert_eq!(tree["style"]["left"],-300);
        assert_eq!(tree["children"][0]["style"]["width"],268.0);
        assert_eq!(view.ask.as_ref().unwrap().deadline,deadline);
        control.request(&json!({"cmd":"metadata","registry":[],"catalog":[]}));
        assert!(!view.request(&facts)["tree"].to_string().contains("Native Notes"));
        view.cancel();
        displays.set(Vec::new());
        assert!(!view.invalidated());
        assert!(view.refresh_ms().is_none());
    }

    #[test]
    fn native_names_include_linux_packages_desktop_matches_and_fallbacks_without_titles() {
        let mut session = Session::default();
        for (surface,app_id) in [(1,"org.pkg"),(2,"org.editor"),(3,"org.some_app"),(4,"")] {
            session.call("open",&[json!({}),json!({"app":"linux","instance":surface,"title":"Secret document","args":{"surface":surface,"appId":app_id}})]).unwrap();
        }
        let metadata = json!({"registry":[{"id":"org.pkg","name":"Package","isolated":true},{"id":"linux","name":"Linux"}],
            "catalog":[{"kind":"linux","desktopId":"org.editor","shortName":"Editor","name":"Editor application"}]});
        assert_eq!(app_names(&session.reader().read(),&metadata),["Package","Editor","Some app","Linux"]);
        let mut other = Session::default();
        other.call("open",&[json!({}),json!({"app":"notes"})]).unwrap();
        assert!(app_names(&other.reader().read(),&metadata).is_empty());
        assert!(app_names(&session.reader().read(),&json!({})).iter().all(|name| !name.contains("Secret")));
    }


    #[test]
    fn mounted_sheet_tracks_sources_without_new_facts_or_restarting_the_request() {
        use crate::{native_view::Host, runtime::native as scene};
        let mut session = Session::default();
        session.call("open",&[json!({}),json!({"app":"notes"})]).unwrap();
        let mut control = crate::app_control::Controller::new(session.clone());
        let metadata = |name| json!({"cmd":"metadata","registry":[{"id":"notes","name":name}],"catalog":[]});
        control.request(&metadata("Notes"));
        let displays = axia_state::Store::new(vec![json!({"x":0,"y":0,"w":640,"h":700,"main":true})]);
        let node = scene::create(scene::VIEW);
        let mut view = View::with_displays(&session,displays.reader());
        view.start(&json!({"action":"poweroff"}),Instant::now());
        view.fade_started = Instant::now().checked_sub(FADE);
        let mut host = Host::new(node,Box::new(view),"",None);
        host.facts(json!({"args":{"action":"poweroff","apps":["Forged"]}}));
        host.action(&json!({"action":["confirm"]}));
        assert_eq!(host.take(),Some(json!([{"kind":"powerSend","action":"poweroff"}])));
        host.action(&json!({"action":["refused"],"extra":{"why":"denied"}}));
        host.take();
        assert!(host.deadline().is_none(),"a refused sheet has no countdown");
        control.request(&metadata("Native Notes"));
        assert_eq!(host.deadline(),Some(0.));
        host.tick(0.);
        assert!(host.deadline().is_none());
        assert!(host.take().is_none(),"a revision must not repeat powerSend");
        displays.set(Vec::new());
        assert_eq!(host.deadline(),Some(0.));
        host.tick(0.);
        assert!(host.deadline().is_none());
        host.action(&json!({"action":["cancel"]}));
        assert_eq!(host.take(),Some(json!([{"kind":"powerClose"}])));
        displays.set(vec![json!({"x":0,"y":0,"w":1000,"h":700})]);
        assert!(host.deadline().is_none(),"a closed sheet stays idle");
        drop(host);
        scene::destroy(node);
    }


    #[test]
    fn backdrop_fades_gradually_and_stops_scheduling_after_the_transition() {
        let now = Instant::now();
        let mut view = View::default();
        view.start(&json!({"action":"reboot"}),now);
        assert_eq!(view.backdrop(false,now),"rgba(15,20,30,0.0000)");
        assert_eq!(view.backdrop(false,now+FADE/2),"rgba(15,20,30,0.1200)");
        assert_eq!(view.backdrop(false,now+FADE),"rgba(15,20,30,0.2400)");
        assert_eq!(view.backdrop(true,now+FADE/2),"rgba(0,0,0,0.1900)");
        assert_eq!(view.backdrop(true,now+FADE*2),"rgba(0,0,0,0.3800)");
        assert_eq!(view.refresh_ms(),Some(16.));
        view.confirm();
        assert_eq!(view.refresh_ms(),Some(16.),"sending during the fade keeps it smooth");
        view.fade_started = now.checked_sub(FADE);
        assert!(view.refresh_ms().is_none(),"sent sheets stop scheduling when the fade ends");
        view.refused("denied");
        view.cancel();
        assert!(view.refresh_ms().is_none());
    }

}
