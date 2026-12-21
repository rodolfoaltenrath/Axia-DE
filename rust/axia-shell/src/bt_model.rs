//! BlueZ object-path validation and model removal, shared with the C transport.
use crate::{dbus_reader::Reader, power_transport::Message};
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
    pub(super) path: [c_char; 96],
    address: [c_char; 20],
    alias: [c_char; 96],
    pub(super) powered: c_int,
    discoverable: c_int,
    discovering: c_int,
    pairable: c_int,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Device {
    pub(super) path: [c_char; 128],
    pub(super) adapter: [c_char; 96],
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
    pub(super) busy: c_int,
}
#[repr(C)]
pub struct Model {
    pub(super) adapters: [Adapter; ADAPTERS],
    pub(super) nadapters: c_int,
    pub(super) devices: [Device; DEVICES],
    pub(super) ndevices: c_int,
}

#[repr(C)]
pub struct ReadState {
    bytes: *const u8,
    len: usize,
    pos: usize,
    big: c_int,
    err: c_int,
}

enum Property<'a> {
    Text(&'a [u8]),
    Number(i64),
    Other,
}

fn read_property<'a>(reader: &mut Reader<'a>, signature: &[u8]) -> Option<Property<'a>> {
    Some(match signature {
        b"s" | b"o" => Property::Text(reader.string()?),
        b"b" => Property::Number(i64::from(reader.u32()? != 0)),
        b"y" => Property::Number(i64::from(reader.take(1)?[0])),
        b"n" | b"q" => {
            reader.align(2)?;
            let bytes: [u8; 2] = reader.take(2)?.try_into().ok()?;
            let value = if reader.big {
                u16::from_be_bytes(bytes)
            } else {
                u16::from_le_bytes(bytes)
            };
            Property::Number(if signature == b"n" {
                i64::from(value as i16)
            } else {
                i64::from(value)
            })
        }
        b"u" => Property::Number(i64::from(reader.u32()?)),
        b"i" => Property::Number(i64::from(reader.u32()? as i32)),
        _ => {
            if !reader.skip(signature, 0)?.is_empty() {
                return None;
            }
            Property::Other
        }
    })
}
fn copy_field(dst: &mut [c_char], src: &[u8]) {
    let n = src.len().min(dst.len() - 1);
    for (d, s) in dst[..n].iter_mut().zip(src) {
        *d = *s as c_char;
    }
    dst[n] = 0;
}
fn apply_adapter(a: &mut Adapter, key: &[u8], value: Property<'_>) {
    match (key, value) {
        (b"Address", Property::Text(s)) => copy_field(&mut a.address, s),
        (b"Alias", Property::Text(s)) => copy_field(&mut a.alias, s),
        (b"Powered", Property::Number(n)) => a.powered = n as c_int,
        (b"Discoverable", Property::Number(n)) => a.discoverable = n as c_int,
        (b"Discovering", Property::Number(n)) => a.discovering = n as c_int,
        (b"Pairable", Property::Number(n)) => a.pairable = n as c_int,
        _ => {}
    }
}
fn apply_device(d: &mut Device, battery: bool, key: &[u8], value: Property<'_>) {
    if battery {
        if let (b"Percentage", Property::Number(n)) = (key, value) {
            d.battery = n as c_int;
        }
        return;
    }
    match (key, value) {
        (b"Address", Property::Text(s)) => copy_field(&mut d.address, s),
        (b"Name", Property::Text(s)) => copy_field(&mut d.name, s),
        (b"Alias", Property::Text(s)) => copy_field(&mut d.alias, s),
        (b"Icon", Property::Text(s)) => copy_field(&mut d.icon, s),
        (b"Adapter", Property::Text(s)) => copy_field(&mut d.adapter, s),
        (b"Class", Property::Number(n)) => d.cls = n as u32,
        (b"Appearance", Property::Number(n)) => d.appearance = n as u16,
        (b"Paired", Property::Number(n)) => d.paired = n as c_int,
        (b"Bonded", Property::Number(n)) => d.bonded = n as c_int,
        (b"Trusted", Property::Number(n)) => d.trusted = n as c_int,
        (b"Connected", Property::Number(n)) => d.connected = n as c_int,
        (b"Blocked", Property::Number(n)) => d.blocked = n as c_int,
        (b"LegacyPairing", Property::Number(n)) => d.legacy = n as c_int,
        (b"RSSI", Property::Number(n)) => {
            d.rssi = n as c_int;
            d.has_rssi = 1;
        }
        _ => {}
    }
}

/// # Safety
/// All pointers must reference live objects for this call; the reader's bytes
/// are borrowed, and the mutable model and reader are owned by the UI thread.
#[no_mangle]
pub unsafe extern "C" fn bt_apply_props(
    model: *mut Model,
    path: *const c_char,
    iface: *const c_char,
    state: *mut ReadState,
) {
    let Some(state) = state.as_mut() else { return };
    if state.err != 0 {
        return;
    }
    if model.is_null()
        || path.is_null()
        || iface.is_null()
        || state.pos > state.len
        || state.len > isize::MAX as usize
        || (state.bytes.is_null() && state.len != 0)
    {
        state.err = 1;
        return;
    }
    let path_bytes = CStr::from_ptr(path).to_bytes();
    let is_device = valid_path(path_bytes) && path_bytes.windows(5).any(|w| w == b"/dev_");
    let is_adapter = valid_path(path_bytes) && !is_device;
    let kind = match CStr::from_ptr(iface).to_bytes() {
        b"org.bluez.Adapter1" if is_adapter => 1,
        b"org.bluez.Device1" if is_device => 2,
        b"org.bluez.Battery1" if is_device => 3,
        _ => 0,
    };
    let a = if kind == 1 {
        axia_bt_model_adapter(model, path, 1)
    } else {
        std::ptr::null_mut()
    };
    let d = if kind == 2 || kind == 3 {
        axia_bt_model_device(model, path, 1)
    } else {
        std::ptr::null_mut()
    };
    let bytes = if state.len == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(state.bytes, state.len)
    };
    let mut reader = Reader {
        bytes,
        pos: state.pos,
        big: state.big != 0,
    };
    let result = reader.each(8, |r| {
        r.align(8)?;
        let key = r.string()?;
        let signature = r.signature()?;
        let value = read_property(r, signature)?;
        if let Some(a) = a.as_mut() {
            apply_adapter(a, key, value);
        } else if let Some(d) = d.as_mut() {
            apply_device(d, kind == 3, key, value);
        }
        Some(())
    });
    state.pos = reader.pos;
    if result.is_none() {
        state.err = 1;
    }
}

unsafe fn read_interfaces(
    model: *mut Model,
    path: *const c_char,
    reader: &mut Reader<'_>,
) -> Option<()> {
    reader.each(8, |r| {
        r.align(8)?;
        let iface = r.string()?;
        // Reader::string verified the NUL immediately following the slice.
        let mut state = ReadState {
            bytes: r.bytes.as_ptr(),
            len: r.bytes.len(),
            pos: r.pos,
            big: i32::from(r.big),
            err: 0,
        };
        bt_apply_props(model, path, iface.as_ptr().cast(), &mut state);
        r.pos = state.pos;
        (state.err == 0).then_some(())
    })
}

/// # Safety
/// The model and message must remain live and distinct during this call.
#[no_mangle]
pub(crate) unsafe extern "C" fn bt_parse_managed(
    model: *mut Model,
    message: *const Message,
) -> c_int {
    let Some(message) = message.as_ref() else {
        return -1;
    };
    if model.is_null()
        || message.sig.is_null()
        || CStr::from_ptr(message.sig).to_bytes() != b"a{oa{sa{sv}}}"
        || (message.body.is_null() && message.body_len != 0)
    {
        return -1;
    }
    let bytes = if message.body_len == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(message.body, message.body_len as usize)
    };
    let mut reader = Reader {
        bytes,
        pos: 0,
        big: message.big_endian != 0,
    };
    let result = reader.each(8, |r| {
        r.align(8)?;
        let path = r.string()?;
        // Reader::string verified the NUL immediately following the slice.
        read_interfaces(model, path.as_ptr().cast(), r)
    });
    if result.is_some() {
        0
    } else {
        -1
    }
}

/// # Safety
/// The model, owner and message are borrowed for the call on the UI thread;
/// message strings and body must be valid and distinct from the mutable model.
#[no_mangle]
pub(crate) unsafe extern "C" fn axia_bt_signal(
    model: *mut Model,
    owner: *const c_char,
    message: *const Message,
) -> c_int {
    let Some(message) = message.as_ref() else {
        return 0;
    };
    if model.is_null()
        || owner.is_null()
        || message.sender.is_null()
        || message.member.is_null()
        || message.sig.is_null()
    {
        return 0;
    }
    let owner = CStr::from_ptr(owner).to_bytes();
    if owner.is_empty() || CStr::from_ptr(message.sender).to_bytes() != owner {
        return 0;
    }
    if message.body.is_null() && message.body_len != 0 {
        return 0;
    }
    let bytes = if message.body_len == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(message.body, message.body_len as usize)
    };
    let mut reader = Reader {
        bytes,
        pos: 0,
        big: message.big_endian != 0,
    };
    match (
        CStr::from_ptr(message.member).to_bytes(),
        CStr::from_ptr(message.sig).to_bytes(),
    ) {
        (b"InterfacesAdded", b"oa{sa{sv}}") => {
            if let Some(path) = reader.string() {
                let _ = read_interfaces(model, path.as_ptr().cast(), &mut reader);
            }
            1
        }
        (b"InterfacesRemoved", b"oas") => {
            if let Some(path) = reader.string() {
                let _ = reader.each(4, |r| {
                    let iface = r.string()?;
                    bt_remove_object(model, path.as_ptr().cast(), iface.as_ptr().cast());
                    Some(())
                });
            }
            1
        }
        (b"PropertiesChanged", b"sa{sv}as") if !message.path.is_null() => {
            let Some(iface) = reader.string() else {
                return 0;
            };
            if !matches!(
                iface,
                b"org.bluez.Adapter1" | b"org.bluez.Device1" | b"org.bluez.Battery1"
            ) {
                return 0;
            }
            if iface != b"org.bluez.Adapter1"
                || !axia_bt_model_adapter(model, message.path, 0).is_null()
            {
                let mut state = ReadState {
                    bytes: reader.bytes.as_ptr(),
                    len: reader.bytes.len(),
                    pos: reader.pos,
                    big: i32::from(reader.big),
                    err: 0,
                };
                bt_apply_props(model, message.path, iface.as_ptr().cast(), &mut state);
            }
            1
        }
        _ => 0,
    }
}

fn field(bytes: &[c_char]) -> &[u8] {
    let len = bytes.iter().position(|&c| c == 0).unwrap_or(bytes.len());
    // c_char has byte alignment and the same layout as u8.
    unsafe { std::slice::from_raw_parts(bytes.as_ptr().cast(), len) }
}

/// Decoded Agent1 call. The transport retains the original message until a reply is sent.
#[repr(C)]
pub struct AgentRequest {
    pub(super) kind: [c_char; 20],
    pub(super) device: [c_char; 128],
    pub(super) value: [c_char; 20],
}

fn agent_copy<const N: usize>(dst: &mut [c_char; N], src: &[u8]) {
    *dst = [0; N];
    for (to, from) in dst.iter_mut().zip(src.iter().take(N - 1)) {
        *to = *from as c_char;
    }
}

/// Returns: unhandled, denied, unknown, invalid device, invalid args, release,
/// cancel, automatic authorization, or a prompt (0 through 8 respectively).
/// The system bus has already validated the message body and owns its storage.
#[no_mangle]
pub unsafe extern "C" fn axia_bt_agent_request(
    model: *const Model,
    owner: *const c_char,
    message: *const Message,
    output: *mut AgentRequest,
) -> c_int {
    let (Some(message), Some(output)) = (message.as_ref(), output.as_mut()) else {
        return 0;
    };
    *output = AgentRequest {
        kind: [0; 20],
        device: [0; 128],
        value: [0; 20],
    };
    if message.path.is_null()
        || CStr::from_ptr(message.path).to_bytes() != b"/org/lordos/BluetoothAgent"
    {
        return 0;
    }
    if owner.is_null()
        || CStr::from_ptr(owner).to_bytes().is_empty()
        || message.sender.is_null()
        || CStr::from_ptr(owner).to_bytes() != CStr::from_ptr(message.sender).to_bytes()
    {
        return 1;
    }
    if message.iface.is_null()
        || CStr::from_ptr(message.iface).to_bytes() != b"org.bluez.Agent1"
        || message.member.is_null()
    {
        return 2;
    }
    let member = CStr::from_ptr(message.member).to_bytes();
    if member == b"Release" {
        return 5;
    }
    if member == b"Cancel" {
        return 6;
    }
    let signature = if message.sig.is_null() {
        &[][..]
    } else {
        CStr::from_ptr(message.sig).to_bytes()
    };
    if signature.first() != Some(&b'o') || (message.body.is_null() && message.body_len != 0) {
        return 3;
    }
    let bytes = if message.body_len == 0 {
        &[][..]
    } else {
        std::slice::from_raw_parts(message.body, message.body_len as usize)
    };
    let mut reader = Reader {
        bytes,
        pos: 0,
        big: message.big_endian != 0,
    };
    let Some(device) = reader.string() else {
        return 3;
    };
    if !valid_path(device) || !device.windows(5).any(|s| s == b"/dev_") {
        return 3;
    }
    let (kind, value) = match (member, signature) {
        (b"RequestPinCode", b"o") => (b"pin".as_slice(), Vec::new()),
        (b"RequestPasskey", b"o") => (b"passkey".as_slice(), Vec::new()),
        (b"RequestAuthorization", b"o") => (b"authorize".as_slice(), Vec::new()),
        (b"AuthorizeService", b"os") => {
            let Some(model) = model.as_ref() else {
                return 4;
            };
            let Some(n) = usize::try_from(model.ndevices)
                .ok()
                .filter(|n| *n <= DEVICES)
            else {
                return 4;
            };
            if model.devices[..n]
                .iter()
                .any(|d| field(&d.path) == device && (d.paired != 0 || d.bonded != 0))
            {
                return 7;
            }
            (b"service".as_slice(), Vec::new())
        }
        (b"RequestConfirmation", b"ou") | (b"DisplayPasskey", b"ouq") => {
            let Some(key) = reader.u32() else { return 4 };
            let kind = if member == b"RequestConfirmation" {
                b"confirm".as_slice()
            } else {
                b"display-passkey".as_slice()
            };
            (kind, format!("{key:06}").into_bytes())
        }
        (b"DisplayPinCode", b"os") => {
            let Some(pin) = reader.string() else { return 4 };
            (
                b"display-pin".as_slice(),
                if pin.len() <= 16 {
                    pin.to_vec()
                } else {
                    Vec::new()
                },
            )
        }
        _ => return 2,
    };
    agent_copy(&mut output.kind, kind);
    agent_copy(&mut output.device, device);
    agent_copy(&mut output.value, &value);
    8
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
    fn wire_align(out: &mut Vec<u8>, n: usize) {
        while out.len() % n != 0 {
            out.push(0);
        }
    }
    fn wire_u32(out: &mut Vec<u8>, n: u32, big: bool) {
        wire_align(out, 4);
        let encoded = if big {
            n.to_be_bytes()
        } else {
            n.to_le_bytes()
        };
        out.extend_from_slice(&encoded);
    }
    fn wire_string(out: &mut Vec<u8>, s: &[u8], big: bool) {
        wire_u32(out, s.len() as u32, big);
        out.extend_from_slice(s);
        out.push(0);
    }
    fn wire_property(out: &mut Vec<u8>, key: &[u8], sig: &[u8], big: bool) {
        wire_align(out, 8);
        wire_string(out, key, big);
        out.push(sig.len() as u8);
        out.extend_from_slice(sig);
        out.push(0);
    }
    fn wire_array(out: &mut Vec<u8>, big: bool) -> (usize, usize) {
        wire_align(out, 4);
        let header = out.len();
        wire_u32(out, 0, big);
        wire_align(out, 8);
        (header, out.len())
    }
    fn wire_end(out: &mut [u8], array: (usize, usize), big: bool) {
        let n = (out.len() - array.1) as u32;
        let encoded = if big {
            n.to_be_bytes()
        } else {
            n.to_le_bytes()
        };
        out[array.0..array.0 + 4].copy_from_slice(&encoded);
    }
    #[test]
    fn agent_validates_owner_decodes_requests_and_authorizes_only_paired_devices() {
        for big in [false, true] {
            let path = c"/org/bluez/hci0/dev_00_AA_01_01_00_01";
            let mut model: Model = unsafe { std::mem::zeroed() };
            let mut body = Vec::new();
            wire_string(&mut body, path.to_bytes(), big);
            wire_u32(&mut body, 12345, big);
            let mut msg: Message = unsafe { std::mem::zeroed() };
            msg.path = c"/org/lordos/BluetoothAgent".as_ptr();
            msg.iface = c"org.bluez.Agent1".as_ptr();
            msg.sender = c":1.20".as_ptr();
            msg.member = c"RequestConfirmation".as_ptr();
            msg.sig = c"ou".as_ptr();
            msg.body = body.as_ptr();
            msg.body_len = body.len() as u32;
            msg.big_endian = u8::from(big);
            let mut out: AgentRequest = unsafe { std::mem::zeroed() };
            let call = |msg: &Message, out: &mut AgentRequest| unsafe {
                axia_bt_agent_request(&model, c":1.20".as_ptr(), msg, out)
            };
            assert_eq!(call(&msg, &mut out), 8);
            assert_eq!(field(&out.kind), b"confirm");
            assert_eq!(field(&out.value), b"012345");
            assert_eq!(field(&out.device), path.to_bytes());
            msg.sender = c":1.21".as_ptr();
            assert_eq!(call(&msg, &mut out), 1);
            msg.sender = c":1.20".as_ptr();
            msg.iface = c"wrong".as_ptr();
            assert_eq!(call(&msg, &mut out), 2);
            msg.iface = c"org.bluez.Agent1".as_ptr();
            msg.body_len -= 1;
            assert_eq!(call(&msg, &mut out), 4);
            msg.body_len = body.len() as u32;
            msg.member = c"AuthorizeService".as_ptr();
            msg.sig = c"os".as_ptr();
            assert_eq!(call(&msg, &mut out), 8);
            assert_eq!(field(&out.kind), b"service");
            let device = unsafe { axia_bt_model_device(&mut model, path.as_ptr(), 1) };
            unsafe {
                (*device).bonded = 1;
            }
            assert_eq!(
                unsafe { axia_bt_agent_request(&model, c":1.20".as_ptr(), &msg, &mut out) },
                7
            );
            msg.member = c"Cancel".as_ptr();
            assert_eq!(
                unsafe { axia_bt_agent_request(&model, c":1.20".as_ptr(), &msg, &mut out) },
                6
            );
            msg.path = c"/other".as_ptr();
            assert_eq!(
                unsafe { axia_bt_agent_request(&model, c":1.20".as_ptr(), &msg, &mut out) },
                0
            );
        }
    }
    #[test]
    fn agent_checks_signatures_device_paths_and_display_pin() {
        let model: Model = unsafe { std::mem::zeroed() };
        let mut body = Vec::new();
        wire_string(&mut body, b"/org/bluez/hci0/dev_00_AA_01_01_00_01", false);
        wire_string(&mut body, b"abcd", false);
        let mut msg: Message = unsafe { std::mem::zeroed() };
        msg.path = c"/org/lordos/BluetoothAgent".as_ptr();
        msg.iface = c"org.bluez.Agent1".as_ptr();
        msg.sender = c":1.1".as_ptr();
        msg.member = c"DisplayPinCode".as_ptr();
        msg.sig = c"os".as_ptr();
        msg.body = body.as_ptr();
        msg.body_len = body.len() as u32;
        let mut out: AgentRequest = unsafe { std::mem::zeroed() };
        let call = |msg: &Message, out: &mut AgentRequest| unsafe {
            axia_bt_agent_request(&model, c":1.1".as_ptr(), msg, out)
        };
        assert_eq!(call(&msg, &mut out), 8);
        assert_eq!(field(&out.kind), b"display-pin");
        assert_eq!(field(&out.value), b"abcd");
        msg.sig = c"o".as_ptr();
        assert_eq!(call(&msg, &mut out), 2);
        msg.sig = c"s".as_ptr();
        assert_eq!(call(&msg, &mut out), 3);
        msg.sig = c"os".as_ptr();
        msg.body_len = 1;
        assert_eq!(call(&msg, &mut out), 3);
        msg.member = c"Release".as_ptr();
        assert_eq!(call(&msg, &mut out), 5);
        msg.sender = std::ptr::null();
        assert_eq!(call(&msg, &mut out), 1);
    }
    #[test]
    fn agent_routes_all_supported_methods_and_limits_display_pin() {
        let model: Model = unsafe { std::mem::zeroed() };
        let mut body = Vec::new();
        wire_string(&mut body, b"/org/bluez/hci1/dev_00_11_22_33_44_55", false);
        wire_string(&mut body, b"12345678901234567", false);
        let mut msg: Message = unsafe { std::mem::zeroed() };
        msg.path = c"/org/lordos/BluetoothAgent".as_ptr();
        msg.iface = c"org.bluez.Agent1".as_ptr();
        msg.sender = c":1.1".as_ptr();
        msg.sig = c"o".as_ptr();
        msg.body = body.as_ptr();
        msg.body_len = body.len() as u32;
        let mut out: AgentRequest = unsafe { std::mem::zeroed() };
        for (method, kind) in [
            (c"RequestPinCode", b"pin".as_slice()),
            (c"RequestPasskey", b"passkey".as_slice()),
            (c"RequestAuthorization", b"authorize".as_slice()),
        ] {
            msg.member = method.as_ptr();
            assert_eq!(
                unsafe { axia_bt_agent_request(&model, c":1.1".as_ptr(), &msg, &mut out) },
                8
            );
            assert_eq!(field(&out.kind), kind);
        }
        msg.member = c"DisplayPinCode".as_ptr();
        msg.sig = c"os".as_ptr();
        assert_eq!(
            unsafe { axia_bt_agent_request(&model, c":1.1".as_ptr(), &msg, &mut out) },
            8
        );
        assert!(field(&out.value).is_empty());
        msg.member = c"NotAMethod".as_ptr();
        assert_eq!(
            unsafe { axia_bt_agent_request(&model, c":1.1".as_ptr(), &msg, &mut out) },
            2
        );
        let mut invalid = Vec::new();
        wire_string(&mut invalid, b"/org/bluez/hci0", false);
        msg.body = invalid.as_ptr();
        msg.body_len = invalid.len() as u32;
        assert_eq!(
            unsafe { axia_bt_agent_request(&model, c":1.1".as_ptr(), &msg, &mut out) },
            3
        );
    }
    #[test]
    fn managed_objects_and_added_interfaces_reject_truncation() {
        for big in [false, true] {
            let mut body = Vec::new();
            let objects = wire_array(&mut body, big);
            wire_align(&mut body, 8);
            wire_string(&mut body, b"/org/bluez/hci0/dev_00_AA_01_01_00_01", big);
            let interfaces = wire_array(&mut body, big);
            wire_align(&mut body, 8);
            wire_string(&mut body, b"org.bluez.Device1", big);
            let props = wire_array(&mut body, big);
            wire_property(&mut body, b"Alias", b"s", big);
            wire_string(&mut body, "Fone 🎧".as_bytes(), big);
            wire_property(&mut body, b"Connected", b"b", big);
            wire_u32(&mut body, 1, big);
            wire_end(&mut body, props, big);
            wire_end(&mut body, interfaces, big);
            wire_end(&mut body, objects, big);
            let mut message: Message = unsafe { std::mem::zeroed() };
            message.sig = c"a{oa{sa{sv}}}".as_ptr();
            message.body = body.as_ptr();
            message.body_len = body.len() as u32;
            message.big_endian = u8::from(big);
            let mut model: Model = unsafe { std::mem::zeroed() };
            assert_eq!(unsafe { bt_parse_managed(&mut model, &message) }, 0);
            assert_eq!(model.ndevices, 1);
            assert_eq!(field(&model.devices[0].alias), "Fone 🎧".as_bytes());
            assert_eq!(model.devices[0].connected, 1);
            let mut added: Model = unsafe { std::mem::zeroed() };
            message.member = c"InterfacesAdded".as_ptr();
            message.sig = c"oa{sa{sv}}".as_ptr();
            message.sender = c":1.7".as_ptr();
            message.body = body[8..].as_ptr();
            message.body_len = (body.len() - 8) as u32;
            assert_eq!(
                unsafe { axia_bt_signal(&mut added, c":1.8".as_ptr(), &message) },
                0
            );
            assert_eq!(added.ndevices, 0);
            assert_eq!(
                unsafe { axia_bt_signal(&mut added, c":1.7".as_ptr(), &message) },
                1
            );
            assert_eq!(added.ndevices, 1);
            assert_eq!(field(&added.devices[0].alias), "Fone 🎧".as_bytes());
            message.sig = c"a{oa{sa{sv}}}".as_ptr();
            message.body = body.as_ptr();
            message.body_len = body.len() as u32;
            message.body_len -= 1;
            assert_eq!(unsafe { bt_parse_managed(&mut model, &message) }, -1);
            message.sig = c"s".as_ptr();
            assert_eq!(unsafe { bt_parse_managed(&mut model, &message) }, -1);
        }
    }
    #[test]
    fn signals_require_current_owner_and_update_only_matching_objects() {
        for big in [false, true] {
            let path = c"/org/bluez/hci0/dev_00_AA_01_01_00_01";
            let mut model: Model = unsafe { std::mem::zeroed() };
            let d = unsafe { axia_bt_model_device(&mut model, path.as_ptr(), 1) };
            assert!(!d.is_null());
            let mut body = Vec::new();
            wire_string(&mut body, b"org.bluez.Device1", big);
            let props = wire_array(&mut body, big);
            wire_property(&mut body, b"Connected", b"b", big);
            wire_u32(&mut body, 1, big);
            wire_end(&mut body, props, big);
            let mut msg: Message = unsafe { std::mem::zeroed() };
            msg.sender = c":1.20".as_ptr();
            msg.member = c"PropertiesChanged".as_ptr();
            msg.sig = c"sa{sv}as".as_ptr();
            msg.path = path.as_ptr();
            msg.body = body.as_ptr();
            msg.body_len = body.len() as u32;
            msg.big_endian = u8::from(big);
            assert_eq!(
                unsafe { axia_bt_signal(&mut model, c":1.21".as_ptr(), &msg) },
                0
            );
            assert_eq!(model.devices[0].connected, 0);
            assert_eq!(
                unsafe { axia_bt_signal(&mut model, c":1.20".as_ptr(), &msg) },
                1
            );
            assert_eq!(model.devices[0].connected, 1);

            let mut removed = Vec::new();
            wire_string(&mut removed, path.to_bytes(), big);
            wire_align(&mut removed, 4);
            let header = removed.len();
            wire_u32(&mut removed, 0, big);
            let start = removed.len();
            wire_string(&mut removed, b"org.bluez.Device1", big);
            let len = (removed.len() - start) as u32;
            let len_bytes = if big {
                len.to_be_bytes()
            } else {
                len.to_le_bytes()
            };
            removed[header..header + 4].copy_from_slice(&len_bytes);
            msg.member = c"InterfacesRemoved".as_ptr();
            msg.sig = c"oas".as_ptr();
            msg.body = removed.as_ptr();
            msg.body_len = removed.len() as u32;
            assert_eq!(
                unsafe { axia_bt_signal(&mut model, c":1.21".as_ptr(), &msg) },
                0
            );
            assert_eq!(model.ndevices, 1);
            assert_eq!(
                unsafe { axia_bt_signal(&mut model, c":1.20".as_ptr(), &msg) },
                1
            );
            assert_eq!(model.ndevices, 0);
            let mut adapter_body = Vec::new();
            wire_string(&mut adapter_body, b"org.bluez.Adapter1", big);
            let props = wire_array(&mut adapter_body, big);
            wire_property(&mut adapter_body, b"Powered", b"b", big);
            wire_u32(&mut adapter_body, 1, big);
            wire_end(&mut adapter_body, props, big);
            msg.member = c"PropertiesChanged".as_ptr();
            msg.sig = c"sa{sv}as".as_ptr();
            msg.path = c"/org/bluez/hci0".as_ptr();
            msg.body = adapter_body.as_ptr();
            msg.body_len = adapter_body.len() as u32;
            assert_eq!(
                unsafe { axia_bt_signal(&mut model, c":1.20".as_ptr(), &msg) },
                1
            );
            assert_eq!(model.nadapters, 0);
            assert!(!unsafe { axia_bt_model_adapter(&mut model, msg.path, 1) }.is_null());
            assert_eq!(
                unsafe { axia_bt_signal(&mut model, c":1.20".as_ptr(), &msg) },
                1
            );
            assert_eq!(model.adapters[0].powered, 1);
        }
    }
    #[test]
    fn properties_parse_both_endiannesses_and_reject_truncation() {
        for big in [false, true] {
            let mut bytes = vec![0; 8];
            wire_property(&mut bytes, b"RSSI", b"n", big);
            wire_align(&mut bytes, 2);
            let signal = if big {
                (-67i16).to_be_bytes()
            } else {
                (-67i16).to_le_bytes()
            };
            bytes.extend_from_slice(&signal);
            wire_property(&mut bytes, b"Connected", b"b", big);
            wire_u32(&mut bytes, 1, big);
            wire_property(&mut bytes, b"UUIDs", b"as", big);
            wire_u32(&mut bytes, 0, big);
            wire_property(&mut bytes, b"Name", b"s", big);
            wire_string(&mut bytes, "Fone 🎧".as_bytes(), big);
            let len = (bytes.len() - 8) as u32;
            let encoded_len = if big {
                len.to_be_bytes()
            } else {
                len.to_le_bytes()
            };
            bytes[..4].copy_from_slice(&encoded_len);
            let mut model: Model = unsafe { std::mem::zeroed() };
            let mut state = ReadState {
                bytes: bytes.as_ptr(),
                len: bytes.len(),
                pos: 0,
                big: i32::from(big),
                err: 0,
            };
            unsafe {
                bt_apply_props(
                    &mut model,
                    c"/org/bluez/hci0/dev_00_AA_01_01_00_01".as_ptr(),
                    c"org.bluez.Device1".as_ptr(),
                    &mut state,
                );
            }
            assert_eq!((state.err, state.pos, model.ndevices), (0, bytes.len(), 1));
            assert_eq!(
                (model.devices[0].rssi, model.devices[0].connected),
                (-67, 1)
            );
            assert_eq!(field(&model.devices[0].name), "Fone 🎧".as_bytes());
            state.pos = 0;
            state.len -= 1;
            unsafe {
                bt_apply_props(
                    &mut model,
                    c"/org/bluez/hci0/dev_00_AA_01_01_00_01".as_ptr(),
                    c"org.bluez.Device1".as_ptr(),
                    &mut state,
                );
            }
            assert_ne!(state.err, 0);
        }
    }
    #[test]
    fn known_properties_map_without_accepting_incorrect_value_types() {
        let mut adapter: Adapter = unsafe { std::mem::zeroed() };
        apply_adapter(&mut adapter, b"Address", Property::Text(b"00:11"));
        apply_adapter(&mut adapter, b"Alias", Property::Text(b"Bluetooth"));
        apply_adapter(&mut adapter, b"Powered", Property::Number(1));
        apply_adapter(&mut adapter, b"Discoverable", Property::Number(1));
        apply_adapter(&mut adapter, b"Discovering", Property::Number(1));
        apply_adapter(&mut adapter, b"Pairable", Property::Number(1));
        apply_adapter(&mut adapter, b"Powered", Property::Text(b"bad"));
        assert_eq!(field(&adapter.address), b"00:11");
        assert_eq!(field(&adapter.alias), b"Bluetooth");
        assert_eq!(
            (
                adapter.powered,
                adapter.discoverable,
                adapter.discovering,
                adapter.pairable
            ),
            (1, 1, 1, 1)
        );
        let mut d: Device = unsafe { std::mem::zeroed() };
        for (k, v) in [
            (b"Address".as_slice(), b"AA".as_slice()),
            (b"Name", b"name"),
            (b"Alias", b"alias"),
            (b"Icon", b"audio"),
            (b"Adapter", b"/org/bluez/hci0"),
        ] {
            apply_device(&mut d, false, k, Property::Text(v));
        }
        for key in [
            b"Paired".as_slice(),
            b"Bonded",
            b"Trusted",
            b"Connected",
            b"Blocked",
            b"LegacyPairing",
        ] {
            apply_device(&mut d, false, key, Property::Number(1));
        }
        apply_device(&mut d, false, b"Class", Property::Number(0x240404));
        apply_device(&mut d, false, b"Appearance", Property::Number(0x1234));
        apply_device(&mut d, true, b"Percentage", Property::Number(75));
        assert_eq!(
            (
                field(&d.address),
                field(&d.name),
                field(&d.alias),
                field(&d.icon),
                field(&d.adapter)
            ),
            (
                b"AA".as_slice(),
                b"name".as_slice(),
                b"alias".as_slice(),
                b"audio".as_slice(),
                b"/org/bluez/hci0".as_slice()
            )
        );
        assert_eq!(
            (
                d.paired,
                d.bonded,
                d.trusted,
                d.connected,
                d.blocked,
                d.legacy
            ),
            (1, 1, 1, 1, 1, 1)
        );
        assert_eq!((d.cls, d.appearance, d.battery), (0x240404, 0x1234, 75));
        apply_device(&mut d, true, b"Connected", Property::Number(0));
        assert_eq!(d.connected, 1);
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
