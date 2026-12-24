//! Cursor-shape protocol on the Wayland thread; the image state remains in C.
use super::ffi::*;
use libc::c_void;
use std::ptr;

extern "C" {
    static zwp_tablet_tool_v2_interface: Interface;
    fn wl__pointer_focus() -> *mut Resource;
    fn axia_cursor_shape_apply(shape: u32);
}
static NONE: Types<2> = Types([ptr::null(); 2]);
static POINTER_TYPES: Types<2> = Types([&DEVICE, &raw const wl_pointer_interface]);
static TABLET_TYPES: Types<2> = Types([&DEVICE, &raw const zwp_tablet_tool_v2_interface]);
static DEVICE_REQUESTS: [Message; 2] = [
    Message::new(b"destroy\0", b"\0", NONE.0.as_ptr()),
    Message::new(b"set_shape\0", b"uu\0", NONE.0.as_ptr()),
];
static DEVICE: Interface = Interface {
    name: c"wp_cursor_shape_device_v1".as_ptr(),
    version: 2,
    method_count: 2,
    methods: DEVICE_REQUESTS.as_ptr(),
    event_count: 0,
    events: ptr::null(),
};
static MANAGER_REQUESTS: [Message; 3] = [
    Message::new(b"destroy\0", b"\0", NONE.0.as_ptr()),
    Message::new(b"get_pointer\0", b"no\0", POINTER_TYPES.0.as_ptr()),
    Message::new(b"get_tablet_tool_v2\0", b"no\0", TABLET_TYPES.0.as_ptr()),
];
#[no_mangle]
pub static axia_cursor_shape_manager_interface: Interface = Interface {
    name: c"wp_cursor_shape_manager_v1".as_ptr(),
    version: 2,
    method_count: 3,
    methods: MANAGER_REQUESTS.as_ptr(),
    event_count: 0,
    events: ptr::null(),
};
unsafe extern "C" fn destroy(_: *mut Client, resource: *mut Resource) {
    wl_resource_destroy(resource);
}
unsafe extern "C" fn set_shape(client: *mut Client, resource: *mut Resource, _: u32, shape: u32) {
    // Preserve the C implementation's accepted range, even for a version-1 device.
    if !(1..=36).contains(&shape) {
        wl_resource_post_error(resource, 1, c"invalid shape %u".as_ptr(), shape);
        return;
    }
    let focus = wl__pointer_focus();
    if !focus.is_null() && wl_resource_get_client(focus) == client {
        axia_cursor_shape_apply(shape);
    }
}
#[repr(C)]
struct DeviceImpl {
    destroy: unsafe extern "C" fn(*mut Client, *mut Resource),
    set_shape: unsafe extern "C" fn(*mut Client, *mut Resource, u32, u32),
}
static DEVICE_IMPL: DeviceImpl = DeviceImpl { destroy, set_shape };
unsafe extern "C" fn get_device(
    client: *mut Client,
    manager: *mut Resource,
    id: u32,
    _: *mut Resource,
) {
    let resource = wl_resource_create(client, &DEVICE, wl_resource_get_version(manager), id);
    if resource.is_null() {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(
        resource,
        (&DEVICE_IMPL as *const DeviceImpl).cast(),
        ptr::null_mut(),
        None,
    );
}
#[repr(C)]
struct ManagerImpl {
    destroy: unsafe extern "C" fn(*mut Client, *mut Resource),
    get_pointer: unsafe extern "C" fn(*mut Client, *mut Resource, u32, *mut Resource),
    get_tablet: unsafe extern "C" fn(*mut Client, *mut Resource, u32, *mut Resource),
}
static MANAGER_IMPL: ManagerImpl = ManagerImpl {
    destroy,
    get_pointer: get_device,
    get_tablet: get_device,
};
#[no_mangle]
pub unsafe extern "C" fn axia_wl_bind_cursor_shape(
    client: *mut Client,
    _: *mut c_void,
    version: u32,
    id: u32,
) {
    let resource = wl_resource_create(
        client,
        &axia_cursor_shape_manager_interface,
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
