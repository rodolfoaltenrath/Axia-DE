use serde_json::Value;
/// What a native view needs from an app: the request interface of compiled apps
/// and the RGBA pixels of the rasters its trees name.
/// What a key carries beyond its name, its character and the Ctrl, Alt, AltGr and Super flags:
/// the physical key code (-1 when unknown), the key without the effect of the modifiers
/// (`base`, "" when unknown), whether it is an auto-repeat, and Shift (which `flags` leave out
/// because the text fields read the shifted name instead).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyFacts<'a> {
    pub code: i32,
    pub base: &'a str,
    pub repeat: bool,
    pub shift: bool,
}

/// An input method's uncommitted text. It never contains the document value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImeComposition {
    pub preedit: String,
    pub candidates: Vec<String>,
    pub selected: usize,
}
impl Default for KeyFacts<'_> {
    fn default() -> Self {
        Self { code: -1, base: "", repeat: false, shift: false }
    }
}
pub trait NativeApp {
    /// Protect sensitive native content before its tree is reconciled or painted.
    fn capture_protected(&self) -> bool { false }
    /// Migrated session models share an immutable native appearance plan.
    /// Legacy/isolated requests still accept their own context facts.
    fn uses_native_appearance(&self) -> bool { false }
    /// Shell scenes keep their palette independent of the native-app styling preference.
    fn uses_shell_appearance(&self) -> bool { false }
    fn set_native_appearance(&mut self, _theme: std::rc::Rc<Value>) {}
    /// Compiled metadata for session views; isolated hosts retain their local catalogs.
    fn set_native_appearance_catalogs(&mut self, _wallpapers: &'static Value, _accents: &'static Value) {}
    /// Translations needed as data (for example, a default file name), rather than as labels.
    fn localized_strings(&self) -> &'static [&'static str] { &[] }
    /// A native state subscription has an unread revision. The host schedules
    /// an immediate sync; the app consumes the invalidation during that sync.
    fn invalidated(&self) -> bool { false }
    /// Resource roots supplied by the host, including user language packs.
    fn resources(&mut self, _assets: &str, _home: Option<&str>) {}
    /// An app may vary its refresh cadence with its current page and state.
    fn refresh_ms(&self) -> Option<f64> {
        None
    }
    /// Active media may need timely control even when its window loses focus.
    fn background_refresh_ms(&self) -> Option<f64> {
        None
    }
    fn request(&mut self, input: &Value) -> Value;
    /// Observe whether a pointer move is over this view, even after remounting.
    /// Return true when the host should reconcile the app's state and deadline.
    fn pointer_moved(&mut self, _inside: bool) -> bool { false }
    /// Whether the scene model consumes profile preferences. Only these views
    /// subscribe; presentation-only views do not wake for unrelated edits.
    fn uses_preferences(&self) -> bool { false }
    /// Session sync borrows the authoritative preferences, with no JSON snapshot.
    /// The read is scoped to this call; persist edits through deferred effects.
    /// Isolated/legacy callers continue to use request(input).
    fn sync_with_preferences(&mut self, input: &Value, _preferences: &Value) -> Value {
        self.request(input)
    }
    /// Full specification behind a revisioned marker, for remount/context recovery.
    fn retained_tree(&self, _key: &str) -> Option<&Value> {
        None
    }
    /// Bind a session-owned display-identification action; isolated apps retain
    /// their existing service transport. The callback does not retain a session.
    fn set_display_identify(&mut self, _action: std::rc::Rc<dyn Fn(&Value) -> bool>) {}
    /// Begin a session-owned display mode transaction.
    fn set_display_apply(&mut self, _action: std::rc::Rc<dyn Fn(&Value, &Value) -> bool>) {}
    /// Bind session-owned Night Light actions without retaining the session.
    fn set_night_action(&mut self, _action: std::rc::Rc<dyn Fn(&str, &Value) -> bool>) {}
    /// Open the session print dialog without the asynchronous JS adapter.
    /// False means this host cannot handle the request and the app should use its fallback.
    fn set_print_action(&mut self, _action: std::rc::Rc<dyn Fn(&Value) -> bool>) {}
    /// Custom native editors share the host's text-focus and paste routing.
    fn text_input(&self) -> bool {
        false
    }
    /// Opt in to the host's native input method rather than a compatibility service.
    fn native_ime(&self) -> bool { false }
    fn set_composition(&mut self, _composition: ImeComposition) {}
    fn paste(&mut self, _text: &str) -> Option<Value> {
        None
    }
    fn blur(&mut self) {}
    fn pixels(&self, _id: &str) -> Option<(usize, usize, &[u8])> {
        None
    }
    /// Transfer an already rendered opaque premultiplied ARGB frame without a UI-thread
    /// copy or conversion. The scene becomes its sole owner.
    fn take_raster(&mut self, _id: &str) -> Option<(usize, usize, Vec<u32>)> {
        None
    }
    /// Optional window-level keyboard input (e.g. Calculator). Fields keep
    /// their existing editing path; None leaves the key with the shell.
    fn key(&mut self, _key: &str, _chr: &str, _flags: i32) -> Option<Value> {
        None
    }
    /// A key with what the plain form drops (see `KeyFacts`). Apps that care (a terminal)
    /// override this; the others see `key`, with Shift back among the flags (1).
    fn key_event(&mut self, key: &str, chr: &str, flags: i32, facts: &KeyFacts) -> Option<Value> {
        self.key(key, chr, flags | i32::from(facts.shift))
    }
}
