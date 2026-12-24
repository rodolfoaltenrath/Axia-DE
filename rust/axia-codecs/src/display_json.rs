//! Display list serialization; input is a short-lived snapshot from the KMS host.
use crate::{
    display_backlight,
    display_config::{self, Conf},
    display_identity::{self, ConnectorName, Output as KmsOutput},
    display_plan::DisplayPlan,
    edid::{self, ModeInfo},
    outputs,
};
use std::{
    ffi::{c_char, c_int, CStr, OsStr},
    io::Write,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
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
/// Collect a consistent Rust snapshot while the host retains the KMS buffers.
#[no_mangle]
unsafe extern "C" fn axia_display_outputs_json(
    plan: *const DisplayPlan,
    saved: *const Conf,
    on_monitor: c_int,
    capture_all: c_int,
    temperature: c_int,
    gamma_size: c_int,
    soft_tint: c_int,
    outputs: *const KmsOutput,
    n: c_int,
    root: *const c_char,
    connector_name: Option<ConnectorName>,
) -> *mut c_char {
    if plan.is_null()
        || saved.is_null()
        || root.is_null()
        || !(0..=8).contains(&n)
        || (n > 0 && outputs.is_null())
    {
        return ptr::null_mut();
    }
    let Some(connector_name) = connector_name else {
        return ptr::null_mut();
    };
    let plan = *plan;
    if !(0..=4).contains(&plan.n) || (plan.n > 0 && !(0..plan.n).contains(&plan.main)) {
        return ptr::null_mut();
    }
    let mut saved = *saved;
    let entries = if n == 0 {
        Vec::new()
    } else {
        slice::from_raw_parts(outputs, n as usize).to_vec()
    };
    let root = PathBuf::from(OsStr::from_bytes(CStr::from_ptr(root).to_bytes()));
    let main = if plan.n > 0 {
        Some(&plan.out[plan.main as usize])
    } else {
        None
    };
    let state = State {
        on_monitor,
        scale: main.map_or(100, |o| o.scale),
        rotation: main.map_or(0, |o| o.rotation),
        mirror: plan.mirror,
        capture_all,
        width: plan.bw,
        height: plan.bh,
        temperature,
        gamma_size,
        soft_tint,
        max_outputs: 4,
    };
    let mut snapshots: Vec<Output> = Vec::new();
    for (i, source) in entries.iter().enumerate() {
        if source.connected == 0 {
            continue;
        }
        let mut out: Output = std::mem::zeroed();
        if display_identity::axia_display_unique_identity(
            entries.as_ptr(),
            i as c_int,
            out.identity.as_mut_ptr().cast(),
            out.identity.len(),
            out.name.as_mut_ptr().cast(),
            out.name.len(),
            Some(connector_name),
        ) != 0
        {
            return ptr::null_mut();
        }
        let connector = display_identity::connector(source, connector_name);
        let len = connector.len().min(out.connector.len() - 1);
        out.connector[..len].copy_from_slice(&connector[..len]);
        out.id = source.id;
        out.mm_w = source.mm_w;
        out.mm_h = source.mm_h;
        out.builtin = c_int::from(matches!(source.connector_type, 7 | 14 | 16));
        out.connected = source.connected;
        let index = plan.out[..plan.n as usize]
            .iter()
            .position(|o| o.conn == source.id);
        out.current = c_int::from(index.map_or(-1, |i| i as c_int) == plan.main);
        out.active = c_int::from(index.is_some());
        let mut edid = edid::Edid::zeroed();
        if !source.edid.is_null()
            && source.edid_len >= 128
            && edid::parse(slice::from_raw_parts(source.edid, 128), &mut edid)
        {
            out.diagonal = edid::diagonal_tenths(&edid);
            out.vendor = edid.vendor;
        }
        out.modes = source.modes.cast();
        out.nmodes = source.nmodes;
        let (pref_w, pref_h) = {
            let Some(modes) = modes(&out) else {
                return ptr::null_mut();
            };
            let preferred = edid::preferred(modes);
            if preferred >= 0 {
                (
                    modes[preferred as usize].hdisplay as c_int,
                    modes[preferred as usize].vdisplay as c_int,
                )
            } else {
                (0, 0)
            }
        };
        out.pref_w = pref_w;
        out.pref_h = pref_h;
        if let Some(i) = index {
            let d = &plan.out[i];
            out.mode_w = d.mode.hdisplay as c_int;
            out.mode_h = d.mode.vdisplay as c_int;
            out.mode_rate = edid::refresh_mhz(&d.mode);
            out.rotation = d.rotation;
            out.scale = d.scale;
            out.recommended = d.recommended;
            out.x = d.view.x;
            out.y = d.view.y;
            out.w = d.view.w;
            out.h = d.view.h;
            out.pw = d.view.pw;
            out.ph = d.view.ph;
        } else {
            out.recommended = outputs::out_scale_recommended(
                out.pref_w,
                out.pref_h,
                source.mm_w as c_int,
                source.mm_h as c_int,
            );
        }
        let id = CStr::from_ptr(out.identity.as_ptr().cast()).to_bytes();
        if let Some(cfg) = display_config::entry(&mut saved, id, false, false) {
            out.has_saved = 1;
            out.saved_w = cfg.w;
            out.saved_h = cfg.h;
            out.saved_refresh = cfg.refresh;
            out.saved_rotation = cfg.rot;
            out.saved_scale = cfg.scale;
        }
        snapshots.push(out);
    }
    let Some(bytes) = serialize(&state, &snapshots, &root) else {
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
