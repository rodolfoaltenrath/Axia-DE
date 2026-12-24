//! Fractional output scale state and protocol, on the Wayland/UI thread.
use super::ffi::*;
use libc::c_void;
use std::ptr;

extern "C" {
    fn axia_fractional_state(surface: *mut c_void) -> *mut FractionalState;
    fn axia_fractional_pointer_scale() -> i32;
}
// Embedded in the C surface until wl_surface storage migrates to Rust.
#[repr(C)]
pub struct FractionalState {
    object: *mut Resource,
    preferred: i32,
}
static NONE: Types<1> = Types([ptr::null()]);
static GET_TYPES: Types<2> = Types([&SCALE, &raw const wl_surface_interface]);
static SCALE_REQUESTS: [Message; 1] = [Message::new(b"destroy\0", b"\0", NONE.0.as_ptr())];
static SCALE_EVENTS: [Message; 1] = [Message::new(b"preferred_scale\0", b"u\0", NONE.0.as_ptr())];
static SCALE: Interface = Interface {
    name: c"wp_fractional_scale_v1".as_ptr(),
    version: 1,
    method_count: 1,
    methods: SCALE_REQUESTS.as_ptr(),
    event_count: 1,
    events: SCALE_EVENTS.as_ptr(),
};
static MANAGER_REQUESTS: [Message; 2] = [
    Message::new(b"destroy\0", b"\0", NONE.0.as_ptr()),
    Message::new(b"get_fractional_scale\0", b"no\0", GET_TYPES.0.as_ptr()),
];
#[no_mangle]
pub static axia_fractional_manager_interface: Interface = Interface {
    name: c"wp_fractional_scale_manager_v1".as_ptr(),
    version: 1,
    method_count: 2,
    methods: MANAGER_REQUESTS.as_ptr(),
    event_count: 0,
    events: ptr::null(),
};
unsafe fn send(resource: *mut Resource, percent: i32) {
    // The protocol uses 120ths. Widen first to avoid signed overflow in the bridge.
    wl_resource_post_event(resource, 0, (i64::from(percent) * 120 / 100) as u32);
}
unsafe extern "C" fn destroy(_: *mut Client, resource: *mut Resource) {
    wl_resource_destroy(resource);
}
unsafe extern "C" fn gone(resource: *mut Resource) {
    let surface = wl_resource_get_user_data(resource);
    let state = axia_fractional_state(surface);
    if !state.is_null() && (*state).object == resource {
        (*state).object = ptr::null_mut();
    }
}
#[repr(C)]
struct ScaleImpl {
    destroy: unsafe extern "C" fn(*mut Client, *mut Resource),
}
static SCALE_IMPL: ScaleImpl = ScaleImpl { destroy };
unsafe extern "C" fn get(
    client: *mut Client,
    manager: *mut Resource,
    id: u32,
    surface: *mut Resource,
) {
    let surface = wl_resource_get_user_data(surface);
    let state = axia_fractional_state(surface);
    if !state.is_null() && !(*state).object.is_null() {
        wl_resource_post_error(manager, 0, c"already has one".as_ptr());
        return;
    }
    let resource = wl_resource_create(client, &SCALE, wl_resource_get_version(manager), id);
    if resource.is_null() {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(
        resource,
        (&SCALE_IMPL as *const ScaleImpl).cast(),
        surface,
        Some(gone),
    );
    if !state.is_null() {
        (*state).object = resource;
        let preferred = (*state).preferred;
        send(
            resource,
            if preferred == 0 {
                axia_fractional_pointer_scale()
            } else {
                preferred
            },
        );
    }
}
#[repr(C)]
struct ManagerImpl {
    destroy: unsafe extern "C" fn(*mut Client, *mut Resource),
    get: unsafe extern "C" fn(*mut Client, *mut Resource, u32, *mut Resource),
}
static MANAGER_IMPL: ManagerImpl = ManagerImpl { destroy, get };
#[no_mangle]
pub unsafe extern "C" fn axia_wl_bind_fractional(
    client: *mut Client,
    _: *mut c_void,
    version: u32,
    id: u32,
) {
    let resource = wl_resource_create(
        client,
        &axia_fractional_manager_interface,
        version as i32,
        id,
    );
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
pub unsafe extern "C" fn axia_fractional_preferred(state: *const FractionalState) -> i32 {
    if state.is_null() {
        0
    } else {
        (*state).preferred
    }
}
#[no_mangle]
pub unsafe extern "C" fn axia_fractional_has_object(state: *const FractionalState) -> i32 {
    i32::from(!state.is_null() && !(*state).object.is_null())
}
#[no_mangle]
pub unsafe extern "C" fn axia_fractional_set_preferred(
    state: *mut FractionalState,
    percent: i32,
) -> i32 {
    if state.is_null() || (*state).preferred == percent {
        return 0;
    }
    (*state).preferred = percent;
    if !(*state).object.is_null() {
        send((*state).object, percent);
    }
    1
}
#[no_mangle]
pub unsafe extern "C" fn axia_fractional_surface_gone(state: *mut FractionalState) {
    if !state.is_null() && !(*state).object.is_null() {
        wl_resource_set_user_data((*state).object, ptr::null_mut());
        (*state).object = ptr::null_mut();
    }
}
