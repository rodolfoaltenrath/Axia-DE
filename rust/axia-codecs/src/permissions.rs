//! Per-app permission decisions and the session's permisos.json file.
use crate::json::{self, Json};
use std::ffi::{c_char, c_int, CStr, CString, OsStr};
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::fd::IntoRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::sync::Mutex;

const NAMES: [&CStr; 11] = [
    c"files",
    c"clipboard",
    c"notifications",
    c"network",
    c"camera",
    c"microphone",
    c"screen",
    c"listen",
    c"usb",
    c"bluetooth",
    c"apps",
];
const SUFFIX: &CStr = c"/.config/axia/permisos.json";
const MAX_ROWS: usize = 512;
const MAX_APP: usize = 47;
const MAX_FILE: u64 = 256 * 1024 - 1;

#[derive(Clone)]
struct Row {
    app: Vec<u8>,
    states: [u8; 11],
    when: [i64; 11],
}

#[derive(Default)]
struct Store {
    rows: Vec<Option<Row>>,
    file: PathBuf,
    loaded: bool,
}

impl Store {
    fn find(&self, app: &[u8]) -> Option<usize> {
        self.rows
            .iter()
            .position(|r| r.as_ref().is_some_and(|r| r.app == app))
    }
    fn find_or_create(&mut self, app: &[u8]) -> Option<usize> {
        if let Some(i) = self.find(app) {
            return Some(i);
        }
        let row = Some(Row {
            app: app[..app.len().min(MAX_APP)].to_vec(),
            states: [0; 11],
            when: [0; 11],
        });
        if let Some(i) = self.rows.iter().position(Option::is_none) {
            self.rows[i] = row;
            Some(i)
        } else if self.rows.len() < MAX_ROWS {
            self.rows.push(row);
            Some(self.rows.len() - 1)
        } else {
            None
        }
    }
    fn init(&mut self, home: &[u8]) {
        let mut bytes = home.to_vec();
        bytes.extend_from_slice(SUFFIX.to_bytes());
        bytes.truncate(libc::PATH_MAX as usize - 1);
        self.file = PathBuf::from(OsStr::from_bytes(&bytes));
        self.loaded = true;
        let Ok(file) = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(&self.file)
        else {
            return;
        };
        let mut buf = Vec::new();
        if file.take(MAX_FILE).read_to_end(&mut buf).is_err() || buf.is_empty() {
            return;
        }
        let Ok(json) = json::parse(&buf) else {
            eprintln!("permisos.json is invalid: ignored");
            return;
        };
        let Some(Json::Obj(apps)) = json.get(b"apps") else {
            return;
        };
        for (app, object) in apps {
            let Json::Obj(perms) = object else { continue };
            let Some(i) = self.find_or_create(app) else {
                continue;
            };
            let row = self.rows[i].as_mut().unwrap();
            for (key, value) in perms {
                let Some(p) = name_index(key) else { continue };
                if !matches!(value, Json::Obj(_)) {
                    continue;
                }
                row.states[p] = match value.get(b"state") {
                    Some(Json::Str(s)) if s == b"allow" => 1,
                    Some(Json::Str(s)) if s == b"deny" => 2,
                    _ => 0,
                };
                row.when[p] = match value.get(b"when") {
                    Some(Json::Num(n)) => *n as i64,
                    _ => 0,
                };
            }
        }
    }
    fn get(&self, app: &[u8], p: usize) -> u8 {
        if !self.loaded {
            return 0;
        }
        self.find(app)
            .and_then(|i| self.rows[i].as_ref())
            .map_or(0, |r| r.states[p])
    }
    fn set(&mut self, app: &[u8], p: usize, state: u8, when: i64) -> bool {
        if !self.loaded {
            return false;
        }
        let Some(i) = self.find_or_create(app) else {
            return false;
        };
        let row = self.rows[i].as_mut().unwrap();
        row.states[p] = state;
        row.when[p] = when;
        self.save()
    }
    fn forget(&mut self, app: &[u8]) {
        if let Some(i) = self.find(app) {
            self.rows[i] = None;
            let _ = self.save();
        }
    }
    fn encoded(&self) -> Vec<u8> {
        let mut out = b"{\n  \"version\": 1,\n  \"apps\": {\n".to_vec();
        let mut first_app = true;
        for row in self
            .rows
            .iter()
            .flatten()
            .filter(|r| r.states.iter().any(|&s| s != 0))
        {
            if !first_app {
                out.extend_from_slice(b",\n");
            }
            first_app = false;
            out.extend_from_slice(b"    ");
            // Match the old json_quote's 200-byte output buffer, including its slack.
            let app = CString::new(row.app.as_slice()).unwrap();
            let mut quoted = [0u8; 200];
            let n =
                unsafe { json::json_quote(quoted.as_mut_ptr().cast(), quoted.len(), app.as_ptr()) };
            out.extend_from_slice(&quoted[..n]);
            out.extend_from_slice(b": {\n");
            let mut first_perm = true;
            for (p, &state) in row.states.iter().enumerate() {
                if state == 0 {
                    continue;
                }
                if !first_perm {
                    out.extend_from_slice(b",\n");
                }
                first_perm = false;
                let name = NAMES[p].to_str().unwrap();
                let state = if state == 1 { "allow" } else { "deny" };
                out.extend_from_slice(
                    format!(
                        "      \"{name}\": {{ \"state\": \"{state}\", \"when\": {} }}",
                        row.when[p]
                    )
                    .as_bytes(),
                );
            }
            out.extend_from_slice(b"\n    }");
        }
        out.extend_from_slice(b"\n  }\n}\n");
        out
    }
    fn save(&self) -> bool {
        let mut tmp = self.file.as_os_str().as_bytes().to_vec();
        tmp.extend_from_slice(b".tmp");
        let tmp = PathBuf::from(OsStr::from_bytes(&tmp));
        let Ok(mut file) = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o666)
            .open(&tmp)
        else {
            return false;
        };
        let wrote = file.write_all(&self.encoded()).is_ok();
        let closed = unsafe { libc::close(file.into_raw_fd()) } == 0;
        if !wrote || !closed || fs::rename(&tmp, &self.file).is_err() {
            let _ = fs::remove_file(&tmp);
            return false;
        }
        true
    }
}

static STORE: Mutex<Store> = Mutex::new(Store {
    rows: Vec::new(),
    file: PathBuf::new(),
    loaded: false,
});
fn name_index(name: &[u8]) -> Option<usize> {
    NAMES.iter().position(|n| n.to_bytes() == name)
}
fn valid_permission(p: c_int) -> Option<usize> {
    usize::try_from(p).ok().filter(|&p| p < NAMES.len())
}
fn lock() -> std::sync::MutexGuard<'static, Store> {
    STORE.lock().unwrap_or_else(|e| e.into_inner())
}

#[repr(C)]
pub struct PermEntry {
    app: [u8; 48],
    perm: c_int,
    state: c_int,
    when: i64,
}

#[no_mangle]
pub extern "C" fn perm_name(p: c_int) -> *const c_char {
    valid_permission(p).map_or(c"?".as_ptr(), |i| NAMES[i].as_ptr())
}
/// # Safety
/// `name` is null or a valid C string.
#[no_mangle]
pub unsafe extern "C" fn perm_from_name(name: *const c_char) -> c_int {
    if name.is_null() {
        return -1;
    }
    name_index(CStr::from_ptr(name).to_bytes()).map_or(-1, |p| p as c_int)
}
/// # Safety
/// `name` is null or a valid C string.
#[no_mangle]
pub unsafe extern "C" fn perm_declarable(name: *const c_char) -> c_int {
    (perm_from_name(name) >= 0) as c_int
}
#[no_mangle]
pub extern "C" fn perm_file_suffix() -> *const c_char {
    SUFFIX.as_ptr()
}
/// # Safety
/// `home` is null or a valid C string.
#[no_mangle]
pub unsafe extern "C" fn perm_init(home: *const c_char) {
    if !home.is_null() {
        lock().init(CStr::from_ptr(home).to_bytes());
    }
}
/// # Safety
/// `app` is null or a valid C string.
#[no_mangle]
pub unsafe extern "C" fn perm_get(app: *const c_char, p: c_int) -> c_int {
    if app.is_null() {
        return 0;
    }
    let Some(p) = valid_permission(p) else {
        return 0;
    };
    lock().get(CStr::from_ptr(app).to_bytes(), p) as c_int
}
/// # Safety
/// `app` is null or a valid C string.
#[no_mangle]
pub unsafe extern "C" fn perm_set(app: *const c_char, p: c_int, state: c_int) -> c_int {
    if app.is_null() {
        return -1;
    }
    let Some(p) = valid_permission(p) else {
        return -1;
    };
    let now = libc::time(std::ptr::null_mut()) as i64;
    if lock().set(CStr::from_ptr(app).to_bytes(), p, state as u8, now) {
        0
    } else {
        -1
    }
}
/// # Safety
/// `app` is null or a valid C string.
#[no_mangle]
pub unsafe extern "C" fn perm_forget(app: *const c_char) {
    if !app.is_null() {
        lock().forget(CStr::from_ptr(app).to_bytes());
    }
}
/// # Safety
/// `out` points to at least `max` writable entries when `max` is positive.
#[no_mangle]
pub unsafe extern "C" fn perm_list(out: *mut PermEntry, max: c_int) -> c_int {
    if out.is_null() || max <= 0 {
        return 0;
    }
    let store = lock();
    let mut n = 0usize;
    for row in store.rows.iter().flatten() {
        for (p, &state) in row.states.iter().enumerate() {
            if state == 0 {
                continue;
            }
            if n >= max as usize {
                return n as c_int;
            }
            let mut entry = PermEntry {
                app: [0; 48],
                perm: p as c_int,
                state: state as c_int,
                when: row.when[p],
            };
            entry.app[..row.app.len()].copy_from_slice(&row.app);
            out.add(n).write(entry);
            n += 1;
        }
    }
    n as c_int
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            let p = std::env::temp_dir().join(format!(
                "axia-permissions-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&p).unwrap();
            fs::create_dir_all(p.join(".config/axia")).unwrap();
            Self(p)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn names_mapping_and_invalid_values() {
        for (i, name) in NAMES.iter().enumerate() {
            unsafe {
                assert_eq!(perm_from_name(name.as_ptr()), i as c_int);
                assert_eq!(CStr::from_ptr(perm_name(i as c_int)), *name);
            }
        }
        unsafe {
            assert_eq!(perm_from_name(c"bogus".as_ptr()), -1);
            assert_eq!(perm_declarable(std::ptr::null()), 0);
            assert_eq!(CStr::from_ptr(perm_name(-1)), c"?");
        }
    }
    #[test]
    fn persists_reload_forget_and_preserves_other_rows() {
        let dir = Scratch::new();
        let mut store = Store::default();
        assert!(!store.set(b"game", 4, 1, 10));
        store.init(dir.0.as_os_str().as_bytes());
        assert!(store.set(b"game", 4, 1, 123));
        assert!(store.set(b"game", 5, 2, 124));
        assert!(store.set(b"other", 1, 1, 125));
        let json = fs::read(&store.file).unwrap();
        assert!(json::parse(&json).is_ok());
        let mut restored = Store::default();
        restored.init(dir.0.as_os_str().as_bytes());
        assert_eq!(restored.get(b"game", 4), 1);
        assert_eq!(restored.get(b"game", 5), 2);
        assert_eq!(restored.rows[0].as_ref().unwrap().when[5], 124);
        assert!(restored.set(b"game", 4, 0, 126));
        restored.forget(b"other");
        let mut again = Store::default();
        again.init(dir.0.as_os_str().as_bytes());
        assert_eq!(again.get(b"game", 4), 0);
        assert_eq!(again.get(b"game", 5), 2);
        assert_eq!(again.get(b"other", 1), 0);
    }
    #[test]
    fn rejects_invalid_json_and_symlinked_input() {
        let dir = Scratch::new();
        let path = dir.0.join(".config/axia/permisos.json");
        fs::write(
            &path,
            b"{\"apps\":{\"game\":{\"camera\":{\"state\":\"allow\"}}},\"apps\":{}} ",
        )
        .unwrap();
        let mut store = Store::default();
        store.init(dir.0.as_os_str().as_bytes());
        assert_eq!(store.get(b"game", 4), 0);
        fs::remove_file(&path).unwrap();
        let target = dir.0.join("target.json");
        fs::write(
            &target,
            b"{\"apps\":{\"game\":{\"camera\":{\"state\":\"allow\"}}}}",
        )
        .unwrap();
        symlink(&target, &path).unwrap();
        let mut store = Store::default();
        store.init(dir.0.as_os_str().as_bytes());
        assert_eq!(store.get(b"game", 4), 0);
    }
    #[test]
    fn bounded_rows_reuse_and_failed_save_keep_memory() {
        let mut store = Store::default();
        store.loaded = true;
        store.file = PathBuf::from("/nonexistent/axia-permissions");
        for i in 0..MAX_ROWS {
            assert!(!store.set(format!("app{i}").as_bytes(), 4, 1, 7));
        }
        assert_eq!(store.get(b"app0", 4), 1);
        assert!(store.find_or_create(b"overflow").is_none());
        store.forget(b"app0");
        assert!(store.find_or_create(b"replacement").is_some());
    }
    #[test]
    fn c_abi_persists_and_lists_real_entries() {
        let dir = Scratch::new();
        let home = CString::new(dir.0.as_os_str().as_bytes()).unwrap();
        unsafe {
            perm_init(home.as_ptr());
            assert_eq!(perm_set(c"abi-app".as_ptr(), 4, 1), 0);
            assert_eq!(perm_set(c"abi-app".as_ptr(), 5, 2), 0);
            let mut entry = PermEntry {
                app: [0; 48],
                perm: 0,
                state: 0,
                when: 0,
            };
            assert_eq!(perm_list(&mut entry, 1), 1);
            assert_eq!(
                CStr::from_ptr(entry.app.as_ptr().cast()).to_bytes(),
                b"abi-app"
            );
            assert_eq!((entry.perm, entry.state), (4, 1));
            assert!(entry.when > 0);
            perm_forget(c"abi-app".as_ptr());
            assert_eq!(perm_get(c"abi-app".as_ptr(), 4), 0);
            assert_eq!(perm_list(&mut entry, 1), 0);
        }
    }
}
