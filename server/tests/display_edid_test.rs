//! EDID and DRM mode tests against the same Rust ABI used by the compositor.
use std::ffi::{c_char, c_int, CStr};
use std::ptr;

#[repr(C)]
#[derive(Default)]
struct Edid {
    vendor: [u8; 4],
    product: u16,
    serial: u32,
    name: [u8; 14],
    serial_text: [u8; 14],
    year: i32,
    week: i32,
    width_cm: i32,
    height_cm: i32,
    pref_w: i32,
    pref_h: i32,
    version: i32,
    revision: i32,
    digital: i32,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Mode {
    clock: u32,
    hdisplay: u16,
    hsync_start: u16,
    hsync_end: u16,
    htotal: u16,
    hskew: u16,
    vdisplay: u16,
    vsync_start: u16,
    vsync_end: u16,
    vtotal: u16,
    vscan: u16,
    vrefresh: u32,
    flags: u32,
    ty: u32,
    name: [u8; 32],
}
#[link(name = "axia_codecs", kind = "static")]
extern "C" {
    fn edid_parse(data: *const u8, len: usize, edid: *mut Edid) -> c_int;
    fn edid_identity(edid: *const Edid, out: *mut c_char, len: usize);
    fn edid_display_name(edid: *const Edid, out: *mut c_char, len: usize);
    fn edid_diagonal_tenths(edid: *const Edid) -> c_int;
    fn mode_refresh_mhz(mode: *const Mode) -> c_int;
    fn mode_preferred(modes: *const Mode, n: c_int) -> c_int;
    fn mode_pick(modes: *const Mode, n: c_int, w: c_int, h: c_int, rate: c_int) -> c_int;
    fn mode_resolutions(modes: *const Mode, n: c_int, out: *mut c_int, max: c_int) -> c_int;
    fn mode_rates(
        modes: *const Mode,
        n: c_int,
        w: c_int,
        h: c_int,
        out: *mut c_int,
        max: c_int,
    ) -> c_int;
}
const QEMU: &str = "00ffffffffffff0049143412000000002a180104a520147806ee91a3544c99260f5054210800e1c0d1c0d100a940b300950081808140ea2900c051201c304026444045cb10000018000000f7000a004082002820000000000000000000fd00327d1ea0ff010a202020202020000000fc0051454d55204d6f6e69746f720a013a";
fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes.split(|b| *b == 0).next().unwrap()).unwrap()
}
fn call_string(f: unsafe extern "C" fn(*const Edid, *mut c_char, usize), e: &Edid) -> String {
    let mut buf = [0; 64];
    unsafe {
        f(e, buf.as_mut_ptr(), buf.len());
        CStr::from_ptr(buf.as_ptr()).to_str().unwrap().to_owned()
    }
}
fn descriptor(d: &mut [u8], slot: usize, tag: u8, value: &str) {
    let x = &mut d[54 + slot * 18..54 + (slot + 1) * 18];
    x.fill(0);
    x[3] = tag;
    for i in 0..13 {
        x[5 + i] = if i < value.len() {
            value.as_bytes()[i]
        } else if i == value.len() {
            b'\n'
        } else {
            b' '
        };
    }
}
fn checksum(d: &mut [u8]) {
    d[127] = 0u8.wrapping_sub(d[..127].iter().fold(0u8, |a, b| a.wrapping_add(*b)));
}
#[test]
fn edid_base_block_identity_and_invalid_inputs() {
    assert_eq!(std::mem::size_of::<Edid>(), 76);
    let mut d: Vec<u8> = QEMU
        .as_bytes()
        .chunks_exact(2)
        .map(|x| u8::from_str_radix(std::str::from_utf8(x).unwrap(), 16).unwrap())
        .collect();
    assert_eq!(d.len(), 128);
    let mut e = Edid::default();
    unsafe {
        assert_eq!(edid_parse(d.as_ptr(), d.len(), &mut e), 0);
        assert_eq!(
            (text(&e.vendor), e.product, text(&e.name)),
            ("RHT", 0x1234, "QEMU Monitor")
        );
        assert_eq!(
            (e.pref_w, e.pref_h, e.width_cm, e.height_cm),
            (1280, 800, 32, 20)
        );
        assert_eq!((e.year, e.version, e.revision), (2014, 1, 4));
        assert_eq!(call_string(edid_identity, &e), "RHT-1234-QEMU_Monitor");
        assert_eq!(call_string(edid_display_name, &e), "QEMU Monitor");
        assert_eq!(edid_diagonal_tenths(&e), 149);
        let mut m = d.clone();
        m[8..16].copy_from_slice(&[0x10, 0xac, 0xc4, 0xa0, 0x78, 0x56, 0x34, 0x12]);
        descriptor(&mut m, 2, 0xff, "7HQ2C93");
        descriptor(&mut m, 3, 0xfc, "DELL U2720Q");
        checksum(&mut m);
        assert_eq!(edid_parse(m.as_ptr(), m.len(), &mut e), 0);
        assert_eq!(
            (text(&e.vendor), e.product, e.serial),
            ("DEL", 0xa0c4, 0x12345678)
        );
        assert_eq!(call_string(edid_identity, &e), "DEL-a0c4-7HQ2C93");
        descriptor(&mut m, 2, 0x10, "");
        checksum(&mut m);
        assert_eq!(edid_parse(m.as_ptr(), m.len(), &mut e), 0);
        assert_eq!(call_string(edid_identity, &e), "DEL-a0c4-12345678");
        m[60] ^= 1;
        assert_ne!(edid_parse(m.as_ptr(), m.len(), &mut e), 0);
        assert_ne!(edid_parse(d.as_ptr(), 100, &mut e), 0);
        d[0] = 1;
        assert_ne!(edid_parse(d.as_ptr(), d.len(), &mut e), 0);
        assert_ne!(edid_parse(ptr::null(), 0, &mut e), 0);
    }
}
fn mode(w: u16, h: u16, clock: u32, ht: u16, vt: u16, preferred: bool, flags: u32) -> Mode {
    Mode {
        hdisplay: w,
        vdisplay: h,
        clock,
        htotal: ht,
        vtotal: vt,
        ty: if preferred { 1 << 3 } else { 0 },
        flags,
        ..Mode::default()
    }
}
#[test]
fn mode_selection_refresh_rates_and_resolutions() {
    assert_eq!(std::mem::size_of::<Mode>(), 68);
    let mut modes = [
        mode(1920, 1080, 148500, 2200, 1125, true, 0),
        mode(1920, 1080, 148352, 2200, 1125, false, 0),
        mode(1920, 1080, 74250, 2200, 1125, false, 0),
        mode(1920, 1080, 74250, 2200, 1125, false, 1 << 4),
        mode(2560, 1440, 241500, 2720, 1481, false, 0),
        mode(1280, 720, 74250, 1650, 750, false, 0),
        mode(1280, 720, 74250, 1980, 750, false, 0),
        mode(1920, 1080, 297000, 2200, 1125, false, 0),
    ];
    let n = modes.len() as i32;
    unsafe {
        for (i, rate) in [(0, 60000), (1, 59940), (3, 60000), (4, 59951)] {
            assert_eq!(mode_refresh_mhz(&modes[i]), rate);
        }
        assert_eq!(mode_refresh_mhz(&Mode::default()), 0);
        assert_eq!(mode_preferred(modes.as_ptr(), n), 0);
        for (w, h, r, expected) in [
            (0, 0, 0, 0),
            (1920, 1080, 59940, 1),
            (1920, 1080, 60000, 0),
            (1920, 1080, 0, 7),
            (1920, 1080, 75000, 0),
            (1280, 720, 50000, 6),
            (800, 600, 0, -1),
        ] {
            assert_eq!(mode_pick(modes.as_ptr(), n, w, h, r), expected);
        }
        let mut res = [0; 8];
        assert_eq!(mode_resolutions(modes.as_ptr(), n, res.as_mut_ptr(), 8), 3);
        assert_eq!(
            [
                modes[res[0] as usize].hdisplay,
                modes[res[1] as usize].hdisplay,
                modes[res[2] as usize].hdisplay
            ],
            [2560, 1920, 1280]
        );
        assert_eq!(res[1], 7);
        let mut rates = [0; 8];
        assert_eq!(
            mode_rates(modes.as_ptr(), n, 1920, 1080, rates.as_mut_ptr(), 8),
            4
        );
        assert_eq!(&rates[..4], &[120000, 60000, 59940, 30000]);
        assert_eq!(mode_preferred(modes.as_ptr(), 0), -1);
        modes[0].ty = 0;
        assert_eq!(mode_preferred(modes.as_ptr(), n), 4);
    }
}
