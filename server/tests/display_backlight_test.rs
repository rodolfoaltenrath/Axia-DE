//! Read-only tests of backlight enumeration through the production ABI.
use std::{
    ffi::{c_char, c_void, CStr, CString, OsString},
    fs,
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::symlink,
    },
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};
#[link(name = "axia_codecs", kind = "static")]
extern "C" {
    fn axia_display_backlights_json(root: *const c_char) -> *mut c_char;
    fn free(p: *mut c_void);
}
static SEQ: AtomicUsize = AtomicUsize::new(0);
struct Root(PathBuf);
impl Root {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "axia-backlights-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
    fn json(&self) -> Vec<u8> {
        let path = CString::new(self.0.as_os_str().as_bytes()).unwrap();
        unsafe {
            let p = axia_display_backlights_json(path.as_ptr());
            assert!(!p.is_null());
            let json = CStr::from_ptr(p).to_bytes().to_vec();
            free(p.cast());
            json
        }
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
#[test]
fn simulated_sysfs_handles_symlinks_escapes_and_missing_fields() {
    let root = Root::new();
    let device = root.0.join("device-target");
    fs::create_dir(&device).unwrap();
    fs::write(device.join("brightness"), "  +67\nignored").unwrap();
    fs::write(device.join("max_brightness"), "255\n").unwrap();
    fs::write(device.join("type"), "ra\"w\\line\nmore").unwrap();
    let dir = root.0.join("backlights");
    fs::create_dir(&dir).unwrap();
    symlink(&device, dir.join("intel_backlight")).unwrap();
    fs::create_dir(dir.join("empty")).unwrap();
    fs::create_dir(dir.join(".hidden")).unwrap();
    fs::create_dir(dir.join("x".repeat(65))).unwrap();
    let view = Root(dir);
    let json = String::from_utf8(view.json()).unwrap();
    assert!(json.starts_with('[') && json.ends_with(']'));
    assert!(
        json.contains(
            "{\"name\":\"intel_backlight\",\"value\":67,\"max\":255,\"type\":\"ra\\\"w\\\\line\"}"
        ),
        "{json}"
    );
    assert!(
        json.contains("{\"name\":\"empty\",\"value\":0,\"max\":0,\"type\":\"\"}"),
        "{json}"
    );
    assert!(!json.contains("hidden") && !json.contains(&"x".repeat(65)));
}
#[test]
fn byte_names_truncation_and_missing_root_match_contract() {
    let root = Root::new();
    let name = OsString::from_vec(vec![b'l', 0xff, b'"']);
    let device = root.0.join(name);
    fs::create_dir(&device).unwrap();
    fs::write(device.join("brightness"), b"-7junk\0and more").unwrap();
    fs::write(device.join("max_brightness"), b"42\n").unwrap();
    fs::write(device.join("type"), vec![b'a'; 40]).unwrap();
    let json = root.json();
    assert!(json.windows(5).any(|w| w == b"l\xff\\\"\""));
    assert!(json.windows(20).any(|w| w == b"\"value\":-7,\"max\":42,"));
    assert!(json.windows(31).any(|w| w == [b'a'; 31]));
    assert!(!json.windows(32).any(|w| w == [b'a'; 32]));
    let missing = CString::new(root.0.join("missing").as_os_str().as_bytes()).unwrap();
    unsafe {
        let p = axia_display_backlights_json(missing.as_ptr());
        assert_eq!(CStr::from_ptr(p).to_bytes(), b"[]");
        free(p.cast());
        assert!(axia_display_backlights_json(std::ptr::null()).is_null());
    }
}
