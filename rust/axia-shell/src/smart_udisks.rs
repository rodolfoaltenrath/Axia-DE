//! Bounded, noninteractive UDisks SMART reads. Run only on a worker thread.
use serde_json::{json, Map, Value};
use std::{
    ffi::{c_char, c_void, CStr, CString},
    ptr,
    time::{Duration, Instant},
};

type Ptr = *mut c_void;
#[repr(C)]
struct GError {
    domain: u32,
    code: i32,
    message: *mut c_char,
}
#[link(name = "gio-2.0")]
extern "C" {
    fn g_bus_get_sync(kind: i32, cancel: Ptr, error: *mut *mut GError) -> Ptr;
    fn g_cancellable_new() -> Ptr;
    fn g_cancellable_cancel(cancel: Ptr);
    fn g_dbus_connection_call_sync(
        bus: Ptr,
        dest: *const c_char,
        path: *const c_char,
        iface: *const c_char,
        method: *const c_char,
        args: Ptr,
        reply: Ptr,
        flags: i32,
        timeout: i32,
        cancel: Ptr,
        error: *mut *mut GError,
    ) -> Ptr;
    fn g_dbus_error_get_remote_error(error: *const GError) -> *mut c_char;
}
#[link(name = "glib-2.0")]
extern "C" {
    fn g_free(data: Ptr);
    fn g_error_free(error: *mut GError);
    fn g_variant_unref(v: Ptr);
    fn g_variant_ref_sink(v: Ptr) -> Ptr;
    fn g_variant_new_string(v: *const c_char) -> Ptr;
    fn g_variant_new_boolean(v: i32) -> Ptr;
    fn g_variant_new_variant(v: Ptr) -> Ptr;
    fn g_variant_new_dict_entry(k: Ptr, v: Ptr) -> Ptr;
    fn g_variant_new_tuple(v: *const Ptr, n: usize) -> Ptr;
    fn g_variant_new_array(t: Ptr, v: *const Ptr, n: usize) -> Ptr;
    fn g_variant_type_new(s: *const c_char) -> Ptr;
    fn g_variant_type_free(t: Ptr);
    fn g_variant_get_type_string(v: Ptr) -> *const c_char;
    fn g_variant_n_children(v: Ptr) -> usize;
    fn g_variant_get_child_value(v: Ptr, i: usize) -> Ptr;
    fn g_variant_get_variant(v: Ptr) -> Ptr;
    fn g_variant_get_string(v: Ptr, len: *mut usize) -> *const c_char;
    fn g_variant_get_boolean(v: Ptr) -> i32;
    fn g_variant_get_byte(v: Ptr) -> u8;
    fn g_variant_get_uint16(v: Ptr) -> u16;
    fn g_variant_get_uint32(v: Ptr) -> u32;
    fn g_variant_get_uint64(v: Ptr) -> u64;
    fn g_variant_get_int32(v: Ptr) -> i32;
    fn g_variant_get_int64(v: Ptr) -> i64;
    fn g_variant_get_double(v: Ptr) -> f64;
}
#[link(name = "gobject-2.0")]
extern "C" {
    fn g_object_unref(v: Ptr);
}

fn cs(s: &str) -> CString {
    CString::new(s).expect("validated D-Bus text")
}
struct Variant(Ptr);
impl Drop for Variant {
    fn drop(&mut self) {
        unsafe { g_variant_unref(self.0) }
    }
}
impl Variant {
    fn owned(p: Ptr) -> Self {
        Self(unsafe { g_variant_ref_sink(p) })
    }
    fn text(s: &str) -> Self {
        Self::owned(unsafe { g_variant_new_string(cs(s).as_ptr()) })
    }
    fn boolean(b: bool) -> Self {
        Self::owned(unsafe { g_variant_new_boolean(b as i32) })
    }
    fn tuple(values: &[Self]) -> Self {
        let p: Vec<_> = values.iter().map(|v| v.0).collect();
        Self::owned(unsafe { g_variant_new_tuple(p.as_ptr(), p.len()) })
    }
    fn options(ata: bool) -> Self {
        let mut entries = Vec::new();
        for key in if ata {
            &["auth.no_user_interaction", "nowakeup"][..]
        } else {
            &["auth.no_user_interaction"][..]
        } {
            let k = Self::text(key);
            let b = Self::boolean(true);
            let v = Self::owned(unsafe { g_variant_new_variant(b.0) });
            entries.push(Self::owned(unsafe { g_variant_new_dict_entry(k.0, v.0) }));
        }
        let p: Vec<_> = entries.iter().map(|v| v.0).collect();
        let dict = unsafe {
            let t = g_variant_type_new(cs("{sv}").as_ptr());
            let result = Self::owned(g_variant_new_array(t, p.as_ptr(), p.len()));
            g_variant_type_free(t);
            result
        };
        Self::tuple(&[dict])
    }
    fn kind(&self) -> &str {
        unsafe { CStr::from_ptr(g_variant_get_type_string(self.0)) }
            .to_str()
            .unwrap_or("")
    }
    fn child(&self, i: usize) -> Option<Self> {
        (i < unsafe { g_variant_n_children(self.0) })
            .then(|| Self(unsafe { g_variant_get_child_value(self.0, i) }))
    }
    fn json(&self, depth: usize) -> Option<Value> {
        if depth > 8 {
            return None;
        }
        let next = depth + 1;
        Some(match self.kind() {
            "s" | "o" => Value::String(
                unsafe { CStr::from_ptr(g_variant_get_string(self.0, ptr::null_mut())) }
                    .to_str()
                    .ok()?
                    .to_owned(),
            ),
            "b" => json!(unsafe { g_variant_get_boolean(self.0) != 0 }),
            "y" => json!(unsafe { g_variant_get_byte(self.0) }),
            "q" => json!(unsafe { g_variant_get_uint16(self.0) }),
            "u" => json!(unsafe { g_variant_get_uint32(self.0) }),
            "t" => json!(unsafe { g_variant_get_uint64(self.0) }),
            "i" => json!(unsafe { g_variant_get_int32(self.0) }),
            "x" => json!(unsafe { g_variant_get_int64(self.0) }),
            "d" => json!(unsafe { g_variant_get_double(self.0) }),
            "v" => Self(unsafe { g_variant_get_variant(self.0) }).json(next)?,
            "a{sv}" => {
                let n = unsafe { g_variant_n_children(self.0) };
                if n > 1024 {
                    return None;
                }
                let mut m = Map::new();
                for i in 0..n {
                    let e = self.child(i)?;
                    let key = e.child(0)?.json(next)?.as_str()?.to_owned();
                    if let Some(value) = e.child(1)?.json(next) {
                        m.insert(key, value);
                    }
                }
                Value::Object(m)
            }
            ty if ty.starts_with('a') || ty.starts_with('(') => {
                let n = unsafe { g_variant_n_children(self.0) };
                if n > 1024 {
                    return None;
                }
                Value::Array(
                    (0..n)
                        .map(|i| self.child(i)?.json(next))
                        .collect::<Option<_>>()?,
                )
            }
            _ => return None,
        })
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Unavailable,
    WouldWake,
    Malformed,
    TimedOut,
}
fn take_error(e: *mut GError) -> Error {
    if e.is_null() {
        return Error::Unavailable;
    }
    unsafe {
        let name = g_dbus_error_get_remote_error(e);
        let would_wake = !name.is_null()
            && CStr::from_ptr(name).to_bytes() == b"org.freedesktop.UDisks2.Error.WouldWakeup";
        if !name.is_null() {
            g_free(name.cast());
        }
        g_error_free(e);
        if would_wake {
            Error::WouldWake
        } else {
            Error::Unavailable
        }
    }
}
struct Bus {
    raw: Ptr,
    deadline: Instant,
}
impl Drop for Bus {
    fn drop(&mut self) {
        unsafe { g_object_unref(self.raw) }
    }
}
impl Bus {
    fn open(deadline: Instant) -> Result<Self, Error> {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Error::TimedOut);
        }
        let cancel = unsafe { g_cancellable_new() };
        if cancel.is_null() {
            return Err(Error::Unavailable);
        }
        let (done, wait) = std::sync::mpsc::sync_channel::<()>(1);
        // The owner retains the object until the cancellation thread has joined.
        let token = cancel as usize;
        let watchdog = std::thread::Builder::new()
            .name("axia-smart-bus-timeout".into())
            .spawn(move || {
                if matches!(
                    wait.recv_timeout(left),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                ) {
                    unsafe { g_cancellable_cancel(token as Ptr) };
                }
            });
        let Ok(watchdog) = watchdog else {
            unsafe { g_object_unref(cancel) };
            return Err(Error::Unavailable);
        };
        let mut err = ptr::null_mut();
        let raw = unsafe { g_bus_get_sync(1, cancel, &mut err) };
        let _ = done.send(());
        let _ = watchdog.join();
        unsafe { g_object_unref(cancel) };
        if raw.is_null() {
            let error = take_error(err);
            if Instant::now() >= deadline {
                Err(Error::TimedOut)
            } else {
                Err(error)
            }
        } else {
            Ok(Self { raw, deadline })
        }
    }
    fn call(
        &self,
        path: &str,
        interface: &str,
        method: &str,
        args: Variant,
    ) -> Result<Value, Error> {
        let left = self.deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Error::TimedOut);
        }
        let mut err = ptr::null_mut();
        let p = unsafe {
            g_dbus_connection_call_sync(
                self.raw,
                cs("org.freedesktop.UDisks2").as_ptr(),
                cs(path).as_ptr(),
                cs(interface).as_ptr(),
                cs(method).as_ptr(),
                args.0,
                ptr::null_mut(),
                0,
                left.as_millis().min(4000).max(1) as i32,
                ptr::null_mut(),
                &mut err,
            )
        };
        if p.is_null() {
            return Err(take_error(err));
        }
        Variant(p).json(0).ok_or(Error::Malformed)
    }
    fn get_all(&self, path: &str, interface: &str) -> Result<Value, Error> {
        let reply = self.call(
            path,
            "org.freedesktop.DBus.Properties",
            "GetAll",
            Variant::tuple(&[Variant::text(interface)]),
        )?;
        reply
            .as_array()
            .and_then(|a| a.first())
            .filter(|v| v.is_object())
            .cloned()
            .ok_or(Error::Malformed)
    }
}

fn block_path(name: &str) -> Option<String> {
    let b = name.as_bytes();
    let valid = if b.starts_with(b"sd") || b.starts_with(b"hd") {
        (3..=5).contains(&b.len()) && b[2..].iter().all(u8::is_ascii_lowercase)
    } else if let Some((ctrl, ns)) = name.strip_prefix("nvme").and_then(|s| s.split_once('n')) {
        let digits = |s: &str| (1..=3).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
        digits(ctrl) && digits(ns)
    } else {
        false
    };
    if !valid {
        return None;
    }
    Some(format!("/org/freedesktop/UDisks2/block_devices/{name}"))
}

const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const ATA: &str = "org.freedesktop.UDisks2.Drive.Ata";
const NVME: &str = "org.freedesktop.UDisks2.NVMe.Controller";

trait Transport {
    fn properties(&self, path: &str, interface: &str) -> Result<Value, Error>;
    fn update(&self, path: &str, interface: &str) -> Result<(), Error>;
    fn attributes(&self, path: &str, interface: &str) -> Result<Value, Error>;
}
impl Transport for Bus {
    fn properties(&self, path: &str, interface: &str) -> Result<Value, Error> {
        self.get_all(path, interface)
    }
    fn update(&self, path: &str, interface: &str) -> Result<(), Error> {
        let reply = self.call(
            path,
            interface,
            "SmartUpdate",
            Variant::options(interface == ATA),
        )?;
        if reply == json!([]) {
            Ok(())
        } else {
            Err(Error::Malformed)
        }
    }
    fn attributes(&self, path: &str, interface: &str) -> Result<Value, Error> {
        let reply = self.call(
            path,
            interface,
            "SmartGetAttributes",
            Variant::options(interface == ATA),
        )?;
        reply
            .as_array()
            .filter(|a| a.len() == 1)
            .map(|a| a[0].clone())
            .ok_or(Error::Malformed)
    }
}
fn drive(t: &impl Transport, block: &str) -> Result<String, Error> {
    let props = t.properties(block, BLOCK)?;
    let drive = props["Drive"].as_str().ok_or(Error::Malformed)?;
    if !drive.starts_with("/org/freedesktop/UDisks2/drives/") {
        return Err(Error::Unavailable);
    }
    Ok(drive.to_owned())
}
fn number(v: &Value) -> Option<f64> {
    v.as_f64().filter(|n| n.is_finite())
}
fn temp(k: Option<f64>) -> Value {
    k.filter(|k| *k > 0.)
        .map_or(Value::Null, |k| json!((k - 273.15).round()))
}
fn known_num(v: &Value) -> Value {
    number(v)
        .filter(|n| *n > 0.)
        .map_or(Value::Null, |n| json!(n))
}

fn summary(interface: &str, p: &Value, attributes: &Value, now: u64) -> Result<Value, Error> {
    if p["SmartUpdated"].as_u64().filter(|v| *v > 0).is_none() {
        return Err(Error::Unavailable);
    }
    let mut model = json!({"passed":null,"attrs":[],"exit":0});
    let (wear, hours, temperature) = if interface == NVME {
        let warnings = p["SmartCriticalWarning"]
            .as_array()
            .ok_or(Error::Malformed)?;
        let mut mask = 0;
        for warning in warnings {
            mask |= match warning.as_str() {
                Some("spare") => 1,
                Some("temperature") => 2,
                Some("degraded") => 4,
                Some("readonly") => 8,
                Some("volatile_mem") => 16,
                // Do not silently call a warning unknown to our health model healthy.
                _ => return Err(Error::Unavailable),
            };
        }
        let spare = attributes["avail_spare"].as_u64().ok_or(Error::Malformed)?;
        let threshold = attributes["spare_thresh"]
            .as_u64()
            .ok_or(Error::Malformed)?;
        let used = attributes["percent_used"]
            .as_u64()
            .ok_or(Error::Malformed)?;
        let media = attributes["media_errors"]
            .as_u64()
            .ok_or(Error::Malformed)?;
        if spare > 100 || threshold > 100 || used > 255 {
            return Err(Error::Malformed);
        }
        model["nvme"] = json!({"criticalWarning":mask,"spare":spare,"spareThreshold":threshold,"mediaErrors":media});
        model["wear"] = json!({"used":used});
        (
            json!(used),
            known_num(&p["SmartPowerOnHours"]),
            temp(number(&p["SmartTemperature"])),
        )
    } else if interface == ATA {
        if p["SmartSupported"] != true || p["SmartEnabled"] != true {
            return Err(Error::Unavailable);
        }
        let failing = p["SmartFailing"].as_bool().ok_or(Error::Malformed)?;
        let attrs = attributes
            .as_array()
            .filter(|a| !a.is_empty() && a.len() <= 64)
            .ok_or(Error::Malformed)?;
        let mut parsed = Vec::new();
        let mut wear = None;
        for a in attrs {
            let row = a
                .as_array()
                .filter(|a| a.len() == 9)
                .ok_or(Error::Malformed)?;
            let flags = row[2].as_u64().ok_or(Error::Malformed)?;
            let value = row[3].as_i64().ok_or(Error::Malformed)?;
            let worst = row[4].as_i64().ok_or(Error::Malformed)?;
            let threshold = row[5].as_i64().ok_or(Error::Malformed)?;
            let below = |v: i64| threshold > 0 && v > 0 && v < 254 && v <= threshold;
            let status = if below(value) {
                "now"
            } else if below(worst) {
                "past"
            } else {
                ""
            };
            parsed.push(json!({"prefail":flags & 1 != 0,"failed":status}));
            // UDisks identifies attributes by name because vendors reuse numeric IDs.
            let name = row[1].as_str().ok_or(Error::Malformed)?;
            if row[7] == 3 && row[6].as_i64().is_some_and(|v| v > 0) {
                match name {
                    "reallocated-sector-count" => model["reallocated"] = row[6].clone(),
                    "current-pending-sector" => model["pending"] = row[6].clone(),
                    "offline-uncorrectable" => model["uncorrectable"] = row[6].clone(),
                    _ => {}
                }
            }
            if wear.is_none()
                && (0..=100).contains(&value)
                && matches!(
                    name,
                    "ssd-life-left"
                        | "media-wearout-indicator"
                        | "percent-lifetime-remain"
                        | "wear-leveling-count"
                )
            {
                wear = Some(100 - value);
            }
        }
        if p["SmartNumBadSectors"].as_i64().is_some_and(|n| n > 0) {
            model["pending"] = p["SmartNumBadSectors"].clone();
        }
        model["passed"] = json!(!failing);
        model["attrs"] = json!(parsed);
        if let Some(used) = wear {
            model["wear"] = json!({"used":used});
        }
        let hours = number(&p["SmartPowerOnSeconds"])
            .filter(|s| *s > 0.)
            .map_or(Value::Null, |s| json!(s / 3600.));
        (
            wear.map_or(Value::Null, |v| json!(v)),
            hours,
            temp(number(&p["SmartTemperature"])),
        )
    } else {
        return Err(Error::Unavailable);
    };
    let judged = axia_hw::smart::request(&json!({"cmd":"judge","model":model}))
        .map_err(|_| Error::Malformed)?;
    if judged["health"] == "unknown" {
        return Err(Error::Unavailable);
    }
    Ok(
        json!({"health":judged["health"],"reasons":judged["reasons"],"temp":temperature,"wear":wear,
        "hours":hours,"standby":false,"supported":true,"t":now}),
    )
}

/// Performs fresh reads; ATA updates and attribute reads always request no wakeup.
fn read_with(t: &impl Transport, name: &str, now: u64) -> Result<Value, Error> {
    let block = block_path(name).ok_or(Error::Malformed)?;
    let disk = drive(t, &block)?;
    let interface = if name.starts_with("nvme") {
        NVME
    } else if name.starts_with("sd") || name.starts_with("hd") {
        ATA
    } else {
        return Err(Error::Unavailable);
    };
    t.update(&disk, interface)?;
    let p = t.properties(&disk, interface)?;
    let a = t.attributes(&disk, interface)?;
    if drive(t, &block)? != disk {
        return Err(Error::Unavailable);
    }
    summary(interface, &p, &a, now)
}

/// A worker may use this; D-Bus calls are bounded and never request interaction.
pub(crate) fn read(name: &str, now: u64, timeout: Duration) -> Result<Value, Error> {
    let deadline = Instant::now().checked_add(timeout).ok_or(Error::TimedOut)?;
    let bus = Bus::open(deadline)?;
    read_with(&bus, name, now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    struct Fake {
        props: Value,
        attrs: Value,
        calls: RefCell<Vec<String>>,
        wake: bool,
        swapped: bool,
        blocks: Cell<usize>,
    }
    impl Transport for Fake {
        fn properties(&self, _: &str, interface: &str) -> Result<Value, Error> {
            if interface == BLOCK {
                let i = self.blocks.get();
                self.blocks.set(i + 1);
                let path = if self.swapped && i > 0 {
                    "other"
                } else {
                    "disk"
                };
                Ok(json!({"Drive":format!("/org/freedesktop/UDisks2/drives/{path}")}))
            } else {
                Ok(self.props.clone())
            }
        }
        fn update(&self, _: &str, interface: &str) -> Result<(), Error> {
            self.calls.borrow_mut().push(format!("update:{interface}"));
            if self.wake {
                Err(Error::WouldWake)
            } else {
                Ok(())
            }
        }
        fn attributes(&self, _: &str, interface: &str) -> Result<Value, Error> {
            self.calls
                .borrow_mut()
                .push(format!("attributes:{interface}"));
            Ok(self.attrs.clone())
        }
    }
    fn nvme() -> Fake {
        Fake {
            props: json!({"SmartUpdated":100,"SmartCriticalWarning":[],"SmartPowerOnHours":500,"SmartTemperature":310}),
            attrs: json!({"avail_spare":100,"spare_thresh":10,"percent_used":3,"media_errors":0}),
            calls: RefCell::new(Vec::new()),
            wake: false,
            swapped: false,
            blocks: Cell::new(0),
        }
    }
    fn ata() -> Fake {
        Fake {
            props: json!({"SmartUpdated":100,"SmartSupported":true,"SmartEnabled":true,"SmartFailing":false,"SmartPowerOnSeconds":7200,"SmartTemperature":310.15,"SmartNumBadSectors":0}),
            attrs: json!([[5, "reallocated-sector-count", 1, 100, 100, 36, 0, 3, {}]]),
            calls: RefCell::new(Vec::new()),
            wake: false,
            swapped: false,
            blocks: Cell::new(0),
        }
    }
    #[test]
    #[ignore = "reads a specifically selected physical drive via the system UDisks service"]
    fn physical_read_when_explicitly_selected() {
        let name = std::env::var("AXIA_SMART_TEST_DISK").expect("select a disk");
        let result = read(&name, 0, Duration::from_secs(5));
        eprintln!("SMART backend result: {result:?}");
        assert!(result.is_ok(), "physical UDisks read failed");
    }
    #[test]
    fn options_are_noninteractive_and_ata_never_wakes() {
        assert!(matches!(Bus::open(Instant::now()), Err(Error::TimedOut)));
        assert_eq!(
            Variant::options(true).json(0).unwrap(),
            json!([{"auth.no_user_interaction":true,"nowakeup":true}])
        );
        assert_eq!(
            Variant::options(false).json(0).unwrap(),
            json!([{"auth.no_user_interaction":true}])
        );
        for bad in ["", "sda1", "/dev/sda", "nvme0n1p1", "nvme١n1", "loop0"] {
            assert!(block_path(bad).is_none(), "{bad}");
        }
        for good in ["sda", "hdaa", "nvme0n1"] {
            assert!(block_path(good).is_some());
        }
        let mut disk = ata();
        disk.wake = true;
        assert_eq!(read_with(&disk, "sda", 1000), Err(Error::WouldWake));
        assert_eq!(disk.calls.borrow().as_slice(), [format!("update:{ATA}")]);
    }
    #[test]
    fn nvme_checks_full_health_and_rejects_missing_or_unknown_data() {
        let disk = nvme();
        let s = read_with(&disk, "nvme0n1", 1000).unwrap();
        assert_eq!(
            (
                s["health"].as_str(),
                s["wear"].as_u64(),
                s["hours"].as_f64()
            ),
            (Some("ok"), Some(3), Some(500.))
        );
        assert_eq!(s["t"], 1000);
        let mut disk = nvme();
        disk.attrs["media_errors"] = json!(4);
        assert_eq!(read_with(&disk, "nvme0n1", 1).unwrap()["health"], "warning");
        let mut disk = nvme();
        disk.props["SmartCriticalWarning"] = json!(["degraded"]);
        assert_eq!(read_with(&disk, "nvme0n1", 1).unwrap()["health"], "failing");
        let mut disk = nvme();
        disk.props["SmartCriticalWarning"] = json!(["unrecognized"]);
        assert_eq!(read_with(&disk, "nvme0n1", 1), Err(Error::Unavailable));
        let mut disk = nvme();
        disk.attrs.as_object_mut().unwrap().remove("media_errors");
        assert_eq!(read_with(&disk, "nvme0n1", 1), Err(Error::Malformed));
        let mut disk = nvme();
        disk.props["SmartUpdated"] = json!(0);
        assert_eq!(read_with(&disk, "nvme0n1", 1), Err(Error::Unavailable));
        let mut disk = nvme();
        disk.swapped = true;
        assert_eq!(read_with(&disk, "nvme0n1", 1), Err(Error::Unavailable));
    }
    #[test]
    fn ata_uses_status_attributes_and_bad_sectors() {
        let disk = ata();
        let s = read_with(&disk, "sda", 1000).unwrap();
        assert_eq!(
            (s["health"].as_str(), s["hours"].as_f64()),
            (Some("ok"), Some(2.))
        );
        assert!((s["temp"].as_f64().unwrap() - 37.).abs() < 0.00001);
        let mut disk = ata();
        disk.props["SmartNumBadSectors"] = json!(3);
        assert_eq!(read_with(&disk, "sda", 1).unwrap()["health"], "warning");
        let mut disk = ata();
        disk.attrs[0][3] = json!(20);
        assert_eq!(read_with(&disk, "sda", 1).unwrap()["health"], "failing");
        let mut disk = ata();
        disk.props["SmartEnabled"] = json!(false);
        assert_eq!(read_with(&disk, "sda", 1), Err(Error::Unavailable));
        let mut disk = ata();
        disk.attrs = json!([]);
        assert_eq!(read_with(&disk, "sda", 1), Err(Error::Malformed));
    }
}
