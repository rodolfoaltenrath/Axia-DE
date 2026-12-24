//! Exercise the production identity ABI with simulated KMS and EDID data.
use std::{
    ffi::{c_char, c_int, c_void, CStr},
    ptr,
};
#[repr(C)]
#[derive(Clone, Copy)]
struct Output {
    id: u32,
    ty: u32,
    type_id: u32,
    connected: c_int,
    mm_w: u32,
    mm_h: u32,
    possible_crtcs: u32,
    current_crtc: u32,
    nmodes: c_int,
    modes: *const c_void,
    edid: *const u8,
    edid_len: usize,
}
#[link(name = "axia_codecs", kind = "static")]
extern "C" {
    fn axia_display_unique_identity(
        outputs: *const Output,
        index: c_int,
        id: *mut c_char,
        id_cap: usize,
        name: *mut c_char,
        name_cap: usize,
        cb: Option<unsafe extern "C" fn(u32) -> *const c_char>,
    ) -> c_int;
}
unsafe extern "C" fn connector(t: u32) -> *const c_char {
    if t == 14 {
        c"eDP".as_ptr()
    } else {
        c"HDMI-A".as_ptr()
    }
}
fn output(t: u32, number: u32, edid: &[u8]) -> Output {
    Output {
        id: number,
        ty: t,
        type_id: number,
        connected: 1,
        mm_w: 0,
        mm_h: 0,
        possible_crtcs: 0,
        current_crtc: 0,
        nmodes: 1,
        modes: ptr::null(),
        edid: if edid.is_empty() {
            ptr::null()
        } else {
            edid.as_ptr()
        },
        edid_len: edid.len(),
    }
}
fn read(outputs: &[Output], i: i32, idcap: usize, namecap: usize) -> (String, String) {
    let mut id = vec![0x55u8; idcap];
    let mut name = vec![0x55u8; namecap];
    unsafe {
        assert_eq!(
            axia_display_unique_identity(
                outputs.as_ptr(),
                i,
                id.as_mut_ptr().cast(),
                id.len(),
                name.as_mut_ptr().cast(),
                name.len(),
                Some(connector)
            ),
            0
        );
    }
    let text = |b: &[u8]| {
        String::from_utf8(b[..b.iter().position(|x| *x == 0).unwrap_or(b.len())].to_vec()).unwrap()
    };
    (text(&id), text(&name))
}
const QEMU:&str="00ffffffffffff0049143412000000002a180104a520147806ee91a3544c99260f5054210800e1c0d1c0d100a940b300950081808140ea2900c051201c304026444045cb10000018000000f7000a004082002820000000000000000000fd00327d1ea0ff010a202020202020000000fc0051454d55204d6f6e69746f720a013a";
#[test]
fn edid_duplicate_and_disconnected_outputs() {
    let edid: Vec<u8> = QEMU
        .as_bytes()
        .chunks_exact(2)
        .map(|b| u8::from_str_radix(std::str::from_utf8(b).unwrap(), 16).unwrap())
        .collect();
    let mut o = [output(11, 1, &edid), output(14, 2, &edid)];
    assert_eq!(
        read(&o, 0, 96, 64),
        ("RHT-1234-QEMU_Monitor".into(), "QEMU Monitor".into())
    );
    assert_eq!(
        read(&o, 1, 96, 64),
        ("RHT-1234-QEMU_Monitor@eDP-2".into(), "QEMU Monitor".into())
    );
    o[0].connected = 0;
    assert_eq!(read(&o, 1, 96, 64).0, "RHT-1234-QEMU_Monitor");
    o[0].connected = 1;
    o[0].nmodes = 0;
    assert_eq!(read(&o, 1, 96, 64).0, "RHT-1234-QEMU_Monitor");
    o[0].nmodes = 1;
    assert_eq!(read(&o, 1, 5, 5), ("RHT-".into(), "QEMU".into()));
    assert_eq!(read(&o, 1, 24, 64).0, "RHT-1234-QEMU_Monitor@e");
}
#[test]
fn connector_fallback_and_limits() {
    let o = [output(11, 7, &[]), output(14, 2, &[1, 2, 3])];
    assert_eq!(read(&o, 0, 96, 64), ("HDMI-A-7".into(), "HDMI-A-7".into()));
    assert_eq!(read(&o, 1, 4, 20), ("eDP".into(), "eDP".into()));
    assert_eq!(read(&o, 0, 1, 8), ("".into(), "".into()));
    unsafe {
        let mut id = [77i8; 10];
        let mut name = [77i8; 10];
        assert_eq!(
            axia_display_unique_identity(
                o.as_ptr(),
                8,
                id.as_mut_ptr(),
                10,
                name.as_mut_ptr(),
                10,
                Some(connector)
            ),
            -1
        );
        assert_eq!(
            axia_display_unique_identity(
                o.as_ptr(),
                0,
                id.as_mut_ptr(),
                0,
                name.as_mut_ptr(),
                10,
                Some(connector)
            ),
            -1
        );
        assert_eq!(
            axia_display_unique_identity(
                o.as_ptr(),
                0,
                id.as_mut_ptr(),
                10,
                name.as_mut_ptr(),
                10,
                None
            ),
            -1
        );
        assert_eq!(id, [77; 10]);
        assert_eq!(name, [77; 10]);
        assert_eq!(
            axia_display_unique_identity(
                o.as_ptr(),
                0,
                id.as_mut_ptr(),
                10,
                ptr::null_mut(),
                0,
                Some(connector)
            ),
            0
        );
        assert_eq!(CStr::from_ptr(id.as_ptr()).to_bytes(), b"HDMI-A-7");
    }
}
