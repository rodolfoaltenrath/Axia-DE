//! Build the display plan from the KMS snapshot and the saved configuration.
use crate::{
    display_config::{self, Conf, OutputIdentity},
    display_identity::{self, ConnectorName, Output},
    edid::{self, ModeInfo},
    outputs::{self, LayoutOutput, ORect, OutView},
};
use std::{
    ffi::{c_char, c_int},
    mem, ptr, slice,
};
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct DisplayOut {
    pub(crate) conn: u32,
    pub(crate) id: [c_char; 96],
    pub(crate) name: [c_char; 64],
    pub(crate) connector: [c_char; 32],
    pub(crate) mode: ModeInfo,
    pub(crate) rotation: c_int,
    pub(crate) scale: c_int,
    pub(crate) recommended: c_int,
    pub(crate) mm_w: c_int,
    pub(crate) mm_h: c_int,
    pub(crate) view: OutView,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct DisplayPlan {
    pub(crate) n: c_int,
    pub(crate) main: c_int,
    pub(crate) mirror: c_int,
    pub(crate) bw: c_int,
    pub(crate) bh: c_int,
    pub(crate) out: [DisplayOut; 4],
}
fn write_text<const N: usize>(dst: &mut [c_char; N], src: &[u8]) {
    for (d, s) in dst.iter_mut().take(N - 1).zip(src) {
        *d = *s as c_char;
    }
}
pub(crate) unsafe fn mode_slice(o: &Output) -> Option<&[ModeInfo]> {
    if o.nmodes <= 0 || o.modes.is_null() {
        return None;
    }
    let count = o.nmodes as usize;
    if count > isize::MAX as usize / mem::size_of::<ModeInfo>() {
        return None;
    }
    Some(slice::from_raw_parts(o.modes.cast(), count))
}
#[no_mangle]
pub(crate) unsafe extern "C" fn axia_display_plan(
    conf: *const Conf,
    outputs: *const Output,
    n: c_int,
    plan: *mut DisplayPlan,
    connector_name: Option<ConnectorName>,
) -> c_int {
    if plan.is_null() {
        return 0;
    }
    ptr::write_bytes(plan, 0, 1);
    if conf.is_null() || (n > 0 && outputs.is_null()) {
        return 0;
    }
    let Some(connector_name) = connector_name else {
        return 0;
    };
    let count = n.clamp(0, 8) as usize;
    // Copy host data before calling its connector-name callback. Pointed-to EDID and mode
    // buffers remain owned and stable for this synchronous operation.
    let entries = if count == 0 {
        Vec::new()
    } else {
        slice::from_raw_parts(outputs, count).to_vec()
    };
    let mut conf = *conf;
    let mut ids = [[0 as c_char; 96]; 8];
    let mut names = [[0 as c_char; 64]; 8];
    let mut available: [OutputIdentity; 8] = mem::zeroed();
    for (i, o) in entries.iter().enumerate() {
        if o.connected == 0 || o.nmodes == 0 {
            continue;
        }
        if mode_slice(o).is_none() {
            return 0;
        }
        if display_identity::axia_display_unique_identity(
            entries.as_ptr(),
            i as c_int,
            ids[i].as_mut_ptr(),
            96,
            names[i].as_mut_ptr(),
            64,
            Some(connector_name),
        ) != 0
        {
            return 0;
        }
        available[i].id = ids[i];
        available[i].available = 1;
    }
    let mut indices = [0; 4];
    let selected = display_config::axia_display_config_select_outputs(
        &conf,
        available.as_ptr(),
        count as c_int,
        indices.as_mut_ptr(),
    );
    if selected <= 0 {
        return 0;
    }
    let mut result: DisplayPlan = mem::zeroed();
    let mut layout = [LayoutOutput::default(); 4];
    for j in 0..selected as usize {
        let i = indices[j] as usize;
        let source = &entries[i];
        let dest = &mut result.out[j];
        let id = std::ffi::CStr::from_ptr(ids[i].as_ptr()).to_bytes();
        let config = display_config::entry(&mut conf, id, false, false).copied();
        dest.conn = source.id;
        dest.id = ids[i];
        dest.name = names[i];
        write_text(
            &mut dest.connector,
            &display_identity::connector(source, connector_name),
        );
        let modes = mode_slice(source).unwrap();
        let mut mi = config
            .filter(|f| f.w != 0)
            .map_or(-1, |f| edid::pick(modes, f.w, f.h, f.refresh));
        if mi < 0 {
            mi = edid::preferred(modes);
        }
        if mi < 0 {
            mi = 0;
        }
        dest.mode = modes[mi as usize];
        dest.rotation = config.map_or(0, |f| f.rot & 3);
        let rotated = dest.rotation & 1 != 0;
        let (pw, ph) = if rotated {
            (dest.mode.vdisplay as i32, dest.mode.hdisplay as i32)
        } else {
            (dest.mode.hdisplay as i32, dest.mode.vdisplay as i32)
        };
        dest.mm_w = if rotated {
            source.mm_h as i32
        } else {
            source.mm_w as i32
        };
        dest.mm_h = if rotated {
            source.mm_w as i32
        } else {
            source.mm_h as i32
        };
        dest.recommended = outputs::out_scale_recommended(pw, ph, dest.mm_w, dest.mm_h);
        dest.scale = config
            .filter(|f| outputs::out_scale_valid(f.scale) != 0)
            .map_or(dest.recommended, |f| f.scale);
        dest.view = outputs::out_view(0, 0, pw, ph, dest.scale);
        layout[j] = LayoutOutput {
            view: dest.view,
            rect: ORect {
                x: config.filter(|f| f.placed != 0).map_or(0, |f| f.x),
                y: config.filter(|f| f.placed != 0).map_or(0, |f| f.y),
                w: dest.view.w,
                h: dest.view.h,
            },
            placed: i32::from(j == 0 || config.is_some_and(|f| f.placed != 0)),
        };
    }
    result.n = selected;
    result.main = 0;
    result.mirror = i32::from(conf.mirror != 0 && selected > 1);
    if outputs::axia_display_plan_layout(
        layout.as_mut_ptr(),
        selected,
        result.mirror,
        &mut result.bw,
        &mut result.bh,
    ) != 0
    {
        return 0;
    }
    for (dest, item) in result.out.iter_mut().zip(layout).take(selected as usize) {
        dest.view = item.view;
    }
    ptr::write(plan, result);
    selected
}

/// Select the first output of the computed plan for the KMS picker.
#[no_mangle]
pub(crate) unsafe extern "C" fn axia_display_pick(
    conf: *const Conf,
    outputs: *const Output,
    n: c_int,
    index: *mut c_int,
    mode: *mut ModeInfo,
    connector_name: Option<ConnectorName>,
) -> c_int {
    if index.is_null() || mode.is_null() {
        return -1;
    }
    let mut plan: DisplayPlan = mem::zeroed();
    if axia_display_plan(conf, outputs, n, &mut plan, connector_name) <= 0 {
        return -1;
    }
    let count = n.clamp(0, 8) as usize;
    let entries = slice::from_raw_parts(outputs, count);
    let Some(i) = entries.iter().position(|o| o.id == plan.out[0].conn) else {
        return -1;
    };
    *index = i as c_int;
    *mode = plan.out[0].mode;
    0
}
