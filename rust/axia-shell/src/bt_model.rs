//! BlueZ object-path validation and model removal, shared with the C transport.
use std::ffi::{c_char, c_int, CStr};
use std::io::Write;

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
pub struct Adapter {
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
pub struct Device {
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
/// `model` and `path` must be valid on the compositor thread; returned pointers
/// borrow fixed model storage and are invalidated by removal or model reset.
#[no_mangle]
pub unsafe extern "C" fn axia_bt_model_adapter(
    model: *mut Model,
    path: *const c_char,
    create: c_int,
) -> *mut Adapter {
    if model.is_null() || path.is_null() {
        return std::ptr::null_mut();
    }
    let text = CStr::from_ptr(path).to_bytes();
    if text.len() >= 96 {
        return std::ptr::null_mut();
    }
    let mut path_storage = [0u8; 96];
    path_storage[..text.len()].copy_from_slice(text);
    let len = text.len();
    let model = &mut *model;
    let Ok(count) = usize::try_from(model.nadapters) else {
        return std::ptr::null_mut();
    };
    if count > ADAPTERS {
        return std::ptr::null_mut();
    }
    if let Some(i) = model.adapters[..count]
        .iter()
        .position(|a| field(&a.path) == &path_storage[..len])
    {
        return std::ptr::addr_of_mut!(model.adapters[i]);
    }
    if create == 0 || count == ADAPTERS {
        return std::ptr::null_mut();
    }
    let adapter = &mut model.adapters[count];
    *adapter = std::mem::zeroed();
    for (dst, src) in adapter.path.iter_mut().zip(&path_storage[..len]) {
        *dst = *src as c_char;
    }
    model.nadapters += 1;
    adapter
}

/// # Safety
/// `model` and `path` must be valid on the compositor thread; returned pointers
/// borrow fixed model storage and are invalidated by removal or model reset.
#[no_mangle]
pub unsafe extern "C" fn axia_bt_model_device(
    model: *mut Model,
    path: *const c_char,
    create: c_int,
) -> *mut Device {
    if model.is_null() || path.is_null() {
        return std::ptr::null_mut();
    }
    let text = CStr::from_ptr(path).to_bytes();
    if text.len() >= 128 {
        return std::ptr::null_mut();
    }
    let mut path_storage = [0u8; 128];
    path_storage[..text.len()].copy_from_slice(text);
    let len = text.len();
    let model = &mut *model;
    let Ok(count) = usize::try_from(model.ndevices) else {
        return std::ptr::null_mut();
    };
    if count > DEVICES {
        return std::ptr::null_mut();
    }
    if let Some(i) = model.devices[..count]
        .iter()
        .position(|d| field(&d.path) == &path_storage[..len])
    {
        return std::ptr::addr_of_mut!(model.devices[i]);
    }
    if create == 0 || count == DEVICES {
        return std::ptr::null_mut();
    }
    let device = &mut model.devices[count];
    *device = std::mem::zeroed();
    for (dst, src) in device.path.iter_mut().zip(&path_storage[..len]) {
        *dst = *src as c_char;
    }
    if let Some(pos) = path_storage[..len].windows(5).position(|s| s == b"/dev_") {
        if pos < device.adapter.len() {
            for (dst, src) in device.adapter.iter_mut().zip(&path_storage[..pos]) {
                *dst = *src as c_char;
            }
        }
    }
    device.battery = -1;
    model.ndevices += 1;
    device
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

fn quote(out: &mut Vec<u8>, text: &[u8]) {
    axia_codecs::json::quote(text, out);
}
fn boolean(v: c_int) -> &'static str {
    if v != 0 {
        "true"
    } else {
        "false"
    }
}
fn name(device: &Device) -> &[u8] {
    if device.alias[0] != 0 {
        field(&device.alias)
    } else if device.name[0] != 0 {
        field(&device.name)
    } else {
        field(&device.address)
    }
}
fn state_json(
    model: &Model,
    available: bool,
    agent: bool,
    prompt: Option<(i32, &[u8], &[u8], &[u8])>,
) -> Option<Vec<u8>> {
    let na = usize::try_from(model.nadapters)
        .ok()
        .filter(|n| *n <= ADAPTERS)?;
    let nd = usize::try_from(model.ndevices)
        .ok()
        .filter(|n| *n <= DEVICES)?;
    let adapter = model.adapters[..na].first();
    let devices = &model.devices[..nd];
    let mut out = Vec::new();
    write!(
        out,
        "{{\"available\":{},\"agent\":{},\"adapter\":",
        available, agent
    )
    .ok()?;
    if let Some(a) = adapter {
        out.extend_from_slice(b"{\"path\":");
        quote(&mut out, field(&a.path));
        out.extend_from_slice(b",\"address\":");
        quote(&mut out, field(&a.address));
        out.extend_from_slice(b",\"name\":");
        quote(&mut out, field(&a.alias));
        write!(
            out,
            ",\"powered\":{},\"discoverable\":{},\"discovering\":{}}}",
            boolean(a.powered),
            boolean(a.discoverable),
            boolean(a.discovering)
        )
        .ok()?;
    } else {
        out.extend_from_slice(b"null");
    }
    out.extend_from_slice(b",\"devices\":[");
    let mut first = true;
    for d in devices {
        if adapter.is_some_and(|a| field(&d.adapter) != field(&a.path)) {
            continue;
        }
        if !first {
            out.push(b',');
        }
        first = false;
        out.extend_from_slice(b"{\"path\":");
        quote(&mut out, field(&d.path));
        out.extend_from_slice(b",\"address\":");
        quote(&mut out, field(&d.address));
        out.extend_from_slice(b",\"name\":");
        quote(&mut out, name(d));
        let named = d.name[0] != 0 || (d.alias[0] != 0 && field(&d.alias) != field(&d.address));
        write!(out, ",\"named\":{},\"icon\":", named).ok()?;
        quote(&mut out, field(&d.icon));
        write!(out, ",\"class\":{},\"appearance\":{},\"paired\":{},\"trusted\":{},\"connected\":{},\"blocked\":{},\"busy\":{},\"battery\":{}", d.cls, d.appearance, d.paired != 0 || d.bonded != 0, boolean(d.trusted), boolean(d.connected), boolean(d.blocked), boolean(d.busy), d.battery).ok()?;
        if d.has_rssi != 0 {
            write!(out, ",\"rssi\":{}", d.rssi).ok()?;
        }
        out.push(b'}');
    }
    out.extend_from_slice(b"],\"prompt\":");
    if let Some((id, kind, path, value)) = prompt {
        let label = devices
            .iter()
            .find(|d| field(&d.path) == path)
            .map(name)
            .unwrap_or(b"");
        write!(out, "{{\"id\":{},\"kind\":", id).ok()?;
        quote(&mut out, kind);
        out.extend_from_slice(b",\"device\":");
        quote(&mut out, path);
        out.extend_from_slice(b",\"name\":");
        quote(&mut out, label);
        out.extend_from_slice(b",\"value\":");
        quote(&mut out, value);
        out.push(b'}');
    } else {
        out.extend_from_slice(b"null");
    }
    out.push(b'}');
    Some(out)
}

/// # Safety
/// Model and any non-null prompt strings must be valid for this call.
#[no_mangle]
pub unsafe extern "C" fn axia_bt_state_json(
    model: *const Model,
    available: c_int,
    agent: c_int,
    active: c_int,
    id: c_int,
    kind: *const c_char,
    path: *const c_char,
    value: *const c_char,
) -> *mut c_char {
    let Some(model) = model.as_ref() else {
        return std::ptr::null_mut();
    };
    let prompt = if active != 0 {
        if kind.is_null() || path.is_null() || value.is_null() {
            return std::ptr::null_mut();
        }
        Some((
            id,
            CStr::from_ptr(kind).to_bytes(),
            CStr::from_ptr(path).to_bytes(),
            CStr::from_ptr(value).to_bytes(),
        ))
    } else {
        None
    };
    let Some(out) = state_json(model, available != 0, agent != 0, prompt) else {
        return std::ptr::null_mut();
    };
    let result = libc::malloc(out.len() + 1).cast::<u8>();
    if result.is_null() {
        return std::ptr::null_mut();
    }
    std::ptr::copy_nonoverlapping(out.as_ptr(), result, out.len());
    *result.add(out.len()) = 0;
    result.cast()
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
    fn model_lookup_creates_once_bounds_capacity_and_preserves_aliases() {
        let mut m: Model = unsafe { std::mem::zeroed() };
        unsafe {
            assert!(axia_bt_model_adapter(&mut m, c"/org/bluez/hci0".as_ptr(), 0).is_null());
            let a = axia_bt_model_adapter(&mut m, c"/org/bluez/hci0".as_ptr(), 1);
            assert!(!a.is_null());
            assert_eq!(
                axia_bt_model_adapter(&mut m, c"/org/bluez/hci0".as_ptr(), 1),
                a
            );
            assert_eq!(m.nadapters, 1);
            let d = axia_bt_model_device(&mut m, c"/org/bluez/hci0/dev_00".as_ptr(), 1);
            assert!(!d.is_null());
            assert_eq!((*d).battery, -1);
            assert_eq!(field(&(*d).adapter), b"/org/bluez/hci0");
            let internal = std::ptr::addr_of!((*d).path).cast();
            assert_eq!(
                axia_bt_model_device(std::ptr::addr_of_mut!(m), internal, 1),
                d
            );
            assert_eq!(m.ndevices, 1);
            m.ndevices = DEVICES as i32;
            assert!(axia_bt_model_device(&mut m, c"other".as_ptr(), 1).is_null());
            m.nadapters = -1;
            assert!(axia_bt_model_adapter(&mut m, c"other".as_ptr(), 1).is_null());
            assert!(axia_bt_model_device(std::ptr::null_mut(), c"x".as_ptr(), 1).is_null());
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
    #[test]
    fn state_json_filters_adapter_and_preserves_names_and_prompt() {
        let mut m: Model = unsafe { std::mem::zeroed() };
        m.nadapters = 1;
        m.ndevices = 2;
        write(&mut m.adapters[0].path, "/org/bluez/hci0");
        write(&mut m.devices[0].path, "/org/bluez/hci0/dev_00");
        write(&mut m.devices[0].adapter, "/org/bluez/hci0");
        write(&mut m.devices[0].address, "AA:BB");
        write(&mut m.devices[0].alias, "Fone \"azul\"");
        m.devices[0].bonded = 1;
        m.devices[0].battery = -1;
        m.devices[0].rssi = -67;
        m.devices[0].has_rssi = 1;
        write(&mut m.devices[1].adapter, "/org/bluez/hci1");
        let output = state_json(
            &m,
            true,
            false,
            Some((7, b"confirm", b"/org/bluez/hci0/dev_00", b"1234")),
        )
        .unwrap();
        let value: serde_json::Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(value["devices"].as_array().unwrap().len(), 1);
        assert_eq!(value["devices"][0]["name"], "Fone \"azul\"");
        assert_eq!(value["devices"][0]["paired"], true);
        assert_eq!(value["devices"][0]["rssi"], -67);
        assert_eq!(value["prompt"]["name"], "Fone \"azul\"");
        assert_eq!(value["prompt"]["id"], 7);
        m.nadapters = 0;
        m.devices[0].has_rssi = 0;
        let output = state_json(&m, false, false, None).unwrap();
        let value: serde_json::Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(value["adapter"], serde_json::Value::Null);
        assert_eq!(value["devices"].as_array().unwrap().len(), 2);
        assert!(value["devices"][0].get("rssi").is_none());
        m.ndevices = 65;
        assert!(state_json(&m, false, false, None).is_none());
    }
}
