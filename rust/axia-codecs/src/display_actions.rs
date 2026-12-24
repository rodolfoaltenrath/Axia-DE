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
pub(crate) unsafe extern "C" fn axia_display_arrange(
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

/// Validate these before the host enumerates KMS outputs.
#[no_mangle]
unsafe extern "C" fn axia_display_mode_args_valid(rotation: c_int, scale: c_int) -> c_int {
    let scale = match scale {
        1 => 100,
        2 => 200,
        n => n,
    };
    c_int::from((0..=3).contains(&rotation) && outputs::out_scale_valid(scale) != 0)
}
unsafe fn output_identity(
    outputs: *const crate::display_identity::Output,
    n: c_int,
    conn: u32,
    name: crate::display_identity::ConnectorName,
) -> Option<(Vec<crate::display_identity::Output>, usize, [c_char; 96])> {
    if !(0..=8).contains(&n) || (n > 0 && outputs.is_null()) {
        return None;
    }
    let entries = if n == 0 {
        Vec::new()
    } else {
        std::slice::from_raw_parts(outputs, n as usize).to_vec()
    };
    let i = entries
        .iter()
        .position(|o| o.id == conn && o.connected != 0 && o.nmodes != 0)?;
    let mut id = [0; 96];
    if crate::display_identity::axia_display_unique_identity(
        entries.as_ptr(),
        i as c_int,
        id.as_mut_ptr(),
        id.len(),
        ptr::null_mut(),
        0,
        Some(name),
    ) != 0
    {
        return None;
    }
    Some((entries, i, id))
}
#[no_mangle]
unsafe extern "C" fn axia_display_request_snapshot(
    live: *mut Conf,
    undo: *mut Conf,
    sync: *mut DisplaySync,
    outputs: *const crate::display_identity::Output,
    n: c_int,
    conn: u32,
    w: c_int,
    h: c_int,
    refresh: c_int,
    rotation: c_int,
    scale: c_int,
    name: Option<crate::display_identity::ConnectorName>,
) -> c_int {
    if live.is_null()
        || undo.is_null()
        || sync.is_null()
        || live == undo
        || axia_display_mode_args_valid(rotation, scale) == 0
    {
        return -1;
    }
    let Some(name) = name else {
        return -1;
    };
    let Some((entries, i, id)) = output_identity(outputs, n, conn, name) else {
        return -1;
    };
    let Some(modes) = crate::display_plan::mode_slice(&entries[i]) else {
        return -1;
    };
    let selected = if w > 0 {
        edid::pick(modes, w, h, refresh)
    } else {
        edid::preferred(modes)
    };
    if selected < 0 {
        return -1;
    }
    let m = &modes[selected as usize];
    if display_config::axia_display_config_set_mode(
        live,
        undo,
        id.as_ptr(),
        m.hdisplay as c_int,
        m.vdisplay as c_int,
        edid::refresh_mhz(m),
        rotation,
        scale,
    ) != 0
    {
        return -1;
    }
    display_config::axia_display_sync_mark(sync);
    0
}
#[no_mangle]
unsafe extern "C" fn axia_display_main_snapshot(
    plan: *const DisplayPlan,
    live: *mut Conf,
    undo: *mut Conf,
    sync: *mut DisplaySync,
    outputs: *const crate::display_identity::Output,
    n: c_int,
    conn: u32,
    name: Option<crate::display_identity::ConnectorName>,
) -> c_int {
    let Some(name) = name else {
        return -1;
    };
    let Some((_, _, id)) = output_identity(outputs, n, conn, name) else {
        return -1;
    };
    axia_display_set_main(plan, live, undo, sync, conn, id.as_ptr())
}
#[no_mangle]
pub(crate) unsafe extern "C" fn axia_display_set_mirror(
    live: *mut Conf,
    undo: *mut Conf,
    sync: *mut DisplaySync,
    on: c_int,
) -> c_int {
    if sync.is_null() || display_config::axia_display_config_set_mirror(live, undo, on) != 0 {
        return -1;
    }
    display_config::axia_display_sync_mark(sync);
    0
}
