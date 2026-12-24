//! XDG and KDE window decorations, on the Wayland/UI thread.
use super::ffi::*;
use libc::c_void;
use std::ptr;

extern "C" {
    static xdg_toplevel_interface: Interface;
    fn axia_decoration_state(surface: *mut c_void) -> *mut DecorationState;
    fn axia_decoration_surface_resource(surface: *mut c_void) -> *mut Resource;
    fn axia_decoration_set_csd(surface: *mut c_void, csd: i32);
    fn axia_decoration_has_top(surface: *mut c_void) -> i32;
    fn axia_decoration_is_toplevel(surface: *mut c_void) -> i32;
    fn axia_decoration_reconfigure(surface: *mut c_void);
}
// Embedded in the C surface until wl_surface storage migrates.
#[repr(C)]
pub struct DecorationState {
    xdg: *mut Resource,
    kde: *mut Resource,
    kde_ssd: i32,
}
static NONE: Types<1> = Types([ptr::null()]);
static XDG_TYPES: Types<2> = Types([
    &axia_decoration_interface,
    &raw const xdg_toplevel_interface,
]);
static XDG_REQUESTS: [Message; 3] = [
    Message::new(b"destroy\0", b"\0", NONE.0.as_ptr()),
    Message::new(b"set_mode\0", b"u\0", NONE.0.as_ptr()),
    Message::new(b"unset_mode\0", b"\0", NONE.0.as_ptr()),
];
static XDG_EVENTS: [Message; 1] = [Message::new(b"configure\0", b"u\0", NONE.0.as_ptr())];
#[no_mangle]
pub static axia_decoration_interface: Interface = Interface {
    name: c"zxdg_toplevel_decoration_v1".as_ptr(),
    version: 2,
    method_count: 3,
    methods: XDG_REQUESTS.as_ptr(),
    event_count: 1,
    events: XDG_EVENTS.as_ptr(),
};
static XDG_MANAGER_REQUESTS: [Message; 2] = [
    Message::new(b"destroy\0", b"\0", NONE.0.as_ptr()),
    Message::new(b"get_toplevel_decoration\0", b"no\0", XDG_TYPES.0.as_ptr()),
];
#[no_mangle]
pub static axia_decoration_manager_interface: Interface = Interface {
    name: c"zxdg_decoration_manager_v1".as_ptr(),
    version: 2,
    method_count: 2,
    methods: XDG_MANAGER_REQUESTS.as_ptr(),
    event_count: 0,
    events: ptr::null(),
};
static KDE_TYPES: Types<2> = Types([&KDE_DECORATION, &raw const wl_surface_interface]);
static KDE_REQUESTS: [Message; 2] = [
    Message::new(b"release\0", b"\0", NONE.0.as_ptr()),
    Message::new(b"request_mode\0", b"u\0", NONE.0.as_ptr()),
];
static KDE_EVENTS: [Message; 1] = [Message::new(b"mode\0", b"u\0", NONE.0.as_ptr())];
static KDE_DECORATION: Interface = Interface {
    name: c"org_kde_kwin_server_decoration".as_ptr(),
    version: 1,
    method_count: 2,
    methods: KDE_REQUESTS.as_ptr(),
    event_count: 1,
    events: KDE_EVENTS.as_ptr(),
};
static KDE_MANAGER_REQUESTS: [Message; 1] =
    [Message::new(b"create\0", b"no\0", KDE_TYPES.0.as_ptr())];
static KDE_MANAGER_EVENTS: [Message; 1] =
    [Message::new(b"default_mode\0", b"u\0", NONE.0.as_ptr())];
#[no_mangle]
pub static axia_kde_decoration_manager_interface: Interface = Interface {
    name: c"org_kde_kwin_server_decoration_manager".as_ptr(),
    version: 1,
    method_count: 1,
    methods: KDE_MANAGER_REQUESTS.as_ptr(),
    event_count: 1,
    events: KDE_MANAGER_EVENTS.as_ptr(),
};

// Each object observes surface destruction, including older objects superseded by
// a later request. The listener must remain at a stable address until detached.
#[repr(C)]
struct Decoration {
    listener: Listener,
    surface: *mut c_void,
}
unsafe extern "C" fn surface_gone(listener: *mut Listener, _: *mut c_void) {
    wl_list_remove((*listener).link.get());
    (*listener.cast::<Decoration>()).surface = ptr::null_mut();
}
unsafe fn create_object(
    client: *mut Client,
    manager: *mut Resource,
    id: u32,
    interface: *const Interface,
    surface: *mut c_void,
    implementation: *const c_void,
    gone: Destroy,
) -> *mut Resource {
    let entry = libc::calloc(1, std::mem::size_of::<Decoration>()).cast::<Decoration>();
    if entry.is_null() {
        wl_client_post_no_memory(client);
        return ptr::null_mut();
    }
    let resource = wl_resource_create(client, interface, wl_resource_get_version(manager), id);
    if resource.is_null() {
        libc::free(entry.cast());
        wl_client_post_no_memory(client);
        return ptr::null_mut();
    }
    let owner = axia_decoration_surface_resource(surface);
    if !owner.is_null() {
        (*entry).surface = surface;
        (*entry).listener.notify = Some(surface_gone);
        wl_resource_add_destroy_listener(owner, &raw mut (*entry).listener);
    }
    wl_resource_set_implementation(resource, implementation, entry.cast(), Some(gone));
    resource
}
unsafe fn surface_of(resource: *mut Resource) -> *mut c_void {
    let entry = wl_resource_get_user_data(resource).cast::<Decoration>();
    if entry.is_null() {
        ptr::null_mut()
    } else {
        (*entry).surface
    }
}
unsafe fn detach(resource: *mut Resource) -> (*mut Decoration, *mut c_void) {
    let entry = wl_resource_get_user_data(resource).cast::<Decoration>();
    if entry.is_null() {
        return (entry, ptr::null_mut());
    }
    let surface = (*entry).surface;
    if !surface.is_null() {
        wl_list_remove((*entry).listener.link.get());
    }
    (entry, surface)
}
unsafe extern "C" fn destroy(_: *mut Client, resource: *mut Resource) {
    wl_resource_destroy(resource);
}
unsafe extern "C" fn xdg_gone(resource: *mut Resource) {
    let (entry, surface) = detach(resource);
    let state = axia_decoration_state(surface);
    if !state.is_null() && (*state).xdg == resource {
        (*state).xdg = ptr::null_mut();
        if axia_decoration_has_top(surface) != 0 {
            axia_decoration_set_csd(surface, i32::from((*state).kde_ssd == 0));
        }
    }
    libc::free(entry.cast());
}
unsafe extern "C" fn kde_gone(resource: *mut Resource) {
    let (entry, surface) = detach(resource);
    let state = axia_decoration_state(surface);
    if !state.is_null() && (*state).kde == resource {
        (*state).kde = ptr::null_mut();
    }
    libc::free(entry.cast());
}
unsafe extern "C" fn xdg_mode(_: *mut Client, resource: *mut Resource, requested: u32) {
    let mode = if requested == 1 { 1_u32 } else { 2_u32 };
    wl_resource_post_event(resource, 0, mode);
    let surface = surface_of(resource);
    if !surface.is_null() {
        axia_decoration_set_csd(surface, i32::from(mode == 1));
        axia_decoration_reconfigure(surface);
    }
}
unsafe extern "C" fn xdg_unset(client: *mut Client, resource: *mut Resource) {
    xdg_mode(client, resource, 2);
}
unsafe extern "C" fn kde_mode(_: *mut Client, resource: *mut Resource, requested: u32) {
    let server = requested == 2;
    wl_resource_post_event(resource, 0, if server { 2_u32 } else { 1_u32 });
    let surface = surface_of(resource);
    let state = axia_decoration_state(surface);
    if !state.is_null() {
        (*state).kde_ssd = i32::from(server);
        if (*state).xdg.is_null() && axia_decoration_is_toplevel(surface) != 0 {
            axia_decoration_set_csd(surface, i32::from(!server));
        }
    }
}
#[repr(C)]
struct XdgImpl {
    destroy: unsafe extern "C" fn(*mut Client, *mut Resource),
    set_mode: unsafe extern "C" fn(*mut Client, *mut Resource, u32),
    unset_mode: unsafe extern "C" fn(*mut Client, *mut Resource),
}
#[repr(C)]
struct KdeImpl {
    release: unsafe extern "C" fn(*mut Client, *mut Resource),
    mode: unsafe extern "C" fn(*mut Client, *mut Resource, u32),
}
static XDG_IMPL: XdgImpl = XdgImpl {
    destroy,
    set_mode: xdg_mode,
    unset_mode: xdg_unset,
};
static KDE_IMPL: KdeImpl = KdeImpl {
    release: destroy,
    mode: kde_mode,
};
unsafe extern "C" fn xdg_get(
    client: *mut Client,
    manager: *mut Resource,
    id: u32,
    toplevel: *mut Resource,
) {
    let surface = wl_resource_get_user_data(toplevel);
    let resource = create_object(
        client,
        manager,
        id,
        &axia_decoration_interface,
        surface,
        (&XDG_IMPL as *const XdgImpl).cast(),
        xdg_gone,
    );
    if resource.is_null() {
        return;
    }
    let state = axia_decoration_state(surface);
    if !state.is_null() {
        (*state).xdg = resource;
        axia_decoration_set_csd(surface, 0);
    }
    wl_resource_post_event(resource, 0, 2_u32);
}
unsafe extern "C" fn kde_create(
    client: *mut Client,
    manager: *mut Resource,
    id: u32,
    surface: *mut Resource,
) {
    let surface = wl_resource_get_user_data(surface);
    let resource = create_object(
        client,
        manager,
        id,
        &KDE_DECORATION,
        surface,
        (&KDE_IMPL as *const KdeImpl).cast(),
        kde_gone,
    );
    if resource.is_null() {
        return;
    }
    let state = axia_decoration_state(surface);
    if !state.is_null() {
        (*state).kde = resource;
    }
    wl_resource_post_event(resource, 0, 2_u32);
}
#[repr(C)]
struct XdgManagerImpl {
    destroy: unsafe extern "C" fn(*mut Client, *mut Resource),
    get: unsafe extern "C" fn(*mut Client, *mut Resource, u32, *mut Resource),
}
#[repr(C)]
struct KdeManagerImpl {
    create: unsafe extern "C" fn(*mut Client, *mut Resource, u32, *mut Resource),
}
static XDG_MANAGER_IMPL: XdgManagerImpl = XdgManagerImpl {
    destroy,
    get: xdg_get,
};
static KDE_MANAGER_IMPL: KdeManagerImpl = KdeManagerImpl { create: kde_create };
#[no_mangle]
pub unsafe extern "C" fn axia_wl_bind_decoration(
    client: *mut Client,
    _: *mut c_void,
    version: u32,
    id: u32,
) {
    let resource = wl_resource_create(
        client,
        &axia_decoration_manager_interface,
        version as i32,
        id,
    );
    if resource.is_null() {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(
        resource,
        (&XDG_MANAGER_IMPL as *const XdgManagerImpl).cast(),
        ptr::null_mut(),
        None,
    );
}
#[no_mangle]
pub unsafe extern "C" fn axia_wl_bind_kde_decoration(
    client: *mut Client,
    _: *mut c_void,
    version: u32,
    id: u32,
) {
    let resource = wl_resource_create(
        client,
        &axia_kde_decoration_manager_interface,
        version as i32,
        id,
    );
    if resource.is_null() {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(
        resource,
        (&KDE_MANAGER_IMPL as *const KdeManagerImpl).cast(),
        ptr::null_mut(),
        None,
    );
    wl_resource_post_event(resource, 0, 2_u32);
}
#[no_mangle]
pub unsafe extern "C" fn axia_decoration_kde_ssd(state: *const DecorationState) -> i32 {
    if state.is_null() {
        0
    } else {
        (*state).kde_ssd
    }
}
