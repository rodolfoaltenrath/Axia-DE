//! Idle inhibition on the Wayland thread. Surfaces are still owned by the C host.
use super::ffi::*;
use libc::c_void;
use std::{cell::RefCell, ptr};

extern "C" {
    fn axia_idle_surface_mapped(surface: *mut Resource) -> i32;
}
static NONE: Types<1> = Types([ptr::null()]);
static CREATE_TYPES: Types<2> = Types([&INHIBITOR, &raw const wl_surface_interface]);
static INHIBITOR_REQUESTS: [Message; 1] = [Message::new(b"destroy\0", b"\0", NONE.0.as_ptr())];
static INHIBITOR: Interface = Interface {
    name: c"zwp_idle_inhibitor_v1".as_ptr(),
    version: 1,
    method_count: 1,
    methods: INHIBITOR_REQUESTS.as_ptr(),
    event_count: 0,
    events: ptr::null(),
};
static MANAGER_REQUESTS: [Message; 2] = [
    Message::new(b"destroy\0", b"\0", NONE.0.as_ptr()),
    Message::new(b"create_inhibitor\0", b"no\0", CREATE_TYPES.0.as_ptr()),
];
#[no_mangle]
pub static axia_idle_inhibit_manager_interface: Interface = Interface {
    name: c"zwp_idle_inhibit_manager_v1".as_ptr(),
    version: 1,
    method_count: 2,
    methods: MANAGER_REQUESTS.as_ptr(),
    event_count: 0,
    events: ptr::null(),
};

// The listener is first so its callback can recover the stable allocation.
#[repr(C)]
struct Inhibitor {
    listener: Listener,
    surface: *mut Resource,
}
thread_local! { static ENTRIES: RefCell<Vec<*mut Inhibitor>> = const { RefCell::new(Vec::new()) }; }

unsafe extern "C" fn surface_gone(listener: *mut Listener, _: *mut c_void) {
    let inhibitor = listener.cast::<Inhibitor>();
    wl_list_remove((*listener).link.get());
    (*inhibitor).surface = ptr::null_mut();
}
unsafe extern "C" fn inhibitor_gone(resource: *mut Resource) {
    let inhibitor = wl_resource_get_user_data(resource).cast::<Inhibitor>();
    if inhibitor.is_null() {
        return;
    }
    ENTRIES.with(|entries| entries.borrow_mut().retain(|&entry| entry != inhibitor));
    if !(*inhibitor).surface.is_null() {
        wl_list_remove((*inhibitor).listener.link.get());
    }
    libc::free(inhibitor.cast());
}
unsafe extern "C" fn destroy(_: *mut Client, resource: *mut Resource) {
    wl_resource_destroy(resource);
}
#[repr(C)]
struct InhibitorImpl {
    destroy: unsafe extern "C" fn(*mut Client, *mut Resource),
}
static INHIBITOR_IMPL: InhibitorImpl = InhibitorImpl { destroy };
unsafe extern "C" fn create(
    client: *mut Client,
    manager: *mut Resource,
    id: u32,
    surface: *mut Resource,
) {
    if ENTRIES
        .with(|entries| entries.borrow_mut().try_reserve(1))
        .is_err()
    {
        wl_client_post_no_memory(client);
        return;
    }
    let inhibitor = libc::calloc(1, std::mem::size_of::<Inhibitor>()).cast::<Inhibitor>();
    if inhibitor.is_null() {
        wl_client_post_no_memory(client);
        return;
    }
    let resource = wl_resource_create(client, &INHIBITOR, wl_resource_get_version(manager), id);
    if resource.is_null() {
        libc::free(inhibitor.cast());
        wl_client_post_no_memory(client);
        return;
    }
    (*inhibitor).surface = surface;
    (*inhibitor).listener.notify = Some(surface_gone);
    wl_resource_add_destroy_listener(surface, &raw mut (*inhibitor).listener);
    ENTRIES.with(|entries| entries.borrow_mut().push(inhibitor));
    wl_resource_set_implementation(
        resource,
        (&INHIBITOR_IMPL as *const InhibitorImpl).cast(),
        inhibitor.cast(),
        Some(inhibitor_gone),
    );
}
#[repr(C)]
struct ManagerImpl {
    destroy: unsafe extern "C" fn(*mut Client, *mut Resource),
    create: unsafe extern "C" fn(*mut Client, *mut Resource, u32, *mut Resource),
}
static MANAGER_IMPL: ManagerImpl = ManagerImpl { destroy, create };
#[no_mangle]
pub unsafe extern "C" fn axia_wl_bind_idle_inhibit(
    client: *mut Client,
    _: *mut c_void,
    version: u32,
    id: u32,
) {
    let resource = wl_resource_create(
        client,
        &axia_idle_inhibit_manager_interface,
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
pub unsafe extern "C" fn wl_idle_inhibited() -> i32 {
    ENTRIES.with(|entries| {
        i32::from(entries.borrow().iter().any(|&entry| {
            let surface = (*entry).surface;
            !surface.is_null() && axia_idle_surface_mapped(surface) != 0
        }))
    })
}
