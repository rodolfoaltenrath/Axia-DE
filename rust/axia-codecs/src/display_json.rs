//! Display list serialization; input is a short-lived snapshot from the KMS host.
use crate::{
    display_backlight,
    edid::{self, ModeInfo},
};
use std::{
    ffi::{c_char, c_int, CStr, OsStr},
    io::Write,
    os::unix::ffi::OsStrExt,
    path::Path,
    ptr, slice,
};
#[repr(C)]
struct Output {
    id: u32,
    mm_w: u32,
    mm_h: u32,
    connector: [u8; 48],
    identity: [u8; 96],
    name: [u8; 64],
    vendor: [u8; 4],
    builtin: c_int,
    connected: c_int,
    current: c_int,
    active: c_int,
    diagonal: c_int,
    pref_w: c_int,
    pref_h: c_int,
    mode_w: c_int,
    mode_h: c_int,
    mode_rate: c_int,
    rotation: c_int,
    scale: c_int,
    recommended: c_int,
    x: c_int,
    y: c_int,
    w: c_int,
    h: c_int,
    pw: c_int,
    ph: c_int,
    has_saved: c_int,
    saved_w: c_int,
    saved_h: c_int,
    saved_refresh: c_int,
    saved_rotation: c_int,
    saved_scale: c_int,
    modes: *const ModeInfo,
    nmodes: c_int,
}
#[repr(C)]
struct State {
    on_monitor: c_int,
    scale: c_int,
    rotation: c_int,
    mirror: c_int,
    capture_all: c_int,
    width: c_int,
    height: c_int,
    temperature: c_int,
    gamma_size: c_int,
    soft_tint: c_int,
    max_outputs: c_int,
}
fn trim(b: &[u8]) -> &[u8] {
    &b[..b.iter().position(|&x| x == 0).unwrap_or(b.len())]
}
fn string(out: &mut Vec<u8>, b: &[u8]) {
    display_backlight::quote(out, trim(b));
}
fn flag(x: c_int) -> &'static str {
    if x != 0 {
        "true"
    } else {
        "false"
    }
}
unsafe fn modes(o: &Output) -> Option<&[ModeInfo]> {
    if o.nmodes < 0 || (o.nmodes > 0 && o.modes.is_null()) {
        return None;
    }
    if o.nmodes == 0 {
        return Some(&[]);
    }
    let n = o.nmodes as usize;
    if n > isize::MAX as usize / std::mem::size_of::<ModeInfo>() {
        return None;
    }
    Some(slice::from_raw_parts(o.modes, n))
}
unsafe fn serialize(s: &State, outputs: &[Output], root: &Path) -> Option<Vec<u8>> {
    let mut b = Vec::new();
    write!(b,"{{\"onMonitor\":{},\"scale\":{},\"rotation\":{},\"mirror\":{},\"captureAll\":{},\"width\":{},\"height\":{},\"temperature\":{},\"gammaSize\":{},\"softTint\":{},\"maxOutputs\":{},\"outputs\":[",flag(s.on_monitor),s.scale,s.rotation,flag(s.mirror),flag(s.capture_all),s.width,s.height,s.temperature,s.gamma_size,flag(s.soft_tint),s.max_outputs).ok()?;
    for (i, o) in outputs.iter().enumerate() {
        let modes = modes(o)?;
        if i > 0 {
            b.push(b',');
        }
        write!(b, "{{\"id\":{},\"connector\":", o.id).ok()?;
        string(&mut b, &o.connector);
        b.extend_from_slice(b",\"identity\":");
        string(&mut b, &o.identity);
        b.extend_from_slice(b",\"name\":");
        string(&mut b, &o.name);
        write!(b,",\"builtin\":{},\"connected\":{},\"current\":{},\"main\":{},\"active\":{},\"mmWidth\":{},\"mmHeight\":{},\"diagonal\":{},\"vendor\":",flag(o.builtin),flag(o.connected),flag(o.current),flag(o.current),flag(o.active),o.mm_w,o.mm_h,o.diagonal).ok()?;
        string(&mut b, &o.vendor);
        write!(
            b,
            ",\"preferred\":{{\"w\":{},\"h\":{}}}",
            o.pref_w, o.pref_h
        )
        .ok()?;
        if o.active != 0 {
            write!(b,",\"mode\":{{\"w\":{},\"h\":{},\"refresh\":{}}},\"rotation\":{},\"scale\":{},\"recommended\":{},\"x\":{},\"y\":{},\"w\":{},\"h\":{},\"pw\":{},\"ph\":{}",o.mode_w,o.mode_h,o.mode_rate,o.rotation,o.scale,o.recommended,o.x,o.y,o.w,o.h,o.pw,o.ph).ok()?;
        } else {
            write!(b, ",\"recommended\":{}", o.recommended).ok()?;
        }
        if o.has_saved != 0 {
            write!(
                b,
                ",\"saved\":{{\"w\":{},\"h\":{},\"refresh\":{},\"rotation\":{},\"scale\":{}}}",
                o.saved_w, o.saved_h, o.saved_refresh, o.saved_rotation, o.saved_scale
            )
            .ok()?;
        }
        b.extend_from_slice(b",\"resolutions\":[");
        for (j, index) in edid::resolutions(modes, 64).into_iter().enumerate() {
            let w = modes[index].hdisplay as c_int;
            let h = modes[index].vdisplay as c_int;
            if j > 0 {
                b.push(b',');
            }
            write!(b, "{{\"w\":{},\"h\":{},\"rates\":[", w, h).ok()?;
            for (k, r) in edid::rates(modes, w, h, 16).iter().enumerate() {
                if k > 0 {
                    b.push(b',');
                }
                write!(b, "{r}").ok()?;
            }
            b.extend_from_slice(b"]}");
        }
        b.extend_from_slice(b"]}");
    }
    b.extend_from_slice(b"],\"backlight\":");
    b.extend_from_slice(&display_backlight::build(root));
    b.push(b'}');
    Some(b)
}
#[no_mangle]
unsafe extern "C" fn axia_display_list_json(
    s: *const State,
    outputs: *const Output,
    n: c_int,
    root: *const c_char,
) -> *mut c_char {
    if s.is_null() || root.is_null() || !(0..=8).contains(&n) || (n > 0 && outputs.is_null()) {
        return ptr::null_mut();
    }
    let outputs = if n == 0 {
        &[]
    } else {
        slice::from_raw_parts(outputs, n as usize)
    };
    let root = Path::new(OsStr::from_bytes(CStr::from_ptr(root).to_bytes()));
    let Some(bytes) = serialize(&*s, outputs, root) else {
        return ptr::null_mut();
    };
    let Some(len) = bytes.len().checked_add(1) else {
        return ptr::null_mut();
    };
    let out = libc::malloc(len).cast::<u8>();
    if out.is_null() {
        return ptr::null_mut();
    }
    ptr::copy_nonoverlapping(bytes.as_ptr(), out, bytes.len());
    *out.add(bytes.len()) = 0;
    out.cast()
}
