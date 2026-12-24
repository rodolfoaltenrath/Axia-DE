//! Exercise the complete display-list host and Rust serializer using simulated KMS outputs.
use std::{
    ffi::{c_char, c_int, c_void, CStr},
    mem::MaybeUninit,
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Mode {
    clock: u32,
    hdisplay: u16,
    hsync_start: u16,
    hsync_end: u16,
    htotal: u16,
    hskew: u16,
    vdisplay: u16,
    vsync_start: u16,
    vsync_end: u16,
    vtotal: u16,
    vscan: u16,
    vrefresh: u32,
    flags: u32,
    ty: u32,
    name: [u8; 32],
}
#[repr(C)]
#[derive(Clone, Copy)]
struct KmsOutput {
    id: u32,
    ty: u32,
    type_id: u32,
    connected: c_int,
    mm_w: u32,
    mm_h: u32,
    possible_crtcs: u32,
    current_crtc: u32,
    nmodes: c_int,
    modes: *mut Mode,
    edid: *mut u8,
    edid_len: usize,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct View {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    pw: i32,
    ph: i32,
    k: f64,
    dx: i32,
    dy: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct DisplayOut {
    conn: u32,
    id: [u8; 96],
    name: [u8; 64],
    connector: [u8; 32],
    mode: Mode,
    rot: i32,
    scale: i32,
    recommended: i32,
    mm_w: i32,
    mm_h: i32,
    view: View,
}
#[repr(C)]
struct DisplayPlan {
    n: i32,
    main: i32,
    mirror: i32,
    bw: i32,
    bh: i32,
    out: [DisplayOut; 4],
}
#[repr(C)]
struct Host {
    kms: Option<unsafe extern "C" fn() -> *mut c_void>,
    redraw: Option<unsafe extern "C" fn()>,
    event: Option<unsafe extern "C" fn(*const c_char, *const c_char)>,
    heads: Option<unsafe extern "C" fn(*mut *mut c_void, c_int) -> c_int>,
}
extern "C" {
    fn display_init(host: *const Host);
    fn display_plan(outs: *const KmsOutput, n: c_int, plan: *mut DisplayPlan) -> c_int;
    fn display_resync_done(ok: c_int, applied: *const DisplayPlan);
    fn display_list_json() -> *mut c_char;
    fn axia_display_list_json(
        state: *const c_void,
        outputs: *const c_void,
        n: c_int,
        root: *const c_char,
    ) -> *mut c_char;
    fn free(p: *mut c_void);
}
static CONNECTED: AtomicBool = AtomicBool::new(false);
static SECONDARY: AtomicBool = AtomicBool::new(false);
static mut KMS: [u64; 256] = [0; 256];
static mut MODES: [Mode; 3] = [
    Mode {
        clock: 148500,
        hdisplay: 1920,
        hsync_start: 0,
        hsync_end: 0,
        htotal: 2200,
        hskew: 0,
        vdisplay: 1080,
        vsync_start: 0,
        vsync_end: 0,
        vtotal: 1125,
        vscan: 0,
        vrefresh: 0,
        flags: 0,
        ty: 8,
        name: [0; 32],
    },
    Mode {
        clock: 297000,
        hdisplay: 1920,
        hsync_start: 0,
        hsync_end: 0,
        htotal: 2200,
        hskew: 0,
        vdisplay: 1080,
        vsync_start: 0,
        vsync_end: 0,
        vtotal: 1125,
        vscan: 0,
        vrefresh: 0,
        flags: 0,
        ty: 0,
        name: [0; 32],
    },
    Mode {
        clock: 74250,
        hdisplay: 1280,
        hsync_start: 0,
        hsync_end: 0,
        htotal: 1650,
        hskew: 0,
        vdisplay: 720,
        vsync_start: 0,
        vsync_end: 0,
        vtotal: 750,
        vscan: 0,
        vrefresh: 0,
        flags: 0,
        ty: 0,
        name: [0; 32],
    },
];
unsafe extern "C" fn kms() -> *mut c_void {
    if CONNECTED.load(Ordering::SeqCst) {
        ptr::addr_of_mut!(KMS).cast()
    } else {
        ptr::null_mut()
    }
}
unsafe extern "C" fn event(_: *const c_char, _: *const c_char) {}
static HOST: Host = Host {
    kms: Some(kms),
    redraw: None,
    event: Some(event),
    heads: None,
};
#[no_mangle]
unsafe extern "C" fn kms_outputs(_: c_int, out: *mut KmsOutput, max: c_int) -> c_int {
    assert!(max >= 2);
    *out = KmsOutput {
        id: 42,
        ty: 11,
        type_id: 2,
        connected: 1,
        mm_w: 520,
        mm_h: 290,
        possible_crtcs: 1,
        current_crtc: 0,
        nmodes: 3,
        modes: ptr::addr_of_mut!(MODES).cast(),
        edid: ptr::null_mut(),
        edid_len: 0,
    };
    *out.add(1) = KmsOutput {
        id: 43,
        ty: 11,
        type_id: 3,
        connected: SECONDARY.load(Ordering::SeqCst) as i32,
        mm_w: 0,
        mm_h: 0,
        possible_crtcs: 0,
        current_crtc: 0,
        nmodes: 0,
        modes: ptr::null_mut(),
        edid: ptr::null_mut(),
        edid_len: 0,
    };
    2
}
#[no_mangle]
unsafe extern "C" fn kms_outputs_free(_: *mut KmsOutput, _: c_int) {}
#[no_mangle]
unsafe extern "C" fn kms_gamma_size(_: *mut c_void) -> c_int {
    0
}
#[no_mangle]
unsafe extern "C" fn kms_set_gamma(
    _: *mut c_void,
    _: c_int,
    _: *const u16,
    _: *const u16,
    _: *const u16,
) -> c_int {
    0
}
#[no_mangle]
unsafe extern "C" fn kms_connector_type_name(_: u32) -> *const c_char {
    c"HDMI\"A".as_ptr()
}
unsafe fn json() -> String {
    let p = display_list_json();
    assert!(!p.is_null());
    let s = CStr::from_ptr(p).to_str().unwrap().to_owned();
    free(p.cast());
    s
}
#[test]
fn simulated_host_serializes_headless_inactive_and_active_outputs() {
    let tmp = std::env::temp_dir().join(format!("axia-display-list-{}", std::process::id()));
    std::fs::create_dir(&tmp).unwrap();
    std::fs::create_dir_all(tmp.join(".config/axia")).unwrap();
    std::fs::write(tmp.join(".config/axia/displays.json"), br#"{"captureAll":true,"displays":{"HDMI\"A-2":{"w":1920,"h":1080,"refresh":60000,"rotation":0,"scale":125}}}"#).unwrap();
    std::env::set_var("HOME", &tmp);
    unsafe {
        display_init(&HOST);
        let headless = json();
        assert!(headless.starts_with("{\"onMonitor\":false,\"scale\":100,\"rotation\":0"));
        assert!(headless.contains("\"outputs\":[]"));
        println!("HEADLESS={headless}");
        CONNECTED.store(true, Ordering::SeqCst);
        let inactive = json();
        assert!(inactive.contains("\"id\":42,\"connector\":\"HDMI\\\"A-2\""));
        assert!(inactive.contains("\"active\":false"));
        assert!(!inactive.contains("\"id\":43"));
        assert!(inactive.contains("\"rates\":[120000,60000]"));
        assert!(inactive.contains(
            "\"saved\":{\"w\":1920,\"h\":1080,\"refresh\":60000,\"rotation\":0,\"scale\":125}"
        ));
        println!("INACTIVE={inactive}");
        let mut outs: [KmsOutput; 2] = std::mem::zeroed();
        assert_eq!(kms_outputs(0, outs.as_mut_ptr(), 2), 2);
        let mut plan = MaybeUninit::<DisplayPlan>::uninit();
        assert_eq!(display_plan(outs.as_ptr(), 2, plan.as_mut_ptr()), 1);
        let plan = plan.assume_init();
        display_resync_done(1, &plan);
        let active = json();
        assert!(active.contains("\"current\":true,\"main\":true,\"active\":true"));
        assert!(active.contains("\"mode\":{\"w\":1920,\"h\":1080,\"refresh\":60000}"));
        println!("ACTIVE={active}");
        SECONDARY.store(true, Ordering::SeqCst);
        let extra = json();
        assert!(extra.contains("\"id\":43"));
        assert!(extra
            .contains("\"preferred\":{\"w\":0,\"h\":0},\"recommended\":100,\"resolutions\":[]"));
        println!("EXTRA={extra}");
    }
    std::fs::remove_dir_all(tmp).unwrap();
}

#[test]
fn serializer_rejects_invalid_abi_arguments() {
    let state = [0i32; 11];
    unsafe {
        let s = state.as_ptr().cast();
        assert!(axia_display_list_json(ptr::null(), ptr::null(), 0, c"/tmp".as_ptr()).is_null());
        assert!(axia_display_list_json(s, ptr::null(), 0, ptr::null()).is_null());
        assert!(axia_display_list_json(s, ptr::null(), 1, c"/tmp".as_ptr()).is_null());
        assert!(axia_display_list_json(s, ptr::null(), -1, c"/tmp".as_ptr()).is_null());
        assert!(axia_display_list_json(s, ptr::null(), 9, c"/tmp".as_ptr()).is_null());
    }
}
