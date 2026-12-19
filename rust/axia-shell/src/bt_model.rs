//! BlueZ object-path validation and model removal, shared with the C transport.
use std::ffi::{c_char, c_int, CStr};

const ADAPTERS: usize = 4;
const DEVICES: usize = 64;

fn valid_path(path: &[u8]) -> bool {
    let Some(rest) = path.strip_prefix(b"/org/bluez/hci") else {
        return false;
    };
    let n = rest.iter().take_while(|c| c.is_ascii_digit()).count();
    if n == 0 {
        return false;
    }
    let rest = &rest[n..];
    if rest.is_empty() {
        return true;
    }
    let Some(address) = rest.strip_prefix(b"/dev_") else {
        return false;
    };
    address.len() == 17
        && address.iter().enumerate().all(|(i, c)| {
            if i % 3 == 2 {
                *c == b'_'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}

/// # Safety
/// `path` must be null or a valid NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn bt_path_valid(path: *const c_char) -> c_int {
    i32::from(!path.is_null() && valid_path(CStr::from_ptr(path).to_bytes()))
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Adapter {
    path: [c_char; 96],
    address: [c_char; 20],
    alias: [c_char; 96],
    powered: c_int,
    discoverable: c_int,
    discovering: c_int,
    pairable: c_int,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Device {
    path: [c_char; 128],
    adapter: [c_char; 96],
    address: [c_char; 20],
    name: [c_char; 96],
    alias: [c_char; 96],
    icon: [c_char; 48],
    cls: u32,
    appearance: u16,
    paired: c_int,
    bonded: c_int,
    trusted: c_int,
    connected: c_int,
    blocked: c_int,
    legacy: c_int,
    rssi: c_int,
    has_rssi: c_int,
    battery: c_int,
    busy: c_int,
}
#[repr(C)]
pub struct Model {
    adapters: [Adapter; ADAPTERS],
    nadapters: c_int,
    devices: [Device; DEVICES],
    ndevices: c_int,
}

fn field(bytes: &[c_char]) -> &[u8] {
    let len = bytes.iter().position(|&c| c == 0).unwrap_or(bytes.len());
    // c_char has byte alignment and the same layout as u8.
    unsafe { std::slice::from_raw_parts(bytes.as_ptr().cast(), len) }
}

/// # Safety
/// Model and strings must be valid for the duration of this call on the UI thread.
#[no_mangle]
pub unsafe extern "C" fn bt_remove_object(
    model: *mut Model,
    path: *const c_char,
    iface: *const c_char,
) {
    if model.is_null() || path.is_null() || iface.is_null() {
        return;
    }
    // The caller may pass a path inside the model that is about to be mutated.
    let path_bytes = CStr::from_ptr(path).to_bytes();
    if path_bytes.len() >= 128 {
        return;
    }
    let mut path_storage = [0u8; 128];
    path_storage[..path_bytes.len()].copy_from_slice(path_bytes);
    let path_len = path_bytes.len();
    let kind = match CStr::from_ptr(iface).to_bytes() {
        b"org.bluez.Device1" => 1,
        b"org.bluez.Battery1" => 2,
        b"org.bluez.Adapter1" => 3,
        _ => return,
    };
    let path = &path_storage[..path_len];
    let model = &mut *model;
    if !(0..=ADAPTERS as c_int).contains(&model.nadapters)
        || !(0..=DEVICES as c_int).contains(&model.ndevices)
    {
        return;
    }
    match kind {
        1 => {
            if let Some(i) = model.devices[..model.ndevices as usize]
                .iter()
                .position(|d| field(&d.path) == path)
            {
                model.ndevices -= 1;
                model.devices[i] = model.devices[model.ndevices as usize];
            }
        }
        2 => {
            if let Some(d) = model.devices[..model.ndevices as usize]
                .iter_mut()
                .find(|d| field(&d.path) == path)
            {
                d.battery = -1;
            }
        }
        3 => {
            if let Some(i) = model.adapters[..model.nadapters as usize]
                .iter()
                .position(|a| field(&a.path) == path)
            {
                model.nadapters -= 1;
                model.adapters[i] = model.adapters[model.nadapters as usize];
            }
            let mut i = 0;
            while i < model.ndevices as usize {
                let p = field(&model.devices[i].path);
                if p.strip_prefix(path)
                    .is_some_and(|rest| rest.first() == Some(&b'/'))
                {
                    model.ndevices -= 1;
                    model.devices[i] = model.devices[model.ndevices as usize];
                } else {
                    i += 1;
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bluez_paths_require_complete_ascii_addresses() {
        for s in ["/org/bluez/hci0", "/org/bluez/hci123/dev_00_aA_01_Ff_00_01"] {
            assert!(valid_path(s.as_bytes()));
        }
        for s in [
            "",
            "/org/bluez/hci",
            "/org/bluez/hcix",
            "/org/bluez/hci1/",
            "/org/bluez/hci1/dev_00_11_22_33_44",
            "/org/bluez/hci1/dev_00_11_22_33_44_5G",
            "/org/bluez/hci1/dev_00_11_22_33_44_55/x",
        ] {
            assert!(!valid_path(s.as_bytes()), "{s}");
        }
        assert_eq!(unsafe { bt_path_valid(std::ptr::null()) }, 0);
    }
    fn write(dst: &mut [c_char], s: &str) {
        for (d, b) in dst.iter_mut().zip(s.bytes().chain([0])) {
            *d = b as c_char;
        }
    }
    #[test]
    fn removals_preserve_other_adapters_and_clear_only_battery() {
        let mut m: Model = unsafe { std::mem::zeroed() };
        m.nadapters = 2;
        m.ndevices = 3;
        write(&mut m.adapters[0].path, "/org/bluez/hci1");
        write(&mut m.adapters[1].path, "/org/bluez/hci10");
        write(&mut m.devices[0].path, "/org/bluez/hci1/dev_00");
        write(&mut m.devices[1].path, "/org/bluez/hci10/dev_01");
        write(&mut m.devices[2].path, "/org/bluez/hci1/dev_02");
        m.devices[1].battery = 80;
        unsafe {
            bt_remove_object(
                &mut m,
                c"/org/bluez/hci10/dev_01".as_ptr(),
                c"org.bluez.Battery1".as_ptr(),
            );
        }
        assert_eq!(m.devices[1].battery, -1);
        unsafe {
            bt_remove_object(
                &mut m,
                c"/org/bluez/hci1".as_ptr(),
                c"org.bluez.Adapter1".as_ptr(),
            );
        }
        assert_eq!((m.nadapters, m.ndevices), (1, 1));
        assert_eq!(field(&m.devices[0].path), b"/org/bluez/hci10/dev_01");
        unsafe {
            let path = std::ptr::addr_of!(m.devices[0].path).cast();
            bt_remove_object(
                std::ptr::addr_of_mut!(m),
                path,
                c"org.bluez.Device1".as_ptr(),
            );
        }
        assert_eq!(m.ndevices, 0);
    }
}
