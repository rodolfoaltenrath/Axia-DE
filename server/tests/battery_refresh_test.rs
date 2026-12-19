//! Exercise production battery refresh through its C ABI using a private fake sysfs.
use std::{
    cell::RefCell,
    ffi::{c_char, c_int, CStr, CString},
    fs,
    path::PathBuf,
};
#[repr(C)]
struct Supply {
    name: [u8; 32],
    battery: c_int,
    device_scope: c_int,
    online: c_int,
    present: c_int,
    percent: c_int,
    status: [u8; 16],
    minutes_left: c_int,
    health: c_int,
    cycles: c_int,
    watts: f64,
    model: [u8; 48],
    vendor: [u8; 48],
    technology: [u8; 16],
}
#[repr(C)]
struct PowerState {
    supplies: [Supply; 8],
    n: c_int,
    on_ac: c_int,
    has_battery: c_int,
    percent: c_int,
    minutes_left: c_int,
    charging: c_int,
}
#[link(name = "axia_shell", kind = "static")]
extern "C" {
    fn hw_battery_start(root: *const c_char, now: f64);
    fn hw_battery_event(now: f64);
    fn hw_tick(now: f64);
    fn hw_timeout(now: f64) -> f64;
    fn hw_power() -> *const PowerState;
    fn hw_set_event(callback: Option<unsafe extern "C" fn(*const c_char, *const c_char)>);
}
thread_local! { static EVENTS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) }; }
unsafe extern "C" fn on_event(kind: *const c_char, json: *const c_char) {
    assert_eq!(CStr::from_ptr(kind).to_bytes(), b"power");
    let json = CStr::from_ptr(json).to_str().unwrap().to_owned();
    // A listener can synchronously query the new state from within a callback.
    assert!(json.contains(&format!("\"percent\":{}", (*hw_power()).percent)));
    EVENTS.with(|events| events.borrow_mut().push(json));
}
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn put(root: &Scratch, name: &str, value: &str) {
    fs::write(root.0.join("BAT0").join(name), value).unwrap();
}
fn main() {
    let root = Scratch(std::env::temp_dir().join(format!("axia-battery-{}", std::process::id())));
    fs::create_dir(&root.0).unwrap();
    fs::create_dir(root.0.join("BAT0")).unwrap();
    put(&root, "type", "Battery\n");
    put(&root, "status", "Discharging\n");
    put(&root, "capacity", "70\n");
    let path = CString::new(root.0.as_os_str().as_encoded_bytes()).unwrap();
    unsafe {
        hw_set_event(Some(on_event));
        assert_eq!(hw_timeout(0.), -1.);
        hw_battery_start(path.as_ptr(), 0.);
        let snapshot = hw_power();
        assert!(!snapshot.is_null());
        assert_eq!((*snapshot).percent, 70);
        assert_eq!(hw_timeout(0.), 10000.);
        assert_eq!(EVENTS.with(|e| e.borrow().len()), 0);
        put(&root, "capacity", "69\n");
        for ms in 1..10000 {
            hw_tick(f64::from(ms));
        }
        assert_eq!((*snapshot).percent, 70);
        hw_tick(10000.);
        assert_eq!(hw_power(), snapshot);
        assert_eq!((*snapshot).percent, 69);
        assert_eq!(hw_timeout(10000.), 10000.);
        assert_eq!(EVENTS.with(|e| e.borrow().len()), 1);
        hw_tick(20000.);
        assert_eq!(EVENTS.with(|e| e.borrow().len()), 1);
        put(&root, "capacity", "71\n");
        put(&root, "status", "Charging\n");
        hw_battery_event(20001.);
        assert_eq!((*snapshot).percent, 71);
        assert_eq!((*snapshot).charging, 1);
        assert_eq!(EVENTS.with(|e| e.borrow().len()), 2);
        hw_tick(20002.);
        assert_eq!(EVENTS.with(|e| e.borrow().len()), 2);
        fs::remove_dir_all(root.0.join("BAT0")).unwrap();
        hw_battery_start(path.as_ptr(), 30000.);
        assert_eq!((*snapshot).has_battery, 0);
        assert_eq!(hw_timeout(30000.), 60000.);
        hw_tick(89999.);
        assert_eq!(EVENTS.with(|e| e.borrow().len()), 2);
    }
    println!("battery-refresh: Rust ABI reads fake sysfs, refreshes, emits changes and handles callbacks");
}
