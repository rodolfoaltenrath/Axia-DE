//! wl_region requests and resource lifetime. Called on the compositor thread.
use super::ffi::*;
use libc::c_void;

#[repr(C)]
struct Rect {
    x1: i64,
    y1: i64,
    x2: i64,
    y2: i64,
}

extern "C" {
    fn input_region_new() -> *mut c_void;
    fn input_region_free(region: *mut c_void);
    fn input_region_append(region: *mut c_void, rect: Rect) -> i32;
    fn input_region_subtract(region: *mut c_void, rect: Rect) -> i32;
}

#[repr(C)]
struct RegionImplementation {
    destroy: unsafe extern "C" fn(*mut Client, *mut Resource),
    add: unsafe extern "C" fn(*mut Client, *mut Resource, i32, i32, i32, i32),
    subtract: unsafe extern "C" fn(*mut Client, *mut Resource, i32, i32, i32, i32),
}

unsafe extern "C" fn destroy(_: *mut Client, resource: *mut Resource) {
    wl_resource_destroy(resource);
}

unsafe fn rectangle(x: i32, y: i32, w: i32, h: i32) -> Option<Rect> {
    (w > 0 && h > 0).then_some(Rect {
        x1: i64::from(x),
        y1: i64::from(y),
        x2: i64::from(x) + i64::from(w),
        y2: i64::from(y) + i64::from(h),
    })
}

unsafe extern "C" fn rgn_add(
    client: *mut Client,
    resource: *mut Resource,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) {
    if let Some(rect) = rectangle(x, y, w, h) {
        if input_region_append(wl_resource_get_user_data(resource), rect) == 0 {
            wl_client_post_no_memory(client);
        }
    }
}

unsafe extern "C" fn rgn_subtract(
    client: *mut Client,
    resource: *mut Resource,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) {
    if let Some(rect) = rectangle(x, y, w, h) {
        if input_region_subtract(wl_resource_get_user_data(resource), rect) == 0 {
            wl_client_post_no_memory(client);
        }
    }
}

unsafe extern "C" fn rgn_gone(resource: *mut Resource) {
    input_region_free(wl_resource_get_user_data(resource));
}

static REGION_IMPL: RegionImplementation = RegionImplementation {
    destroy,
    add: rgn_add,
    subtract: rgn_subtract,
};

#[no_mangle]
pub unsafe extern "C" fn axia_wl_region_create(
    client: *mut Client,
    parent: *mut Resource,
    id: u32,
) {
    let region = input_region_new();
    if region.is_null() {
        wl_client_post_no_memory(client);
        return;
    }
    let resource = wl_resource_create(
        client,
        &raw const wl_region_interface,
        wl_resource_get_version(parent),
        id,
    );
    if resource.is_null() {
        input_region_free(region);
        wl_client_post_no_memory(client);
        return;
    }
    wl_resource_set_implementation(
        resource,
        (&REGION_IMPL as *const RegionImplementation).cast(),
        region,
        Some(rgn_gone),
    );
}
