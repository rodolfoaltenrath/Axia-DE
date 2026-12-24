//! wp_tearing_control_v1: double-buffered presentation hints on the Wayland thread.
use super::ffi::*;
use libc::c_void;
use std::ptr;

extern "C" {
    fn axia_tearing_state(surface: *mut c_void) -> *mut TearingState;
}
#[repr(C)]
pub struct TearingState {
    object: *mut Resource,
    pending: i32,
    current: i32,
}

// Protocol v1 descriptors, replacing the generated C protocol code.
static NONE: Types<2> = Types([ptr::null(); 2]);
static GET_TYPES: Types<2> = Types([&CONTROL, &raw const wl_surface_interface]);
static CONTROL_REQUESTS: [Message; 2] = [
    Message::new(b"set_presentation_hint\0", b"u\0", NONE.0.as_ptr()),
    Message::new(b"destroy\0", b"\0", NONE.0.as_ptr()),
];
static CONTROL: Interface = Interface {
    name: c"wp_tearing_control_v1".as_ptr(),
    version: 1,
    method_count: 2,
    methods: CONTROL_REQUESTS.as_ptr(),
    event_count: 0,
    events: ptr::null(),
};
static MANAGER_REQUESTS: [Message; 2] = [
    Message::new(b"destroy\0", b"\0", NONE.0.as_ptr()),
    Message::new(b"get_tearing_control\0", b"no\0", GET_TYPES.0.as_ptr()),
];
#[no_mangle]
pub static axia_tearing_manager_interface: Interface = Interface {
    name: c"wp_tearing_control_manager_v1".as_ptr(),
    version: 1,
    method_count: 2,
    methods: MANAGER_REQUESTS.as_ptr(),
    event_count: 0,
    events: ptr::null(),
};
#[repr(C)]
struct ControlImpl {
    hint: unsafe extern "C" fn(*mut Client, *mut Resource, u32),
    destroy: unsafe extern "C" fn(*mut Client, *mut Resource),
}
#[repr(C)]
struct ManagerImpl {
    destroy: unsafe extern "C" fn(*mut Client, *mut Resource),
    get: unsafe extern "C" fn(*mut Client, *mut Resource, u32, *mut Resource),
}
unsafe extern "C" fn destroy(_: *mut Client, resource: *mut Resource) {
    wl_resource_destroy(resource);
}
unsafe extern "C" fn hint(_: *mut Client, resource: *mut Resource, hint: u32) {
    let surface = wl_resource_get_user_data(resource);
    if surface.is_null() {
        return;
    }
    let state = axia_tearing_state(surface);
    if !state.is_null() {
        (*state).pending = i32::from(hint == 1);
    }
}
unsafe extern "C" fn gone(resource: *mut Resource) {
    let surface = wl_resource_get_user_data(resource);
    if surface.is_null() {
        return;
    }
    let state = axia_tearing_state(surface);
    if !state.is_null() {
        (*state).object = ptr::null_mut();
        (*state).pending = 0;
    }
}
static CONTROL_IMPL: ControlImpl = ControlImpl { hint, destroy };
unsafe extern "C" fn get(
    client: *mut Client,
    manager: *mut Resource,
    id: u32,
    surface: *mut Resource,
) {
    let surf = wl_resource_get_user_data(surface);
    let state = axia_tearing_state(surf);
    if state.is_null() {
        wl_resource_post_error(manager, 0, c"invalid surface".as_ptr());
        return;
    }
    if !(*state).object.is_null() {
        wl_resource_post_error(manager, 0, c"already has a tearing control".as_ptr());
        return;
    }
    let resource = wl_resource_create(client, &CONTROL, wl_resource_get_version(manager), id);
    if resource.is_null() {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(
        resource,
        (&CONTROL_IMPL as *const ControlImpl).cast(),
        surf,
        Some(gone),
    );
    (*state).object = resource;
}
static MANAGER_IMPL: ManagerImpl = ManagerImpl { destroy, get };
#[no_mangle]
pub unsafe extern "C" fn axia_wl_bind_tearing(
    client: *mut Client,
    _: *mut c_void,
    version: u32,
    id: u32,
) {
    let resource = wl_resource_create(client, &axia_tearing_manager_interface, version as i32, id);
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
pub unsafe extern "C" fn axia_tearing_commit(state: *mut TearingState) {
    if !state.is_null() {
        (*state).current = (*state).pending;
    }
}
#[no_mangle]
pub unsafe extern "C" fn axia_tearing_current(state: *const TearingState) -> i32 {
    if state.is_null() {
        0
    } else {
        (*state).current
    }
}
#[no_mangle]
pub unsafe extern "C" fn axia_tearing_surface_gone(state: *mut TearingState) {
    if !state.is_null() && !(*state).object.is_null() {
        wl_resource_set_user_data((*state).object, ptr::null_mut());
        (*state).object = ptr::null_mut();
    }
}
