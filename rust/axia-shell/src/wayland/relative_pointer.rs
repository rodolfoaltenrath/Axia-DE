//! Relative mouse protocol and dispatch on the Wayland/UI thread.
use super::ffi::*;
use libc::c_void;
use std::{cell::RefCell, ptr};

extern "C" {
    fn wl__pointer_focus() -> *mut Resource;
    fn wl__pointers() -> *mut List;
}
#[derive(Clone, Copy)]
struct Entry {
    resource: *mut Resource,
    client: *mut Client,
}
thread_local! { static ENTRIES: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) }; }

static NONE: Types<6> = Types([ptr::null(); 6]);
static GET_TYPES: Types<2> = Types([&RELATIVE, &raw const wl_pointer_interface]);
static RELATIVE_REQUESTS: [Message; 1] = [Message::new(b"destroy\0", b"\0", NONE.0.as_ptr())];
static RELATIVE_EVENTS: [Message; 1] = [Message::new(
    b"relative_motion\0",
    b"uuffff\0",
    NONE.0.as_ptr(),
)];
static RELATIVE: Interface = Interface {
    name: c"zwp_relative_pointer_v1".as_ptr(),
    version: 1,
    method_count: 1,
    methods: RELATIVE_REQUESTS.as_ptr(),
    event_count: 1,
    events: RELATIVE_EVENTS.as_ptr(),
};
static MANAGER_REQUESTS: [Message; 2] = [
    Message::new(b"destroy\0", b"\0", NONE.0.as_ptr()),
    Message::new(b"get_relative_pointer\0", b"no\0", GET_TYPES.0.as_ptr()),
];
#[no_mangle]
pub static axia_relative_pointer_manager_interface: Interface = Interface {
    name: c"zwp_relative_pointer_manager_v1".as_ptr(),
    version: 1,
    method_count: 2,
    methods: MANAGER_REQUESTS.as_ptr(),
    event_count: 0,
    events: ptr::null(),
};
#[repr(C)]
struct RelativeImpl {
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
unsafe extern "C" fn gone(resource: *mut Resource) {
    ENTRIES.with(|state| {
        state
            .borrow_mut()
            .retain(|entry| entry.resource != resource)
    });
}
static RELATIVE_IMPL: RelativeImpl = RelativeImpl { destroy };
unsafe extern "C" fn get(client: *mut Client, manager: *mut Resource, id: u32, _: *mut Resource) {
    let resource = wl_resource_create(client, &RELATIVE, wl_resource_get_version(manager), id);
    if resource.is_null() {
        wl_client_post_no_memory(client);
        return;
    }
    let registered = ENTRIES.with(|state| {
        let mut entries = state.borrow_mut();
        if entries.try_reserve(1).is_err() {
            return false;
        }
        entries.push(Entry { resource, client });
        true
    });
    if !registered {
        wl_resource_destroy(resource);
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(
        resource,
        (&RELATIVE_IMPL as *const RelativeImpl).cast(),
        ptr::null_mut(),
        Some(gone),
    );
}
static MANAGER_IMPL: ManagerImpl = ManagerImpl { destroy, get };
#[no_mangle]
pub unsafe extern "C" fn axia_wl_bind_relative_pointer(
    client: *mut Client,
    _: *mut c_void,
    version: u32,
    id: u32,
) {
    let resource = wl_resource_create(
        client,
        &axia_relative_pointer_manager_interface,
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

// Match wl_fixed_from_double: 24.8 values rounded to nearest, ties away from zero.
fn fixed(value: f64) -> i32 {
    (value * 256.0).round() as i32
}
#[no_mangle]
pub unsafe extern "C" fn wl_pointer_relative(dx: f64, dy: f64) {
    if dx == 0.0 && dy == 0.0 {
        return;
    }
    let focus = wl__pointer_focus();
    if focus.is_null() {
        return;
    }
    let client = wl_resource_get_client(focus);
    if client.is_null() {
        return;
    }
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut time);
    let us = (time.tv_sec as u64)
        .wrapping_mul(1_000_000)
        .wrapping_add(time.tv_nsec as u64 / 1_000);
    let (x, y) = (fixed(dx), fixed(dy));
    let count = ENTRIES.with(|state| state.borrow().len());
    let mut sent = false;
    // No allocation per motion and no RefCell borrow across libwayland calls.
    for i in (0..count).rev() {
        let entry = ENTRIES.with(|state| state.borrow().get(i).copied());
        if let Some(entry) = entry.filter(|entry| entry.client == client) {
            wl_resource_post_event(entry.resource, 0, (us >> 32) as u32, us as u32, x, y, x, y);
            sent = true;
        }
    }
    if !sent {
        return;
    }
    let head = wl__pointers();
    if head.is_null() {
        return;
    }
    let mut link = (*head).next;
    while !link.is_null() && link != head {
        let next = (*link).next;
        let resource = wl_resource_from_link(link);
        if wl_resource_get_client(resource) == client && wl_resource_get_version(resource) >= 5 {
            wl_resource_post_event(resource, 5);
        }
        link = next;
    }
}
