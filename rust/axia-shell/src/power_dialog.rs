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
use crate::native_view::NativeApp;
use serde_json::{json, Value};
use std::rc::Rc;
use std::time::{Duration, Instant};

const SECONDS: u64 = 60;
const DANGER: &str = "#e5483f";
/// How often the countdown is looked at.
const TICK_MS: f64 = 250.;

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
}

struct Ask {
    reboot: bool,
    state: State,
    deadline: Instant,
}

impl View {
    fn start(&mut self, args: &Value, now: Instant) {
        self.started = true;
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
    fn tree(&self, args: &Value, theme: &Value, now: Instant) -> Value {
        let Some(ask) = &self.ask else {
            return json!({"kind":"view","key":"power","style":{"pointerEvents":"none"}});
        };
        let word = |restart: &str, shutdown: &str| format!("shell.power.{}", if ask.reboot { restart } else { shutdown });
        let line = |label: Value, color: Value| json!({"kind":"text","label":label,
            "style":{"fontSize":13,"color":color,"lineHeight":1.4,"textAlign":"start"}});
        let dim = || theme["textDim"].clone();
        let mut children = vec![json!({"kind":"text","label":{"key":word("restartTitle", "shutdownTitle")},
            "style":{"fontSize":17,"fontWeight":600,"color":theme["text"],"textAlign":"start"}})];
        match ask.state {
            State::Sent => children.push(line(json!({"key":word("restarting", "shuttingDown")}), dim())),
            State::Denied => children.push(line(json!({"key":"shell.power.denied"}), json!(DANGER))),
            State::Inhibited => children.push(line(json!({"key":"shell.power.inhibited"}), json!(DANGER))),
            State::Unavailable => children.push(line(json!({"key":"shell.power.unavailable"}), json!(DANGER))),
            State::Ask => {
                let left = ask.deadline.saturating_duration_since(now).as_millis().div_ceil(1000);
                children.push(line(json!({"key":word("restartCountdown", "shutdownCountdown"),"params":{"count":left as u64}}), dim()));
                let apps: Vec<&str> = args["apps"].as_array().into_iter().flatten().filter_map(Value::as_str).take(64).collect();
                if !apps.is_empty() {
                    children.push(line(json!({"key":"shell.power.apps","params":{"list":apps.join(", ")}}), dim()));
                }
            }
        }
        if ask.state != State::Sent {
            let button = |name: &str, label: String, primary: bool| json!({"kind":"view","key":name,"events":{"onClick":[name]},
                "hoverStyle":{"opacity":0.85},
                "style":{"height":30,"paddingHorizontal":14,"borderRadius":theme["controlRadius"].as_f64().unwrap_or(6.),
                    "justifyContent":"center","alignItems":"center","backgroundColor":if primary {json!(DANGER)} else {theme["control"].clone()}},
                "children":[{"kind":"text","label":{"key":label},
                    "style":{"fontSize":13,"fontWeight":500,"color":if primary {json!("#fff")} else {theme["text"].clone()},"whiteSpace":"nowrap"}}]});
            let mut buttons = vec![button("cancel", "shell.power.cancel".into(), false)];
            if ask.state == State::Ask {
                buttons.push(button("confirm", word("restart", "shutdown"), true));
            }
            children.push(json!({"kind":"view","style":{"flexDirection":"row","justifyContent":"flex-end","gap":8,"marginTop":12},"children":buttons}));
        }
        let display = &args["display"];
        // a click on the sheet stays there; outside it cancels
        let sheet = json!({"kind":"view","key":"sheet","events":{"onClick":["keep"]},
            "style":{"width":400_f64.min(display["w"].as_f64().unwrap_or(640.) - 24.),"padding":24,"gap":8,
                "borderRadius":theme["groupRadius"].as_f64().unwrap_or(10.) + 2.,"backgroundColor":theme["windowBg"],
                "border":format!("1px solid {}",theme["separator"].as_str().unwrap_or("#777")),"boxShadow":"0 14px 36px rgba(0,0,0,0.45)"},
            "children":children});
        let mut root = json!({"kind":"view","key":"power","style":{"position":"absolute","left":display["x"],"top":display["y"],
            "width":display["w"],"height":display["h"],"backgroundColor":"rgba(0,0,0,0.3)","alignItems":"center","justifyContent":"center"},
            "children":[sheet]});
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
    fn refresh_ms(&self) -> Option<f64> {
        self.ask.as_ref().filter(|ask| ask.state == State::Ask).map(|_| TICK_MS)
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
}
