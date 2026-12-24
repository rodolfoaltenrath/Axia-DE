//! Public display entry points that no longer need a C implementation.
//! Access is confined to the compositor thread; no Rust borrow is held over host callbacks.
use crate::{
    display_actions, display_config,
    display_identity::{ConnectorName, Output},
    display_plan::{self, DisplayPlan},
    display_state::state_ptr,
    edid::ModeInfo,
};
use std::{
    ffi::{c_char, c_int, c_void},
    ptr,
};
#[repr(C)]
struct Host {
    kms: Option<unsafe extern "C" fn() -> *mut c_void>,
    redraw: Option<unsafe extern "C" fn()>,
    event: Option<unsafe extern "C" fn(*const c_char, *const c_char)>,
    heads: Option<unsafe extern "C" fn(*mut *mut c_void, c_int) -> c_int>,
}
extern "C" {
    fn kms_connector_type_name(t: u32) -> *const c_char;
}
unsafe fn kms() -> *mut c_void {
    let s = state_ptr();
    let host = ptr::read(ptr::addr_of!((*s).host)).cast::<Host>();
    if host.is_null() {
        return ptr::null_mut();
    }
    let callback = ptr::read(ptr::addr_of!((*host).kms));
    callback.map_or(ptr::null_mut(), |f| f())
}
#[no_mangle]
unsafe extern "C" fn display_plan(
    outputs: *const Output,
    n: c_int,
    plan: *mut DisplayPlan,
) -> c_int {
    let s = state_ptr();
    display_plan::axia_display_plan(
        ptr::addr_of!((*s).live),
        outputs,
        n,
        plan,
        Some(kms_connector_type_name as ConnectorName),
    )
}
#[no_mangle]
unsafe extern "C" fn display_pick(
    outputs: *const Output,
    n: c_int,
    index: *mut c_int,
    mode: *mut ModeInfo,
) -> c_int {
    let s = state_ptr();
    display_plan::axia_display_pick(
        ptr::addr_of!((*s).live),
        outputs,
        n,
        index,
        mode,
        Some(kms_connector_type_name as ConnectorName),
    )
}
#[no_mangle]
unsafe extern "C" fn display_take_resync() -> c_int {
    let s = state_ptr();
    let sync = ptr::addr_of_mut!((*s).sync);
    if display_config::axia_display_sync_dirty(sync) == 0 || kms().is_null() {
        return 0;
    }
    display_config::axia_display_sync_take(sync);
    1
}
#[no_mangle]
unsafe extern "C" fn display_current() -> *const DisplayPlan {
    ptr::addr_of!((*state_ptr()).cur)
}
#[no_mangle]
unsafe extern "C" fn display_cpu_only() -> c_int {
    let s = state_ptr();
    let p = ptr::addr_of!((*s).cur);
    let n = ptr::read(ptr::addr_of!((*p).n));
    if !(0..=4).contains(&n) {
        return 0;
    }
    for i in 0..n as usize {
        if ptr::read(ptr::addr_of!((*p).out[i].rotation)) != 0 {
            return 1;
        }
    }
    0
}
#[no_mangle]
unsafe extern "C" fn display_temperature() -> c_int {
    ptr::read(ptr::addr_of!((*state_ptr()).kelvin))
}
#[no_mangle]
unsafe extern "C" fn display_soft_lut() -> *const u8 {
    let s = state_ptr();
    if ptr::read(ptr::addr_of!((*s).soft)) == 0 {
        ptr::null()
    } else {
        ptr::addr_of!((*s).lut).cast()
    }
}
#[no_mangle]
unsafe extern "C" fn display_set_mirror(on: c_int) -> c_int {
    if kms().is_null() {
        return -1;
    }
    let s = state_ptr();
    display_actions::axia_display_set_mirror(
        ptr::addr_of_mut!((*s).live),
        ptr::addr_of_mut!((*s).undo),
        ptr::addr_of_mut!((*s).sync),
        on,
    )
}
#[no_mangle]
unsafe extern "C" fn display_set_capture_all(all: c_int) {
    let s = state_ptr();
    let value = c_int::from(all != 0);
    if ptr::read(ptr::addr_of!((*s).capture_all)) == value {
        return;
    }
    ptr::write(ptr::addr_of_mut!((*s).capture_all), value);
    display_config::axia_display_config_store(
        ptr::addr_of!((*s).path).cast(),
        ptr::addr_of!((*s).saved),
        value,
    );
}
#[no_mangle]
unsafe extern "C" fn display_capture_all() -> c_int {
    ptr::read(ptr::addr_of!((*state_ptr()).capture_all))
}
#[no_mangle]
unsafe extern "C" fn display_arrange(
    conn: u32,
    x: c_int,
    y: c_int,
    apply: c_int,
    sx: *mut c_int,
    sy: *mut c_int,
) -> c_int {
    let s = state_ptr();
    display_actions::axia_display_arrange(
        ptr::addr_of!((*s).cur),
        ptr::addr_of_mut!((*s).live),
        ptr::addr_of_mut!((*s).undo),
        ptr::addr_of_mut!((*s).sync),
        conn,
        x,
        y,
        apply,
        sx,
        sy,
    )
}
#[no_mangle]
unsafe extern "C" fn display_hotplug_seq() -> u32 {
    ptr::read(ptr::addr_of!((*state_ptr()).hotplug_seq))
}
