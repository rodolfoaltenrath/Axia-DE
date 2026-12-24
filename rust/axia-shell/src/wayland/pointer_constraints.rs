//! Pointer constraints, owned by the Wayland thread; surfaces remain owned by C.
use super::{ffi::*, ptrlock};
use libc::c_void;
use std::ptr;

extern "C" {
    fn axia_constraint_focus(surface: *mut c_void, on: *mut i32, kb: *mut i32);
    fn axia_constraint_cursor_changed();
}

static NONE: Types<2> = Types([ptr::null(); 2]);
static REGION: Types<1> = Types([&raw const wl_region_interface]);
static LOCK_TYPES: Types<5> = Types([
    &LOCKED,
    &raw const wl_surface_interface,
    &raw const wl_pointer_interface,
    &raw const wl_region_interface,
    ptr::null(),
]);
static CONFINE_TYPES: Types<5> = Types([
    &CONFINED,
    &raw const wl_surface_interface,
    &raw const wl_pointer_interface,
    &raw const wl_region_interface,
    ptr::null(),
]);
static MANAGER_REQUESTS: [Message; 3] = [
    Message::new(b"destroy\0", b"\0", NONE.0.as_ptr()),
    Message::new(b"lock_pointer\0", b"noo?ou\0", LOCK_TYPES.0.as_ptr()),
    Message::new(b"confine_pointer\0", b"noo?ou\0", CONFINE_TYPES.0.as_ptr()),
];
#[no_mangle]
pub static axia_pointer_constraints_interface: Interface = Interface {
    name: c"zwp_pointer_constraints_v1".as_ptr(),
    version: 1,
    method_count: 3,
    methods: MANAGER_REQUESTS.as_ptr(),
    event_count: 0,
    events: ptr::null(),
};
static LOCKED_REQUESTS: [Message; 3] = [
    Message::new(b"destroy\0", b"\0", NONE.0.as_ptr()),
    Message::new(b"set_cursor_position_hint\0", b"ff\0", NONE.0.as_ptr()),
    Message::new(b"set_region\0", b"?o\0", REGION.0.as_ptr()),
];
static LOCKED_EVENTS: [Message; 2] = [
    Message::new(b"locked\0", b"\0", NONE.0.as_ptr()),
    Message::new(b"unlocked\0", b"\0", NONE.0.as_ptr()),
];
static LOCKED: Interface = Interface {
    name: c"zwp_locked_pointer_v1".as_ptr(),
    version: 1,
    method_count: 3,
    methods: LOCKED_REQUESTS.as_ptr(),
    event_count: 2,
    events: LOCKED_EVENTS.as_ptr(),
};
static CONFINED_REQUESTS: [Message; 2] = [
    Message::new(b"destroy\0", b"\0", NONE.0.as_ptr()),
    Message::new(b"set_region\0", b"?o\0", REGION.0.as_ptr()),
];
static CONFINED_EVENTS: [Message; 2] = [
    Message::new(b"confined\0", b"\0", NONE.0.as_ptr()),
    Message::new(b"unconfined\0", b"\0", NONE.0.as_ptr()),
];
static CONFINED: Interface = Interface {
    name: c"zwp_confined_pointer_v1".as_ptr(),
    version: 1,
    method_count: 2,
    methods: CONFINED_REQUESTS.as_ptr(),
    event_count: 2,
    events: CONFINED_EVENTS.as_ptr(),
};

#[repr(C)]
struct Constraint {
    resource: *mut Resource,
    surface: *mut c_void,
    lock: i32,
    active: i32,
    oneshot: i32,
    spent: i32,
}
// Only the Wayland/UI thread calls this module. Superseded resources retain their
// own allocation until libwayland invokes their destructor, but no surface pointer.
static mut CURRENT: *mut Constraint = ptr::null_mut();

unsafe fn send(k: *mut Constraint, on: bool) {
    wl_resource_post_event((*k).resource, u32::from(!on));
}
#[no_mangle]
pub unsafe extern "C" fn axia_constraint_update() {
    let k = CURRENT;
    if k.is_null() || (*k).surface.is_null() {
        return;
    }
    let (mut on, mut kb) = (0, 0);
    axia_constraint_focus((*k).surface, &mut on, &mut kb);
    let action = ptrlock::ptrlock_step(
        &raw mut (*k).active,
        &raw mut (*k).spent,
        (*k).oneshot,
        on,
        kb,
    );
    if action != 0 {
        send(k, action == 1);
        axia_constraint_cursor_changed();
    }
}
#[no_mangle]
pub unsafe extern "C" fn axia_constraint_escape() {
    let k = CURRENT;
    if !k.is_null() && ptrlock::ptrlock_escape(&raw mut (*k).active, &raw mut (*k).spent) != 0 {
        send(k, false);
        axia_constraint_cursor_changed();
    }
}
#[no_mangle]
pub unsafe extern "C" fn axia_constraint_surface_gone(surface: *mut c_void) {
    let k = CURRENT;
    if !k.is_null() && (*k).surface == surface {
        (*k).surface = ptr::null_mut();
        (*k).active = 0;
    }
}
#[no_mangle]
pub unsafe extern "C" fn wl_pointer_locked() -> i32 {
    let k = CURRENT;
    i32::from(!k.is_null() && (*k).active != 0 && (*k).lock != 0)
}
#[no_mangle]
pub unsafe extern "C" fn axia_constraint_confined_surface() -> *mut c_void {
    let k = CURRENT;
    if !k.is_null() && (*k).active != 0 && (*k).lock == 0 {
        (*k).surface
    } else {
        ptr::null_mut()
    }
}
unsafe extern "C" fn destroy(_: *mut Client, resource: *mut Resource) {
    wl_resource_destroy(resource);
}
unsafe extern "C" fn gone(resource: *mut Resource) {
    let k = wl_resource_get_user_data(resource).cast::<Constraint>();
    if k.is_null() {
        return;
    }
    if CURRENT == k {
        CURRENT = ptr::null_mut();
    }
    axia_constraint_cursor_changed();
    libc::free(k.cast());
}
unsafe extern "C" fn hint(_: *mut Client, _: *mut Resource, _: i32, _: i32) {}
unsafe extern "C" fn region(_: *mut Client, _: *mut Resource, _: *mut Resource) {}
#[repr(C)]
struct LockedImpl {
    destroy: unsafe extern "C" fn(*mut Client, *mut Resource),
    hint: unsafe extern "C" fn(*mut Client, *mut Resource, i32, i32),
    region: unsafe extern "C" fn(*mut Client, *mut Resource, *mut Resource),
}
#[repr(C)]
struct ConfinedImpl {
    destroy: unsafe extern "C" fn(*mut Client, *mut Resource),
    region: unsafe extern "C" fn(*mut Client, *mut Resource, *mut Resource),
}
static LOCKED_IMPL: LockedImpl = LockedImpl {
    destroy,
    hint,
    region,
};
static CONFINED_IMPL: ConfinedImpl = ConfinedImpl { destroy, region };
unsafe fn create(
    client: *mut Client,
    manager: *mut Resource,
    id: u32,
    surface: *mut Resource,
    lifetime: u32,
    lock: bool,
) {
    let s = wl_resource_get_user_data(surface);
    if s.is_null() {
        wl_resource_post_error(manager, 0, c"invalid surface".as_ptr());
        return;
    }
    let previous = CURRENT;
    if !previous.is_null() && (*previous).surface == s {
        wl_resource_post_error(manager, 1, c"already constrained".as_ptr());
        return;
    }
    let k = libc::calloc(1, std::mem::size_of::<Constraint>()).cast::<Constraint>();
    if k.is_null() {
        wl_client_post_no_memory(client);
        return;
    }
    let resource = wl_resource_create(client, if lock { &LOCKED } else { &CONFINED }, 1, id);
    if resource.is_null() {
        libc::free(k.cast());
        wl_client_post_no_memory(client);
        return;
    }
    (*k).resource = resource;
    (*k).surface = s;
    (*k).lock = i32::from(lock);
    (*k).oneshot = i32::from(lifetime == 1);
    let implementation = if lock {
        (&LOCKED_IMPL as *const LockedImpl).cast()
    } else {
        (&CONFINED_IMPL as *const ConfinedImpl).cast()
    };
    wl_resource_set_implementation(resource, implementation, k.cast(), Some(gone));
    if !previous.is_null() {
        if (*previous).active != 0 {
            send(previous, false);
        }
        (*previous).surface = ptr::null_mut();
    }
    CURRENT = k;
    axia_constraint_update();
}
type Create = unsafe extern "C" fn(
    *mut Client,
    *mut Resource,
    u32,
    *mut Resource,
    *mut Resource,
    *mut Resource,
    u32,
);
unsafe extern "C" fn lock(
    c: *mut Client,
    m: *mut Resource,
    id: u32,
    s: *mut Resource,
    _: *mut Resource,
    _: *mut Resource,
    life: u32,
) {
    create(c, m, id, s, life, true);
}
unsafe extern "C" fn confine(
    c: *mut Client,
    m: *mut Resource,
    id: u32,
    s: *mut Resource,
    _: *mut Resource,
    _: *mut Resource,
    life: u32,
) {
    create(c, m, id, s, life, false);
}
#[repr(C)]
struct ManagerImpl {
    destroy: unsafe extern "C" fn(*mut Client, *mut Resource),
    lock: Create,
    confine: Create,
}
static MANAGER_IMPL: ManagerImpl = ManagerImpl {
    destroy,
    lock,
    confine,
};
#[no_mangle]
pub unsafe extern "C" fn axia_wl_bind_pointer_constraints(
    client: *mut Client,
    _: *mut c_void,
    version: u32,
    id: u32,
) {
    let resource = wl_resource_create(
        client,
        &axia_pointer_constraints_interface,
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
