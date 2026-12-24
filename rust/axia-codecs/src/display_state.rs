//! Storage for the display controller. The host and callbacks use this on the compositor thread.
use crate::{
    display_config::{Conf, DisplaySync},
    display_idle::DisplayIdle,
    display_plan::DisplayPlan,
};
use std::{
    ffi::{c_char, c_int, c_uint, c_void},
    mem::{offset_of, size_of},
    ptr, slice,
};
#[repr(C)]
struct DisplayState {
    host: *const c_void,
    path: [c_char; 4096],
    saved: Conf,
    live: Conf,
    undo: Conf,
    capture_all: c_int,
    sync: DisplaySync,
    cur: DisplayPlan,
    kelvin: c_int,
    soft: c_int,
    lut: [[u8; 256]; 3],
    idle: DisplayIdle,
    hotplug_seq: c_uint,
}
// All fields have valid all-zero representations. No Rust references to this mutable global
// cross a host call; its lifetime and single-threaded use match the compositor's former C state.
static mut STATE: DisplayState = DisplayState {
    kelvin: 6500,
    ..unsafe { std::mem::zeroed() }
};
#[no_mangle]
unsafe extern "C" fn axia_display_state_checked(
    size: usize,
    offsets: *const usize,
    n: usize,
) -> *mut DisplayState {
    let expected = [
        offset_of!(DisplayState, host),
        offset_of!(DisplayState, path),
        offset_of!(DisplayState, saved),
        offset_of!(DisplayState, live),
        offset_of!(DisplayState, undo),
        offset_of!(DisplayState, capture_all),
        offset_of!(DisplayState, sync),
        offset_of!(DisplayState, cur),
        offset_of!(DisplayState, kelvin),
        offset_of!(DisplayState, soft),
        offset_of!(DisplayState, lut),
        offset_of!(DisplayState, idle),
        offset_of!(DisplayState, hotplug_seq),
    ];
    if size != size_of::<DisplayState>() || n != expected.len() || offsets.is_null() {
        return ptr::null_mut();
    }
    if slice::from_raw_parts(offsets, n) != expected {
        return ptr::null_mut();
    }
    ptr::addr_of_mut!(STATE)
}
