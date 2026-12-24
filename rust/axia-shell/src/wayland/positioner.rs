//! xdg_positioner requests and popup placement on the Wayland/UI thread.
use super::ffi::*;

extern "C" {
    static xdg_positioner_interface: Interface;
}
#[repr(C)]
pub struct Positioner {
    w: i32,
    h: i32,
    ax: i32,
    ay: i32,
    aw: i32,
    ah: i32,
    anchor: i32,
    gravity: i32,
    constraint: i32,
    ox: i32,
    oy: i32,
}
#[repr(C)]
pub struct Position {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}
unsafe fn state<'a>(resource: *mut Resource) -> Option<&'a mut Positioner> {
    wl_resource_get_user_data(resource)
        .cast::<Positioner>()
        .as_mut()
}
unsafe extern "C" fn destroy(_: *mut Client, resource: *mut Resource) {
    wl_resource_destroy(resource);
}
unsafe extern "C" fn gone(resource: *mut Resource) {
    libc::free(wl_resource_get_user_data(resource));
}
unsafe extern "C" fn size(_: *mut Client, r: *mut Resource, w: i32, h: i32) {
    if let Some(p) = state(r) {
        p.w = w;
        p.h = h;
    }
}
unsafe extern "C" fn rect(_: *mut Client, r: *mut Resource, x: i32, y: i32, w: i32, h: i32) {
    if let Some(p) = state(r) {
        p.ax = x;
        p.ay = y;
        p.aw = w;
        p.ah = h;
    }
}
unsafe extern "C" fn anchor(_: *mut Client, r: *mut Resource, value: u32) {
    if let Some(p) = state(r) {
        p.anchor = value as i32;
    }
}
unsafe extern "C" fn gravity(_: *mut Client, r: *mut Resource, value: u32) {
    if let Some(p) = state(r) {
        p.gravity = value as i32;
    }
}
unsafe extern "C" fn constraint(_: *mut Client, r: *mut Resource, value: u32) {
    if let Some(p) = state(r) {
        p.constraint = value as i32;
    }
}
unsafe extern "C" fn offset(_: *mut Client, r: *mut Resource, x: i32, y: i32) {
    if let Some(p) = state(r) {
        p.ox = x;
        p.oy = y;
    }
}
unsafe extern "C" fn reactive(_: *mut Client, _: *mut Resource) {}
unsafe extern "C" fn parent_size(_: *mut Client, _: *mut Resource, _: i32, _: i32) {}
unsafe extern "C" fn parent_configure(_: *mut Client, _: *mut Resource, _: u32) {}
#[repr(C)]
struct PositionerImpl {
    destroy: unsafe extern "C" fn(*mut Client, *mut Resource),
    size: unsafe extern "C" fn(*mut Client, *mut Resource, i32, i32),
    rect: unsafe extern "C" fn(*mut Client, *mut Resource, i32, i32, i32, i32),
    anchor: unsafe extern "C" fn(*mut Client, *mut Resource, u32),
    gravity: unsafe extern "C" fn(*mut Client, *mut Resource, u32),
    constraint: unsafe extern "C" fn(*mut Client, *mut Resource, u32),
    offset: unsafe extern "C" fn(*mut Client, *mut Resource, i32, i32),
    reactive: unsafe extern "C" fn(*mut Client, *mut Resource),
    parent_size: unsafe extern "C" fn(*mut Client, *mut Resource, i32, i32),
    parent_configure: unsafe extern "C" fn(*mut Client, *mut Resource, u32),
}
static IMPL: PositionerImpl = PositionerImpl {
    destroy,
    size,
    rect,
    anchor,
    gravity,
    constraint,
    offset,
    reactive,
    parent_size,
    parent_configure,
};
#[no_mangle]
pub unsafe extern "C" fn axia_wl_positioner_create(
    client: *mut Client,
    manager: *mut Resource,
    id: u32,
) {
    let p = libc::calloc(1, std::mem::size_of::<Positioner>()).cast::<Positioner>();
    if p.is_null() {
        wl_client_post_no_memory(client);
        return;
    }
    let resource = wl_resource_create(
        client,
        &raw const xdg_positioner_interface,
        wl_resource_get_version(manager),
        id,
    );
    if resource.is_null() {
        libc::free(p.cast());
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(
        resource,
        (&IMPL as *const PositionerImpl).cast(),
        p.cast(),
        Some(gone),
    );
}
fn left(e: i32) -> bool {
    matches!(e, 3 | 5 | 6)
}
fn right(e: i32) -> bool {
    matches!(e, 4 | 7 | 8)
}
fn top(e: i32) -> bool {
    matches!(e, 1 | 5 | 7)
}
fn bottom(e: i32) -> bool {
    matches!(e, 2 | 6 | 8)
}
fn flip_v(e: i32) -> i32 {
    match e {
        1 => 2,
        2 => 1,
        5 => 6,
        6 => 5,
        7 => 8,
        8 => 7,
        _ => e,
    }
}
fn flip_h(e: i32) -> i32 {
    match e {
        3 => 4,
        4 => 3,
        5 => 7,
        7 => 5,
        6 => 8,
        8 => 6,
        _ => e,
    }
}
fn place(p: &Positioner, anchor: i32, gravity: i32) -> (i32, i32) {
    let ax = p.ax.wrapping_add(if left(anchor) {
        0
    } else if right(anchor) {
        p.aw
    } else {
        p.aw / 2
    });
    let ay = p.ay.wrapping_add(if top(anchor) {
        0
    } else if bottom(anchor) {
        p.ah
    } else {
        p.ah / 2
    });
    let x = ax
        .wrapping_sub(if left(gravity) {
            p.w
        } else if right(gravity) {
            0
        } else {
            p.w / 2
        })
        .wrapping_add(p.ox);
    let y = ay
        .wrapping_sub(if top(gravity) {
            p.h
        } else if bottom(gravity) {
            0
        } else {
            p.h / 2
        })
        .wrapping_add(p.oy);
    (x, y)
}
#[no_mangle]
pub unsafe extern "C" fn axia_positioner_place(
    positioner: *const Positioner,
    bounded: i32,
    ox: f32,
    oy: f32,
    width: f32,
    height: f32,
    out: *mut Position,
) -> i32 {
    let (Some(p), Some(out)) = (positioner.as_ref(), out.as_mut()) else {
        return 0;
    };
    let (mut x, mut y) = place(p, p.anchor, p.gravity);
    if bounded != 0 {
        if (oy + y as f32 + p.h as f32 > height || oy + (y as f32) < 0.0) && p.constraint & 8 != 0 {
            let (_, fy) = place(p, flip_v(p.anchor), flip_v(p.gravity));
            if oy + fy as f32 >= 0.0 && oy + fy as f32 + p.h as f32 <= height {
                y = fy;
            }
        }
        if (ox + x as f32 + p.w as f32 > width || ox + (x as f32) < 0.0) && p.constraint & 4 != 0 {
            let (fx, _) = place(p, flip_h(p.anchor), flip_h(p.gravity));
            if ox + fx as f32 >= 0.0 && ox + fx as f32 + p.w as f32 <= width {
                x = fx;
            }
        }
        // Preserve the compositor's existing edge sliding, regardless of flags.
        if ox + x as f32 + p.w as f32 > width {
            x = (width - p.w as f32 - ox) as i32;
        }
        if oy + y as f32 + p.h as f32 > height {
            y = (height - p.h as f32 - oy) as i32;
        }
        if ox + (x as f32) < 0.0 {
            x = (-ox) as i32;
        }
        if oy + (y as f32) < 0.0 {
            y = (-oy) as i32;
        }
    }
    *out = Position {
        x,
        y,
        width: p.w,
        height: p.h,
    };
    1
}
