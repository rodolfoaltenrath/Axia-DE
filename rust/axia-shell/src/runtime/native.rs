//! Safe scene access for trees built in Rust (native views). UI thread only, like
//! the rest of the runtime: these are the operations the QuickJS bridge performs
//! for React (`lord.createNode`, `setStyle`, `setText`, `setProp`), without JS.
use super::{types::*, with_scene};
use std::ffi::{CStr, CString};
pub const VIEW: i32 = 0;
pub const TEXT: i32 = 1;
pub const IMAGE: i32 = 2;
pub const MEDIA: i32 = 6;
/// A terminal session drawn by the compositor's terminal renderer (NODE_TERM).
pub const TERM: i32 = 4;
const RAW: i32 = 3;
/// A converted style value (crate::css_style), as the renderer sends it to `lord.setStyle`.
#[derive(Clone, Debug, PartialEq)]
pub enum Prop {
    Num(f64),
    Str(String),
    /// `linear-gradient`: angle and the two ARGB stops.
    Gradient(f64, f64, f64),
}
fn cstring(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}
/// The scene still exists: thread-local storage is destroyed in no fixed order at
/// exit, and a view dropped then must not touch it.
pub fn alive() -> bool {
    super::SCENE.try_with(|_| ()).is_ok()
}
/// A node ID may be reused after removal; native bindings retain this generation too.
pub(crate) fn generation(id: i32) -> Option<u64> {
    super::SCENE.try_with(|s| s.borrow().generation(id as usize)).ok().flatten()
}
/// The renderer's live root and its identity. A reused node ID is a different root.
#[cfg(not(test))]
pub(crate) fn root() -> Option<(i32, u64)> {
    unsafe { with_scene(|s, ui| {
        let id = super::id(s, ui.root)?;
        Some((id as i32, s.generation(id)?))
    }) }
}
#[cfg(test)]
thread_local! { static TEST_ROOT: std::cell::Cell<Option<(i32,u64)>> = const { std::cell::Cell::new(None) }; }
#[cfg(test)]
pub(crate) fn root() -> Option<(i32,u64)> {
    TEST_ROOT.with(|root|root.get().filter(|(id,value)|generation(*id)==Some(*value)))
}
#[cfg(test)]
pub(crate) fn set_test_root(id: i32) { TEST_ROOT.with(|root|root.set(generation(id).map(|generation|(id,generation)))); }
#[cfg(test)]
pub(crate) fn test_display_none(id: i32) -> Option<bool> {
    unsafe { with_scene(|s, _| s.node(id as usize).map(|node|node.s.display_none != 0)) }
}
#[cfg(test)]
pub(crate) fn test_pointer_mode(id: i32) -> Option<u8> {
    unsafe { with_scene(|s, _| s.node(id as usize).map(|node|node.s.pointer_none)) }
}
#[cfg(test)]
pub(crate) fn test_box_style(id: i32) -> Option<(f32,f32,f32,f32)> {
    unsafe { with_scene(|s, _| s.node(id as usize).map(|node|(node.s.pos[0].v,node.s.pos[1].v,node.s.width.v,node.s.height.v))) }
}
pub(crate) fn animation_props(id: i32) -> Option<crate::anim::AnimProps> {
    unsafe { with_scene(|s, _| {
        let n=s.node(id as usize)?;
        let mut p=crate::anim::AnimProps { opacity:n.s.opacity,translate_x:n.s.translate_x,translate_y:n.s.translate_y,..Default::default() };
        if let Some(ext)=n.s.ext.as_ref() {
            p.scale_x=ext.scale_x;p.scale_y=ext.scale_y;
            if !(ext.origin_x.unit==2 && ext.origin_x.v==50. && ext.origin_y.unit==2 && ext.origin_y.v==50.) {
                let px=|d:Dim,size:f32|match d.unit {1=>d.v,2=>size*d.v/100.,_=>size/2.};
                p.origin_set=1;p.origin_x=px(ext.origin_x,n.w);p.origin_y=px(ext.origin_y,n.h);
            }
        }
        Some(p)
    }) }
}
pub(crate) fn apply_animation(id: i32, p: crate::anim::AnimProps) {
    let values=[Prop::Num(p.scale_x as f64),Prop::Num(p.scale_y as f64),Prop::Num(p.opacity as f64),
        Prop::Num(p.translate_x as f64),Prop::Num(p.translate_y as f64),Prop::Num(p.origin_x as f64),Prop::Num(p.origin_y as f64)];
    set_style(id,&[("scaleX",Some(&values[0])),("scaleY",Some(&values[1])),("opacity",Some(&values[2])),
        ("translateX",Some(&values[3])),("translateY",Some(&values[4])),
        ("transformOriginX",(p.origin_set!=0).then_some(&values[5])),("transformOriginY",(p.origin_set!=0).then_some(&values[6]))]);
}
/// A new detached node; 0 when the scene is out of memory.
pub fn create(kind: i32) -> i32 {
    unsafe { with_scene(|s, ui| s.create(kind, ui) as i32) }
}
pub fn exists(id: i32) -> bool {
    id > 0 && unsafe { with_scene(|s, _| s.node(id as usize).is_some()) }
}
pub(crate) fn first_child(id: i32) -> i32 {
    if !exists(id) { return 0; }
    unsafe { with_scene(|scene, _| scene.first(id as usize) as i32) }
}
/// Native content can protect its mount synchronously, without a React commit.
pub(crate) fn set_capture_protected(id: i32, protected: bool) {
    unsafe { with_scene(|s, ui| {
        let Some(node)=s.node_mut(id as usize) else {return;};
        let value=u8::from(protected);
        if node.protect!=value {node.protect=value;s.damage_subtree(id as usize,ui);}
    }); }
}
/// Destroys the node and its subtree (their images are released by the scene).
pub fn destroy(id: i32) {
    if exists(id) {
        unsafe { super::node_destroy(super::node_get(id)) }
    }
}
/// Inserts `child` into `parent` before `before` (0: at the end).
pub fn insert(parent: i32, child: i32, before: i32) -> bool {
    if parent <= 0 || child <= 0 {
        return false;
    }
    unsafe {
        with_scene(|s, ui| {
            let before = if before > 0 && s.parent(before as usize) == parent as usize {
                before as usize
            } else {
                0
            };
            s.insert(parent as usize, child as usize, before, ui)
        })
    }
}
/// The string of a TEXT node. As React's text instances, it lives in a RAW child:
/// layout, painting and `gather_text` read those.
pub fn set_label(id: i32, text: &str) {
    let raw = unsafe {
        with_scene(|s, _| {
            let first = s.first(id as usize);
            (first != 0 && s.node(first).is_some_and(|n| n.kind == RAW)).then_some(first as i32)
        })
    };
    let raw = match raw {
        Some(raw) => raw,
        None => {
            let raw = create(RAW);
            if raw == 0 || !insert(id, raw, 0) {
                destroy(raw);
                return;
            }
            raw
        }
    };
    set_text(raw, text);
}
fn set_text(id: i32, text: &str) {
    let text = cstring(text);
    unsafe {
        with_scene(|s, ui| {
            if s.node(id as usize).is_some() {
                s.set_text(id as usize, &text, ui)
            }
        })
    }
}
/// Applies changed properties (`None` resets one) and repaints or relayouts as needed.
pub fn set_style(id: i32, props: &[(&str, Option<&Prop>)]) {
    if props.is_empty() || !exists(id) {
        return;
    }
    unsafe {
        with_scene(|s, ui| {
            let Some(n) = s.node_mut(id as usize) else {
                return;
            };
            let before = n.s;
            let ext_before = (!n.s.ext.is_null()).then(|| StyleExt::copy_values(n.s.ext));
            for (key, value) in props {
                let _ = match value {
                    None if *key == "gradient" => {
                        n.s.has_gradient = 0;
                        true
                    }
                    None => n.s.reset(key),
                    Some(Prop::Num(v)) => n.s.set_number(key, *v),
                    Some(Prop::Str(v)) => n.s.set_string(key, &cstring(v)),
                    Some(Prop::Gradient(a, from, to)) => n.s.set_gradient(*a, *from, *to),
                };
            }
            s.restyled(id as usize, &before, ext_before.as_ref(), ui);
        })
    }
}
/// The node's box after the last layout: absolute x, y, width and height.
pub fn frame(id: i32) -> Option<(f32, f32, f32, f32)> {
    unsafe { with_scene(|s, _| s.node(id as usize).map(|n| (n.ax, n.ay, n.w, n.h))) }
}
pub fn parent(id: i32) -> i32 {
    if !exists(id) {
        return 0;
    }
    unsafe { with_scene(|s, _| s.parent(id as usize) as i32) }
}
pub fn next_sibling(id: i32) -> i32 {
    if !exists(id) {
        return 0;
    }
    unsafe { with_scene(|s, _| s.next(id as usize) as i32) }
}
/// Is `id` the node `ancestor` or inside it?
pub fn within(mut id: i32, ancestor: i32) -> bool {
    for _ in 0..4096 {
        if id <= 0 {
            return false;
        }
        if id == ancestor {
            return true;
        }
        id = parent(id);
    }
    false
}
/// An image node shows a file (as `setProp(id, 'src', path)`).
#[cfg(not(test))]
pub fn set_image_path(id: i32, path: &str) {
    let path = cstring(path);
    unsafe {
        let n = super::node_get(id);
        if n.is_null() {
            return;
        }
        super::image::image_release((*n).img.cast());
        (*n).img = super::image::image_get(path.as_ptr()).cast();
        super::node_invalidate(n);
    }
}
#[cfg(test)]
pub fn set_image_path(_id: i32, _path: &str) {}
/// An image node shows RGBA pixels (as `setProp(id, 'pixels', …)`), reusing its image.
pub fn set_image_pixels(id: i32, width: usize, height: usize, rgba: &[u8]) {
    if width == 0 || height == 0 || width > 4096 || height > 4096 || rgba.len() < width * height * 4
    {
        return;
    }
    unsafe {
        let n = super::node_get(id);
        if n.is_null() || (*n).kind != IMAGE {
            return;
        }
        let image =
            super::image::image_pixels((*n).img.cast(), width as i32, height as i32, rgba.as_ptr());
        if !image.is_null() {
            (*n).img = image.cast();
        }
        super::node_invalidate(n);
    }
}
/// Move an opaque premultiplied worker frame into the scene. Opaque is a
/// contract of the native renderer; transparent renderers use pixels() instead.
pub fn set_owned_image(id: i32, width: usize, height: usize, pixels: Vec<u32>) {
    if width == 0 || height == 0 || width > 4096 || height > 4096 || pixels.len() != width * height { return; }
    unsafe {
        let Some(n) = super::node_get(id).as_mut().filter(|n| n.kind == IMAGE) else { return; };
        n.img = super::image::owned_argb(n.img.cast(), width as i32, height as i32, pixels).cast();
        super::node_invalidate(n);
    }
}
/// Bind the existing source to its compositor node; frames stay in the media
/// helper/renderer's path and never pass through the view adapter.
pub fn set_media_source(id: i32, source: i32) -> bool {
    let source=source.max(0);
    unsafe {
        let Some(node) = super::node_get(id).as_mut().filter(|n| n.kind == MEDIA) else { return false; };
        if node.term == source { return true; }
        #[cfg(not(test))]
        {
            extern "C" { fn js_media_node(node: *mut std::ffi::c_void, source: i32); }
            js_media_node((node as *mut Node).cast(), source.max(0));
        }
        #[cfg(test)]
        { node.term = source.max(0); }
        super::node_invalidate(node);
        true
    }
}
/// Bind a terminal node to its session. Cells, cursor, selection and images are painted by the
/// session itself; the view adapter only names which session the node shows.
pub fn set_terminal_session(id: i32, session: i32) -> bool {
    let session = session.max(0);
    unsafe {
        let Some(node) = super::node_get(id).as_mut().filter(|n| n.kind == TERM) else { return false; };
        if node.term == session { return true; }
        #[cfg(not(test))]
        {
            extern "C" { fn js_term_node(node: *mut std::ffi::c_void, session: i32); }
            js_term_node((node as *mut Node).cast(), session);
        }
        #[cfg(test)]
        { node.term = session; super::node_invalidate(node); }
        true
    }
}
/// A returned document handle is copied once when it changes. The scene owns
/// its image independently; the service lock covers only this bounded copy.
pub fn set_document_image(id: i32, handle: i32) -> bool {
    unsafe {
        let Some(node) = super::node_get(id).as_mut().filter(|n| n.kind == IMAGE) else { return false; };
        if handle <= 0 {
            super::image::image_release(node.img.cast()); node.img = std::ptr::null_mut();
            super::node_invalidate(node); return true;
        }
        document_image(handle, |width,height,pixels| {
            let image = super::image::image_argb(node.img.cast(),width,height,pixels);
            if image.is_null() { return false; }
            node.img = image.cast(); super::node_invalidate(node); true
        })
    }
}
#[cfg(not(test))]
fn document_image(handle:i32, copy:impl FnOnce(i32,i32,*const u32)->bool)->bool {
    extern "C" {
        fn doc_image_lock(handle:i32,width:*mut i32,height:*mut i32)->*const u32;
        fn doc_image_unlock();
    }
    struct Unlock;
    impl Drop for Unlock { fn drop(&mut self) { unsafe { doc_image_unlock(); } } }
    let (mut width,mut height)=(0,0);
    let pixels=unsafe { doc_image_lock(handle,&mut width,&mut height) };
    let _unlock=Unlock;
    !pixels.is_null() && copy(width,height,pixels)
}
#[cfg(test)]
thread_local! { static DOCUMENTS:std::cell::RefCell<std::collections::HashMap<i32,(i32,i32,Vec<u32>)>>=Default::default(); }
#[cfg(test)]
pub(crate) fn document_fixture(handle:i32,width:i32,height:i32,pixels:Vec<u32>) {
    DOCUMENTS.with(|images| { images.borrow_mut().insert(handle,(width,height,pixels)); });
}
#[cfg(test)]
pub(crate) fn image_dimensions(id:i32)->(i32,i32) {
    let (mut w,mut h)=(0,0);
    unsafe {
        if let Some(node)=super::node_get(id).as_ref() {
            super::image::image_size(node.img.cast(),&mut w,&mut h);
        }
    }
    (w,h)
}
#[cfg(test)]
fn document_image(handle:i32,copy:impl FnOnce(i32,i32,*const u32)->bool)->bool {
    DOCUMENTS.with(|images| images.borrow().get(&handle).is_some_and(|(w,h,p)| copy(*w,*h,p.as_ptr())))
}
/// The strings in a subtree, one per line in tree order (tests and accessibility).
/// Unlike `node_gather_text`, which joins one TEXT node's runs, this descends views.
pub fn gather_text(id: i32) -> String {
    if !exists(id) {
        return String::new();
    }
    unsafe {
        with_scene(|s, _| {
            let root = id as usize;
            let mut lines = Vec::new();
            let mut n = s.first(root);
            while n != 0 && lines.len() < 65536 {
                let node = s.node(n).unwrap();
                if node.kind == RAW && !node.text.is_null() {
                    lines.push(CStr::from_ptr(node.text).to_string_lossy().into_owned());
                }
                n = s.next_in_subtree(root, n, true);
            }
            lines.join("\n")
        })
    }
}

/// Use the engine's first-strong bidi rule, also used by lord.text.direction.
#[cfg(not(test))]
pub fn text_rtl(text: &str) -> bool {
    extern "C" { fn text_direction(text: *const std::ffi::c_char) -> i32; }
    let text = cstring(text);
    unsafe { text_direction(text.as_ptr()) != 0 }
}
// Like image loading above, the C text engine is absent from scene unit tests.
#[cfg(test)]
pub fn text_rtl(text: &str) -> bool {
    text.chars().take(256).find(|c| c.is_alphabetic()).is_some_and(|c|
        matches!(c as u32,0x0590..=0x08ff|0xfb1d..=0xfdff|0xfe70..=0xfefc|0x10800..=0x10fff|0x1e800..=0x1eeff))
}
