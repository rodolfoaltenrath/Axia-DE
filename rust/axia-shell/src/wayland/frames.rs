//! wl_surface.frame callback queues, on the Wayland/UI thread.
use super::ffi::*;
use libc::c_void;
use std::ptr;

extern "C" {
    fn axia_frames_state(surface: *mut c_void) -> *mut FrameState;
}
// Embedded in the C surface until the remaining wl_surface state migrates.
#[repr(C)]
pub struct FrameState {
    pending: List,
    committed: List,
}
unsafe extern "C" fn callback_gone(resource: *mut Resource) {
    wl_list_remove(wl_resource_get_link(resource));
}
#[no_mangle]
pub unsafe extern "C" fn axia_wl_surface_frame(
    client: *mut Client,
    surface: *mut Resource,
    id: u32,
) {
    let state = axia_frames_state(wl_resource_get_user_data(surface));
    if state.is_null() {
        wl_resource_post_error(surface, 0, c"invalid surface".as_ptr());
        return;
    }
    let callback = wl_resource_create(client, &raw const wl_callback_interface, 1, id);
    if callback.is_null() {
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(callback, ptr::null(), ptr::null_mut(), Some(callback_gone));
    let pending = &raw mut (*state).pending;
    wl_list_insert((*pending).prev, wl_resource_get_link(callback));
}
#[no_mangle]
pub unsafe extern "C" fn axia_frames_init(state: *mut FrameState) {
    if state.is_null() {
        return;
    }
    wl_list_init(&raw mut (*state).pending);
    wl_list_init(&raw mut (*state).committed);
}
#[no_mangle]
pub unsafe extern "C" fn axia_frames_commit(state: *mut FrameState) {
    if state.is_null() {
        return;
    }
    let pending = &raw mut (*state).pending;
    let committed = &raw mut (*state).committed;
    wl_list_insert_list((*committed).prev, pending);
    wl_list_init(pending);
}
#[no_mangle]
pub unsafe extern "C" fn axia_frames_done(state: *mut FrameState, time: u32) -> i32 {
    if state.is_null() {
        return 0;
    }
    let list = &raw mut (*state).committed;
    let mut any = false;
    while (*list).next != list {
        let callback = wl_resource_from_link((*list).next);
        wl_resource_post_event(callback, 0, time);
        wl_resource_destroy(callback); // callback_gone unlinks it
        any = true;
    }
    i32::from(any)
}
unsafe fn clear(list: *mut List) {
    while (*list).next != list {
        wl_resource_destroy(wl_resource_from_link((*list).next));
    }
}
#[no_mangle]
pub unsafe extern "C" fn axia_frames_clear(state: *mut FrameState) {
    if state.is_null() {
        return;
    }
    clear(&raw mut (*state).pending);
    clear(&raw mut (*state).committed);
}
