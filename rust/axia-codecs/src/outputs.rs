//! Geometry for the shared logical desktop. The public entry points preserve outputs.h's C ABI.
use std::{
    ffi::{c_double, c_float, c_int},
    slice,
};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ORect {
    pub(crate) x: c_int,
    pub(crate) y: c_int,
    pub(crate) w: c_int,
    pub(crate) h: c_int,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Rect {
    x0: c_int,
    y0: c_int,
    x1: c_int,
    y1: c_int,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct OutView {
    pub(crate) x: c_int,
    pub(crate) y: c_int,
    pub(crate) w: c_int,
    pub(crate) h: c_int,
    pub(crate) pw: c_int,
    pub(crate) ph: c_int,
    pub(crate) k: c_double,
    pub(crate) dx: c_int,
    pub(crate) dy: c_int,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct LayoutOutput {
    pub(crate) view: OutView,
    pub(crate) rect: ORect,
    pub(crate) placed: c_int,
}

/// Finish a bounded display plan without exposing intermediate changes on failure.
#[no_mangle]
pub(crate) unsafe extern "C" fn axia_display_plan_layout(
    outputs: *mut LayoutOutput,
    n: c_int,
    mirror: c_int,
    bw: *mut c_int,
    bh: *mut c_int,
) -> c_int {
    if outputs.is_null() || bw.is_null() || bh.is_null() || !(1..=4).contains(&n) {
        return -1;
    }
    let mut plan = slice::from_raw_parts(outputs, n as usize).to_vec();
    let (width, height);
    if mirror != 0 && n > 1 {
        width = plan[0].view.w;
        height = plan[0].view.h;
        for output in &mut plan[1..] {
            output.view = out_view_mirror(width, height, output.view.pw, output.view.ph);
        }
    } else {
        let mut rects: Vec<ORect> = plan.iter().map(|o| o.rect).collect();
        rects[0].x = 0;
        rects[0].y = 0;
        for j in 1..rects.len() {
            if plan[j].placed != 0 {
                continue;
            }
            let right = rects[..j]
                .iter()
                .map(|r| r.x as i64 + r.w as i64)
                .max()
                .unwrap_or(0)
                .max(0);
            rects[j].x = int(right);
            rects[j].y = 0;
        }
        out_fix(rects.as_mut_ptr(), n);
        let (mut w, mut h) = (0, 0);
        out_normalize(rects.as_mut_ptr(), n, &mut w, &mut h);
        width = w;
        height = h;
        for (output, r) in plan.iter_mut().zip(rects) {
            output.view.x = r.x;
            output.view.y = r.y;
        }
    }
    std::ptr::copy_nonoverlapping(plan.as_ptr(), outputs, n as usize);
    *bw = width;
    *bh = height;
    0
}

fn valid_scale(p: i32) -> bool {
    (100..=200).contains(&p) && p % 25 == 0
}
fn scale_round(f: f64) -> i32 {
    if !(f > 0.0) {
        return 100;
    }
    ((f * 100.0 / 25.0).round() * 25.0).clamp(100.0, 200.0) as i32
}
fn int(v: i64) -> i32 {
    v.clamp(i32::MIN as i64, i32::MAX as i64) as i32
}
fn logical_size(pw: i32, ph: i32, scale: i32) -> (i32, i32) {
    let scale = if valid_scale(scale) { scale } else { 100 } as i64;
    (
        int((pw as i64 * 100 + scale / 2) / scale),
        int((ph as i64 * 100 + scale / 2) / scale),
    )
}
#[no_mangle]
pub(crate) extern "C" fn out_scale_valid(p: i32) -> i32 {
    i32::from(valid_scale(p))
}
#[no_mangle]
extern "C" fn out_scale_round(f: f64) -> i32 {
    scale_round(f)
}
#[no_mangle]
pub(crate) extern "C" fn out_scale_recommended(pw: i32, ph: i32, mw: i32, mh: i32) -> i32 {
    if pw <= 0 || ph <= 0 || mw <= 0 || mh <= 0 {
        return 100;
    }
    let pixels = ((pw as f64).powi(2) + (ph as f64).powi(2)).sqrt();
    let inches = ((mw as f64).powi(2) + (mh as f64).powi(2)).sqrt() / 25.4;
    if inches < 3.0 {
        return 100;
    }
    let mut pct = scale_round(pixels / inches / 110.0);
    while pct > 100
        && (pw as i64 * 100 / (pct as i64) < 1024 || ph as i64 * 100 / (pct as i64) < 600)
    {
        pct -= 25;
    }
    pct
}
#[no_mangle]
unsafe extern "C" fn out_logical_size(pw: i32, ph: i32, pct: i32, lw: *mut i32, lh: *mut i32) {
    let (w, h) = logical_size(pw, ph, pct);
    if !lw.is_null() {
        *lw = w;
    }
    if !lh.is_null() {
        *lh = h;
    }
}
#[no_mangle]
pub(crate) extern "C" fn out_view(x: i32, y: i32, pw: i32, ph: i32, pct: i32) -> OutView {
    let pct = if valid_scale(pct) { pct } else { 100 };
    let (w, h) = logical_size(pw, ph, pct);
    OutView {
        x,
        y,
        w,
        h,
        pw,
        ph,
        k: pct as f64 / 100.0,
        dx: 0,
        dy: 0,
    }
}
#[no_mangle]
extern "C" fn out_view_mirror(lw: i32, lh: i32, pw: i32, ph: i32) -> OutView {
    let mut v = OutView {
        x: 0,
        y: 0,
        w: lw,
        h: lh,
        pw,
        ph,
        k: 1.0,
        dx: 0,
        dy: 0,
    };
    if lw > 0 && lh > 0 {
        v.k = (pw as f64 / lw as f64).min(ph as f64 / lh as f64);
        v.dx = ((pw as f64 - lw as f64 * v.k) / 2.0).round() as i32;
        v.dy = ((ph as f64 - lh as f64 * v.k) / 2.0).round() as i32;
    }
    v
}
fn phys(v: &OutView, x: f64, y: f64) -> (f64, f64) {
    (
        (x - v.x as f64) * v.k + v.dx as f64,
        (y - v.y as f64) * v.k + v.dy as f64,
    )
}
fn logical(v: &OutView, x: f64, y: f64) -> (f64, f64) {
    (
        (x - v.dx as f64) / v.k + v.x as f64,
        (y - v.dy as f64) / v.k + v.y as f64,
    )
}
#[no_mangle]
unsafe extern "C" fn out_to_phys(v: *const OutView, x: f64, y: f64, px: *mut f64, py: *mut f64) {
    if let Some(v) = v.as_ref() {
        let (a, b) = phys(v, x, y);
        if !px.is_null() {
            *px = a;
        }
        if !py.is_null() {
            *py = b;
        }
    }
}
#[no_mangle]
unsafe extern "C" fn out_to_logical(v: *const OutView, x: f64, y: f64, lx: *mut f64, ly: *mut f64) {
    if let Some(v) = v.as_ref() {
        let (a, b) = logical(v, x, y);
        if !lx.is_null() {
            *lx = a;
        }
        if !ly.is_null() {
            *ly = b;
        }
    }
}
#[no_mangle]
unsafe extern "C" fn out_phys_rect(
    v: *const OutView,
    mut x0: f32,
    mut y0: f32,
    mut x1: f32,
    mut y1: f32,
) -> Rect {
    let Some(v) = v.as_ref() else {
        return Rect::default();
    };
    if x0 < v.x as f32 {
        x0 = v.x as f32;
    }
    if y0 < v.y as f32 {
        y0 = v.y as f32;
    }
    let right = int(v.x as i64 + v.w as i64);
    let bottom = int(v.y as i64 + v.h as i64);
    if x1 > right as f32 {
        x1 = right as f32;
    }
    if y1 > bottom as f32 {
        y1 = bottom as f32;
    }
    if x1 <= x0 || y1 <= y0 {
        return Rect::default();
    }
    let (a, b) = phys(v, x0 as f64, y0 as f64);
    let (c, d) = phys(v, x1 as f64, y1 as f64);
    let pad = i32::from(v.k != 1.0);
    let r = Rect {
        x0: (a.floor() as i32).saturating_sub(pad).max(0),
        y0: (b.floor() as i32).saturating_sub(pad).max(0),
        x1: (c.ceil() as i32).saturating_add(pad).min(v.pw),
        y1: (d.ceil() as i32).saturating_add(pad).min(v.ph),
    };
    if r.x1 <= r.x0 || r.y1 <= r.y0 {
        Rect::default()
    } else {
        r
    }
}
#[no_mangle]
unsafe extern "C" fn out_logical_box(
    v: *const OutView,
    r: Rect,
    x0: *mut f32,
    y0: *mut f32,
    x1: *mut f32,
    y1: *mut f32,
) {
    if let Some(v) = v.as_ref() {
        let (a, b) = logical(v, r.x0 as f64, r.y0 as f64);
        let (c, d) = logical(v, r.x1 as f64, r.y1 as f64);
        if !x0.is_null() {
            *x0 = a.floor() as f32;
        }
        if !y0.is_null() {
            *y0 = b.floor() as f32;
        }
        if !x1.is_null() {
            *x1 = c.ceil() as f32;
        }
        if !y1.is_null() {
            *y1 = d.ceil() as f32;
        }
    }
}

fn overlaps(a: ORect, b: ORect) -> bool {
    (a.x as i64) < b.x as i64 + b.w as i64
        && (b.x as i64) < a.x as i64 + a.w as i64
        && (a.y as i64) < b.y as i64 + b.h as i64
        && (b.y as i64) < a.y as i64 + a.h as i64
}
fn touching(a: ORect, b: ORect) -> bool {
    ((a.x as i64 + a.w as i64 == b.x as i64 || b.x as i64 + b.w as i64 == a.x as i64)
        && (a.y as i64) < b.y as i64 + b.h as i64
        && (b.y as i64) < a.y as i64 + a.h as i64)
        || ((a.y as i64 + a.h as i64 == b.y as i64 || b.y as i64 + b.h as i64 == a.y as i64)
            && (a.x as i64) < b.x as i64 + b.w as i64
            && (b.x as i64) < a.x as i64 + a.w as i64)
}
fn clamp(v: i64, lo: i64, hi: i64) -> i64 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}
fn align(v: i64, len: i64, o: i64, olen: i64, snap: i64) -> i64 {
    if (v - o).abs() <= snap {
        o
    } else if (v + len - (o + olen)).abs() <= snap {
        o + olen - len
    } else if (v + len / 2 - (o + olen / 2)).abs() <= snap {
        o + olen / 2 - len / 2
    } else {
        v
    }
}
fn snap_rect(r: &[ORect], moving: usize, want_x: i32, want_y: i32, snap: i32) -> (i32, i32) {
    let w = r[moving].w as i64;
    let h = r[moving].h as i64;
    let x = want_x as i64;
    let y = want_y as i64;
    let mut best = i128::MAX;
    let (mut bx, mut by) = (want_x, want_y);
    for (i, o) in r.iter().enumerate() {
        if i == moving {
            continue;
        }
        let (ox, oy, ow, oh) = (o.x as i64, o.y as i64, o.w as i64, o.h as i64);
        let yy = align(clamp(y, oy - h + 1, oy + oh - 1), h, oy, oh, snap as i64);
        let xx = align(clamp(x, ox - w + 1, ox + ow - 1), w, ox, ow, snap as i64);
        for (cx, cy) in [(ox + ow, yy), (ox - w, yy), (xx, oy + oh), (xx, oy - h)] {
            if cx < i32::MIN as i64
                || cx > i32::MAX as i64
                || cy < i32::MIN as i64
                || cy > i32::MAX as i64
            {
                continue;
            }
            let candidate = ORect {
                x: cx as i32,
                y: cy as i32,
                w: w as i32,
                h: h as i32,
            };
            if r.iter()
                .enumerate()
                .any(|(j, other)| j != moving && overlaps(candidate, *other))
            {
                continue;
            }
            let dx = (cx - x) as i128;
            let dy = (cy - y) as i128;
            let distance = dx * dx + dy * dy;
            if distance < best {
                best = distance;
                bx = cx as i32;
                by = cy as i32;
            }
        }
    }
    if best == i128::MAX && r.len() > 1 {
        let right = r
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != moving)
            .map(|(_, o)| o.x as i64 + o.w as i64)
            .max()
            .unwrap();
        bx = int(right);
        by = r[if moving == 0 { 1 } else { 0 }].y;
    }
    (bx, by)
}
unsafe fn rects<'a>(r: *const ORect, n: i32) -> Option<&'a [ORect]> {
    if n < 0 || (n > 0 && r.is_null()) {
        return None;
    }
    if n == 0 {
        Some(&[])
    } else {
        Some(slice::from_raw_parts(r, n as usize))
    }
}
unsafe fn rects_mut<'a>(r: *mut ORect, n: i32) -> Option<&'a mut [ORect]> {
    if n < 0 || (n > 0 && r.is_null()) {
        return None;
    }
    if n == 0 {
        Some(&mut [])
    } else {
        Some(slice::from_raw_parts_mut(r, n as usize))
    }
}
#[no_mangle]
pub(crate) unsafe extern "C" fn out_snap(
    r: *const ORect,
    n: i32,
    moving: i32,
    x: i32,
    y: i32,
    margin: i32,
    ox: *mut i32,
    oy: *mut i32,
) {
    let result = rects(r, n).and_then(|r| {
        usize::try_from(moving)
            .ok()
            .filter(|i| *i < r.len())
            .map(|i| snap_rect(r, i, x, y, margin))
    });
    if let Some((a, b)) = result {
        if !ox.is_null() {
            *ox = a;
        }
        if !oy.is_null() {
            *oy = b;
        }
    }
}
#[no_mangle]
pub(crate) unsafe extern "C" fn out_fits(r: *const ORect, n: i32, moving: i32, x: i32, y: i32) -> i32 {
    if n < 2 {
        return 1;
    }
    let Some(r) = rects(r, n) else {
        return 0;
    };
    let Ok(i) = usize::try_from(moving) else {
        return 0;
    };
    let Some(cur) = r.get(i) else {
        return 0;
    };
    let candidate = ORect {
        x,
        y,
        w: cur.w,
        h: cur.h,
    };
    let mut touch = false;
    for (j, o) in r.iter().enumerate() {
        if j == i {
            continue;
        }
        if overlaps(candidate, *o) {
            return 0;
        }
        touch |= touching(candidate, *o);
    }
    i32::from(touch)
}
fn valid(r: &[ORect]) -> bool {
    if r.len() <= 1 {
        return true;
    }
    if r.len() > 64 {
        return false;
    }
    for (i, a) in r.iter().enumerate() {
        if r[i + 1..].iter().any(|b| overlaps(*a, *b)) {
            return false;
        }
    }
    let mut seen = 1u64;
    loop {
        let old = seen;
        for (i, a) in r.iter().enumerate() {
            if seen & (1 << i) != 0 {
                continue;
            }
            if r.iter()
                .enumerate()
                .any(|(j, b)| seen & (1 << j) != 0 && touching(*a, *b))
            {
                seen |= 1 << i;
            }
        }
        if seen == old {
            break;
        }
    }
    seen == if r.len() == 64 {
        u64::MAX
    } else {
        (1u64 << r.len()) - 1
    }
}
#[no_mangle]
unsafe extern "C" fn out_valid(r: *const ORect, n: i32) -> i32 {
    if n <= 1 {
        return 1;
    }
    if n > 64 {
        return 0;
    }
    rects(r, n).map_or(0, |r| i32::from(valid(r)))
}
#[no_mangle]
unsafe extern "C" fn out_fix(r: *mut ORect, n: i32) {
    let Some(r) = rects_mut(r, n) else {
        return;
    };
    if valid(r) {
        return;
    }
    for i in 1..r.len() {
        let (x, y) = snap_rect(&r[..=i], i, r[i].x, r[i].y, 0);
        r[i].x = x;
        r[i].y = y;
    }
}
#[no_mangle]
unsafe extern "C" fn out_normalize(r: *mut ORect, n: i32, bw: *mut i32, bh: *mut i32) {
    if bw.is_null() || bh.is_null() {
        return;
    }
    if n <= 0 {
        *bw = 0;
        *bh = 0;
        return;
    }
    let Some(r) = rects_mut(r, n) else {
        return;
    };
    if r.is_empty() {
        *bw = 0;
        *bh = 0;
        return;
    }
    let x0 = r.iter().map(|o| o.x as i64).min().unwrap();
    let y0 = r.iter().map(|o| o.y as i64).min().unwrap();
    let x1 = r.iter().map(|o| o.x as i64 + o.w as i64).max().unwrap();
    let y1 = r.iter().map(|o| o.y as i64 + o.h as i64).max().unwrap();
    for o in r.iter_mut() {
        o.x = int(o.x as i64 - x0);
        o.y = int(o.y as i64 - y0);
    }
    *bw = int(x1 - x0);
    *bh = int(y1 - y0);
}
#[no_mangle]
unsafe extern "C" fn out_auto(r: *mut ORect, n: i32) {
    let Some(r) = rects_mut(r, n) else {
        return;
    };
    let mut x = 0i64;
    for o in r {
        o.x = int(x);
        o.y = 0;
        x += o.w as i64;
    }
}
fn at(r: &[ORect], x: i32, y: i32) -> i32 {
    r.iter()
        .position(|o| {
            x >= o.x
                && y >= o.y
                && (x as i64) < o.x as i64 + o.w as i64
                && (y as i64) < o.y as i64 + o.h as i64
        })
        .map_or(-1, |i| i as i32)
}
#[no_mangle]
unsafe extern "C" fn out_at(r: *const ORect, n: i32, x: i32, y: i32) -> i32 {
    rects(r, n).map_or(-1, |r| at(r, x, y))
}
#[no_mangle]
unsafe extern "C" fn out_clamp(r: *const ORect, n: i32, x: *mut i32, y: *mut i32) {
    if x.is_null() || y.is_null() {
        return;
    }
    let Some(r) = rects(r, n) else {
        return;
    };
    let (orig_x, orig_y) = (*x, *y);
    if at(r, orig_x, orig_y) >= 0 {
        return;
    }
    let mut best = i128::MAX;
    let (mut bx, mut by) = (orig_x, orig_y);
    for o in r {
        if o.w <= 0 || o.h <= 0 {
            continue;
        }
        let cx = clamp(orig_x as i64, o.x as i64, o.x as i64 + o.w as i64 - 1);
        let cy = clamp(orig_y as i64, o.y as i64, o.y as i64 + o.h as i64 - 1);
        let dx = (cx - orig_x as i64) as i128;
        let dy = (cy - orig_y as i64) as i128;
        let d = dx * dx + dy * dy;
        if d < best {
            best = d;
            bx = int(cx);
            by = int(cy);
        }
    }
    *x = bx;
    *y = by;
}
#[no_mangle]
unsafe extern "C" fn out_best(
    r: *const ORect,
    n: i32,
    x0: c_float,
    y0: c_float,
    x1: c_float,
    y1: c_float,
) -> i32 {
    let Some(r) = rects(r, n) else {
        return -1;
    };
    let (mut best, mut area) = (-1, 0.0);
    for (i, o) in r.iter().enumerate() {
        let w = (x1 as f64).min(o.x as f64 + o.w as f64) - (x0 as f64).max(o.x as f64);
        let h = (y1 as f64).min(o.y as f64 + o.h as f64) - (y0 as f64).max(o.y as f64);
        if w > 0.0 && h > 0.0 && w * h > area {
            area = w * h;
            best = i as i32;
        }
    }
    best
}
