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

#[link(name = "axia_codecs", kind = "static")]
extern "C" {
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
        let found = axia_display_config_entry(&mut loaded, c"screen\"1".as_ptr(), 0);
        assert_eq!(found, &mut loaded.c[0] as *mut Cfg);
        assert_eq!((*found).refresh, 165000);
        assert!(axia_display_config_entry(&mut loaded, c"absent".as_ptr(), 0).is_null());
        let added = axia_display_config_entry(&mut loaded, c"second".as_ptr(), 1);
        assert!(!added.is_null());
        assert_eq!((loaded.n, (*added).w), (2, 0));
    }
    println!("display-config: production ABI, file round trip and invalid input passed");
}
