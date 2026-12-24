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
    pending_source: [i32; 4],
    source: [i32; 4],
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
        (*state).pending_source[2] = -256;
    } else {
        if x < 0 || y < 0 || w <= 0 || h <= 0 {
            wl_resource_post_error(resource, 0, c"invalid source rectangle".as_ptr());
            return;
        }
        (*state).pending_source = [x, y, w, h];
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
    (*state).pending_source[2] = -256;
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
        (*state).source[2] = -256;
        (*state).pending_source[2] = -256;
    }
}
/// Check the effective pending state before wl_surface.commit changes anything.
/// `has_buffer` describes the buffer after the pending attach, if any.
#[no_mangle]
pub unsafe extern "C" fn axia_viewport_validate(
    state: *const ViewportState,
    has_buffer: i32,
    buffer_w: i32,
    buffer_h: i32,
    scale: i32,
    transform: i32,
) -> i32 {
    if state.is_null() {
        return 1;
    }
    let (source, width, height) = if (*state).dirty != 0 {
        (
            (*state).pending_source,
            (*state).pending_width,
            (*state).pending_height,
        )
    } else {
        ((*state).source, (*state).width, (*state).height)
    };
    if source[2] <= 0 || source[3] <= 0 {
        return 1;
    }
    let bad_size = (width <= 0 || height <= 0) && (source[2] % 256 != 0 || source[3] % 256 != 0);
    let scale = i64::from(scale.max(1));
    let (buffer_w, buffer_h) = if matches!(transform, 1 | 3 | 5 | 7) {
        (buffer_h, buffer_w)
    } else {
        (buffer_w, buffer_h)
    };
    let outside = has_buffer != 0
        && ((i64::from(source[0]) + i64::from(source[2])) * scale > i64::from(buffer_w) * 256
            || (i64::from(source[1]) + i64::from(source[3])) * scale > i64::from(buffer_h) * 256);
    if bad_size || outside {
        if !(*state).object.is_null() {
            if bad_size {
                wl_resource_post_error(
                    (*state).object,
                    1,
                    c"fractional source requires a destination".as_ptr(),
                );
            } else {
                wl_resource_post_error(
                    (*state).object,
                    2,
                    c"source rectangle outside buffer".as_ptr(),
                );
            }
        }
        return 0;
    }
    1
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
    } else if (*state).source[2] > 0 && (*state).source[3] > 0 {
        *lw = (*state).source[2] / 256;
        *lh = (*state).source[3] / 256;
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
    if !state.is_null() && (*state).source[2] > 0 {
        let scale = scale.max(1) as f32;
        (*sx, *sy, *sw, *sh) = (
            ((*state).source[0] as f64 / 256.0) as f32 * scale,
            ((*state).source[1] as f64 / 256.0) as f32 * scale,
            ((*state).source[2] as f64 / 256.0) as f32 * scale,
            ((*state).source[3] as f64 / 256.0) as f32 * scale,
        );
    }
}
#[no_mangle]
pub unsafe extern "C" fn axia_viewport_has_crop(state: *const ViewportState) -> i32 {
    i32::from(!state.is_null() && (*state).source[2] >= 0)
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
                || (*state).source[2] > 0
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validation_uses_exact_fixed_values_and_pending_buffer_scale() {
        unsafe {
            let mut state = ViewportState {
                object: ptr::null_mut(),
                pending_source: [0, 0, 5120, 5120],
                source: [0, 0, -256, 0],
                pending_width: 0,
                pending_height: 0,
                width: 0,
                height: 0,
                dirty: 1,
            };
            assert_eq!(axia_viewport_validate(&state, 1, 40, 40, 2, 0), 1);
            state.pending_source[0] = 1; // one 24.8 unit beyond the buffer
            assert_eq!(axia_viewport_validate(&state, 1, 40, 40, 2, 0), 0);
            assert_eq!(axia_viewport_validate(&state, 0, 0, 0, 2, 0), 1);
            state.pending_source = [0, 0, 257, 256];
            assert_eq!(axia_viewport_validate(&state, 0, 0, 0, 2, 0), 0);
            state.pending_source = [0, 0, i32::MAX, 256]; // f32 would round away the fraction
            assert_eq!(axia_viewport_validate(&state, 0, 0, 0, 2, 0), 0);
            state.pending_source = [0, 0, 257, 256];
            state.pending_width = 10;
            state.pending_height = 10;
            assert_eq!(axia_viewport_validate(&state, 1, 40, 40, 2, 0), 1);
            state.pending_source = [i32::MAX, i32::MAX, i32::MAX, i32::MAX];
            assert_eq!(
                axia_viewport_validate(&state, 1, i32::MAX, i32::MAX, i32::MAX, 0),
                0
            );
            state.pending_source = [0, 299 * 256, 256, 20 * 256];
            for transform in [1, 3, 5, 7] {
                assert_eq!(axia_viewport_validate(&state, 1, 640, 480, 2, transform), 1);
            }
            for transform in [0, 2, 4, 6] {
                assert_eq!(axia_viewport_validate(&state, 1, 640, 480, 2, transform), 0);
            }
            state.dirty = 0; // unchanged committed state takes precedence over pending
            assert_eq!(axia_viewport_validate(&state, 1, 1, 1, 1, 0), 1);
        }
    }
}
