//! What the Overview shows: the windows of the desktop in view (or of one app) as miniatures in a grid
//! under the strip of desktops, from the session's own state. The Overview used to work this out in
//! `sdk/overview.jsx` from its mirror of the windows; the rules are the same:
//!   - the theme's own panels (builtin apps) stay out, and so do fullscreen and picture-in-picture windows
//!     and the windows of other desktops;
//!   - a maximized window is drawn at the size of the work area of its display, the others at their own;
//!   - the strip takes the top of the work area (or 14 px, with no strip), and the grid the rest.
use crate::winmodel::{OVERVIEW_GRID, Rect, WindowState};
use axia_native::windows::{launcher_identity, WindowRef};
use serde_json::{json, Map, Value};
use std::collections::HashMap;

/// What the model reads besides the windows, all of it the session's.
pub struct Inputs<'a> {
    /// The apps the shell knows (`builtin`, `package`, `isolated`…) and the installed Linux ones.
    pub registry: &'a [Value],
    pub catalog: &'a [Value],
    /// The physical displays (`x`, `y`, `w`, `h`, `main`).
    pub displays: &'a [Value],
    /// The profile's Dock preferences and `menuBarAllDisplays`, which shape the work area.
    pub prefs: &'a Value,
    pub rtl: bool,
}

fn rect(display: &Value) -> Option<Rect> {
    Rect::from_value(display)
}

/// The work area of a display: its bar and, on the main one, the Dock.
fn work_area(i: &Inputs, display: &Value) -> Rect {
    let Some(frame) = rect(display) else { return Rect::default() };
    if ![frame.x, frame.y, frame.w, frame.h].iter().all(|v| v.is_finite()) || frame.w <= 0. || frame.h <= 0. { return frame; }
    let area = crate::window_policy::work_area(
        crate::window_policy::Rect { x: frame.x, y: frame.y, w: frame.w, h: frame.h },
        display["main"] == true, i.prefs["dockSize"].as_f64(), i.prefs["dockPosition"].as_str(),
        i.prefs["dockAutohide"] == true, i.prefs["menuBarAllDisplays"] == true,
    );
    // The compatibility response could not represent infinite coordinates.
    if ![area.x, area.y, area.w, area.h].iter().all(|v| v.is_finite()) { frame }
    else { Rect::new(area.x, area.y, area.w, area.h) }
}

fn main_display<'a>(i: &Inputs<'a>) -> Option<&'a Value> {
    i.displays.iter().find(|d| d["main"] == true).or_else(|| i.displays.first())
}

/// The display a frame is mostly on, else the one under its centre, else the main one.
fn display_for<'a>(i: &Inputs<'a>, frame: Rect) -> Option<&'a Value> {
    let mut best = None;
    let mut area = 0.;
    for d in i.displays {
        let Some(r) = rect(d) else { continue };
        let (w, h) = ((frame.x + frame.w).min(r.x + r.w) - frame.x.max(r.x), (frame.y + frame.h).min(r.y + r.h) - frame.y.max(r.y));
        if w > 0. && h > 0. && w * h > area {
            area = w * h;
            best = Some(d);
        }
    }
    best.or_else(|| {
        let (cx, cy) = (frame.x + frame.w / 2., frame.y + frame.h / 2.);
        i.displays.iter().find(|d| rect(d).is_some_and(|r| cx >= r.x && cx < r.x + r.w && cy >= r.y && cy < r.y + r.h))
    }).or_else(|| main_display(i))
}

/// `{app, list: [ids], places: {id: {x, y, w, h, scale, ly, lh}}, strip, area}`, or null with no display.
pub fn compute(state: &WindowState, i: &Inputs, app: Option<&str>) -> Value {
    let Some(main) = main_display(i) else { return Value::Null };
    let (area, display) = (work_area(i, main), rect(main).unwrap_or_default());
    let builtin = |id: &str| i.registry.iter().any(|a| a["id"] == id && a["builtin"] == true);
    let mut list = Vec::new();
    let mut frames = Vec::new();
    for w in state.windows() {
        let linux = w.id().starts_with("linux#");
        if (!linux && builtin(w.app())) || w.fullscreen() || w.pip() || w.desktop() != state.active_desktop() {
            continue;
        }
        if let Some(app) = app {
            let at = WindowRef { id: w.id(), app: w.app(), title: w.title(), args: w.args() };
            if launcher_identity(&at, i.registry, i.catalog) != app {
                continue;
            }
        }
        let own = w.frame();
        let drawn = if w.maximized() { display_for(i, own).map_or(own, |d| work_area(i, d)) } else { own };
        frames.push((drawn.w, drawn.h));
        list.push(w.id().to_owned());
    }
    let desktops = state.desktops();
    let strip = if app.is_some() {
        Value::Null
    } else {
        let aspect = display.w / display.h.max(1.);
        crate::winmodel::overview_strip(&json!(desktops), area, &json!({"aspect": aspect, "canAdd": desktops.len() < crate::winmodel::MAX_DESKTOPS, "rtl": i.rtl}))
    };
    let top = strip["h"].as_f64().unwrap_or(14.);
    let below = Rect::new(area.x, area.y + top, area.w, area.h - top);
    let mut places = Map::new();
    for (id, place) in list.iter().zip(crate::winmodel::grid(&frames, below, &OVERVIEW_GRID)) {
        places.insert(id.clone(), place.to_value());
    }
    // a window the grid had no room for isn't listed
    list.retain(|id| places.contains_key(id));
    json!({"app": app, "list": list, "places": places, "strip": strip, "area": area.to_value()})
}

struct IconCatalog<'a> {
    registry: HashMap<&'a str, &'a Value>,
    catalog: &'a [Value],
}
impl<'a> IconCatalog<'a> {
    fn new(metadata: &'a Value) -> Option<Self> {
        let registry = metadata["registry"].as_array()?.iter().filter_map(|app|app["id"].as_str().map(|id|(id,app))).collect();
        Some(Self { registry, catalog: metadata["catalog"].as_array()? })
    }
}

/// The descriptor follows windowIconFacts: packages take precedence over matching Linux desktop files.
fn thumbnail_icon(w: &crate::winmodel::Window<'_>, metadata: &IconCatalog<'_>) -> Option<Value> {
    let lookup = |id: &str| metadata.registry.get(id.split('#').next().unwrap_or_default()).copied();
    let app_id = w.args()["appId"].as_str().unwrap_or("");
    let app = lookup(w.id());
    let selected = if w.id().starts_with("linux#") {
        lookup(app_id).filter(|app| (app["package"] == true || app["isolated"] == true) && app["icon"] == true)
            .or_else(||metadata.catalog.iter().find(|app| app["kind"] == "linux" &&
                axia_native::windows::matches_desktop(app_id,app["desktopId"].as_str().unwrap_or(""),app["wmClass"].as_str().unwrap_or(""))))
    } else { app.filter(|app|app["icon"] == true) };
    if let Some(selected) = selected {
        let descriptor = selected.get("iconData").filter(|value|value.is_object())?;
        if descriptor["kind"] == "app" && selected["nativeIcon"] != true {
            let app = lookup(app_id).or(app).unwrap_or(selected);
            return Some(json!({"kind":"app","id":app["id"],"name":app["name"]}));
        }
        return Some(descriptor.clone());
    }
    let name = if !w.id().starts_with("linux#") { w.id() } else if !app_id.is_empty() { app_id }
        else if !w.title().is_empty() { w.title() } else { "Linux" };
    Some(json!({"kind":"letter","name":name}))
}

/// The chrome uses the same window order, titles and icon descriptors as the session's model.
pub(crate) fn add_native_chrome(layout: &mut Value, state: &WindowState, facts: Option<&crate::winmodel::Facts>, metadata: &Value) {
    let Some(list) = layout.get("list").and_then(Value::as_array) else { return; };
    let Some(places) = layout.get("places").and_then(Value::as_object) else { return; };
    let icons = IconCatalog::new(metadata);
    let windows: Vec<Value> = list.iter().filter_map(|id| {
        let id = id.as_str()?;
        let window = state.window(id)?;
        let place = places.get(id)?;
        let mut out = json!({"id":id,"x":place["x"],"y":place["y"],"w":place["w"],"h":place["h"],
            "ly":place["ly"],"lh":place["lh"],"maximized":window.maximized()});
        if !window.title().is_empty() { out["title"] = json!(window.title()); }
        else if let Some(icons) = &icons {
            let app = icons.registry.get(id.split('#').next().unwrap_or_default());
            out["title"] = json!(app.and_then(|app|app["name"].as_str()).unwrap_or(""));
        }
        if let Some(icon) = icons.as_ref().and_then(|icons|thumbnail_icon(&window,icons)) { out["icon"] = icon; }
        Some(out)
    }).collect();
    layout["nativeChrome"] = json!(windows);
    layout["nativeViewModel"] = json!(true);
    layout["nativeViewTheme"] = json!(true);
    layout["nativeViewLive"] = json!(true);
    layout["nativeBackdrop"] = json!(true);
    layout["nativePlaceholder"] = json!(true);
    if let Some(facts) = facts { add_strip_miniatures(layout,state,facts,icons.as_ref()); }
}

/// Desktop thumbnails use the same authoritative windows and theme work areas as the window frames.
fn add_strip_miniatures(layout: &mut Value, state: &WindowState, facts: &crate::winmodel::Facts, icons: Option<&IconCatalog<'_>>) {
    let Some(main) = facts.main_bounds() else { return; };
    let Some(cards) = layout.get_mut("strip").and_then(|strip|strip.get_mut("cards")).and_then(Value::as_array_mut) else { return; };
    for card in cards {
        let Some(desktop) = card["id"].as_i64() else { continue; };
        let scale = card["w"].as_f64().unwrap_or(0.) / main.w.max(1.);
        let windows: Vec<Value> = state.windows().filter(|w| {
            !w.minimized() && !w.pip() && !w.fullscreen() && w.desktop() == desktop &&
                (w.id().starts_with("linux#") || !facts.builtin(w.id().split('#').next().unwrap_or_default()))
        }).map(|w| {
            let frame = w.frame();
            let frame = if w.maximized() { facts.work(facts.display_for(frame)).unwrap_or(frame) } else { frame };
            let mut out = json!({"id":w.id(),"x":(frame.x-main.x)*scale,"y":(frame.y-main.y)*scale,
                "w":(frame.w*scale).max(10.),"h":(frame.h*scale).max(8.)});
            if let Some(icon) = icons.and_then(|icons|thumbnail_icon(&w,icons)) { out["icon"] = icon; }
            out
        }).collect();
        card["windows"] = json!(windows);
    }
}

/// Snap Assist borrows the authoritative windows and uses the theme's current display facts.
pub(crate) fn compute_assist(state: &WindowState, facts: &crate::winmodel::Facts, id: &str,
    zone: &str, display_id: &Value, layout: &[Value]) -> Value {
    use crate::snap::{self, SnapRect, Zone};
    let Some(zone) = Zone::from_name(zone) else { return Value::Null };
    let Some(display) = facts.display_index(display_id) else { return Value::Null };
    let Some(snapped) = state.window(id) else { return Value::Null };
    if snapped.snapped() != Some(zone.name()) || (!snapped.pip() && snapped.desktop() != state.active_desktop()) {
        return Value::Null;
    }
    let occupied: Vec<Zone> = state.windows().filter(|w| w.id() != id && !w.minimized() && !w.fullscreen() && !w.pip()
        && w.desktop() == state.active_desktop() && facts.display_for(w.frame()) == Some(display))
        .filter_map(|w| w.snapped().and_then(Zone::from_name)).collect();
    let layout: Vec<Zone> = layout.iter().filter_map(|v| v.as_str().and_then(Zone::from_name)).collect();
    let Some(target) = snap::assist_zones(zone, &layout, &occupied).first().copied() else { return Value::Null };
    let Some(work) = facts.work(Some(display)) else { return Value::Null };
    let target_area = snap::zone_rect(target, SnapRect::new(work.x,work.y,work.w,work.h));
    let area = Rect::new(target_area.x,target_area.y,target_area.w,target_area.h);
    let candidates: Vec<_> = state.windows().rev().filter(|w| {
        let builtin = facts.builtin(w.id().split('#').next().unwrap_or_default());
        (!builtin || w.id().starts_with("linux#")) && w.id() != id && !w.fullscreen() && !w.pip()
            && w.desktop() == state.active_desktop()
            && !(w.snapped().is_some() && facts.display_for(w.frame()) == Some(display))
    }).take(12).collect();
    let frames: Vec<_> = candidates.iter().map(|w| {
        let frame = w.frame();
        let shown = if w.maximized() { facts.work(facts.display_for(frame)).unwrap_or(frame) } else { frame };
        (shown.w,shown.h)
    }).collect();
    let places = crate::winmodel::grid(&frames,area,&crate::winmodel::ASSIST_GRID);
    if places.is_empty() { return Value::Null; }
    let list: Vec<_> = candidates.iter().take(places.len()).map(|w|w.id()).collect();
    let places: Map<String,Value> = candidates.iter().zip(places).map(|(w,p)|(w.id().into(),p.to_value())).collect();
    json!({"app":null,"list":list,"places":places,"strip":null,"area":area.to_value(),"target":target.name()})
}

#[cfg(test)]
#[path = "overview_model_tests.rs"]
mod tests;
