//! Files' own symbols, composed from compositor views: no icon theme, emoji font
//! or image asset is needed. Coordinates are fractions of the symbol's size.
use serde_json::{json, Value};

fn node(style: Value, children: Vec<Value>) -> Value {
    json!({"type":"view","style":style,"children":children})
}

struct Canvas<'a> {
    size: f64,
    color: &'a str,
    shapes: Vec<Value>,
}

impl Canvas<'_> {
    fn style(&self, x: f64, y: f64, w: f64, h: f64, radius: f64) -> Value {
        let s = self.size;
        json!({"position":"absolute","left":s*x,"top":s*y,"width":(s*w).max(1.),"height":(s*h).max(1.),"borderRadius":s*radius})
    }
    fn fill(&mut self, x: f64, y: f64, w: f64, h: f64, radius: f64) {
        let mut style = self.style(x, y, w, h, radius);
        style["backgroundColor"] = json!(self.color);
        self.shapes.push(node(style, vec![]));
    }
    fn outline(&mut self, x: f64, y: f64, w: f64, h: f64, radius: f64) {
        let mut style = self.style(x, y, w, h, radius);
        style["borderWidth"] = json!((self.size * 0.09).max(1.2));
        style["borderColor"] = json!(self.color);
        self.shapes.push(node(style, vec![]));
    }
    fn finish(self) -> Value {
        node(
            json!({"width":self.size,"height":self.size,"flexShrink":0}),
            self.shapes,
        )
    }
}

/// A symbol in one colour; `None` for a name this module does not draw.
pub fn symbol(name: &str, size: f64, color: &str) -> Option<Value> {
    let mut c = Canvas {
        size,
        color,
        shapes: Vec::new(),
    };
    match name {
        "grid" | "apps" => {
            for (x, y) in [(0.08, 0.08), (0.56, 0.08), (0.08, 0.56), (0.56, 0.56)] {
                c.fill(x, y, 0.36, 0.36, 0.1);
            }
        }
        "list" => {
            for y in [0.16, 0.44, 0.72] {
                c.fill(0.06, y, 0.14, 0.13, 0.05);
                c.fill(0.3, y, 0.64, 0.13, 0.05);
            }
        }
        "columns" => {
            for x in [0.06, 0.39, 0.72] {
                c.fill(x, 0.1, 0.23, 0.8, 0.07);
            }
        }
        "gallery" => {
            c.fill(0.06, 0.08, 0.88, 0.52, 0.09);
            for x in [0.06, 0.38, 0.7] {
                c.fill(x, 0.7, 0.24, 0.22, 0.06);
            }
        }
        "details" => {
            c.outline(0.04, 0.12, 0.92, 0.76, 0.16);
            c.fill(0.62, 0.2, 0.22, 0.6, 0.04);
        }
        "more" => {
            for x in [0.1, 0.42, 0.74] {
                c.fill(x, 0.42, 0.17, 0.17, 0.09);
            }
        }
        "home" => {
            // A roof in steps: views have no slanted edges.
            c.fill(0.38, 0.08, 0.24, 0.13, 0.05);
            c.fill(0.24, 0.2, 0.52, 0.13, 0.05);
            c.fill(0.08, 0.32, 0.84, 0.13, 0.05);
            c.outline(0.18, 0.42, 0.64, 0.5, 0.08);
        }
        "user" => {
            c.outline(0.04, 0.04, 0.92, 0.92, 0.46);
            c.fill(0.36, 0.23, 0.28, 0.28, 0.14);
            c.fill(0.22, 0.58, 0.56, 0.23, 0.115);
        }
        "desktop" | "computer" => {
            c.outline(0.04, 0.1, 0.92, 0.62, 0.1);
            c.fill(0.43, 0.72, 0.14, 0.14, 0.);
            c.fill(0.26, 0.84, 0.48, 0.1, 0.04);
        }
        "downloads" => {
            c.fill(0.43, 0.06, 0.14, 0.4, 0.04);
            c.fill(0.23, 0.42, 0.54, 0.11, 0.03);
            c.fill(0.31, 0.52, 0.38, 0.1, 0.03);
            c.fill(0.41, 0.61, 0.18, 0.1, 0.03);
            c.fill(0.1, 0.82, 0.8, 0.12, 0.05);
        }
        "documents" => {
            c.outline(0.16, 0.04, 0.68, 0.92, 0.12);
            for y in [0.34, 0.52, 0.7] {
                c.fill(0.32, y, 0.36, 0.08, 0.03);
            }
        }
        "pictures" => {
            c.outline(0.04, 0.1, 0.92, 0.8, 0.14);
            c.fill(0.24, 0.27, 0.18, 0.18, 0.09);
            c.fill(0.52, 0.5, 0.18, 0.1, 0.04);
            c.fill(0.38, 0.59, 0.46, 0.1, 0.04);
            c.fill(0.16, 0.68, 0.7, 0.12, 0.04);
        }
        "music" => {
            c.fill(0.34, 0.12, 0.11, 0.62, 0.);
            c.fill(0.78, 0.06, 0.11, 0.6, 0.);
            c.fill(0.34, 0.08, 0.55, 0.15, 0.03);
            c.fill(0.12, 0.62, 0.33, 0.28, 0.14);
            c.fill(0.56, 0.54, 0.33, 0.28, 0.14);
        }
        "videos" => {
            c.outline(0.04, 0.14, 0.92, 0.72, 0.16);
            c.fill(0.37, 0.34, 0.12, 0.32, 0.02);
            c.fill(0.49, 0.4, 0.11, 0.2, 0.02);
            c.fill(0.6, 0.45, 0.08, 0.1, 0.02);
        }
        "recent" => {
            c.outline(0.06, 0.06, 0.88, 0.88, 0.44);
            c.fill(0.45, 0.24, 0.1, 0.31, 0.04);
            c.fill(0.45, 0.46, 0.28, 0.1, 0.04);
        }
        "network" => {
            c.outline(0.04, 0.04, 0.92, 0.92, 0.46);
            c.outline(0.3, 0.04, 0.4, 0.92, 0.2);
            c.fill(0.08, 0.45, 0.84, 0.09, 0.);
        }
        _ => return None,
    }
    Some(c.finish())
}

/// The colour each place keeps in the sidebar.
fn place_color(name: &str) -> &'static str {
    match name {
        "home" => "#f09a52",
        "user" => "#70aaff",
        "desktop" => "#35b8d6",
        "downloads" => "#58bf7a",
        "documents" => "#5c97f0",
        "pictures" => "#c07ae0",
        "music" => "#2fc2ad",
        "videos" => "#e8727c",
        _ => "#9a9ca3",
    }
}

/// `place-<name>`: a sidebar place in its own colour.
pub fn place(name: &str, size: f64) -> Option<Value> {
    let name = name.strip_prefix("place-")?;
    symbol(name, size, place_color(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_toolbar_symbol_and_place_is_drawn_inside_its_box() {
        let names = [
            "grid", "list", "columns", "gallery", "details", "more", "home", "desktop",
            "computer", "downloads", "documents", "pictures", "music", "videos", "recent",
            "network", "apps", "user",
        ];
        for name in names {
            let art = symbol(name, 20., "#fff").unwrap_or_else(|| panic!("no symbol {name}"));
            for shape in art["children"].as_array().unwrap() {
                let at = |key: &str| shape["style"][key].as_f64().unwrap();
                assert!(at("left") + at("width") <= 20.01, "{name} is too wide");
                assert!(at("top") + at("height") <= 20.01, "{name} is too tall");
            }
        }
        assert!(place("place-music", 20.).is_some());
        assert!(place("folder", 20.).is_none());
        assert!(symbol("missing", 20., "#fff").is_none());
    }
}
