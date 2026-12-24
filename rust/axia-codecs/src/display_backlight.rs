//! Read and serialize the display backlight list without changing hardware.
use crate::json::json_quote;
use std::{
    ffi::{c_char, CStr, OsStr},
    fs::{self, File},
    io::Read,
    os::unix::ffi::OsStrExt,
    path::Path,
    ptr,
};

// Match the old single read of at most 31 bytes and its C-string/newline handling.
fn read_field(path: &Path) -> Vec<u8> {
    let mut data = [0u8; 31];
    let count = File::open(path)
        .and_then(|mut f| f.read(&mut data))
        .unwrap_or(0);
    let end = data[..count]
        .iter()
        .position(|&x| x == b'\n' || x == 0)
        .unwrap_or(count);
    data[..end].to_vec()
}
pub(crate) fn quote(out: &mut Vec<u8>, bytes: &[u8]) {
    let mut input = bytes.to_vec();
    input.push(0);
    let mut quoted = vec![0; bytes.len() * 6 + 12];
    let n = unsafe {
        json_quote(
            quoted.as_mut_ptr().cast(),
            quoted.len(),
            input.as_ptr().cast(),
        )
    };
    out.extend_from_slice(&quoted[..n]);
}
fn number(data: &[u8]) -> libc::c_long {
    let mut value = data.to_vec();
    value.push(0);
    unsafe { libc::strtol(value.as_ptr().cast(), ptr::null_mut(), 10) }
}
pub(crate) fn build(root: &Path) -> Vec<u8> {
    let mut result = Vec::from(&b"["[..]);
    let mut first = true;
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let bytes = name.as_bytes();
            if bytes.first() == Some(&b'.') || bytes.len() > 64 {
                continue;
            }
            let path = entry.path();
            let value = number(&read_field(&path.join("brightness")));
            let max = number(&read_field(&path.join("max_brightness")));
            let kind = read_field(&path.join("type"));
            if !first {
                result.push(b',');
            }
            first = false;
            result.extend_from_slice(b"{\"name\":");
            quote(&mut result, bytes);
            result.extend_from_slice(
                format!(",\"value\":{value},\"max\":{max},\"type\":").as_bytes(),
            );
            quote(&mut result, &kind);
            result.push(b'}');
        }
    }
    result.push(b']');
    result
}
/// Return a malloc-owned JSON array. A missing or unreadable root produces `[]`.
#[no_mangle]
unsafe extern "C" fn axia_display_backlights_json(root: *const c_char) -> *mut c_char {
    if root.is_null() {
        return ptr::null_mut();
    }
    let path = Path::new(OsStr::from_bytes(CStr::from_ptr(root).to_bytes()));
    let bytes = build(path);
    let Some(cap) = bytes.len().checked_add(1) else {
        return ptr::null_mut();
    };
    let out = libc::malloc(cap).cast::<u8>();
    if out.is_null() {
        return ptr::null_mut();
    }
    ptr::copy_nonoverlapping(bytes.as_ptr(), out, bytes.len());
    *out.add(bytes.len()) = 0;
    out.cast()
}
