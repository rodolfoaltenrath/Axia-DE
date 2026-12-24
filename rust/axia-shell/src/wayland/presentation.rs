//! Wayland presentation feedback queues on the compositor thread.
use super::ffi::*;
use libc::c_void;
use std::ptr;

extern "C" {
    fn axia_presentation_state(surface: *mut c_void) -> *mut PresentationState;
    fn axia_presentation_sync_outputs(surface: *mut c_void, feedback: *mut Resource);
}
// Embedded in the C surface until wl_surface storage migrates.
#[repr(C)]
pub struct PresentationState {
    pending: List,
    committed: List,
    sent: List,
}
static NONE: Types<7> = Types([ptr::null(); 7]);
static FEEDBACK_TYPES: Types<2> = Types([&raw const wl_surface_interface, &FEEDBACK]);
static OUTPUT_TYPES: Types<1> = Types([&raw const wl_output_interface]);
static FEEDBACK_EVENTS: [Message; 3] = [
    Message::new(b"sync_output\0", b"o\0", OUTPUT_TYPES.0.as_ptr()),
    Message::new(b"presented\0", b"uuuuuuu\0", NONE.0.as_ptr()),
    Message::new(b"discarded\0", b"\0", NONE.0.as_ptr()),
];
static FEEDBACK: Interface = Interface {
    name: c"wp_presentation_feedback".as_ptr(),
    version: 2,
    method_count: 0,
    methods: ptr::null(),
    event_count: 3,
    events: FEEDBACK_EVENTS.as_ptr(),
};
static REQUESTS: [Message; 2] = [
    Message::new(b"destroy\0", b"\0", NONE.0.as_ptr()),
    Message::new(b"feedback\0", b"on\0", FEEDBACK_TYPES.0.as_ptr()),
];
static EVENTS: [Message; 1] = [Message::new(b"clock_id\0", b"u\0", NONE.0.as_ptr())];
#[no_mangle]
pub static axia_presentation_interface: Interface = Interface {
    name: c"wp_presentation".as_ptr(),
    version: 2,
    method_count: 2,
    methods: REQUESTS.as_ptr(),
    event_count: 1,
    events: EVENTS.as_ptr(),
};
unsafe extern "C" fn destroy(_: *mut Client, resource: *mut Resource) {
    wl_resource_destroy(resource);
}
unsafe extern "C" fn feedback_gone(resource: *mut Resource) {
    wl_list_remove(wl_resource_get_link(resource));
}
unsafe extern "C" fn feedback(
    client: *mut Client,
    manager: *mut Resource,
    surface: *mut Resource,
    id: u32,
) {
    let surface = wl_resource_get_user_data(surface);
    let state = axia_presentation_state(surface);
    if state.is_null() {
        wl_resource_post_error(manager, 0, c"invalid surface".as_ptr());
        return;
    }
    let resource = wl_resource_create(client, &FEEDBACK, 1, id);
    if resource.is_null() {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(resource, ptr::null(), ptr::null_mut(), Some(feedback_gone));
    let pending = &raw mut (*state).pending;
    wl_list_insert((*pending).prev, wl_resource_get_link(resource));
}
#[repr(C)]
struct PresentationImpl {
    destroy: unsafe extern "C" fn(*mut Client, *mut Resource),
    feedback: unsafe extern "C" fn(*mut Client, *mut Resource, *mut Resource, u32),
}
static IMPL: PresentationImpl = PresentationImpl { destroy, feedback };
#[no_mangle]
pub unsafe extern "C" fn axia_wl_bind_presentation(
    client: *mut Client,
    _: *mut c_void,
    version: u32,
    id: u32,
) {
    let resource = wl_resource_create(client, &axia_presentation_interface, version as i32, id);
    if resource.is_null() {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(
        resource,
        (&IMPL as *const PresentationImpl).cast(),
        ptr::null_mut(),
        None,
    );
    wl_resource_post_event(resource, 0, libc::CLOCK_MONOTONIC as u32);
}
#[no_mangle]
pub unsafe extern "C" fn axia_presentation_init(state: *mut PresentationState) {
    if state.is_null() {
        return;
    }
    wl_list_init(&raw mut (*state).pending);
    wl_list_init(&raw mut (*state).committed);
    wl_list_init(&raw mut (*state).sent);
}
unsafe fn append(destination: *mut List, source: *mut List) {
    wl_list_insert_list((*destination).prev, source);
    wl_list_init(source);
}
#[no_mangle]
pub unsafe extern "C" fn axia_presentation_commit(state: *mut PresentationState) {
    if !state.is_null() {
        append(&raw mut (*state).committed, &raw mut (*state).pending);
    }
}
#[no_mangle]
pub unsafe extern "C" fn axia_presentation_frame_done(state: *mut PresentationState) {
    if !state.is_null() {
        append(&raw mut (*state).sent, &raw mut (*state).committed);
    }
}
unsafe fn discard(list: *mut List) -> bool {
    let mut any = false;
    while (*list).next != list {
        let feedback = wl_resource_from_link((*list).next);
        wl_resource_post_event(feedback, 2);
        wl_resource_destroy(feedback); // callback unlinks it
        any = true;
    }
    any
}
#[no_mangle]
pub unsafe extern "C" fn axia_presentation_discard_unseen(state: *mut PresentationState) -> i32 {
    if state.is_null() {
        return 0;
    }
    let committed = discard(&raw mut (*state).committed);
    let sent = discard(&raw mut (*state).sent);
    i32::from(committed || sent)
}
#[no_mangle]
pub unsafe extern "C" fn axia_presentation_clear(state: *mut PresentationState) {
    if state.is_null() {
        return;
    }
    discard(&raw mut (*state).pending);
    discard(&raw mut (*state).committed);
    discard(&raw mut (*state).sent);
}
#[no_mangle]
pub unsafe extern "C" fn axia_presentation_sync_output(
    feedback: *mut Resource,
    output: *mut Resource,
) {
    if !feedback.is_null() && !output.is_null() {
        wl_resource_post_event(feedback, 0, output);
    }
}
#[no_mangle]
pub unsafe extern "C" fn axia_presentation_presented(
    state: *mut PresentationState,
    surface: *mut c_void,
    ns: u64,
    seq: u32,
    refresh: u32,
) {
    if state.is_null() || surface.is_null() {
        return;
    }
    let list = &raw mut (*state).sent;
    while (*list).next != list {
        let feedback = wl_resource_from_link((*list).next);
        axia_presentation_sync_outputs(surface, feedback);
        let sec = ns / 1_000_000_000;
        wl_resource_post_event(
            feedback,
            1,
            (sec >> 32) as u32,
            sec as u32,
            (ns % 1_000_000_000) as u32,
            refresh,
            0_u32,
            seq,
            7_u32,
        );
        wl_resource_destroy(feedback);
    }
}
