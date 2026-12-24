//! wl_subcompositor and wl_subsurface requests on the compositor thread.
use super::ffi::*;
use libc::c_void;
use std::ptr;

extern "C" {
    fn axia_subsurface_validate(surface: *mut c_void, parent: *mut c_void) -> i32;
    fn axia_subsurface_position(surface: *mut c_void, x: i32, y: i32);
    fn axia_subsurface_attach(surface: *mut c_void, parent: *mut c_void, resource: *mut Resource);
    fn axia_subsurface_detach(surface: *mut c_void);
}

#[repr(C)]
struct SubsurfaceImplementation {
    destroy: unsafe extern "C" fn(*mut Client, *mut Resource),
    position: unsafe extern "C" fn(*mut Client, *mut Resource, i32, i32),
    above: unsafe extern "C" fn(*mut Client, *mut Resource, *mut Resource),
    below: unsafe extern "C" fn(*mut Client, *mut Resource, *mut Resource),
    sync: unsafe extern "C" fn(*mut Client, *mut Resource),
    desync: unsafe extern "C" fn(*mut Client, *mut Resource),
}
#[repr(C)]
struct SubcompositorImplementation {
    destroy: unsafe extern "C" fn(*mut Client, *mut Resource),
    get_subsurface:
        unsafe extern "C" fn(*mut Client, *mut Resource, u32, *mut Resource, *mut Resource),
}
unsafe extern "C" fn destroy(_: *mut Client, resource: *mut Resource) {
    wl_resource_destroy(resource);
}
unsafe extern "C" fn position(_: *mut Client, resource: *mut Resource, x: i32, y: i32) {
    let surface = wl_resource_get_user_data(resource);
    if !surface.is_null() {
        axia_subsurface_position(surface, x, y);
    }
}
// Preserve the current compositor behavior for stacking and sync requests.
unsafe extern "C" fn place(_: *mut Client, _: *mut Resource, _: *mut Resource) {}
unsafe extern "C" fn sync(_: *mut Client, _: *mut Resource) {}
unsafe extern "C" fn gone(resource: *mut Resource) {
    let surface = wl_resource_get_user_data(resource);
    if !surface.is_null() {
        axia_subsurface_detach(surface);
    }
}
static SUBSURFACE: SubsurfaceImplementation = SubsurfaceImplementation {
    destroy,
    position,
    above: place,
    below: place,
    sync,
    desync: sync,
};
unsafe extern "C" fn get_subsurface(
    client: *mut Client,
    manager: *mut Resource,
    id: u32,
    surface: *mut Resource,
    parent: *mut Resource,
) {
    let s = wl_resource_get_user_data(surface);
    let p = wl_resource_get_user_data(parent);
    match axia_subsurface_validate(s, p) {
        0 => {}
        1 => {
            wl_resource_post_error(manager, 0, c"invalid subsurface role".as_ptr());
            return;
        }
        2 => {
            wl_resource_post_error(manager, 1, c"invalid subsurface parent".as_ptr());
            return;
        }
        _ => {
            wl_client_post_no_memory(client);
            return;
        }
    }
    let resource = wl_resource_create(
        client,
        &raw const wl_subsurface_interface,
        wl_resource_get_version(manager),
        id,
    );
    if resource.is_null() {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(
        resource,
        (&SUBSURFACE as *const SubsurfaceImplementation).cast(),
        s,
        Some(gone),
    );
    axia_subsurface_attach(s, p, resource);
}
static SUBCOMPOSITOR: SubcompositorImplementation = SubcompositorImplementation {
    destroy,
    get_subsurface,
};

#[no_mangle]
pub unsafe extern "C" fn axia_wl_bind_subcompositor(
    client: *mut Client,
    _: *mut c_void,
    version: u32,
    id: u32,
) {
    let resource = wl_resource_create(
        client,
        &raw const wl_subcompositor_interface,
        version as i32,
        id,
    );
    if resource.is_null() {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(
        resource,
        (&SUBCOMPOSITOR as *const SubcompositorImplementation).cast(),
        ptr::null_mut(),
        None,
    );
}
