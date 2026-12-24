//! Exercise the complete display-list host and Rust serializer using simulated KMS outputs.
use std::{
    ffi::{c_char, c_int, c_void, CStr},
    mem::MaybeUninit,
    ptr,
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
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
#[derive(Clone, Copy)]
struct Saved {
    id: [c_char; 96],
    w: i32,
    h: i32,
    refresh: i32,
    rotation: i32,
    scale: i32,
    x: i32,
    y: i32,
    placed: i32,
}
#[repr(C)]
struct Conf {
    entries: [Saved; 16],
    n: i32,
    mirror: i32,
    main: [c_char; 96],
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
    fn axia_display_plan(
        conf: *const Conf,
        outs: *const KmsOutput,
        n: c_int,
        plan: *mut DisplayPlan,
        name: Option<unsafe extern "C" fn(u32) -> *const c_char>,
    ) -> c_int;
    fn display_resync_done(ok: c_int, applied: *const DisplayPlan);
    fn display_list_json() -> *mut c_char;
    fn axia_display_outputs_json(
        plan: *const DisplayPlan,
        saved: *const Conf,
        on: c_int,
        capture: c_int,
        temp: c_int,
        gamma: c_int,
        soft: c_int,
        outputs: *const KmsOutput,
        n: c_int,
        root: *const c_char,
        name: Option<unsafe extern "C" fn(u32) -> *const c_char>,
    ) -> *mut c_char;
    fn free(p: *mut c_void);
}
static CONNECTED: AtomicBool = AtomicBool::new(false);
static SECONDARY: AtomicBool = AtomicBool::new(false);
static DUPLICATE: AtomicBool = AtomicBool::new(false);
fn fixture_edid() -> &'static [u8] {
    static EDID: OnceLock<Vec<u8>> = OnceLock::new();
    EDID.get_or_init(|| "00ffffffffffff0049143412000000002a180104a520147806ee91a3544c99260f5054210800e1c0d1c0d100a940b300950081808140ea2900c051201c304026444045cb10000018000000f7000a004082002820000000000000000000fd00327d1ea0ff010a202020202020000000fc0051454d55204d6f6e69746f720a013a".as_bytes().chunks_exact(2).map(|c|u8::from_str_radix(std::str::from_utf8(c).unwrap(),16).unwrap()).collect())
}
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
    let duplicate = DUPLICATE.load(Ordering::SeqCst);
    let edid = if duplicate {
        fixture_edid().as_ptr() as *mut u8
    } else {
        ptr::null_mut()
    };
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
        edid,
        edid_len: if duplicate { 128 } else { 0 },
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
        nmodes: if duplicate { 3 } else { 0 },
        modes: if duplicate {
            ptr::addr_of_mut!(MODES).cast()
        } else {
            ptr::null_mut()
        },
        edid,
        edid_len: if duplicate { 128 } else { 0 },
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
        DUPLICATE.store(true, Ordering::SeqCst);
        let duplicate = json();
        assert!(duplicate.contains("\"identity\":\"RHT-1234-QEMU_Monitor\""));
        assert!(duplicate.contains("\"identity\":\"RHT-1234-QEMU_Monitor@HDMI\\\"A-3\""));
        println!("DUPLICATE={duplicate}");
    }
    std::fs::remove_dir_all(tmp).unwrap();
}

#[test]
fn serializer_rejects_invalid_abi_arguments() {
    unsafe {
        let mut plan: DisplayPlan = std::mem::zeroed();
        let conf: Conf = std::mem::zeroed();
        let cb = Some(kms_connector_type_name as unsafe extern "C" fn(u32) -> *const c_char);
        assert!(axia_display_outputs_json(
            ptr::null(),
            &conf,
            0,
            0,
            6500,
            0,
            0,
            ptr::null(),
            0,
            c"/tmp".as_ptr(),
            cb
        )
        .is_null());
        assert!(axia_display_outputs_json(
            &plan,
            ptr::null(),
            0,
            0,
            6500,
            0,
            0,
            ptr::null(),
            0,
            c"/tmp".as_ptr(),
            cb
        )
        .is_null());
        assert!(axia_display_outputs_json(
            &plan,
            &conf,
            0,
            0,
            6500,
            0,
            0,
            ptr::null(),
            0,
            ptr::null(),
            cb
        )
        .is_null());
        assert!(axia_display_outputs_json(
            &plan,
            &conf,
            0,
            0,
            6500,
            0,
            0,
            ptr::null(),
            1,
            c"/tmp".as_ptr(),
            cb
        )
        .is_null());
        assert!(axia_display_outputs_json(
            &plan,
            &conf,
            0,
            0,
            6500,
            0,
            0,
            ptr::null(),
            -1,
            c"/tmp".as_ptr(),
            cb
        )
        .is_null());
        assert!(axia_display_outputs_json(
            &plan,
            &conf,
            0,
            0,
            6500,
            0,
            0,
            ptr::null(),
            9,
            c"/tmp".as_ptr(),
            cb
        )
        .is_null());
        assert!(axia_display_outputs_json(
            &plan,
            &conf,
            0,
            0,
            6500,
            0,
            0,
            ptr::null(),
            0,
            c"/tmp".as_ptr(),
            None
        )
        .is_null());
        plan.n = 1;
        plan.main = 1;
        assert!(axia_display_outputs_json(
            &plan,
            &conf,
            0,
            0,
            6500,
            0,
            0,
            ptr::null(),
            0,
            c"/tmp".as_ptr(),
            cb
        )
        .is_null());
    }
}

#[test]
fn planning_handles_main_rotation_mirroring_and_invalid_buffers() {
    unsafe {
        let mut conf: Conf = std::mem::zeroed();
        let put = |dst: &mut [c_char; 96], src: &[u8]| {
            for (d, s) in dst.iter_mut().zip(src) {
                *d = *s as c_char;
            }
        };
        put(&mut conf.main, b"HDMI\"A-3");
        put(&mut conf.entries[0].id, b"HDMI\"A-2");
        conf.entries[0].w = 1920;
        conf.entries[0].h = 1080;
        conf.entries[0].refresh = 120000;
        conf.entries[0].scale = 100;
        conf.entries[0].x = 700;
        conf.entries[0].placed = 1;
        put(&mut conf.entries[1].id, b"HDMI\"A-3");
        conf.entries[1].w = 1920;
        conf.entries[1].h = 1080;
        conf.entries[1].refresh = 60000;
        conf.entries[1].rotation = 1;
        conf.entries[1].scale = 125;
        conf.n = 2;
        let mut outs: [KmsOutput; 2] = std::mem::zeroed();
        for (i, out) in outs.iter_mut().enumerate() {
            out.id = 42 + i as u32;
            out.ty = 11;
            out.type_id = 2 + i as u32;
            out.connected = 1;
            out.mm_w = 520;
            out.mm_h = 290;
            out.nmodes = 3;
            out.modes = ptr::addr_of_mut!(MODES).cast();
        }
        let mut plan = MaybeUninit::<DisplayPlan>::uninit();
        assert_eq!(
            axia_display_plan(
                &conf,
                outs.as_ptr(),
                2,
                plan.as_mut_ptr(),
                Some(kms_connector_type_name)
            ),
            2
        );
        let mut plan = plan.assume_init();
        assert_eq!((plan.n, plan.main, plan.mirror), (2, 0, 0));
        assert_eq!((plan.out[0].conn, plan.out[1].conn), (43, 42));
        assert_eq!(
            (
                plan.out[0].rot,
                plan.out[0].scale,
                plan.out[0].view.pw,
                plan.out[0].view.ph
            ),
            (1, 125, 1080, 1920)
        );
        assert_eq!(plan.out[1].mode.clock, 297000);
        conf.mirror = 1;
        assert_eq!(
            axia_display_plan(
                &conf,
                outs.as_ptr(),
                2,
                &mut plan,
                Some(kms_connector_type_name)
            ),
            2
        );
        assert_eq!(plan.mirror, 1);
        assert_eq!(
            (plan.out[1].view.w, plan.out[1].view.h),
            (plan.out[0].view.w, plan.out[0].view.h)
        );
        outs[0].modes = ptr::null_mut();
        assert_eq!(
            axia_display_plan(
                &conf,
                outs.as_ptr(),
                2,
                &mut plan,
                Some(kms_connector_type_name)
            ),
            0
        );
        assert_eq!((plan.n, plan.bw, plan.bh), (0, 0, 0));
        assert_eq!(
            axia_display_plan(
                &conf,
                ptr::null(),
                1,
                &mut plan,
                Some(kms_connector_type_name)
            ),
            0
        );
        assert_eq!(
            axia_display_plan(&conf, outs.as_ptr(), 2, &mut plan, None),
            0
        );
        assert_eq!(
            axia_display_plan(
                &conf,
                outs.as_ptr(),
                2,
                ptr::null_mut(),
                Some(kms_connector_type_name)
            ),
            0
        );
    }
}
#[test]
fn planning_caps_outputs_and_handles_empty_inputs() {
    unsafe {
        let conf: Conf = std::mem::zeroed();
        let mut outs: [KmsOutput; 8] = std::mem::zeroed();
        for (i, out) in outs.iter_mut().enumerate() {
            out.id = i as u32 + 1;
            out.type_id = i as u32 + 1;
            out.connected = 1;
            out.nmodes = 3;
            out.modes = ptr::addr_of_mut!(MODES).cast();
        }
        let mut plan: DisplayPlan = std::mem::zeroed();
        assert_eq!(
            axia_display_plan(
                &conf,
                outs.as_ptr(),
                10,
                &mut plan,
                Some(kms_connector_type_name)
            ),
            4
        );
        assert_eq!(
            [
                plan.out[0].conn,
                plan.out[1].conn,
                plan.out[2].conn,
                plan.out[3].conn
            ],
            [1, 2, 3, 4]
        );
        assert_eq!(
            axia_display_plan(
                &conf,
                ptr::null(),
                -1,
                &mut plan,
                Some(kms_connector_type_name)
            ),
            0
        );
        assert_eq!((plan.n, plan.bw, plan.bh), (0, 0, 0));
    }
}
#[test]
fn serializer_builds_multi_output_snapshot_and_backlights() {
    use std::os::unix::ffi::OsStrExt;
    let tmp = std::env::temp_dir().join(format!("axia-list-snapshot-{}", std::process::id()));
    std::fs::create_dir(&tmp).unwrap();
    std::fs::create_dir(tmp.join("panel")).unwrap();
    std::fs::write(tmp.join("panel/brightness"), "71\n").unwrap();
    std::fs::write(tmp.join("panel/max_brightness"), "100\n").unwrap();
    std::fs::write(tmp.join("panel/type"), "raw\n").unwrap();
    unsafe {
        let mut conf: Conf = std::mem::zeroed();
        for (d, s) in conf.entries[0].id.iter_mut().zip(b"HDMI\"A-3") {
            *d = *s as c_char;
        }
        conf.entries[0].w = 1920;
        conf.entries[0].h = 1080;
        conf.entries[0].refresh = 60000;
        conf.entries[0].rotation = 1;
        conf.entries[0].scale = 150;
        conf.n = 1;
        let mut plan: DisplayPlan = std::mem::zeroed();
        plan.n = 2;
        plan.main = 1;
        plan.mirror = 1;
        plan.bw = 1920;
        plan.bh = 1080;
        for i in 0..2 {
            let d = &mut plan.out[i];
            d.conn = 42 + i as u32;
            d.mode = ptr::read(ptr::addr_of!(MODES).cast::<Mode>());
            d.scale = if i == 0 { 100 } else { 150 };
            d.rot = i as i32;
            d.recommended = 125;
            d.view = View {
                x: (i * 1920) as i32,
                y: 0,
                w: 1920,
                h: 1080,
                pw: 1920,
                ph: 1080,
                k: 1.0,
                dx: 0,
                dy: 0,
            };
        }
        let mut outputs: [KmsOutput; 3] = std::mem::zeroed();
        for (i, o) in outputs.iter_mut().enumerate() {
            o.id = 42 + i as u32;
            o.ty = if i == 0 { 14 } else { 11 };
            o.type_id = 2 + i as u32;
            o.connected = if i == 2 { 0 } else { 1 };
            o.mm_w = 520;
            o.mm_h = 290;
            o.nmodes = 3;
            o.modes = ptr::addr_of_mut!(MODES).cast();
        }
        let root = std::ffi::CString::new(tmp.as_os_str().as_bytes()).unwrap();
        let p = axia_display_outputs_json(
            &plan,
            &conf,
            1,
            1,
            3400,
            256,
            0,
            outputs.as_ptr(),
            3,
            root.as_ptr(),
            Some(kms_connector_type_name),
        );
        assert!(!p.is_null());
        let json = CStr::from_ptr(p).to_str().unwrap().to_owned();
        free(p.cast());
        assert!(json.starts_with(
            "{\"onMonitor\":true,\"scale\":150,\"rotation\":1,\"mirror\":true,\"captureAll\":true"
        ));
        assert!(json.contains(
            "\"builtin\":true,\"connected\":true,\"current\":false,\"main\":false,\"active\":true"
        ));
        assert!(json.contains(
            "\"builtin\":false,\"connected\":true,\"current\":true,\"main\":true,\"active\":true"
        ));
        assert!(json.contains(
            "\"saved\":{\"w\":1920,\"h\":1080,\"refresh\":60000,\"rotation\":1,\"scale\":150}"
        ));
        assert!(json.contains("\"name\":\"panel\",\"value\":71,\"max\":100,\"type\":\"raw\""));
        assert!(!json.contains("\"id\":44"));
    }
    std::fs::remove_dir_all(tmp).unwrap();
}
