//! Identify an app only from the root-owned session's cgroup subtree.
use crate::fwrules::app_canon;
use std::ffi::{c_char, c_int, c_uint, CStr, CString};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

const BASE: &[u8] = b"/system.slice/lordos.service/lordos-session-";
// Mirrors FW_APP_MAX in server/src/fw/rules.h.
const MAX_SCOPE: usize = 128 + 32;

/// Return the canonical app ID for this user's scope, including nested cgroups.
pub fn from_cgroup(path: &[u8], uid: u32) -> Option<Vec<u8>> {
    let rest = path.strip_prefix(BASE)?;
    let end = rest.iter().position(|&b| b == b'/')?;
    let number = CString::new(&rest[..end]).ok()?;
    let mut parsed_end = std::ptr::null_mut();
    // Match the existing C strtoul contract, including its accepted sign/whitespace.
    let parsed = unsafe { libc::strtoul(number.as_ptr(), &mut parsed_end, 10) };
    if parsed_end == number.as_ptr().cast_mut()
        || unsafe { *parsed_end } != 0
        || parsed != uid as libc::c_ulong
    {
        return None;
    }
    let path = &rest[end + 1..];
    let scope_len = path
        .iter()
        .position(|&b| b == b'/' || b == b'\n')
        .unwrap_or(path.len());
    let scope = &path[..scope_len];
    if scope.len() < 18
        || scope.len() >= MAX_SCOPE
        || !scope.starts_with(b"app-lordos-")
        || !scope.ends_with(b".scope")
    {
        return None;
    }
    app_canon(scope)
}

/// Match fgets' 1023-byte segments and the first unified cgroup line.
fn from_reader(mut reader: impl BufRead, uid: u32) -> Result<Option<Vec<u8>>, std::io::Error> {
    let mut line = Vec::new();
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line)? == 0 {
            return Err(std::io::ErrorKind::NotFound.into());
        }
        for part in line.chunks(1023) {
            if let Some(path) = part.strip_prefix(b"0::") {
                let end = path.iter().position(|&b| b == 0).unwrap_or(path.len());
                return Ok(from_cgroup(&path[..end], uid));
            }
        }
    }
}

fn from_pid(pid: u32, uid: u32) -> Result<Option<Vec<u8>>, std::io::Error> {
    let path = format!("/proc/{pid}/cgroup");
    from_reader(BufReader::new(File::open(Path::new(&path))?), uid)
}

unsafe fn write_result(value: Option<Vec<u8>>, out: *mut c_char, capacity: usize) -> c_int {
    let Some(value) = value else { return -1 };
    if out.is_null() || value.len() >= capacity {
        return -1;
    }
    std::ptr::copy_nonoverlapping(value.as_ptr(), out.cast::<u8>(), value.len());
    out.add(value.len()).write(0);
    0
}

/// # Safety
/// `path` is a C string; `out` is writable for `capacity` bytes.
#[no_mangle]
pub unsafe extern "C" fn appid_of_cgroup(
    path: *const c_char,
    out: *mut c_char,
    capacity: usize,
) -> c_int {
    if path.is_null() {
        return -1;
    }
    write_result(
        from_cgroup(CStr::from_ptr(path).to_bytes(), libc::getuid()),
        out,
        capacity,
    )
}

/// # Safety
/// `out` is writable for `capacity` bytes.
#[no_mangle]
pub unsafe extern "C" fn appid_of_pid(pid: c_uint, out: *mut c_char, capacity: usize) -> c_int {
    match from_pid(pid, libc::getuid()) {
        Ok(id) => {
            if write_result(id, out, capacity) == 0 {
                0
            } else {
                1
            }
        }
        Err(_) => -1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn path(uid: u32, scope: &str) -> String {
        format!("/system.slice/lordos.service/lordos-session-{uid}/{scope}")
    }

    #[test]
    fn scopes_are_anchored_to_the_callers_root_owned_session() {
        let expected = path(1000, "app-lordos-org.example.Editor.scope");
        assert_eq!(
            from_cgroup(expected.as_bytes(), 1000).as_deref(),
            Some(b"desktop:org.example.Editor".as_slice())
        );
        assert_eq!(
            from_cgroup(format!("{expected}/nested/job\n").as_bytes(), 1000).as_deref(),
            Some(b"desktop:org.example.Editor".as_slice())
        );
        assert_eq!(
            from_cgroup(
                path(1000, "app-lordos-lpk-com.example.scope").as_bytes(),
                1000
            )
            .as_deref(),
            Some(b"lpk:com.example".as_slice())
        );
        assert!(from_cgroup(expected.as_bytes(), 1001).is_none());
        for fake in [
            format!("/user.slice/user-1000.slice{expected}"),
            expected.replacen("/system.slice", "/other.slice", 1),
            expected.replacen("lordos.service", "lordos.service.fake", 1),
            path(1000, "app-lordos-.scope"),
            path(1000, "app-lordos-bad:name.scope"),
            path(1000, "app-lordos-foo.scope.evil"),
            path(1000, "something/app-lordos-foo.scope"),
        ] {
            assert!(from_cgroup(fake.as_bytes(), 1000).is_none(), "{fake}");
        }
    }

    #[test]
    fn uid_scope_lengths_and_canonicalization() {
        for uid in ["1000", "+1000", "0001000", " 1000"] {
            let p = format!(
                "{}{}{}",
                String::from_utf8_lossy(BASE),
                uid,
                "/app-lordos-foo.scope"
            );
            assert_eq!(
                from_cgroup(p.as_bytes(), 1000).as_deref(),
                Some(b"desktop:foo".as_slice())
            );
        }
        for uid in ["", "1000x", "-1000", "999999999999999999999999999999"] {
            let p = format!(
                "{}{}{}",
                String::from_utf8_lossy(BASE),
                uid,
                "/app-lordos-foo.scope"
            );
            assert!(from_cgroup(p.as_bytes(), 1000).is_none());
        }
        assert!(from_cgroup(
            path(1000, &format!("app-lordos-{}.scope", "x".repeat(150))).as_bytes(),
            1000
        )
        .is_none());
    }

    #[test]
    fn proc_parser_preserves_status_and_first_unified_line() {
        let p = path(1000, "app-lordos-foo.scope");
        let data = format!("2:cpu:/somewhere\n0::{p}/child\n");
        assert_eq!(
            from_reader(Cursor::new(data), 1000).unwrap().as_deref(),
            Some(b"desktop:foo".as_slice())
        );
        let data = format!("0::/wrong\n0::{p}\n");
        assert!(from_reader(Cursor::new(data), 1000).unwrap().is_none());
        assert!(from_reader(Cursor::new("2:cpu:/x\n"), 1000).is_err());
        let data = format!("{}0::{p}\n", "x".repeat(1023));
        assert_eq!(
            from_reader(Cursor::new(data), 1000).unwrap().as_deref(),
            Some(b"desktop:foo".as_slice())
        );
    }

    #[test]
    fn abi_checks_buffers_and_reads_the_live_proc_entry() {
        let uid = unsafe { libc::getuid() };
        let p = CString::new(path(uid, "app-lordos-foo.scope")).unwrap();
        let mut out = [0x55u8; 64];
        unsafe {
            assert_eq!(appid_of_cgroup(p.as_ptr(), out.as_mut_ptr().cast(), 12), 0);
            assert_eq!(&out[..12], b"desktop:foo\0");
            let old = out;
            assert_eq!(appid_of_cgroup(p.as_ptr(), out.as_mut_ptr().cast(), 11), -1);
            assert_eq!(out, old);
            assert_eq!(
                appid_of_cgroup(std::ptr::null(), out.as_mut_ptr().cast(), 64),
                -1
            );
            let expected = from_pid(std::process::id(), uid);
            let result = appid_of_pid(std::process::id(), out.as_mut_ptr().cast(), 64);
            let expected_status = match expected {
                Ok(Some(id)) if id.len() < out.len() => 0,
                Ok(_) => 1,
                Err(_) => -1,
            };
            assert_eq!(result, expected_status);
            assert_eq!(appid_of_pid(u32::MAX, out.as_mut_ptr().cast(), 64), -1);
        }
    }
}
