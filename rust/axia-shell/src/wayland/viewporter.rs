//! wp_viewporter protocol and double-buffered crop/scale state.
use super::ffi::*;
use libc::c_void;
use std::ptr;

extern "C" {
    fn axia_viewport_state(surface: *mut c_void) -> *mut ViewportState;
}
#[repr(C)]
pub struct ViewportState {
    object: *mut Resource,
    pending_source: [f32; 4],
    source: [f32; 4],
    pending_width: i32,
    pending_height: i32,
    width: i32,
    height: i32,
    dirty: i32,
}
static NONE: Types<4> = Types([ptr::null(); 4]);
static GET_TYPES: Types<2> = Types([&VIEWPORT, &raw const wl_surface_interface]);
static VIEWPORT_REQUESTS: [Message; 3] = [
    Message::new(b"destroy\0", b"\0", NONE.0.as_ptr()),
    Message::new(b"set_source\0", b"ffff\0", NONE.0.as_ptr()),
    Message::new(b"set_destination\0", b"ii\0", NONE.0.as_ptr()),
];
static VIEWPORT: Interface = Interface {
    name: c"wp_viewport".as_ptr(),
    version: 1,
    method_count: 3,
    methods: VIEWPORT_REQUESTS.as_ptr(),
    event_count: 0,
    events: ptr::null(),
};
static MANAGER_REQUESTS: [Message; 2] = [
    Message::new(b"destroy\0", b"\0", NONE.0.as_ptr()),
    Message::new(b"get_viewport\0", b"no\0", GET_TYPES.0.as_ptr()),
];
#[no_mangle]
pub static axia_viewporter_interface: Interface = Interface {
    name: c"wp_viewporter".as_ptr(),
    version: 1,
    method_count: 2,
    methods: MANAGER_REQUESTS.as_ptr(),
    event_count: 0,
    events: ptr::null(),
};
#[repr(C)]
struct ViewportImpl {
    destroy: unsafe extern "C" fn(*mut Client, *mut Resource),
    source: unsafe extern "C" fn(*mut Client, *mut Resource, i32, i32, i32, i32),
    destination: unsafe extern "C" fn(*mut Client, *mut Resource, i32, i32),
}
#[repr(C)]
struct ManagerImpl {
    destroy: unsafe extern "C" fn(*mut Client, *mut Resource),
    get: unsafe extern "C" fn(*mut Client, *mut Resource, u32, *mut Resource),
}
unsafe extern "C" fn destroy(_: *mut Client, resource: *mut Resource) {
    wl_resource_destroy(resource);
}
unsafe fn live_state(resource: *mut Resource) -> *mut ViewportState {
    let surface = wl_resource_get_user_data(resource);
    if surface.is_null() {
        wl_resource_post_error(resource, 3, c"no surface".as_ptr());
        return ptr::null_mut();
    }
    axia_viewport_state(surface)
}
unsafe extern "C" fn source(
    _: *mut Client,
    resource: *mut Resource,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) {
    let state = live_state(resource);
    if state.is_null() {
        return;
    }
    if [x, y, w, h] == [-256; 4] {
        (*state).pending_source[2] = -1.0;
    } else {
        if x < 0 || y < 0 || w <= 0 || h <= 0 {
            wl_resource_post_error(resource, 0, c"invalid source rectangle".as_ptr());
            return;
        }
        (*state).pending_source = [x, y, w, h].map(|v| (v as f64 / 256.0) as f32);
    }
    (*state).dirty = 1;
}
unsafe extern "C" fn destination(_: *mut Client, resource: *mut Resource, w: i32, h: i32) {
    let state = live_state(resource);
    if state.is_null() {
        return;
    }
    if w == -1 && h == -1 {
        (*state).pending_width = 0;
        (*state).pending_height = 0;
    } else {
        if w <= 0 || h <= 0 {
            wl_resource_post_error(resource, 0, c"invalid destination".as_ptr());
            return;
        }
        (*state).pending_width = w;
        (*state).pending_height = h;
    }
    (*state).dirty = 1;
}
unsafe extern "C" fn gone(resource: *mut Resource) {
    let surface = wl_resource_get_user_data(resource);
    if surface.is_null() {
        return;
    }
    let state = axia_viewport_state(surface);
    if state.is_null() {
        return;
    }
    (*state).object = ptr::null_mut();
    (*state).pending_source[2] = -1.0;
    (*state).pending_width = 0;
    (*state).pending_height = 0;
    (*state).dirty = 1;
}
static VIEWPORT_IMPL: ViewportImpl = ViewportImpl {
    destroy,
    source,
    destination,
};
unsafe extern "C" fn get(
    client: *mut Client,
    manager: *mut Resource,
    id: u32,
    surface: *mut Resource,
) {
    let surf = wl_resource_get_user_data(surface);
    let state = axia_viewport_state(surf);
    if state.is_null() {
        wl_resource_post_error(manager, 0, c"invalid surface".as_ptr());
        return;
    }
    if !(*state).object.is_null() {
        wl_resource_post_error(manager, 0, c"already has a viewport".as_ptr());
        return;
    }
    let resource = wl_resource_create(client, &VIEWPORT, 1, id);
    if resource.is_null() {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(
        resource,
        (&VIEWPORT_IMPL as *const ViewportImpl).cast(),
        surf,
        Some(gone),
    );
    (*state).object = resource;
}
static MANAGER_IMPL: ManagerImpl = ManagerImpl { destroy, get };
#[no_mangle]
pub unsafe extern "C" fn axia_wl_bind_viewporter(
    client: *mut Client,
    _: *mut c_void,
    version: u32,
    id: u32,
) {
    let resource = wl_resource_create(client, &axia_viewporter_interface, version as i32, id);
    if resource.is_null() {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(
        resource,
        (&MANAGER_IMPL as *const ManagerImpl).cast(),
        ptr::null_mut(),
        None,
    );
}
#[no_mangle]
pub unsafe extern "C" fn axia_viewport_init(state: *mut ViewportState) {
    if !state.is_null() {
        (*state).source[2] = -1.0;
        (*state).pending_source[2] = -1.0;
    }
}
#[no_mangle]
pub unsafe extern "C" fn axia_viewport_commit(state: *mut ViewportState) {
    if state.is_null() {
        return;
    }
    if (*state).dirty != 0 {
        (*state).source = (*state).pending_source;
        (*state).width = (*state).pending_width;
        (*state).height = (*state).pending_height;
        (*state).dirty = 0;
    }
}
#[no_mangle]
pub unsafe extern "C" fn axia_viewport_apply(
    state: *mut ViewportState,
    w: i32,
    h: i32,
    scale: i32,
    lw: *mut i32,
    lh: *mut i32,
) {
    if state.is_null() || lw.is_null() || lh.is_null() {
        return;
    }
    if (*state).width > 0 && (*state).height > 0 {
        *lw = (*state).width;
        *lh = (*state).height;
    } else if (*state).source[2] > 0.0 && (*state).source[3] > 0.0 {
        *lw = (*state).source[2] as i32;
        *lh = (*state).source[3] as i32;
    } else {
        let scale = scale.max(1);
        *lw = w / scale;
        *lh = h / scale;
    }
}
#[no_mangle]
pub unsafe extern "C" fn axia_viewport_source(
    state: *const ViewportState,
    w: i32,
    h: i32,
    scale: i32,
    sx: *mut f32,
    sy: *mut f32,
    sw: *mut f32,
    sh: *mut f32,
) {
    if sx.is_null() || sy.is_null() || sw.is_null() || sh.is_null() {
        return;
    }
    (*sx, *sy, *sw, *sh) = (0.0, 0.0, w as f32, h as f32);
    if !state.is_null() && (*state).source[2] > 0.0 {
        let scale = scale.max(1) as f32;
        (*sx, *sy, *sw, *sh) = (
            (*state).source[0] * scale,
            (*state).source[1] * scale,
            (*state).source[2] * scale,
            (*state).source[3] * scale,
        );
    }
}
#[no_mangle]
pub unsafe extern "C" fn axia_viewport_has_crop(state: *const ViewportState) -> i32 {
    i32::from(!state.is_null() && (*state).source[2] >= 0.0)
}
#[no_mangle]
pub unsafe extern "C" fn axia_viewport_has_object(state: *const ViewportState) -> i32 {
    i32::from(!state.is_null() && !(*state).object.is_null())
}
#[no_mangle]
pub unsafe extern "C" fn axia_viewport_blocks_scanout(state: *const ViewportState) -> i32 {
    i32::from(
        !state.is_null()
            && (!(*state).object.is_null()
                || (*state).source[2] > 0.0
                || ((*state).width > 0 && (*state).height > 0)),
    )
}
#[no_mangle]
pub unsafe extern "C" fn axia_viewport_surface_gone(state: *mut ViewportState) {
    if !state.is_null() && !(*state).object.is_null() {
        wl_resource_set_user_data((*state).object, ptr::null_mut());
        (*state).object = ptr::null_mut();
    }
}
