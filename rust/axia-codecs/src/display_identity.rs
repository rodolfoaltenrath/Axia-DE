//! Stable identities for connected display outputs, preserving the host's EDID and KMS ABI.
use crate::edid::{self, Edid};
use std::{
    ffi::{c_char, c_int, c_void, CStr},
    ptr, slice,
};
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Output {
    pub(crate) id: u32,
    pub(crate) connector_type: u32,
    pub(crate) type_id: u32,
    pub(crate) connected: c_int,
    pub(crate) mm_w: u32,
    pub(crate) mm_h: u32,
    pub(crate) possible_crtcs: u32,
    pub(crate) current_crtc: u32,
    pub(crate) nmodes: c_int,
    pub(crate) modes: *const c_void,
    pub(crate) edid: *const u8,
    pub(crate) edid_len: usize,
}
pub(crate) type ConnectorName = unsafe extern "C" fn(u32) -> *const c_char;
pub(crate) unsafe fn connector(o: &Output, name: ConnectorName) -> Vec<u8> {
    let p = name(o.connector_type);
    let mut v = if p.is_null() {
        b"Unknown".to_vec()
    } else {
        CStr::from_ptr(p).to_bytes().to_vec()
    };
    v.extend_from_slice(format!("-{}", o.type_id).as_bytes());
    v
}
fn truncate(mut text: Vec<u8>, capacity: usize) -> Vec<u8> {
    text.truncate(capacity.saturating_sub(1));
    text
}
unsafe fn identity(
    o: &Output,
    id_cap: usize,
    name_cap: usize,
    connector_name: ConnectorName,
) -> (Vec<u8>, Vec<u8>) {
    let mut e = Edid::zeroed();
    // EDID parsing uses only its 128-byte base block; don't borrow an unchecked tail.
    let valid = !o.edid.is_null()
        && o.edid_len >= 128
        && edid::parse(slice::from_raw_parts(o.edid, 128), &mut e);
    if valid {
        let mut id = edid::identity(&e);
        for b in &mut id {
            if !(b.is_ascii_alphanumeric() || *b == b'-' || *b == b'.') {
                *b = b'_';
            }
        }
        (
            truncate(id, id_cap),
            truncate(edid::display_name(&e), name_cap),
        )
    } else {
        let id = truncate(connector(o, connector_name), id_cap);
        let label = truncate(id.clone(), name_cap);
        (id, label)
    }
}
unsafe fn write_text(out: *mut c_char, cap: usize, text: &[u8]) {
    if out.is_null() || cap == 0 {
        return;
    }
    let n = text.len().min(cap - 1);
    ptr::copy_nonoverlapping(text.as_ptr(), out.cast(), n);
    *out.add(n) = 0;
}
/// `outputs` contains at least index+1 KMS entries; strings have their stated capacities.
#[no_mangle]
pub(crate) unsafe extern "C" fn axia_display_unique_identity(
    outputs: *const Output,
    index: c_int,
    id: *mut c_char,
    id_cap: usize,
    name: *mut c_char,
    name_cap: usize,
    connector_name: Option<ConnectorName>,
) -> c_int {
    if outputs.is_null() || id.is_null() || id_cap == 0 || !(0..8).contains(&index) {
        return -1;
    }
    let Some(connector_name) = connector_name else {
        return -1;
    };
    // Copy the host entries before calling its connector-name callback.
    let entries = slice::from_raw_parts(outputs, index as usize + 1).to_vec();
    let current = &entries[index as usize];
    let (mut result, label) = identity(current, id_cap, name_cap, connector_name);
    for earlier in &entries[..index as usize] {
        if earlier.connected == 0 || earlier.nmodes == 0 {
            continue;
        }
        let (other, _) = identity(earlier, 96, 0, connector_name);
        if other == result {
            let mut suffix = vec![b'@'];
            suffix.extend_from_slice(&connector(current, connector_name));
            let room = id_cap.saturating_sub(1).saturating_sub(result.len());
            result.extend_from_slice(&suffix[..suffix.len().min(room)]);
            break;
        }
    }
    write_text(id, id_cap, &result);
    write_text(name, name_cap, &label);
    0
}
