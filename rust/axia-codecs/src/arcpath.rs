//! Archive extraction path policy, shared with the document helper.
//! Paths are byte strings: archive names are not required to be UTF-8.
use std::ffi::{c_char, c_int, c_uint, CStr};

const PATH_MAX: usize = 4000;
const DEPTH_MAX: usize = 64;

/// Normalize a relative archive entry. Parent components are always forbidden.
pub fn clean_path(name: &[u8], capacity: usize) -> Option<Vec<u8>> {
    if capacity < 2 || name.is_empty() || name.len() > PATH_MAX || name[0] == b'/' {
        return None;
    }
    let mut output = Vec::new();
    let mut depth = 0;
    for component in name.split(|&b| b == b'/') {
        if component.is_empty() || component == b"." {
            continue;
        }
        if component == b".."
            || component.len() > 255
            || component.iter().any(|&b| b < 0x20 || b == 0x7f)
        {
            return None;
        }
        depth += 1;
        if depth > DEPTH_MAX
            || output.len() + usize::from(!output.is_empty()) + component.len() + 1 > capacity
        {
            return None;
        }
        if !output.is_empty() {
            output.push(b'/');
        }
        output.extend_from_slice(component);
    }
    if output.is_empty() {
        None
    } else {
        Some(output)
    }
}

/// Only leading parent components may ascend, and only within the archive root.
pub fn link_ok(entry: &[u8], target: &[u8]) -> bool {
    if target.is_empty() || target[0] == b'/' || target.len() > PATH_MAX {
        return false;
    }
    let mut depth = entry.iter().filter(|&&b| b == b'/').count();
    let mut down = false;
    for component in target.split(|&b| b == b'/') {
        if component.is_empty() {
            continue;
        }
        if component.iter().any(|&b| b < 0x20) {
            return false;
        }
        if component == b"." {
            continue;
        }
        if component == b".." {
            if down || depth == 0 {
                return false;
            }
            depth -= 1;
        } else {
            down = true;
            depth += 1;
            if depth > DEPTH_MAX * 2 {
                return false;
            }
        }
    }
    true
}

pub fn under(path: &[u8], prefix: &[u8]) -> bool {
    prefix.is_empty()
        || path
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.is_empty() || rest[0] == b'/')
}

/// # Safety
/// The input must be NUL-terminated and `out` must be writable for `capacity` bytes.
#[no_mangle]
pub unsafe extern "C" fn arc_clean_path(
    name: *const c_char,
    out: *mut c_char,
    capacity: usize,
) -> c_int {
    if name.is_null() || out.is_null() {
        return -1;
    }
    let Some(clean) = clean_path(CStr::from_ptr(name).to_bytes(), capacity) else {
        return -1;
    };
    std::ptr::copy_nonoverlapping(clean.as_ptr(), out.cast::<u8>(), clean.len());
    out.add(clean.len()).write(0);
    0
}

/// # Safety
/// Non-null arguments must point to NUL-terminated C strings.
#[no_mangle]
pub unsafe extern "C" fn arc_link_ok(entry: *const c_char, target: *const c_char) -> c_int {
    if entry.is_null() || target.is_null() {
        return 0;
    }
    link_ok(
        CStr::from_ptr(entry).to_bytes(),
        CStr::from_ptr(target).to_bytes(),
    ) as c_int
}

/// # Safety
/// Non-null arguments must point to NUL-terminated C strings.
#[no_mangle]
pub unsafe extern "C" fn arc_under(path: *const c_char, prefix: *const c_char) -> c_int {
    if path.is_null() || prefix.is_null() {
        return 0;
    }
    under(
        CStr::from_ptr(path).to_bytes(),
        CStr::from_ptr(prefix).to_bytes(),
    ) as c_int
}

#[no_mangle]
pub extern "C" fn arc_file_mode(mode: c_uint) -> c_uint {
    (mode & 0o755) | 0o600
}

#[no_mangle]
pub extern "C" fn arc_dir_mode(mode: c_uint) -> c_uint {
    (mode & 0o755) | 0o700
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    #[test]
    fn names_and_component_limits() {
        for (name, want) in [
            ("a.txt", "a.txt"),
            ("dir/sub/a.txt", "dir/sub/a.txt"),
            ("./dir//sub/./a.txt", "dir/sub/a.txt"),
            ("dir/", "dir"),
            ("ñandú/日本語/файл.txt", "ñandú/日本語/файл.txt"),
            ("..foo/bar..", "..foo/bar.."),
            (r"a\..\b", r"a\..\b"),
        ] {
            assert_eq!(
                clean_path(name.as_bytes(), 4001).as_deref(),
                Some(want.as_bytes()),
                "{name}"
            );
        }
        for name in [
            "",
            ".",
            "./",
            "/etc/passwd",
            "//etc/passwd",
            "../x",
            "a/../../x",
            "a/..",
            "a/b/../c",
            "a\nb",
            "a\x7f",
        ] {
            assert!(clean_path(name.as_bytes(), 4001).is_none(), "{name:?}");
        }
        assert!(clean_path(&vec![b'x'; 256], 4001).is_none());
        assert!(clean_path(&vec![b'x'; 255], 256).is_some());
        assert!(clean_path("d/".repeat(64).as_bytes(), 4001).is_some());
        assert!(clean_path("d/".repeat(65).as_bytes(), 4001).is_none());
        let boundary = format!(
            "{}{}",
            format!("{}/", "x".repeat(255)).repeat(15),
            "x".repeat(160)
        );
        assert_eq!(boundary.len(), 4000);
        assert!(clean_path(boundary.as_bytes(), 4001).is_some());
        assert!(clean_path(format!("{boundary}x").as_bytes(), 5000).is_none());
        assert_eq!(clean_path(b"\xff/a", 5), Some(b"\xff/a".to_vec()));
        assert_eq!(clean_path(b"abc", 4), Some(b"abc".to_vec()));
        assert_eq!(clean_path(b"abc", 3), None);
    }

    #[test]
    fn links_only_ascend_before_descending() {
        for (entry, target, expected) in [
            ("a/link", "b", true),
            ("a/link", "../b", true),
            ("a/b/link", "../../c", true),
            ("a/b/link", "../../../c", false),
            ("link", "..", false),
            ("link", "../x", false),
            ("link", "/etc/passwd", false),
            ("link", "", false),
            ("a/link", "./b/./c", true),
            ("a/link", "b/../../x", false),
            ("a/b/link", "../c/../../d", false),
            ("a/link", "x\n", false),
            ("a/link", "x\x7f", true),
        ] {
            assert_eq!(
                link_ok(entry.as_bytes(), target.as_bytes()),
                expected,
                "{entry} -> {target:?}"
            );
        }
        assert!(!link_ok(b"a/link", &vec![b'x'; 4001]));
        assert!(!link_ok(b"a/link", "x/".repeat(129).as_bytes()));
    }

    #[test]
    fn prefix_and_permissions() {
        for (path, prefix, expected) in [
            ("a/b/c", "a/b", true),
            ("a/b", "a/b", true),
            ("a/bc", "a/b", false),
            ("x", "", true),
        ] {
            assert_eq!(under(path.as_bytes(), prefix.as_bytes()), expected);
        }
        assert_eq!(arc_file_mode(0o4777), 0o755);
        assert_eq!(arc_file_mode(0), 0o600);
        assert_eq!(arc_dir_mode(0o2000), 0o700);
        assert_eq!(arc_file_mode(0o666), 0o644);
        for mode in 0..=0o7777 {
            assert_eq!(arc_file_mode(mode) & 0o7022, 0);
            assert_eq!(arc_dir_mode(mode) & 0o7000, 0);
        }
    }

    #[test]
    fn c_abi_preserves_non_utf8_and_enforces_capacity() {
        let name = CString::new(b"./\xff//file".as_slice()).unwrap();
        let mut out = [0x55u8; 16];
        unsafe {
            assert_eq!(arc_clean_path(name.as_ptr(), out.as_mut_ptr().cast(), 7), 0);
            assert_eq!(&out[..7], b"\xff/file\0");
            let previous = out;
            assert_eq!(
                arc_clean_path(name.as_ptr(), out.as_mut_ptr().cast(), 6),
                -1
            );
            assert_eq!(out, previous);
            assert_eq!(
                arc_clean_path(std::ptr::null(), out.as_mut_ptr().cast(), 16),
                -1
            );
            assert_eq!(arc_link_ok(std::ptr::null(), name.as_ptr()), 0);
        }
    }
}
