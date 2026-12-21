//! Production Bluetooth ABI exercised with complete, validated D-Bus messages.
use std::{
    ffi::{c_char, c_int, c_void, CStr},
    ptr,
};

#[repr(C)]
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
struct Device {
    path: [c_char; 128],
    adapter: [c_char; 96],
    address: [c_char; 20],
    name: [c_char; 96],
    alias: [c_char; 96],
    icon: [c_char; 48],
    class: u32,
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
struct Model {
    adapters: [Adapter; 4],
    nadapters: c_int,
    devices: [Device; 64],
    ndevices: c_int,
}
#[repr(C)]
struct Buffer {
    data: *mut u8,
    len: usize,
    cap: usize,
    oom: c_int,
}
#[repr(C)]
struct Message {
    kind: u8,
    flags: u8,
    big_endian: u8,
    serial: u32,
    reply_serial: u32,
    path: *const c_char,
    iface: *const c_char,
    member: *const c_char,
    error: *const c_char,
    dest: *const c_char,
    sender: *const c_char,
    sig: *const c_char,
    body: *const u8,
    body_len: u32,
    raw: *mut u8,
    raw_len: usize,
}
#[repr(C)]
struct Header {
    kind: u8,
    flags: u8,
    serial: u32,
    reply_serial: u32,
    path: *const c_char,
    iface: *const c_char,
    member: *const c_char,
    error: *const c_char,
    dest: *const c_char,
    sig: *const c_char,
    sender: *const c_char,
}
#[repr(C)]
struct Reader {
    bytes: *const u8,
    len: usize,
    pos: usize,
    big_endian: c_int,
    err: c_int,
}

#[link(name = "axia_shell", kind = "static")]
extern "C" {
    fn bt_model() -> *mut Model;
    fn bt_path_valid(path: *const c_char) -> c_int;
    fn bt_parse_managed(model: *mut Model, msg: *const Message) -> c_int;
    fn bt_apply_props(
        model: *mut Model,
        path: *const c_char,
        iface: *const c_char,
        reader: *mut Reader,
    );
    fn bt_remove_object(model: *mut Model, path: *const c_char, iface: *const c_char);
    fn bt_state_json() -> *mut c_char;
}
extern "C" {
    fn dw_init(w: *mut Buffer);
    fn dw_free(w: *mut Buffer);
    fn dw_struct(w: *mut Buffer);
    fn dw_align(w: *mut Buffer, alignment: c_int);
    fn dw_str(w: *mut Buffer, s: *const c_char);
    fn dw_variant(w: *mut Buffer, sig: *const c_char);
    fn dw_bool(w: *mut Buffer, value: c_int);
    fn dw_u8(w: *mut Buffer, value: u8);
    fn dw_u32(w: *mut Buffer, value: u32);
    fn dw_arr_begin(w: *mut Buffer, alignment: c_int) -> usize;
    fn dw_arr_end(w: *mut Buffer, mark: usize);
    fn dbus_build(header: *const Header, body: *const Buffer, out: *mut Buffer) -> c_int;
    fn dbus_msg_size(buf: *const u8, len: usize) -> isize;
    fn dbus_msg_parse(buf: *const u8, len: usize, msg: *mut Message) -> c_int;
    fn dbus_msg_free(msg: *mut Message);
    fn dr_init(reader: *mut Reader, msg: *const Message);
    fn dr_str(reader: *mut Reader, len: *mut u32) -> *const c_char;
    fn free(p: *mut c_void);
}

struct Writer(Buffer);
impl Writer {
    fn new() -> Self {
        let mut b = unsafe { std::mem::zeroed() };
        unsafe { dw_init(&mut b) };
        Self(b)
    }
    fn string(&mut self, value: &CStr) {
        unsafe { dw_str(&mut self.0, value.as_ptr()) }
    }
    fn begin(&mut self, alignment: c_int) -> usize {
        unsafe { dw_arr_begin(&mut self.0, alignment) }
    }
    fn end(&mut self, mark: usize) {
        unsafe { dw_arr_end(&mut self.0, mark) }
    }
    fn structure(&mut self) {
        unsafe { dw_struct(&mut self.0) }
    }
    fn property(&mut self, key: &CStr, signature: &CStr) {
        self.structure();
        self.string(key);
        unsafe { dw_variant(&mut self.0, signature.as_ptr()) };
    }
    fn text(&mut self, key: &CStr, signature: &CStr, value: &CStr) {
        self.property(key, signature);
        self.string(value);
    }
    fn boolean(&mut self, key: &CStr, value: bool) {
        self.property(key, c"b");
        unsafe { dw_bool(&mut self.0, i32::from(value)) };
    }
    fn number(&mut self, key: &CStr, value: u32) {
        self.property(key, c"u");
        unsafe { dw_u32(&mut self.0, value) };
    }
    fn byte(&mut self, key: &CStr, value: u8) {
        self.property(key, c"y");
        unsafe { dw_u8(&mut self.0, value) };
    }
    fn short(&mut self, key: &CStr, value: i16) {
        self.property(key, c"n");
        unsafe {
            dw_align(&mut self.0, 2);
            for byte in value.to_le_bytes() {
                dw_u8(&mut self.0, byte);
            }
        }
    }
    fn strings(&mut self, key: &CStr, first: &CStr, second: &CStr) {
        self.property(key, c"as");
        let array = self.begin(4);
        self.string(first);
        self.string(second);
        self.end(array);
    }
}
impl Drop for Writer {
    fn drop(&mut self) {
        unsafe { dw_free(&mut self.0) }
    }
}
struct Parsed(Message);
impl Parsed {
    fn new(signature: &CStr, body: &Writer, kind: u8) -> Self {
        let mut header: Header = unsafe { std::mem::zeroed() };
        header.kind = kind;
        header.serial = 7;
        header.reply_serial = if kind == 2 { 3 } else { 0 };
        header.sig = signature.as_ptr();
        header.sender = c":1.5".as_ptr();
        if kind == 4 {
            header.path = c"/org/bluez/hci0/dev_00_AA_01_01_00_01".as_ptr();
            header.iface = c"org.freedesktop.DBus.Properties".as_ptr();
            header.member = c"PropertiesChanged".as_ptr();
        }
        let mut encoded = Writer::new();
        let mut msg: Message = unsafe { std::mem::zeroed() };
        unsafe {
            assert_eq!(dbus_build(&header, &body.0, &mut encoded.0), 0);
            assert_eq!(
                dbus_msg_size(encoded.0.data, encoded.0.len),
                encoded.0.len as isize
            );
            assert_eq!(dbus_msg_parse(encoded.0.data, encoded.0.len, &mut msg), 0);
        }
        Self(msg)
    }
}
impl Drop for Parsed {
    fn drop(&mut self) {
        unsafe { dbus_msg_free(&mut self.0) }
    }
}
fn text(bytes: &[c_char]) -> &CStr {
    unsafe { CStr::from_ptr(bytes.as_ptr()) }
}

fn managed_body() -> Writer {
    let mut b = Writer::new();
    let objects = b.begin(8);
    b.structure();
    b.string(c"/org/bluez/hci0");
    let interfaces = b.begin(8);
    b.structure();
    b.string(c"org.bluez.DBus.Introspectable");
    let empty = b.begin(8);
    b.end(empty);
    b.structure();
    b.string(c"org.bluez.Adapter1");
    let props = b.begin(8);
    b.text(c"Address", c"s", c"00:AA:01:00:00:00");
    b.text(c"Alias", c"s", c"lordos-notes");
    b.boolean(c"Powered", true);
    b.boolean(c"Discoverable", false);
    b.boolean(c"Discovering", true);
    b.number(c"Class", 0x6c010c);
    b.strings(
        c"UUIDs",
        c"0000110e-0000-1000-8000-00805f9b34fb",
        c"0000110c-0000-1000-8000-00805f9b34fb",
    );
    b.end(props);
    b.end(interfaces);
    b.structure();
    b.string(c"/org/bluez/hci0/dev_00_AA_01_01_00_01");
    let interfaces = b.begin(8);
    b.structure();
    b.string(c"org.bluez.Device1");
    let props = b.begin(8);
    b.text(c"Address", c"s", c"00:AA:01:01:00:01");
    b.text(c"Name", c"s", c"Auriculares de prueba");
    b.text(c"Alias", c"s", c"Auriculares de prueba");
    b.text(c"Icon", c"s", c"audio-headset");
    b.text(c"Adapter", c"o", c"/org/bluez/hci0");
    b.number(c"Class", 0x240404);
    b.boolean(c"Paired", true);
    b.boolean(c"Trusted", true);
    b.boolean(c"Connected", false);
    b.short(c"RSSI", -67);
    b.strings(
        c"UUIDs",
        c"0000110b-0000-1000-8000-00805f9b34fb",
        c"0000111e-0000-1000-8000-00805f9b34fb",
    );
    b.end(props);
    b.structure();
    b.string(c"org.bluez.Battery1");
    let props = b.begin(8);
    b.byte(c"Percentage", 80);
    b.end(props);
    b.end(interfaces);
    b.structure();
    b.string(c"/org/bluez/hci1/dev_11_22_33_44_55_66");
    let interfaces = b.begin(8);
    b.structure();
    b.string(c"org.bluez.Device1");
    let props = b.begin(8);
    b.text(c"Address", c"s", c"11:22:33:44:55:66");
    b.end(props);
    b.end(interfaces);
    b.structure();
    b.string(c"/org/bluez");
    let interfaces = b.begin(8);
    b.structure();
    b.string(c"org.bluez.AgentManager1");
    let props = b.begin(8);
    b.end(props);
    b.end(interfaces);
    b.end(objects);
    b
}

#[test]
fn validates_bluez_paths() {
    unsafe {
        for path in [
            c"/org/bluez/hci0",
            c"/org/bluez/hci12/dev_00_AA_01_01_00_01",
        ] {
            assert_ne!(bt_path_valid(path.as_ptr()), 0);
        }
        for path in [
            c"/org/bluez/hci0/dev_00_AA_01_01_00",
            c"/org/bluez/hci0/dev_00_AA_01_01_00_0G",
            c"/org/bluez/hci0/dev_00_AA_01_01_00_01/sep1",
            c"/org/bluez/hcix",
            c"/org/evil/hci0",
        ] {
            assert_eq!(bt_path_valid(path.as_ptr()), 0);
        }
        assert_eq!(bt_path_valid(ptr::null()), 0);
    }
}

#[test]
fn complete_dbus_messages_update_bluetooth_model_and_json() {
    unsafe {
        let model = bt_model();
        assert!(!model.is_null());
        ptr::write_bytes(model, 0, 1);
        let msg = Parsed::new(c"a{oa{sa{sv}}}", &managed_body(), 2);
        assert_eq!(bt_parse_managed(model, &msg.0), 0);
        {
            let m = &*model;
            assert_eq!((m.nadapters, m.ndevices), (1, 2));
            assert_eq!(text(&m.adapters[0].address), c"00:AA:01:00:00:00");
            assert_eq!(text(&m.adapters[0].alias), c"lordos-notes");
            assert_eq!(
                (
                    m.adapters[0].powered,
                    m.adapters[0].discoverable,
                    m.adapters[0].discovering
                ),
                (1, 0, 1)
            );
            let d = &m.devices[0];
            assert_eq!(text(&d.path), c"/org/bluez/hci0/dev_00_AA_01_01_00_01");
            assert_eq!(text(&d.adapter), c"/org/bluez/hci0");
            assert_eq!(text(&d.name), c"Auriculares de prueba");
            assert_eq!(text(&d.icon), c"audio-headset");
            assert_eq!(d.class, 0x240404);
            assert_eq!(
                (
                    d.paired,
                    d.trusted,
                    d.connected,
                    d.has_rssi,
                    d.rssi,
                    d.battery
                ),
                (1, 1, 0, 1, -67, 80)
            );
            assert_eq!(m.devices[1].battery, -1);
            assert_eq!(text(&m.devices[1].adapter), c"/org/bluez/hci1");
        }

        let mut body = Writer::new();
        body.string(c"org.bluez.Device1");
        let props = body.begin(8);
        body.boolean(c"Connected", true);
        body.text(c"Alias", c"s", c"Mis auriculares");
        body.end(props);
        let invalidated = body.begin(4);
        body.string(c"RSSI");
        body.end(invalidated);
        let msg = Parsed::new(c"sa{sv}as", &body, 4);
        let mut reader: Reader = std::mem::zeroed();
        dr_init(&mut reader, &msg.0);
        let iface = dr_str(&mut reader, ptr::null_mut());
        assert_eq!(CStr::from_ptr(iface), c"org.bluez.Device1");
        bt_apply_props(model, msg.0.path, iface, &mut reader);
        assert_eq!(reader.err, 0);
        assert_eq!(
            (
                (*model).devices[0].connected,
                text(&(*model).devices[0].alias)
            ),
            (1, c"Mis auriculares")
        );
        let path = c"/org/bluez/hci0/dev_00_AA_01_01_00_01";
        bt_remove_object(model, path.as_ptr(), c"org.bluez.Battery1".as_ptr());
        assert_eq!((*model).devices[0].battery, -1);
        let json = bt_state_json();
        assert!(!json.is_null());
        let state = CStr::from_ptr(json).to_str().unwrap().to_owned();
        free(json.cast());
        assert!(
            state.contains("\"available\":false")
                && state.contains("\"name\":\"Mis auriculares\"")
                && state.contains("\"connected\":true")
        );
        assert!(state.contains("\"rssi\":-67") && !state.contains("11:22:33:44:55:66"));

        let mut body = Writer::new();
        body.string(c"org.bluez.Device1");
        let props = body.begin(8);
        body.boolean(c"Paired", false);
        body.end(props);
        let invalidated = body.begin(4);
        body.end(invalidated);
        let mut msg = Parsed::new(c"sa{sv}as", &body, 4);
        msg.0.body_len -= 6;
        let mut reader: Reader = std::mem::zeroed();
        dr_init(&mut reader, &msg.0);
        let iface = dr_str(&mut reader, ptr::null_mut());
        bt_apply_props(model, msg.0.path, iface, &mut reader);
        assert_ne!(reader.err, 0);
        bt_remove_object(
            model,
            c"/org/bluez/hci0".as_ptr(),
            c"org.bluez.Adapter1".as_ptr(),
        );
        assert_eq!(((*model).nadapters, (*model).ndevices), (0, 1));
        assert_eq!(text(&(*model).devices[0].address), c"11:22:33:44:55:66");
        bt_remove_object(
            model,
            c"/org/bluez/hci1/dev_11_22_33_44_55_66".as_ptr(),
            c"org.bluez.Device1".as_ptr(),
        );
        assert_eq!((*model).ndevices, 0);
        let mut body = Writer::new();
        body.string(c"x");
        let msg = Parsed::new(c"s", &body, 2);
        assert_ne!(bt_parse_managed(model, &msg.0), 0);
    }
}
