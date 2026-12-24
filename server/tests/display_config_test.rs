//! Exercise the saved-display ABI through the optimized production library.
use std::{
    ffi::{c_char, c_int, c_void, CStr, CString},
    mem::{offset_of, size_of},
    os::unix::ffi::OsStrExt,
    path::PathBuf,
    ptr,
};

#[repr(C)]
struct Cfg {
    id: [c_char; 96],
    w: c_int,
    h: c_int,
    refresh: c_int,
    rot: c_int,
    scale: c_int,
    x: c_int,
    y: c_int,
    placed: c_int,
}
#[repr(C)]
struct Conf {
    c: [Cfg; 16],
    n: c_int,
    mirror: c_int,
    main_id: [c_char; 96],
}
#[repr(C)]
#[derive(Default)]
struct DisplaySync {
    dirty: c_int,
    retry: c_int,
    save_pending: c_int,
}
#[repr(C)]
struct MonitorSnapshot {
    id: [c_char; 96],
    w: c_int,
    h: c_int,
    refresh: c_int,
    rot: c_int,
    scale: c_int,
}

#[repr(C)]
struct PlacementSnapshot {
    id: [c_char; 96],
    x: c_int,
    y: c_int,
}

#[repr(C)]
struct OutputIdentity {
    id: [c_char; 96],
    available: c_int,
}

#[link(name = "axia_codecs", kind = "static")]
extern "C" {
    fn axia_display_config_select_outputs(
        conf: *const Conf,
        outputs: *const OutputIdentity,
        n: c_int,
        indexes: *mut c_int,
    ) -> c_int;
    fn axia_display_sync_mark(sync: *mut DisplaySync);
    fn axia_display_sync_dirty(sync: *const DisplaySync) -> c_int;
    fn axia_display_sync_take(sync: *mut DisplaySync) -> c_int;
    fn axia_display_sync_finish(
        sync: *mut DisplaySync,
        ok: c_int,
        live: *mut Conf,
        undo: *const Conf,
    ) -> c_int;
    fn axia_display_sync_request_save(sync: *mut DisplaySync) -> c_int;
    fn axia_display_sync_take_save(sync: *mut DisplaySync) -> c_int;
    fn axia_display_config_parse(
        text: *const u8,
        len: usize,
        out: *mut Conf,
        capture: *mut c_int,
    ) -> c_int;
    fn axia_display_config_json(conf: *const Conf, capture: c_int) -> *mut c_char;
    fn axia_display_config_load(path: *const c_char, out: *mut Conf, capture: *mut c_int) -> c_int;
    fn axia_display_config_store(path: *const c_char, conf: *const Conf, capture: c_int) -> c_int;
    fn axia_display_config_entry(conf: *mut Conf, id: *const c_char, create: c_int) -> *mut Cfg;
    fn axia_display_config_set_mode(
        live: *mut Conf,
        undo: *mut Conf,
        id: *const c_char,
        w: c_int,
        h: c_int,
        refresh: c_int,
        rotation: c_int,
        scale: c_int,
    ) -> c_int;
    fn axia_display_config_set_mirror(live: *mut Conf, undo: *mut Conf, on: c_int) -> c_int;
    fn axia_display_config_set_main(
        live: *mut Conf,
        undo: *mut Conf,
        id: *const c_char,
        outputs: *const PlacementSnapshot,
        n: c_int,
        old_main: c_int,
        new_main: c_int,
    ) -> c_int;
    fn axia_display_config_set_positions(
        live: *mut Conf,
        undo: *mut Conf,
        outputs: *const PlacementSnapshot,
        n: c_int,
        main: c_int,
    ) -> c_int;
    fn axia_display_config_keep(
        saved: *mut Conf,
        live: *mut Conf,
        monitors: *const MonitorSnapshot,
        n: c_int,
        main: c_int,
    ) -> c_int;
}
extern "C" {
    fn free(p: *mut c_void);
}
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn main() {
    assert_eq!(
        (
            size_of::<Cfg>(),
            offset_of!(Cfg, w),
            offset_of!(Cfg, placed)
        ),
        (128, 96, 124)
    );
    assert_eq!(
        (
            size_of::<Conf>(),
            offset_of!(Conf, n),
            offset_of!(Conf, main_id)
        ),
        (2152, 2048, 2056)
    );
    assert_eq!(
        (
            size_of::<MonitorSnapshot>(),
            offset_of!(MonitorSnapshot, scale)
        ),
        (116, 112)
    );
    let text = br#"{"main":"screen\"1","mirror":true,"captureAll":true,"displays":{"screen\"1":{"w":1920,"h":1080,"refresh":165000,"scale":1,"x":-20,"y":4}}}"#;
    let mut conf: Conf = unsafe { std::mem::zeroed() };
    let mut capture = -1;
    unsafe {
        assert_eq!(
            axia_display_config_parse(text.as_ptr(), text.len(), &mut conf, &mut capture),
            0
        );
        assert_eq!(
            (
                conf.n,
                conf.mirror,
                capture,
                conf.c[0].scale,
                conf.c[0].x,
                conf.c[0].placed
            ),
            (1, 1, 1, 100, -20, 1)
        );
        let encoded = axia_display_config_json(&conf, capture);
        assert!(!encoded.is_null());
        let bytes = CStr::from_ptr(encoded).to_bytes();
        assert!(bytes.windows(9).any(|w| w == b"screen\\\"1"));
        let mut copy: Conf = std::mem::zeroed();
        let mut copy_capture = 0;
        assert_eq!(
            axia_display_config_parse(bytes.as_ptr(), bytes.len(), &mut copy, &mut copy_capture),
            0
        );
        free(encoded.cast());
        assert_eq!((copy.n, copy_capture, copy.c[0].refresh), (1, 1, 165000));
        assert_eq!(
            axia_display_config_parse(b"{".as_ptr(), 1, &mut copy, &mut copy_capture),
            -1
        );
        assert_eq!((copy.n, copy_capture), (1, 1));
        assert!(axia_display_config_json(ptr::null(), 0).is_null());
        let mut sync = DisplaySync::default();
        let undo: Conf = std::mem::zeroed();
        axia_display_sync_mark(&mut sync);
        assert_eq!(axia_display_sync_dirty(&sync), 1);
        assert_eq!(axia_display_sync_request_save(&mut sync), 1);
        assert_eq!(axia_display_sync_take(&mut sync), 1);
        assert_eq!(axia_display_sync_finish(&mut sync, 0, &mut copy, &undo), 1);
        assert_eq!((copy.n, axia_display_sync_take_save(&mut sync)), (0, 0));
        assert_eq!(axia_display_sync_take(&mut sync), 1);
        assert_eq!(axia_display_sync_finish(&mut sync, 1, &mut copy, &undo), 0);
        assert_eq!(axia_display_sync_take_save(&mut sync), 1);
        let dir =
            Scratch(std::env::temp_dir().join(format!("axia-display-abi-{}", std::process::id())));
        std::fs::create_dir(&dir.0).unwrap();
        let path = CString::new(dir.0.join("displays.json").as_os_str().as_bytes()).unwrap();
        assert_eq!(axia_display_config_store(path.as_ptr(), &conf, capture), 0);
        let mut loaded: Conf = std::mem::zeroed();
        let mut loaded_capture = -1;
        assert_eq!(
            axia_display_config_load(path.as_ptr(), &mut loaded, &mut loaded_capture),
            0
        );
        assert_eq!(
            (loaded.n, loaded_capture, loaded.c[0].refresh),
            (1, 1, 165000)
        );
        let mut outputs: [OutputIdentity; 3] = std::mem::zeroed();
        outputs[0].available = 1;
        outputs[1].available = 1;
        outputs[2].available = 1;
        outputs[1].id = loaded.main_id;
        let mut order = [-1; 4];
        assert_eq!(
            axia_display_config_select_outputs(&loaded, outputs.as_ptr(), 3, order.as_mut_ptr()),
            3
        );
        assert_eq!(order, [1, 0, 2, -1]);
        assert_eq!(
            axia_display_config_select_outputs(&loaded, outputs.as_ptr(), 9, order.as_mut_ptr()),
            -1
        );
        assert_eq!(order, [1, 0, 2, -1]);
        let found = axia_display_config_entry(&mut loaded, c"screen\"1".as_ptr(), 0);
        assert_eq!(found, &mut loaded.c[0] as *mut Cfg);
        assert_eq!((*found).refresh, 165000);
        assert!(axia_display_config_entry(&mut loaded, c"absent".as_ptr(), 0).is_null());
        let added = axia_display_config_entry(&mut loaded, c"second".as_ptr(), 1);
        assert!(!added.is_null());
        assert_eq!((loaded.n, (*added).w), (2, 0));
        let mut undo: Conf = std::mem::zeroed();
        assert_eq!(
            axia_display_config_set_mode(
                &mut loaded,
                &mut undo,
                c"second".as_ptr(),
                1280,
                720,
                60000,
                2,
                150
            ),
            0
        );
        assert_eq!(
            (undo.c[1].w, loaded.c[1].w, loaded.c[1].scale),
            (0, 1280, 150)
        );
        assert_eq!(
            axia_display_config_set_mode(
                &mut loaded,
                &mut undo,
                c"second".as_ptr(),
                1,
                1,
                1,
                4,
                150
            ),
            -1
        );
        assert_eq!((undo.c[1].w, loaded.c[1].w), (0, 1280));
        assert_eq!(axia_display_config_set_mirror(&mut loaded, &mut undo, 0), 0);
        assert_eq!((undo.mirror, loaded.mirror), (1, 0));
        let positions = [
            PlacementSnapshot {
                id: loaded.c[0].id,
                x: -100,
                y: 50,
            },
            PlacementSnapshot {
                id: loaded.c[1].id,
                x: 300,
                y: 100,
            },
        ];
        assert_eq!(
            axia_display_config_set_positions(&mut loaded, &mut undo, positions.as_ptr(), 2, 1),
            0
        );
        assert_eq!(
            (loaded.c[0].x, loaded.c[0].y, loaded.c[1].x, undo.c[0].x),
            (-400, -50, 0, -20)
        );
        assert_eq!(
            axia_display_config_set_positions(&mut loaded, &mut undo, positions.as_ptr(), 2, 2),
            -1
        );
        assert_eq!((loaded.c[0].x, undo.c[0].x), (-400, -20));
        assert_eq!(
            axia_display_config_set_main(
                &mut loaded,
                &mut undo,
                c"second".as_ptr(),
                positions.as_ptr(),
                2,
                0,
                1
            ),
            0
        );
        assert_eq!((loaded.c[0].x, loaded.c[1].x, undo.c[0].x), (-400, 0, -400));
        assert_eq!(
            CStr::from_ptr(loaded.main_id.as_ptr()).to_bytes(),
            b"second"
        );
        let snapshot = MonitorSnapshot {
            id: loaded.c[0].id,
            w: 2560,
            h: 1440,
            refresh: 144000,
            rot: 1,
            scale: 125,
        };
        let mut saved: Conf = std::mem::zeroed();
        assert_eq!(
            axia_display_config_keep(&mut saved, &mut loaded, &snapshot, 1, 0),
            0
        );
        assert_eq!(
            (
                saved.n,
                saved.c[0].w,
                saved.c[0].scale,
                saved.c[0].x,
                saved.c[0].placed
            ),
            (1, 2560, 125, -400, 1)
        );
        assert_eq!(
            axia_display_config_keep(&mut saved, &mut loaded, &snapshot, 5, 0),
            -1
        );
        assert_eq!((saved.n, saved.c[0].w), (1, 2560));
    }
    println!("display-config: production ABI, file round trip and invalid input passed");
}
