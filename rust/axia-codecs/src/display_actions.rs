//! Coordinate display arrangement and saved state using the shared Rust model.
use crate::{
    display_config::{self, Conf, DisplaySync, MonitorSnapshot, PlacementSnapshot},
    display_plan::DisplayPlan,
    edid,
    outputs::{self, ORect},
};
use std::{
    ffi::{c_char, c_int},
    mem, ptr,
};
fn positions(plan: &DisplayPlan) -> [PlacementSnapshot; 4] {
    let mut positions: [PlacementSnapshot; 4] = unsafe { mem::zeroed() };
    for (dst, src) in positions.iter_mut().zip(&plan.out).take(plan.n as usize) {
        dst.id = src.id;
        dst.x = src.view.x;
        dst.y = src.view.y;
    }
    positions
}
#[no_mangle]
unsafe extern "C" fn axia_display_arrange(
    plan: *const DisplayPlan,
    live: *mut Conf,
    undo: *mut Conf,
    sync: *mut DisplaySync,
    conn: u32,
    x: c_int,
    y: c_int,
    apply: c_int,
    sx: *mut c_int,
    sy: *mut c_int,
) -> c_int {
    if plan.is_null()
        || live.is_null()
        || undo.is_null()
        || sync.is_null()
        || sx.is_null()
        || sy.is_null()
        || live == undo
    {
        return -1;
    }
    let plan = *plan;
    if plan.mirror != 0 || !(2..=4).contains(&plan.n) || !(0..plan.n).contains(&plan.main) {
        return -1;
    }
    let Some(moving) = plan.out[..plan.n as usize]
        .iter()
        .position(|o| o.conn == conn)
    else {
        return -1;
    };
    let mut rects = [ORect::default(); 4];
    for (r, o) in rects.iter_mut().zip(&plan.out).take(plan.n as usize) {
        *r = ORect {
            x: o.view.x,
            y: o.view.y,
            w: o.view.w,
            h: o.view.h,
        };
    }
    let snap = if outputs::out_fits(rects.as_ptr(), plan.n, moving as c_int, x, y) != 0 {
        0
    } else {
        24
    };
    let (mut px, mut py) = (0, 0);
    outputs::out_snap(
        rects.as_ptr(),
        plan.n,
        moving as c_int,
        x,
        y,
        snap,
        &mut px,
        &mut py,
    );
    rects[moving].x = px;
    rects[moving].y = py;
    *sx = px;
    *sy = py;
    if apply == 0 {
        return 0;
    }
    let mut positions = positions(&plan);
    for (p, r) in positions.iter_mut().zip(rects).take(plan.n as usize) {
        p.x = r.x;
        p.y = r.y;
    }
    if display_config::axia_display_config_set_positions(
        live,
        undo,
        positions.as_ptr(),
        plan.n,
        plan.main,
    ) != 0
    {
        return -1;
    }
    display_config::axia_display_sync_mark(sync);
    0
}
#[no_mangle]
unsafe extern "C" fn axia_display_set_main(
    plan: *const DisplayPlan,
    live: *mut Conf,
    undo: *mut Conf,
    sync: *mut DisplaySync,
    conn: u32,
    id: *const c_char,
) -> c_int {
    if plan.is_null()
        || live.is_null()
        || undo.is_null()
        || sync.is_null()
        || id.is_null()
        || live == undo
    {
        return -1;
    }
    let plan = *plan;
    if !(0..=4).contains(&plan.n) {
        return -1;
    }
    let pos = positions(&plan);
    let next = plan.out[..plan.n as usize]
        .iter()
        .position(|o| o.conn == conn)
        .map_or(-1, |i| i as c_int);
    if display_config::axia_display_config_set_main(
        live,
        undo,
        id,
        pos.as_ptr(),
        plan.n,
        plan.main,
        next,
    ) != 0
    {
        return -1;
    }
    display_config::axia_display_sync_mark(sync);
    0
}
#[no_mangle]
unsafe extern "C" fn axia_display_keep_plan(
    plan: *const DisplayPlan,
    saved: *mut Conf,
    live: *mut Conf,
    undo: *mut Conf,
) -> c_int {
    if plan.is_null()
        || saved.is_null()
        || live.is_null()
        || undo.is_null()
        || saved == live
        || saved == undo
        || live == undo
    {
        return -1;
    }
    let plan = *plan;
    if !(0..=4).contains(&plan.n) {
        return -1;
    }
    let mut snapshot: [MonitorSnapshot; 4] = mem::zeroed();
    for (dst, src) in snapshot.iter_mut().zip(&plan.out).take(plan.n as usize) {
        dst.id = src.id;
        dst.w = src.mode.hdisplay as c_int;
        dst.h = src.mode.vdisplay as c_int;
        dst.refresh = edid::refresh_mhz(&src.mode);
        dst.rot = src.rotation;
        dst.scale = src.scale;
    }
    if display_config::axia_display_config_keep(saved, live, snapshot.as_ptr(), plan.n, plan.main)
        != 0
    {
        return -1;
    }
    ptr::write(undo, *live);
    0
}
