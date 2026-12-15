//! Monitor palette. The mode follows the system theme sent by the host; data colors
//! stay the same in both modes so a series keeps its meaning.
use serde_json::Value;
/// Borrow facts and native colors independently, without constructing a JSON overlay.
pub struct Context<'a> { facts: &'a Value, colors: Option<&'a Value> }
impl<'a> Context<'a> {
    pub fn new(facts: &'a Value, colors: Option<&'a Value>) -> Self { Self { facts, colors } }
}
impl std::ops::Index<&str> for Context<'_> {
    type Output = Value;
    fn index(&self, key: &str) -> &Value {
        if key == "theme" { self.colors.unwrap_or(&self.facts[key]) } else { &self.facts[key] }
    }
}

pub use axia_native::axia_libs::surfaces::Palette;
pub const KERNEL: &str = "#e5484d";
pub const APPS: &str = "#f5b324";
pub const CACHE: &str = "#3b8ff6";
pub const FREE: &str = "#34c759";
pub const OTHER: &str = "#8e8e93";
pub const CPU: &str = "#d55bd6";
pub const DISK: &str = "#2cc9b5";
pub const RX: &str = "#3b8ff6";
pub const TX: &str = "#f5853d";
pub fn rgba(hex: &str) -> [u8; 4] {
    let h = hex.trim_start_matches('#');
    let byte = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("ff"), 16).unwrap_or(255);
    [
        byte(0),
        byte(2),
        byte(4),
        if h.len() >= 8 { byte(6) } else { 255 },
    ]
}
pub fn palette(context: &Context<'_>) -> Palette {
    axia_native::axia_libs::surfaces::palette(&context["theme"])
}