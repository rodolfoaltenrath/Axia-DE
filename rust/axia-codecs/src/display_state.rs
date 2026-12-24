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
pub(crate) struct DisplayState {
    pub(crate) host: *const c_void,
    pub(crate) path: [c_char; 4096],
    pub(crate) saved: Conf,
    pub(crate) live: Conf,
    pub(crate) undo: Conf,
    pub(crate) capture_all: c_int,
    pub(crate) sync: DisplaySync,
    pub(crate) cur: DisplayPlan,
    pub(crate) kelvin: c_int,
    pub(crate) soft: c_int,
    pub(crate) lut: [[u8; 256]; 3],
    pub(crate) idle: DisplayIdle,
    pub(crate) hotplug_seq: c_uint,
}
// All fields have valid all-zero representations. No Rust references to this mutable global
// cross a host call; its lifetime and single-threaded use match the compositor's former C state.
static mut STATE: DisplayState = DisplayState {
    kelvin: 6500,
    ..unsafe { std::mem::zeroed() }
};
pub(crate) fn state_ptr() -> *mut DisplayState {
    ptr::addr_of_mut!(STATE)
}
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
    state_ptr()
}
