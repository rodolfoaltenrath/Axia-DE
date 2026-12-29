//! Dock hover policy, session window selection and aggregate capture budget.
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::{c_char, CStr, CString},
};
const OPEN_MS: f64 = 140.;
const LEAVE_MS: f64 = 300.;
const CAPTURE_MS: f64 = 1000. / 20.;
#[derive(Clone, Copy, PartialEq, Eq)]
struct ImageTarget { node: i32, generation: Option<u64> }

/// Select the same last 128 non-PiP windows as the Dock, newest first. Until
/// the catalog has been synchronized, the compatibility host must select them.
pub(crate) fn window_ids(state: &crate::winmodel::WindowState, metadata: &Value, key: &str) -> Option<Vec<String>> {
    let registry = metadata["registry"].as_array()?;
    let catalog = metadata["catalog"].as_array()?;
    Some(state.windows().rev().filter(|window| {
        if window.pip() { return false; }
        let at = axia_native::windows::WindowRef { id:window.id(), app:window.id().split('#').next().unwrap_or_default(), title:window.title(), args:window.args() };
        let identity = axia_native::windows::launcher_identity(&at, registry, catalog);
        let dock = if identity.starts_with("linux:") { identity }
            else {
                let package = registry.iter().find(|app|app["id"] == identity)
                    .is_some_and(|app|app["builtin"] != true && app["package"] == true);
                crate::launcher::dock_model::typed_identity(&identity, package).unwrap_or(identity)
            };
        dock == key
    }).take(128).map(|window|window.id().to_owned()).collect())
}
#[derive(Default)]
struct Preview {
    key: String,
    activated: String,
    since: f64,
    left: Option<f64>,
    open: bool,
    page: usize,
    pages: usize,
    capacity: usize,
    anchor: Option<(f64, f64)>,
    signatures: HashMap<i32, u64>,
    cards: Vec<Value>,
    images: HashMap<String, ImageTarget>,
    cursor: usize,
    next_capture: f64,
    interval: f64,
    cost: f64,
    last_poll: Option<Value>,
    sources: HashMap<i32,u64>,
    native_scheduler: bool,
    hover_armed: bool,
    hover_ready: bool,
    native_outside: bool,
    native_escape: bool,
    bounds: Option<(f64,f64,f64,f64)>,
}
impl Preview {
    fn clear_interaction(&mut self) {
        // Opening another app must not bypass a slow GPU's aggregate cooldown.
        *self = Self {
            activated: std::mem::take(&mut self.activated),
            images: std::mem::take(&mut self.images),
            cursor: self.cursor,
            next_capture: self.next_capture,
            interval: self.interval,
            cost: self.cost,
            ..Self::default()
        };
    }
    fn update(&mut self, v: &Value, now: f64) -> Value {
        let key = v["key"].as_str().unwrap_or("");
        // A disabled preview still observes real pointer departures. Its empty
        // effective key alone cannot distinguish a departure from fullscreen.
        if let Some(hover) = v["hoverKey"].as_str() {
            if self.activated != hover {
                self.activated.clear();
            }
        }
        if v["op"] == "activate" {
            self.clear_interaction();
            self.activated = key.chars().take(1024).collect();
            return json!({"open":false,"pending":false});
        }
        if v["op"] == "dismiss" {
            self.clear_interaction();
            return json!({"open":false,"pending":false});
        }
        if !self.activated.is_empty() {
            if self.activated == key {
                return json!({"open":false,"pending":false});
            }
            self.activated.clear();
        }
        let inside = v["inside"].as_bool().unwrap_or(false);
        if !key.is_empty() {
            if self.key != key {
                self.clear_interaction();
                self.key = key.chars().take(1024).collect();
                self.since = now;
                self.interval = self.interval.max(CAPTURE_MS);
            }
            self.left = None;
        } else if !inside {
            let left = *self.left.get_or_insert(now);
            if !self.open || now - left >= LEAVE_MS {
                self.clear_interaction();
            }
        } else {
            self.left = None;
        }
        let empty = vec![];
        let all = v["windows"].as_array().unwrap_or(&empty);
        if self.key.is_empty() || all.is_empty() {
            self.open = false;
            return json!({"open":false,"pending":false});
        }
        if !self.open && now - self.since >= OPEN_MS {
            self.open = true;
        }
        if !self.open {
            return json!({"open":false,"pending":true,"waitMs":(OPEN_MS-(now-self.since)).max(1.)});
        }
        let number = |key: &str, fallback: f64| {
            v[key]
                .as_f64()
                .filter(|n| n.is_finite())
                .unwrap_or(fallback)
        };
        let aw = number("aw", 1366.).clamp(160., 32768.);
        let ah = number("ah", 768.).clamp(120., 32768.);
        let ax = number("ax", 0.);
        let ay = number("ay", 0.);
        let side = v["side"].as_str().unwrap_or("bottom");
        // Keep side docks' panels inside the space between the Dock and the far edge.
        let x = number("x", ax + aw / 2.);
        let y = number("y", ay + ah - 80.);
        // Hold the opening position as Dock magnification settles under the pointer.
        let (x, y) = *self.anchor.get_or_insert((x, y));
        let room_w = if side == "left" {
            ax + aw - x - 12.
        } else if side == "right" {
            x - ax - 12.
        } else {
            aw - 24.
        };
        let room_h = if side == "bottom" {
            y - ay - 32.
        } else {
            ah - 56.
        };
        let card_w = ((room_w - 24.).max(72.)).min(232.);
        let image_h = (card_w * 0.61).min((room_h - 72.).max(36.));
        let capacity = (((room_w - 16.) / (card_w + 8.)).floor() as usize).clamp(1, 4);
        let pages = all.len().div_ceil(capacity).max(1);
        self.pages = pages;
        self.capacity = capacity;
        if v["op"] == "page" {
            self.page = if v["back"].as_bool().unwrap_or(false) {
                (self.page + pages - 1) % pages
            } else {
                (self.page + 1) % pages
            };
        }
        self.page = self.page.min(pages - 1);
        let cards: Vec<Value> = all
            .iter()
            .skip(self.page * capacity)
            .take(capacity)
            .map(|window| {
                let mut card = window.clone();
                let dimension = |key: &str, fallback: f64| window[key].as_f64()
                    .filter(|n| n.is_finite() && *n > 0.).unwrap_or(fallback);
                let w = dimension("width", card_w);
                let h = dimension("height", image_h);
                let scale = (card_w / w).min(image_h / h);
                card["imageWidth"] = json!((w * scale).max(1.));
                card["imageHeight"] = json!((h * scale).max(1.));
                card["width"] = json!((w * scale).clamp(72., card_w));
                card
            })
            .collect();
        self.cards = cards.clone();
        let width = 16. + cards.iter().map(|c| c["width"].as_f64().unwrap() + 8.).sum::<f64>() - 8.;
        let tallest = cards.iter().map(|c| c["imageHeight"].as_f64().unwrap()).fold(0., f64::max);
        let height = 16. + tallest + 30. + if pages > 1 { 28. } else { 0. };
        let left = if side == "left" {
            x
        } else if side == "right" {
            x - width
        } else {
            x - width / 2.
        };
        let top = if side == "bottom" {
            y - height
        } else {
            y - height / 2.
        };
        self.signatures.retain(|node, _| {
            cards.iter().any(|c| {
                c["node"].as_i64() == Some(*node as i64)
                    || c["surface"]
                        .as_i64()
                        .filter(|s| *s > 0)
                        .map(|s| s | 0x40000000)
                        == Some(*node as i64)
            })
        });
        json!({"open":true,"pending":false,"key":self.key,"cards":cards,"page":self.page,"pages":pages,
            "left":left.clamp(ax + 4., (ax + aw - width - 4.).max(ax + 4.)),
            "top":top.clamp(ay + 30., (ay + ah - height - 4.).max(ay + 30.)),
            "width":width,"height":height,"cardWidth":card_w,"imageHeight":image_h})
    }
    fn due(&mut self, source: i32, signature: u64, now: f64, force: bool) -> bool {
        if !self.open
            || source <= 0
            || now < self.next_capture
            || (!force && self.signatures.get(&source) == Some(&signature))
        {
            return false;
        }
        self.signatures.insert(source, signature);
        let period = self.interval.max(CAPTURE_MS);
        // Space captures from their actual start. Recovering a previous deadline
        // after a late wake-up would bunch captures together instead of staying smooth.
        self.next_capture = now + period;
        true
    }
    fn bind_image(&mut self, input: &Value) {
        let Some(id) = input["window"].as_str().filter(|id| !id.is_empty() && id.len() <= 512) else { return; };
        let target = input["node"].as_i64().and_then(|v| i32::try_from(v).ok()).unwrap_or(0);
        if target <= 0 { self.images.remove(id); }
        else if self.images.contains_key(id) || self.images.len() < 128 { self.images.insert(id.to_owned(), ImageTarget { node:target, generation:None }); }
    }
    /// A click must still describe the page that produced its scene nodes.
    fn matches_view(&self, view: &Value) -> bool {
        self.open && view["open"] == true && view["key"].as_str() == Some(self.key.as_str())
            && view["page"].as_u64() == Some(self.page as u64) && view["pages"].as_u64() == Some(self.pages as u64)
            && view["cards"].as_array().is_some_and(|cards| cards.len() == self.cards.len()
                && cards.iter().zip(&self.cards).all(|(a,b)|a["id"].is_string() && a["id"]==b["id"]))
    }
    fn remember(&mut self, v:&Value, out:&Value) {
        self.bounds=if out["open"]==true {
            out["left"].as_f64().zip(out["top"].as_f64()).zip(out["width"].as_f64().zip(out["height"].as_f64()))
                .map(|((x,y),(w,h))|(x,y,w,h))
        } else {None};
        if out["open"] != true && out["pending"] != true { self.last_poll=None; self.sources.clear(); return; }
        let mut poll=v.clone();
        poll["op"]=json!("poll");
        self.last_poll=Some(poll);
        if self.native_scheduler { self.remember_sources(); }
    }
    fn remember_sources(&mut self) {
        self.sources.clear();
        for window in self.last_poll.as_ref().and_then(|v|v["windows"].as_array()).into_iter().flatten() {
            let Some(node)=window["node"].as_i64().and_then(|n|i32::try_from(n).ok()).filter(|n|*n>0) else {continue;};
            if let Some(generation)=crate::runtime::native::generation(node) { self.sources.insert(node,generation); }
        }
    }
    fn candidate(&self, offset: usize) -> Option<(usize, Capture)> {
        if !self.open || offset >= self.cards.len() { return None; }
        let index = (self.cursor + offset) % self.cards.len();
        let card = &self.cards[index];
        if card["protected"] == true { return None; }
        let target = *self.images.get(card["id"].as_str()?)?;
        if target.generation.is_some_and(|generation| crate::runtime::native::generation(target.node) != Some(generation)) { return None; }
        let raw_surface = card["surface"].as_i64().unwrap_or(0);
        let surface = if raw_surface == 0 { None } else { Some(i32::try_from(raw_surface).ok().filter(|v| *v > 0 && *v < 0x40000000)?) };
        let source = surface.or_else(|| card["node"].as_i64().and_then(|v| i32::try_from(v).ok()).filter(|v| *v > 0))?;
        let dimension = |field: &str, max: f64| card[field].as_f64().filter(|v| v.is_finite() && *v > 0. && v.ceil() <= max).map(|v| v.ceil() as i32);
        Some((index, Capture { source, target:target.node, width: dimension("imageWidth",384.)?, height: dimension("imageHeight",256.)?, surface: surface.is_some() as i32 }))
    }
    fn done(&mut self, cost: f64, now: f64) {
        self.cost = if self.cost == 0. {
            cost
        } else {
            self.cost * 0.75 + cost * 0.25
        };
        // Target <= 3% of one UI thread, with an immediate backoff after a slow readback.
        let budget = (self.cost.max(cost) * 34.).min(1000.);
        self.interval = budget.max(CAPTURE_MS);
        // Measure periods from capture start: adding the readback duration to
        // every period would keep even inexpensive captures below the target.
        self.next_capture = self.next_capture.max(now - cost + budget);
    }
    fn wait(&self, now: f64) -> f64 {
        let capture = if self.next_capture > now {
            self.next_capture - now
        } else {
            // Unchanged content must not turn an expired deadline into a spin.
            self.interval.max(CAPTURE_MS)
        };
        // Capture backoff must never postpone the pointer's dismissal deadline.
        self.left.map_or(capture, |left| capture.min((left + LEAVE_MS - now).max(1.)))
    }
    fn finish(&mut self, source: i32, cost: f64, now: f64, success: bool) {
        self.done(cost, now);
        if !success {
            // Keep the prior thumbnail, but do not acknowledge content that
            // failed to reach it. Retry after the normal aggregate cooldown.
            self.signatures.remove(&source);
        }
    }
}
thread_local! { static STATES: RefCell<(u32, HashMap<u32, Preview>)> = RefCell::new((0, HashMap::new())); }
/// Native hosts bind a generation as well as a node ID so stale unmounts cannot
/// remove a newer host's image after the compositor recycles an ID.
pub(crate) fn native_image(handle: u32, window: &str, node: i32, generation: u64, bind: bool) {
    let _ = STATES.try_with(|states| {
        let mut states = states.borrow_mut();
        let Some(preview) = states.1.get_mut(&handle) else { return; };
        let target = ImageTarget { node, generation:Some(generation) };
        if bind {
            if !window.is_empty() && window.len() <= 512 && node > 0 && (preview.images.contains_key(window) || preview.images.len() < 128) {
                preview.images.insert(window.to_owned(), target);
            }
        } else if preview.images.get(window) == Some(&target) {
            preview.images.remove(window);
        }
    });
}
/// Update only the page currently presented by this native host. The caller
/// verifies that the session and catalog still describe the displayed data.
pub(crate) fn native_page(handle:u32, view:&Value, back:bool, windows:usize) -> bool {
    STATES.with(|states| {
        let mut states=states.borrow_mut();
        let Some(preview)=states.1.get_mut(&handle).filter(|p|p.matches_view(view) && p.capacity>0
            && p.pages>1 && windows.div_ceil(p.capacity).max(1)==p.pages) else {return false;};
        preview.page=if back {(preview.page+preview.pages-1)%preview.pages} else {(preview.page+1)%preview.pages};
        true
    })
}
pub(crate) fn native_dismiss_card(handle:u32, view:&Value, id:&str) -> bool {
    STATES.with(|states| {
        let mut states=states.borrow_mut();
        let Some(preview)=states.1.get_mut(&handle).filter(|p|p.matches_view(view) && p.cards.iter().any(|card|card["id"]==id)) else {return false;};
        preview.clear_interaction();
        true
    })
}
pub(crate) fn native_start(handle:u32) -> bool {
    STATES.with(|states| {
        let mut states=states.borrow_mut();
        let Some(preview)=states.1.get_mut(&handle).filter(|p|p.open && p.last_poll.is_some()) else { return false; };
        preview.native_scheduler=true;
        preview.remember_sources();
        true
    })
}
pub(crate) fn native_stop(handle:u32) {
    let _=STATES.try_with(|states| {
        if let Some(preview)=states.borrow_mut().1.get_mut(&handle) {preview.native_scheduler=false;preview.sources.clear();}
    });
}
pub(crate) fn native_dismiss_enabled(handle:u32, outside:bool, escape:bool) {
    STATES.with(|states| if let Some(preview)=states.borrow_mut().1.get_mut(&handle) {
        preview.native_outside=outside && preview.native_scheduler;
        preview.native_escape=escape && preview.native_scheduler;
    });
}
/// Dismiss one eligible panel without consuming Escape for other listeners.
#[no_mangle]
pub extern "C" fn axia_dock_preview_escape()->u32 {
    STATES.with(|states| {
        let mut states=states.borrow_mut();
        let Some((&id,preview))=states.1.iter_mut().find(|(_,p)|p.open && p.native_scheduler && p.native_escape) else {return 0;};
        preview.clear_interaction();
        id
    })
}
/// A press is outside the displayed rectangle, including its exclusive right
/// and bottom edges. Return one dismissed handle; the caller drains all eight.
#[no_mangle]
pub extern "C" fn axia_dock_preview_outside(x:f64,y:f64)->u32 {
    if !x.is_finite() || !y.is_finite() {return 0;}
    STATES.with(|states| {
        let mut states=states.borrow_mut();
        let Some((&id,preview))=states.1.iter_mut().find(|(_,p)|p.open && p.native_scheduler && p.native_outside &&
            p.bounds.is_some_and(|(left,top,width,height)|x<left || x>=left+width || y<top || y>=top+height)) else {return 0;};
        preview.clear_interaction();
        id
    })
}
pub(crate) fn native_delay(handle:u32,now:f64) -> Option<f64> {
    STATES.with(|states| states.borrow().1.get(&handle).filter(|p|p.native_scheduler && p.open).map(|p|p.wait(now)))
}
/// The native panel owns its hover while it schedules its own lifetime.
pub(crate) fn native_inside(handle:u32, inside:bool, now:f64) -> Option<bool> {
    STATES.with(|states| {
        let mut states=states.borrow_mut();
        let preview=states.1.get_mut(&handle).filter(|p|p.native_scheduler && p.open)?;
        let poll=preview.last_poll.as_ref()?;
        if (poll["inside"]==true)==inside {return Some(false);}
        let mut poll=poll.clone();
        poll["inside"]=json!(inside);
        let out=preview.update(&poll,now);
        preview.remember(&poll,&out);
        Some(true)
    })
}
/// The deadline only wakes the adapter, which rechecks the current pointer and
/// window bindings before opening. Never retain stale JS facts as an action.
pub(crate) fn hover_tick(now:f64) {
    STATES.with(|states| for preview in states.borrow_mut().1.values_mut() {
        if preview.hover_armed && now >= preview.since + OPEN_MS {
            preview.hover_armed=false;
            preview.hover_ready=true;
        }
    });
}
pub(crate) fn hover_delay(now:f64) -> Option<f64> {
    STATES.with(|states| states.borrow().1.values().filter(|p|p.hover_armed)
        .map(|p|(p.since+OPEN_MS-now).max(0.)).reduce(f64::min))
}
pub(crate) fn hover_pending() -> bool {
    STATES.with(|states| states.borrow().1.values().any(|p|p.hover_ready))
}
#[no_mangle]
pub extern "C" fn axia_dock_preview_hover_take() -> u32 {
    STATES.with(|states| {
        let mut states=states.borrow_mut();
        let Some((&id,preview))=states.1.iter_mut().find(|(_,p)|p.hover_ready) else {return 0;};
        preview.hover_ready=false;
        id
    })
}
/// Advance grace time and retained dimensions without a JS timer. Stale source
/// IDs ask the adapter for fresh bindings before another capture is attempted.
pub(crate) fn native_tick(handle:u32, now:f64, fullscreen:bool) -> Option<(Value,bool)> {
    STATES.with(|states| {
        let mut states=states.borrow_mut();
        let preview=states.1.get_mut(&handle).filter(|p|p.native_scheduler && p.open)?;
        let mut poll=preview.last_poll.clone()?;
        if fullscreen { poll["op"]=json!("dismiss"); }
        let stale=preview.sources.iter().any(|(&node,&generation)|crate::runtime::native::generation(node)!=Some(generation));
        if stale && !fullscreen { return Some((Value::Null,true)); }
        if let Some(windows)=poll["windows"].as_array_mut() {
            for window in windows {
                let surface=window["surface"].as_i64().and_then(|n|i32::try_from(n).ok()).unwrap_or(0);
                let node=window["node"].as_i64().and_then(|n|i32::try_from(n).ok()).unwrap_or(0);
                let size=if surface>0 {surface_size(surface)} else {crate::runtime::native::frame(node).map(|r|(r.2 as f64,r.3 as f64))};
                if let Some((w,h))=size.filter(|(w,h)|*w>0. && *h>0. && w.is_finite() && h.is_finite()) {
                    window["width"]=json!(w);window["height"]=json!(h);
                }
            }
        }
        let out=preview.update(&poll,now);
        preview.remember(&poll,&out);
        Some((out,false))
    })
}
#[cfg(not(test))]
fn surface_size(id:i32) -> Option<(f64,f64)> {
    extern "C" { fn wl_preview_size(id:i32,w:*mut i32,h:*mut i32)->i32; }
    let (mut w,mut h)=(0,0);
    (unsafe {wl_preview_size(id,&mut w,&mut h)} != 0).then_some((w as f64,h as f64))
}
#[cfg(test)]
fn surface_size(_id:i32) -> Option<(f64,f64)> { None }
fn request(v: Value, now: f64) -> Value {
    STATES.with(|states| {
        let mut states = states.borrow_mut();
        if v["op"] == "create" {
            if states.1.len() >= 8 {
                return json!({"error":"preview limit"});
            }
            states.0 = states.0.wrapping_add(1).max(1);
            let id = states.0;
            states.1.insert(id, Preview::default());
            return json!({"id":id});
        }
        let id = v["id"].as_u64().unwrap_or(0) as u32;
        if v["op"] == "close" {
            states.1.remove(&id);
            return json!({});
        }
        states
            .1
            .get_mut(&id)
            .map(|s| {
                if v["op"] == "schedule" {
                    json!({"waitMs":s.wait(now)})
                } else if v["op"] == "hoverArm" {
                    let armed=!s.open && !s.key.is_empty() && s.last_poll.is_some();
                    s.hover_armed=armed;
                    s.hover_ready=false;
                    json!({"armed":armed})
                } else if v["op"] == "insideState" {
                    json!({"inside":s.last_poll.as_ref().is_some_and(|poll|poll["inside"]==true)})
                } else if v["op"] == "image" {
                    s.bind_image(&v);
                    json!({})
                } else {
                    s.hover_armed=false;
                    s.hover_ready=false;
                    let mut v=v;
                    if s.native_scheduler && v["inside"].is_null() {
                        v["inside"]=json!(s.last_poll.as_ref().is_some_and(|poll|poll["inside"]==true));
                    }
                    let out=s.update(&v, now);
                    s.remember(&v,&out);
                    out
                }
            })
            .unwrap_or(json!({"open":false,"pending":false}))
    })
}

/// A borrowed candidate for the compositor's synchronous capture call.
#[repr(C)]
pub struct Capture { source: i32, target: i32, width: i32, height: i32, surface: i32 }

// -1 means the page is exhausted, 0 means skip this slot, 1 provides a candidate.
#[no_mangle]
pub unsafe extern "C" fn axia_dock_preview_candidate(id: u32, offset: u32, out: *mut Capture, index: *mut u32) -> i32 {
    let (Some(out), Some(index)) = (out.as_mut(), index.as_mut()) else { return -1; };
    STATES.with(|states| {
        let states = states.borrow();
        let Some(preview) = states.1.get(&id).filter(|p| p.open && (offset as usize) < p.cards.len()) else { return -1; };
        let Some((at, capture)) = preview.candidate(offset as usize) else { return 0; };
        *out = capture;
        *index = at as u32;
        1
    })
}

#[no_mangle]
pub extern "C" fn axia_dock_preview_captured(id: u32, index: u32) {
    STATES.with(|states| {
        if let Some(preview) = states.borrow_mut().1.get_mut(&id).filter(|p| p.open && (index as usize) < p.cards.len()) {
            preview.cursor = (index as usize + 1) % preview.cards.len();
        }
    });
}
#[no_mangle]
pub extern "C" fn axia_dock_preview_reset() {
    STATES.with(|states| *states.borrow_mut() = (0, HashMap::new()));
}

// UI-thread only. C bounds input to 128 KiB and supplies a finite monotonic timestamp.
#[no_mangle]
pub unsafe extern "C" fn axia_dock_preview_request(input: *const c_char, now: f64) -> *mut c_char {
    if input.is_null() || !now.is_finite() {
        return std::ptr::null_mut();
    }
    let result = CStr::from_ptr(input)
        .to_str()
        .ok()
        .and_then(|s| serde_json::from_str(s).ok())
        .map(|v| request(v, now))
        .unwrap_or(json!({"error":"invalid preview request"}));
    CString::new(result.to_string()).unwrap().into_raw()
}
#[no_mangle]
pub unsafe extern "C" fn axia_dock_preview_free(value: *mut c_char) {
    if !value.is_null() {
        drop(CString::from_raw(value));
    }
}
#[no_mangle]
pub extern "C" fn axia_dock_preview_due(
    id: u32,
    source: i32,
    signature: u64,
    now: f64,
    force: i32,
) -> i32 {
    STATES.with(|states| {
        states
            .borrow_mut()
            .1
            .get_mut(&id)
            .map(|s| s.due(source, signature, now, force != 0) as i32)
            .unwrap_or(0)
    })
}
#[no_mangle]
pub extern "C" fn axia_dock_preview_finish(
    id: u32,
    source: i32,
    cost: f64,
    now: f64,
    success: i32,
) {
    STATES.with(|states| {
        if let Some(s) = states.borrow_mut().1.get_mut(&id) {
            s.finish(source, cost, now, success != 0);
        }
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_escape_only_dismisses_opted_in_live_panels() {
        axia_dock_preview_reset();
        let first=request(json!({"op":"create"}),0.)["id"].as_u64().unwrap() as u32;
        let second=request(json!({"op":"create"}),0.)["id"].as_u64().unwrap() as u32;
        let input=json!({"op":"poll","id":first,"key":"app:notes","aw":1000,"ah":700,
            "windows":[{"id":"notes#1","width":200,"height":100}]});
        let mut other=input.clone();other["id"]=json!(second);
        for poll in [&input,&other] {request(poll.clone(),0.);request(poll.clone(),200.);}
        assert!(native_start(first));assert!(native_start(second));
        native_dismiss_enabled(first,true,false);native_dismiss_enabled(second,false,true);
        assert_eq!(axia_dock_preview_escape(),second);
        assert_eq!(axia_dock_preview_escape(),0,"older adapters retain their Escape listener");
        native_dismiss_enabled(first,true,true);native_stop(first);
        assert_eq!(axia_dock_preview_escape(),0,"an unmounted host cannot dismiss");
        request(json!({"op":"close","id":first}),201.);
        request(json!({"op":"close","id":second}),201.);
    }
    #[test]
    fn native_outside_respects_displayed_bounds_capability_and_lifetime() {
        axia_dock_preview_reset();
        let id=request(json!({"op":"create"}),0.)["id"].as_u64().unwrap() as u32;
        let input=json!({"op":"poll","id":id,"key":"app:notes","inside":false,"aw":1000,"ah":700,
            "windows":[{"id":"notes#1","width":200,"height":100}]});
        request(input.clone(),0.);let state=request(input.clone(),200.);
        let (x,y,w,h)=(state["left"].as_f64().unwrap(),state["top"].as_f64().unwrap(),
            state["width"].as_f64().unwrap(),state["height"].as_f64().unwrap());
        assert!(native_start(id));
        assert_eq!(axia_dock_preview_outside(x-1.,y),0,"older adapters retain their listener");
        native_dismiss_enabled(id,true,false);
        assert_eq!(axia_dock_preview_outside(x,y),0,"top-left is inside");
        assert_eq!(axia_dock_preview_outside(x+w-0.01,y+h-0.01),0,"bottom-right interior is inside");
        assert_eq!(axia_dock_preview_outside(f64::NAN,y),0);
        assert_eq!(axia_dock_preview_outside(x+w,y),id,"the right edge is outside");
        assert_eq!(axia_dock_preview_outside(x+w,y),0,"a click dismisses each preview only once");
        request(input.clone(),300.);request(input,500.);assert!(native_start(id));
        native_dismiss_enabled(id,true,false);native_stop(id);
        assert_eq!(axia_dock_preview_outside(x,y+h),0,"unmounted native hosts cannot dismiss");
        request(json!({"op":"close","id":id}),501.);
    }
    #[test]
    fn native_panel_hover_survives_polls_and_transfers_to_the_legacy_host() {
        axia_dock_preview_reset();
        let id=request(json!({"op":"create"}),0.)["id"].as_u64().unwrap() as u32;
        let mut input=json!({"op":"poll","id":id,"key":"app:notes","hoverKey":"app:notes","inside":false,
            "aw":1000,"ah":700,"windows":[{"id":"notes#1","width":200,"height":100}]});
        request(input.clone(),0.);request(input.clone(),200.);
        assert!(native_start(id));
        assert_eq!(native_inside(id,true,210.),Some(true));
        assert_eq!(native_inside(id,true,211.),Some(false));
        input["key"]=json!("");input["hoverKey"]=json!("");input["inside"]=Value::Null;
        assert_eq!(request(input.clone(),220.)["open"],true);
        assert_eq!(native_tick(id,1000.,false).unwrap().0["open"],true);
        assert_eq!(request(json!({"op":"insideState","id":id}),1000.)["inside"],true);
        native_stop(id);
        assert_eq!(native_inside(id,false,1001.),None);
        assert_eq!(request(json!({"op":"insideState","id":id}),1001.)["inside"],true);
        input["inside"]=json!(true);
        assert_eq!(request(input.clone(),1500.)["open"],true);
        input["inside"]=json!(false);
        assert_eq!(request(input.clone(),1501.)["open"],true);
        assert_eq!(request(input,1802.)["open"],false);
        assert_eq!(native_inside(id,true,1803.),None);
        request(json!({"op":"close","id":id}),1804.);
    }
    #[test]
    fn native_hover_deadlines_are_one_shot_and_cancel_stale_work() {
        axia_dock_preview_reset();
        let id=request(json!({"op":"create"}),0.)["id"].as_u64().unwrap() as u32;
        let other=request(json!({"op":"create"}),0.)["id"].as_u64().unwrap() as u32;
        let input=json!({"op":"poll","id":id,"key":"app:notes","aw":1000,"ah":700,
            "windows":[{"id":"notes#1","width":200,"height":100}]});
        assert_eq!(request(json!({"op":"hoverArm","id":id}),0.)["armed"],false);
        assert_eq!(request(input.clone(),10.)["pending"],true);
        assert_eq!(request(json!({"op":"hoverArm","id":id}),10.)["armed"],true);
        assert_eq!(hover_delay(100.),Some(50.));
        hover_tick(149.); assert!(!hover_pending());
        hover_tick(150.); assert!(hover_pending());
        assert_eq!(axia_dock_preview_hover_take(),id);
        assert_eq!(axia_dock_preview_hover_take(),0);
        assert_eq!(request(input.clone(),150.)["open"],true);
        assert_eq!(request(json!({"op":"hoverArm","id":id}),150.)["armed"],false);
        request(json!({"op":"dismiss","id":id}),200.);
        request(input.clone(),201.); request(json!({"op":"hoverArm","id":id}),201.);
        request(json!({"op":"dismiss","id":id}),250.);
        hover_tick(500.); assert!(!hover_pending());
        let mut second=input.clone(); second["id"]=json!(other);
        request(input.clone(),501.); request(json!({"op":"hoverArm","id":id}),501.);
        request(second,502.); request(json!({"op":"hoverArm","id":other}),502.);
        hover_tick(642.); assert!(hover_pending());
        request(json!({"op":"close","id":id}),643.);
        assert_eq!(axia_dock_preview_hover_take(),other);
        assert_eq!(axia_dock_preview_hover_take(),0);
        request(json!({"op":"close","id":other}),644.);
        assert_eq!(hover_delay(644.),None);
    }
    #[test]
    fn native_scheduler_tracks_leave_fullscreen_and_stale_sources() {
        axia_dock_preview_reset();
        let id=request(json!({"op":"create"}),0.)["id"].as_u64().unwrap() as u32;
        let node=crate::runtime::native::create(crate::runtime::native::VIEW);
        let input=json!({"op":"poll","id":id,"key":"app:notes","hoverKey":"app:notes","aw":1000,"ah":700,
            "windows":[{"id":"notes#1","node":node,"width":200,"height":100}]});
        request(input.clone(),0.);request(input.clone(),200.);
        assert!(native_start(id));
        assert!(native_delay(id,200.).is_some());
        let mut leave=input.clone();leave["key"]=json!("");leave["hoverKey"]=json!("");
        request(leave,250.);
        assert_eq!(native_tick(id,549.,false).unwrap().0["open"],true);
        assert_eq!(native_tick(id,551.,false).unwrap().0["open"],false);
        assert!(native_delay(id,552.).is_none());
        request(input.clone(),600.);request(input.clone(),750.);
        assert!(native_start(id));
        crate::runtime::native::destroy(node);
        let (state,stale)=native_tick(id,751.,false).unwrap();
        assert!(stale && state.is_null(),"a recycled source requests fresh bindings");
        assert_eq!(native_tick(id,752.,true).unwrap().0["open"],false,"fullscreen dismisses even if a source is stale");
        assert!(native_delay(id,753.).is_none());
        request(json!({"op":"close","id":id}),754.);
    }
    #[test]
    fn native_paging_rejects_stale_views_and_counts() {
        axia_dock_preview_reset();
        let id=request(json!({"op":"create"}),0.)["id"].as_u64().unwrap() as u32;
        let windows:Vec<_>=(0..5).map(|n|json!({"id":format!("n{n}"),"width":200,"height":100})).collect();
        let input=json!({"op":"poll","id":id,"key":"app:notes","aw":1000,"ah":700,"windows":windows});
        request(input.clone(),0.);
        let first=request(input.clone(),200.);
        assert_eq!(first["pages"],2);
        assert!(!native_page(id,&first,false,4),"the window count must still yield the displayed pages");
        assert!(native_page(id,&first,false,5));
        assert!(!native_page(id,&first,false,5),"a delayed click cannot reuse an old page");
        let second=request(input.clone(),201.);
        assert_eq!(second["page"],1);
        assert!(!native_dismiss_card(id,&first,"n0"),"a stale page cannot dismiss the current one");
        assert!(!native_dismiss_card(id,&second,"n0"),"a card from another page is not actionable");
        assert!(native_page(id,&second,true,5));
        let again=request(input,202.);
        assert_eq!(again["page"],0);
        assert!(native_dismiss_card(id,&again,"n0"));
        assert!(!native_dismiss_card(id,&again,"n0"),"a dismissed preview is not actionable");
        request(json!({"op":"close","id":id}),203.);
    }
    #[test]
    fn capture_selection_rotates_live_page_and_respects_binding_and_privacy() {
        axia_dock_preview_reset();
        let id = request(json!({"op":"create"}),0.)["id"].as_u64().unwrap() as u32;
        let input = json!({"op":"poll","id":id,"key":"app:notes","inside":false,"aw":1000,"ah":700,
            "windows":[{"id":"a","node":10,"width":200,"height":100},
                {"id":"b","surface":20,"width":100,"height":200},
                {"id":"private","node":30,"protected":true,"width":100,"height":100}]});
        request(input.clone(),0.);
        request(input,200.);
        for (name,node) in [("a",101),("b",102),("private",103)] {
            request(json!({"op":"image","id":id,"window":name,"node":node}),200.);
        }
        let get = |offset| {
            let mut out = Capture {source:0,target:0,width:0,height:0,surface:0};
            let mut index = 0;
            let code = unsafe { axia_dock_preview_candidate(id,offset,&mut out,&mut index) };
            (code,index,out)
        };
        let (code,index,first) = get(0);
        assert_eq!((code,index,first.source,first.target,first.surface),(1,0,10,101,0));
        assert!(first.width > 0 && first.width <= 384 && first.height > 0 && first.height <= 256);
        axia_dock_preview_captured(id,index);
        let (code,index,second) = get(0);
        assert_eq!((code,index,second.source,second.target,second.surface),(1,1,20,102,1));
        assert_eq!(get(1).0,0,"protected card must never become a candidate");
        request(json!({"op":"image","id":id,"window":"b","node":0}),201.);
        assert_eq!(get(0).0,0,"unmounted target is not captured");
        assert_eq!(get(2).2.source,10,"rotation skips missing targets without losing the other card");
        let node=crate::runtime::native::create(crate::runtime::native::IMAGE);
        let first_generation=crate::runtime::native::generation(node).unwrap();
        native_image(id,"a",node,first_generation,true);
        crate::runtime::native::destroy(node);
        let recycled=crate::runtime::native::create(crate::runtime::native::IMAGE);
        assert_eq!(recycled,node);
        assert_eq!(get(2).0,0,"a stale binding cannot capture into a recycled node");
        let second_generation=crate::runtime::native::generation(recycled).unwrap();
        native_image(id,"a",recycled,second_generation,true);
        native_image(id,"a",node,first_generation,false);
        assert_eq!(get(2).0,1,"an old host cannot unbind a recycled node's new generation");
        native_image(id,"a",recycled,second_generation,false);
        assert_eq!(get(2).0,0,"unmount removes its own generation");
        crate::runtime::native::destroy(recycled);
        request(json!({"op":"dismiss","id":id}),202.);
        assert_eq!(get(0).0,-1,"dismissed panels cannot capture");
        request(json!({"op":"close","id":id}),203.);
        assert_eq!(get(0).0,-1,"closed handles cannot capture");
    }
    #[test]
    fn session_selection_follows_dock_identities_order_pip_and_limit() {
        let mut session = crate::winmodel::Session::default();
        let metadata = json!({"registry":[
            {"id":"files"}, {"id":"notes"}, {"id":"pkg","package":true},
            {"id":"isolated","isolated":true}, {"id":"panel","builtin":true}
        ],"catalog":[
            {"id":"desktop:org.Editor","kind":"linux","desktopId":"org.Editor","wmClass":"Edit"},
            {"id":"desktop:other","kind":"linux","desktopId":"other","wmClass":"Edit"}
        ]});
        let mut windows:Vec<_> = (0..130).map(|i|json!({"id":format!("notes#{i}"),"app":"notes"})).collect();
        windows.extend([
            json!({"id":"notes#pip","app":"notes","pip":true}),
            json!({"id":"files#1","app":"files"}),
            json!({"id":"linux#1","app":"linux","args":{"appId":"EDIT"}}),
            json!({"id":"linux#2","app":"linux","args":{"appId":"pkg","pkg":true}}),
            json!({"id":"linux#3","app":"linux","args":{"appId":"isolated","pkg":true}}),
            json!({"id":"linux#4","app":"linux","args":{"appId":"Unknown"}}),
            json!({"id":"unknown#1","app":"unknown"}),
            json!({"id":"panel#1","app":"panel"}),
            // The JS adapter groups by the ID, even if an unusual model has a different app field.
            json!({"id":"files#2","app":"notes"}),
        ]);
        session.debug_load(&windows);
        let reader = session.reader();
        let state = reader.read();
        assert_eq!(window_ids(&state,&Value::Null,"app:files"),None);
        let ids = window_ids(&state,&metadata,"app:notes").unwrap();
        assert_eq!(ids.len(),128);
        assert_eq!(ids.first().unwrap(),"notes#129");
        assert_eq!(ids.last().unwrap(),"notes#2");
        assert_eq!(window_ids(&state,&metadata,"app:files").unwrap(),["files#2","files#1"]);
        assert_eq!(window_ids(&state,&metadata,"desktop:org.Editor").unwrap(),["linux#1"]);
        assert_eq!(window_ids(&state,&metadata,"lpk:pkg").unwrap(),["linux#2"]);
        assert_eq!(window_ids(&state,&metadata,"app:isolated").unwrap(),["linux#3"]);
        assert_eq!(window_ids(&state,&metadata,"linux:Unknown").unwrap(),["linux#4"]);
        assert_eq!(window_ids(&state,&metadata,"app:unknown").unwrap(),["unknown#1"]);
        assert_eq!(window_ids(&state,&metadata,"app:panel").unwrap(),["panel#1"]);
    }
    #[test]
    fn failed_capture_retries_with_existing_pixels_without_bypassing_the_cooldown() {
        let mut s = Preview {
            open: true,
            interval: CAPTURE_MS,
            ..Preview::default()
        };
        assert!(s.due(1, 10, 0., false));
        s.finish(1, 2., 2., true);
        assert!(s.due(2, 20, 70., false));
        s.finish(2, 2., 72., false);
        assert!(!s.due(2, 20, 137., false));
        assert!(
            !s.due(1, 10, 140., false),
            "successful images remain deduplicated"
        );
        assert!(
            s.due(2, 20, 138., false),
            "retry even when the old image is still present"
        );
        s.finish(2, 2., 142., true);
        assert!(!s.due(2, 20, 1000., false));
    }
    fn input(key: &str, inside: bool) -> Value {
        json!({"key":key,"inside":inside,"windows":[{"id":"a","node":5}],"aw":800,"ah":600,"x":400,"y":500})
    }
    #[test]
    fn delay_grace_and_switching_apps() {
        let mut s = Preview::default();
        assert_eq!(s.update(&input("a", false), 0.)["pending"], true);
        assert_eq!(s.update(&input("a", false), 139.)["open"], false);
        assert_eq!(s.update(&input("a", false), 140.)["open"], true);
        assert_eq!(s.update(&input("", false), 430.)["open"], true);
        assert_eq!(s.update(&input("", true), 600.)["open"], true);
        assert_eq!(s.update(&input("b", false), 610.)["open"], false);
        assert_eq!(s.update(&input("b", false), 1030.)["open"], true);
        s.update(&input("", false), 1040.);
        assert_eq!(s.update(&input("", false), 1340.)["open"], false);
    }
    #[test]
    fn activation_waits_for_a_fresh_hover_even_when_the_window_arrives_later() {
        let mut s = Preview::default();
        let mut click = input("a", false);
        click["op"] = json!("activate");
        click["windows"] = json!([]);
        assert_eq!(s.update(&click, 0.)["pending"], false);
        for now in [1., 140., 500., 5000.] {
            let out = s.update(&input("a", false), now);
            assert_eq!(out["open"], false);
            assert_eq!(out["pending"], false);
            assert!(!s.due(5, 1, now, true));
        }
        s.update(&input("", false), 5010.);
        assert_eq!(s.update(&input("a", false), 5020.)["waitMs"], 140.);
        assert_eq!(s.update(&input("a", false), 5159.)["open"], false);
        assert_eq!(s.update(&input("a", false), 5160.)["open"], true);
    }
    #[test]
    fn activation_closes_an_open_preview_and_survives_dismissal() {
        let mut s = Preview::default();
        s.update(&input("a", false), 0.);
        s.update(&input("a", false), 140.);
        assert!(s.due(5, 1, 140., true));
        s.done(20., 160.);
        let mut click = input("a", false);
        click["op"] = json!("activate");
        assert_eq!(s.update(&click, 170.)["open"], false);
        s.update(&json!({"op":"dismiss"}), 180.);
        assert_eq!(s.update(&input("a", false), 1000.)["pending"], false);
        assert_eq!(s.update(&input("b", false), 1010.)["waitMs"], 140.);
        assert_eq!(s.update(&input("b", false), 1150.)["open"], true);
    }
    #[test]
    fn disabled_preview_tracks_departures_without_rearming_a_stationary_pointer() {
        let mut s = Preview::default();
        let mut click = input("a", false);
        click["op"] = json!("activate");
        s.update(&click, 0.);
        let mut blocked = input("", false);
        blocked["op"] = json!("dismiss");
        blocked["hoverKey"] = json!("a");
        s.update(&blocked, 100.);
        assert_eq!(s.update(&input("a", false), 500.)["pending"], false);
        blocked["hoverKey"] = json!("");
        s.update(&blocked, 600.);
        blocked["hoverKey"] = json!("a");
        s.update(&blocked, 700.);
        assert_eq!(s.update(&input("a", false), 800.)["waitMs"], 140.);
        assert_eq!(s.update(&input("a", false), 939.)["open"], false);
        assert_eq!(s.update(&input("a", false), 940.)["open"], true);
    }
    #[test]
    fn hover_deadline_reports_remaining_time_and_cancels_without_capture() {
        let mut s = Preview::default();
        assert_eq!(s.update(&input("a", false), 0.)["waitMs"], 140.);
        assert_eq!(s.update(&input("a", false), 37.)["waitMs"], 103.);
        assert_eq!(s.update(&input("b", false), 38.)["waitMs"], 140.);
        assert_eq!(s.update(&input("", false), 80.)["pending"], false);
        assert!(!s.due(5, 1, 1000., true));
    }
    #[test]
    fn capture_cooldown_survives_app_switch_and_dismissal() {
        let mut s = Preview::default();
        s.update(&input("a", false), 0.);
        s.update(&input("a", false), 140.);
        assert!(s.due(5, 1, 140., true));
        s.done(20., 160.); // 680 ms between starts: next capture at 820 ms
        s.update(&input("b", false), 170.);
        assert_eq!(s.update(&input("b", false), 310.)["open"], true);
        assert!(!s.due(6, 1, 310., true));
        s.update(&json!({"op":"dismiss"}), 320.);
        s.update(&input("c", false), 330.);
        s.update(&input("c", false), 470.);
        assert!(!s.due(7, 1, 470., true));
        assert!(s.due(7, 1, 841., true));
    }
    #[test]
    fn popup_stays_put_when_dock_shrinks_and_pointer_enters_preview() {
        let mut s = Preview::default();
        let mut v = input("a", false);
        s.update(&v, 0.);
        let first = s.update(&v, 230.);
        v["x"] = json!(540.);
        v["y"] = json!(560.);
        let shrink = s.update(&v, 240.);
        v["key"] = json!("");
        v["inside"] = json!(true);
        let enter = s.update(&v, 260.);
        assert_eq!(first["left"], shrink["left"]);
        assert_eq!(first["top"], shrink["top"]);
        assert_eq!(first["left"], enter["left"]);
        assert_eq!(first["top"], enter["top"]);
    }
    #[test]
    fn aggregate_budget_deduplicates_and_backs_off() {
        let mut s = Preview {
            open: true,
            interval: CAPTURE_MS,
            ..Preview::default()
        };
        assert!(s.due(1, 10, 0., false));
        assert!(!s.due(2, 20, 0., false));
        s.done(2., 2.);
        assert!(!s.due(1, 10, 100., false));
        assert!(s.due(2, 20, 100., false));
        s.done(20., 120.);
        assert!(!s.due(1, 11, 200., false));
        assert!(s.due(1, 11, 801., false));
        s.open = false;
        assert!(!s.due(1, 12, 2000., true));
    }
    #[test]
    fn fast_captures_reach_20_fps_without_adding_readback_time_to_each_period() {
        let mut s = Preview { open: true, ..Preview::default() };
        let mut now = 0.;
        for frame in 0..20 {
            assert!(s.due(1, frame, now, false));
            s.finish(1, 1., now + 1., true);
            assert!(!s.due(2, frame, now + CAPTURE_MS - 0.01, false));
            let wait = s.wait(now + 1.);
            assert!((wait - (CAPTURE_MS - 1.)).abs() < 1e-6);
            now += 1. + wait;
        }
        assert!((now - 1000.).abs() < 1e-6);
    }
    #[test]
    fn expensive_captures_keep_the_existing_cpu_budget_and_idle_polling_is_bounded() {
        let mut s = Preview { open: true, ..Preview::default() };
        assert!(s.due(1, 1, 0., false));
        s.finish(1, 8., 8., true);
        assert!((s.wait(8.) - 264.).abs() < 1e-6);
        assert!(!s.due(2, 1, 271., false));
        assert!(s.due(2, 1, 272., false));
        assert!(8. / s.interval < 0.03);
        assert!(!s.due(1, 1, 2000., false));
        assert!(s.wait(2000.) >= CAPTURE_MS);
    }
    #[test]
    fn late_scheduler_and_idle_never_catch_up_in_a_burst() {
        let mut s = Preview { open: true, ..Preview::default() };
        assert!(s.due(1, 1, 0., false));
        s.finish(1, 1., 1., true);
        assert!(s.due(1, 2, CAPTURE_MS + 3., false));
        s.finish(1, 1., CAPTURE_MS + 4., true);
        assert!((s.next_capture - (CAPTURE_MS * 2. + 3.)).abs() < 1e-6);
        // A wake-up just short of a full period late used to allow another
        // cheap capture only 3.4 ms later.
        let late = s.next_capture + CAPTURE_MS - 1.;
        assert!(s.due(1, 3, late, false));
        s.finish(1, 0.1, late + 0.1, true);
        assert!(!s.due(2, 4, late + CAPTURE_MS - 0.01, false));
        assert!((s.next_capture - (late + CAPTURE_MS)).abs() < 1e-6);
        assert!(s.due(1, 4, 5000., false));
        assert!((s.next_capture - (5000. + CAPTURE_MS)).abs() < 1e-6);
        assert!(!s.due(2, 4, 5001., false));
    }
    #[test]
    fn slow_readback_never_delays_leave_grace_and_entering_the_panel_cancels_it() {
        let mut s = Preview::default();
        s.update(&input("a", false), 0.);
        s.update(&input("a", false), 140.);
        assert!(s.due(5, 1, 140., true));
        s.finish(5, 20., 160., true);
        s.update(&input("", false), 200.);
        assert_eq!(s.wait(200.), LEAVE_MS);
        s.update(&input("", true), 250.);
        assert_eq!(s.wait(250.), 570.);
    }
    #[test]
    fn each_thumbnail_keeps_its_source_ratio_inside_the_existing_capture_budget() {
        let mut s = Preview::default();
        let mut v = input("a", false);
        v["windows"] = json!([
            {"id":"wide","node":1,"width":600.,"height":300.},
            {"id":"square","node":2,"width":500.,"height":500.},
            {"id":"portrait","node":3,"width":300.,"height":600.}
        ]);
        v["aw"] = json!(1400.);
        s.update(&v, 0.);
        let out = s.update(&v, 140.);
        let cards = out["cards"].as_array().unwrap();
        for (card, ratio) in cards.iter().zip([2., 1., 0.5]) {
            let w = card["imageWidth"].as_f64().unwrap();
            let h = card["imageHeight"].as_f64().unwrap();
            assert!((w / h - ratio).abs() < 1e-6);
            assert!(w <= 232. && h <= 232. * 0.61);
            assert!(card["width"].as_f64().unwrap() >= w);
        }
        assert!(cards[0]["width"].as_f64().unwrap() > cards[1]["width"].as_f64().unwrap());
        assert!(cards[1]["width"].as_f64().unwrap() > cards[2]["width"].as_f64().unwrap());
        v["windows"][0]["width"] = json!(300.);
        v["windows"][0]["height"] = json!(600.);
        let resized = s.update(&v, 150.);
        assert_eq!(resized["cards"][0]["imageWidth"], out["cards"][2]["imageWidth"]);
    }
    #[test]
    fn pagination_and_screen_edges_are_bounded() {
        for side in ["bottom", "left", "right"] {
            let mut s = Preview::default();
            let mut v = input("a", false);
            v["windows"] = json!((1..=20)
                .map(|i| json!({"id":i.to_string(),"node":i}))
                .collect::<Vec<_>>());
            v["side"] = json!(side);
            v["x"] = json!(if side == "left" { 80. } else { 720. });
            s.update(&v, 0.);
            let r = s.update(&v, 500.);
            assert!(r["cards"].as_array().unwrap().len() <= 4);
            assert!(r["left"].as_f64().unwrap() >= 0.);
            assert!(r["left"].as_f64().unwrap() + r["width"].as_f64().unwrap() <= 800.);
            v["op"] = json!("page");
            let next = s.update(&v, 600.);
            assert_eq!(next["page"], 1);
        }
    }
}
