//! What the Control Center reads and changes in the real session: the profile settings, the session
//! sound client, the brightness service, what the playing app published, and the requests it
//! passes on to the shell (Settings, Log Out, the media keys).
use super::control_center::Sources;
use crate::winmodel::WeakSession;
use axia_state::Reader;
use serde_json::{json, Value};
use std::{cell::RefCell, rc::Rc};

/// The slot the scene service fills when the playing app publishes (see `control_command`).
pub(super) type Playing = Rc<RefCell<Value>>;

pub(super) struct Live {
    home: String,
    settings: Reader<Value>,
    playing: Playing,
    owner: WeakSession,
}

impl Live {
    pub(super) fn new(home: &str, playing: Playing, owner: WeakSession) -> Self {
        let home = crate::settings::profile(home);
        let settings = crate::settings::with(&home, |s| s.reader());
        Self { home, settings, playing, owner }
    }
}

#[cfg(not(test))]
mod sound {
    use serde_json::Value;
    use std::ffi::{c_char, c_int, CStr};
    extern "C" {
        fn snd_state_json() -> *mut c_char;
        fn snd_set_level(kind: c_int, index: u32, level: f64) -> c_int;
        fn snd_set_mute(kind: c_int, index: u32, mute: c_int) -> c_int;
    }
    /// The sound client's full state (it answers from memory; nothing blocks).
    pub(super) fn state() -> Value {
        // SAFETY: the pointer is a malloc'd, terminated copy that this function frees.
        unsafe {
            let p = snd_state_json();
            if p.is_null() {
                return Value::Null;
            }
            let value = serde_json::from_slice(CStr::from_ptr(p).to_bytes()).unwrap_or(Value::Null);
            libc::free(p.cast());
            value
        }
    }
    pub(super) fn set_level(index: u32, level: f64) {
        // SAFETY: plain values; a disconnected server drops the attempt.
        unsafe { snd_set_level(0, index, level) };
    }
    pub(super) fn set_mute(index: u32, mute: bool) {
        // SAFETY: as above.
        unsafe { snd_set_mute(0, index, c_int::from(mute)) };
    }
}
/// Unit tests of the session never open an audio server.
#[cfg(test)]
mod sound {
    use serde_json::Value;
    pub(super) fn state() -> Value {
        Value::Null
    }
    pub(super) fn set_level(_: u32, _: f64) {}
    pub(super) fn set_mute(_: u32, _: bool) {}
}

impl Sources for Live {
    fn settings(&self) -> Value {
        let settings = self.settings.read();
        json!({"mode":settings["mode"],"effects":settings["effects"],"accent":settings["accent"]})
    }
    fn set_settings(&self, patch: Value) {
        let Some(fields) = patch.as_object() else { return };
        let fields: Vec<(&str, &Value)> = fields.iter().map(|(key, value)| (key.as_str(), value)).collect();
        crate::settings::with(&self.home, |s| s.set_many(&fields));
    }
    fn sound(&self) -> Value {
        let state = sound::state();
        if state["connected"] != true {
            return Value::Null;
        }
        let sinks = state["sinks"].as_array();
        let sink = sinks.and_then(|sinks| sinks.iter().find(|sink| sink["default"] == true).or_else(|| sinks.first()));
        sink.cloned().unwrap_or(Value::Null)
    }
    fn set_level(&self, index: u64, level: f64) {
        if let Ok(index) = u32::try_from(index) {
            sound::set_level(index, level.clamp(0., 1.));
        }
    }
    fn set_mute(&self, index: u64, mute: bool) {
        if let Ok(index) = u32::try_from(index) {
            sound::set_mute(index, mute);
        }
    }
    fn brightness(&self) -> Value {
        crate::brightness::request(json!({"op":"state"}))
    }
    fn set_brightness(&self, name: &str, percent: u32) {
        crate::brightness::request(json!({"op":"set","name":name,"percent":percent}));
    }
    fn now_playing(&self) -> Value {
        self.playing.borrow().clone()
    }
    fn shell(&self, action: &str) {
        if let Some(owner) = self.owner.upgrade() {
            owner.queue_service_effects(vec![json!({"kind":"controlCenter","action":action})]);
        }
    }
}
