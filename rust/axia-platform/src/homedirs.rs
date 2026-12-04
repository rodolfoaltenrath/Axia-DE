//! Common user directories and xdg-user-dirs, created relative to an open home.
use std::{ffi::{c_char, c_int, CStr}, os::fd::{AsRawFd, FromRawFd, OwnedFd}, ptr};

const NAMES: [[&CStr; 6]; 3] = [
    [c"Escritorio", c"Documentos", c"Descargas", c"Música", c"Imágenes", c"Videos"],
    [c"Desktop", c"Documents", c"Downloads", c"Music", c"Pictures", c"Videos"],
    [c"Área de trabalho", c"Documentos", c"Downloads", c"Música", c"Imagens", c"Vídeos"],
];
const KEYS: [&str; 6] = ["DESKTOP", "DOCUMENTS", "DOWNLOAD", "MUSIC", "PICTURES", "VIDEOS"];
fn language(locale: &[u8]) -> usize {
    if locale.starts_with(b"es") { 0 } else if locale.starts_with(b"pt") { 2 } else { 1 }
}
fn language_name(index: usize) -> &'static CStr { [c"es", c"en", c"pt"][index] }
unsafe fn bytes<'a>(value: *const c_char) -> &'a [u8] {
    if value.is_null() { b"" } else { CStr::from_ptr(value).to_bytes() }
}
/// # Safety
/// `locale` must be null or a pointer to a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn homedirs_ui_lang(locale: *const c_char) -> *const c_char {
    language_name(language(bytes(locale))).as_ptr()
}
/// # Safety
/// `ui_lang` must be null or a pointer to a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn homedirs_name(ui_lang: *const c_char, index: c_int) -> *const c_char {
    let lang = match bytes(ui_lang) { b"es" => 0, b"pt" => 2, _ => 1 };
    usize::try_from(index).ok().and_then(|index| NAMES[lang].get(index)).map_or(ptr::null(), |name|name.as_ptr())
}
fn open_dir_at(parent: c_int, name: &CStr, uid: libc::uid_t, gid: libc::gid_t) -> Option<OwnedFd> {
    let created = unsafe { libc::mkdirat(parent, name.as_ptr(), 0o755) } == 0;
    if !created && std::io::Error::last_os_error().raw_os_error() != Some(libc::EEXIST) { return None; }
    let fd = unsafe { libc::openat(parent, name.as_ptr(), libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC) };
    if fd < 0 { return None; }
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    if created && unsafe { libc::fchown(fd.as_raw_fd(), uid, gid) } != 0 { return None; }
    Some(fd)
}
fn write_new(parent: c_int, name: &CStr, text: &[u8], uid: libc::uid_t, gid: libc::gid_t) -> bool {
    let fd = unsafe { libc::openat(parent, name.as_ptr(), libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC, 0o644) };
    if fd < 0 { return std::io::Error::last_os_error().raw_os_error() == Some(libc::EEXIST); }
    let mut offset = 0;
    while offset < text.len() {
        let n = unsafe { libc::write(fd, text[offset..].as_ptr().cast(), text.len() - offset) };
        if n > 0 { offset += n as usize; }
        else if n < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted { continue; }
        else { break; }
    }
    let owned = unsafe { libc::fchown(fd, uid, gid) } == 0;
    let closed = unsafe { libc::close(fd) } == 0;
    offset == text.len() && owned && closed
}
/// # Safety
/// `home` must point to a NUL-terminated path. `locale` may be null, or point
/// to a NUL-terminated locale. Ownership changes use the caller's privileges.
#[no_mangle]
pub unsafe extern "C" fn homedirs_create(home: *const c_char, uid: libc::uid_t, gid: libc::gid_t, locale: *const c_char) -> c_int {
    if home.is_null() { return -1; }
    let hfd = libc::open(home, libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC);
    if hfd < 0 { return -1; }
    let hfd = OwnedFd::from_raw_fd(hfd);
    let locale = bytes(locale);
    let lang = language(locale);
    let mut ok = true;
    for name in NAMES[lang] { if open_dir_at(hfd.as_raw_fd(), name, uid, gid).is_none() { ok = false; } }
    if let Some(config) = open_dir_at(hfd.as_raw_fd(), c".config", uid, gid) {
        let mut text = String::from("# User folders (xdg-user-dirs). Written by LordOS when the account was created.\n");
        for (key, name) in KEYS.iter().zip(NAMES[lang]) {
            text.push_str(&format!("XDG_{key}_DIR=\"$HOME/{}\"\n", name.to_str().unwrap()));
        }
        text.push_str("XDG_TEMPLATES_DIR=\"$HOME/\"\nXDG_PUBLICSHARE_DIR=\"$HOME/\"\n");
        if !write_new(config.as_raw_fd(), c"user-dirs.dirs", text.as_bytes(), uid, gid) { ok = false; }
        let default = [b"es_ES".as_slice(), b"en_US", b"pt_BR"][lang];
        let code = if locale.starts_with(language_name(lang).to_bytes()) { &locale[..locale.len().min(63)] } else { default };
        let end = code.iter().position(|c| *c == b'.' || *c == b'@').unwrap_or(code.len());
        let mut code = code[..end].to_vec(); code.push(b'\n');
        if !write_new(config.as_raw_fd(), c"user-dirs.locale", &code, uid, gid) { ok = false; }
    } else { ok = false; }
    if ok { 0 } else { -1 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{ffi::CString, fs, os::unix::{ffi::OsStrExt, fs::{symlink, MetadataExt}}, path::{Path, PathBuf}, sync::atomic::{AtomicU64, Ordering}};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Home(PathBuf);
    impl Home {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!("axia-homedirs-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            fs::create_dir(&root).unwrap(); Self(root)
        }
        fn path(&self) -> &Path { &self.0 }
        fn create(&self, locale: Option<&CStr>) -> i32 {
            let home = CString::new(self.0.as_os_str().as_bytes()).unwrap();
            unsafe { homedirs_create(home.as_ptr(), libc::getuid(), libc::getgid(), locale.map_or(ptr::null(), CStr::as_ptr)) }
        }
    }
    impl Drop for Home { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }
    #[test]
    fn languages_directories_and_xdg_files_preserve_user_changes() {
        for (locale, names, line, code) in [
            (c"es_AR.UTF-8", &NAMES[0], "XDG_DOCUMENTS_DIR=\"$HOME/Documentos\"", "es_AR\n"),
            (c"en_US.UTF-8", &NAMES[1], "XDG_DOWNLOAD_DIR=\"$HOME/Downloads\"", "en_US\n"),
            (c"pt_BR.UTF-8", &NAMES[2], "XDG_DESKTOP_DIR=\"$HOME/Área de trabalho\"", "pt_BR\n"),
            (c"C.UTF-8", &NAMES[1], "XDG_PICTURES_DIR=\"$HOME/Pictures\"", "en_US\n"),
        ] {
            let home = Home::new();
            assert_eq!(home.create(Some(locale)), 0);
            let ui = unsafe { homedirs_ui_lang(locale.as_ptr()) };
            for (i, name) in names.iter().enumerate() {
                let path = home.path().join(name.to_str().unwrap());
                let meta = fs::symlink_metadata(&path).unwrap();
                assert!(meta.is_dir());
                assert_eq!(meta.uid(), unsafe { libc::getuid() });
                assert_eq!(unsafe { CStr::from_ptr(homedirs_name(ui, i as i32)) }, *name);
            }
            let config = home.path().join(".config");
            let dirs = config.join("user-dirs.dirs");
            let text = fs::read_to_string(&dirs).unwrap();
            assert!(text.contains(line));
            assert!(text.contains("XDG_TEMPLATES_DIR=\"$HOME/\""));
            assert!(text.contains("XDG_PUBLICSHARE_DIR=\"$HOME/\""));
            assert_eq!(fs::read_to_string(config.join("user-dirs.locale")).unwrap(), code);
            fs::write(&dirs, "user change\n").unwrap();
            assert_eq!(home.create(Some(locale)), 0);
            assert_eq!(fs::read_to_string(dirs).unwrap(), "user change\n");
        }
        assert_eq!(unsafe { CStr::from_ptr(homedirs_ui_lang(ptr::null())) }, c"en");
        assert!(unsafe { homedirs_name(ptr::null(), -1) }.is_null());
        assert!(unsafe { homedirs_name(c"pt".as_ptr(), 6) }.is_null());
        assert!(unsafe { homedirs_create(ptr::null(), 0, 0, ptr::null()) } < 0);
    }
    #[test]
    fn symlinks_are_never_followed_and_existing_files_are_never_replaced() {
        let home = Home::new();
        let other = Home::new();
        symlink(other.path(), home.path().join(".config")).unwrap();
        assert_eq!(home.create(Some(c"es_ES.UTF-8")), -1);
        assert!(!other.path().join("user-dirs.dirs").exists());
        fs::remove_file(home.path().join(".config")).unwrap();
        fs::create_dir(home.path().join(".config")).unwrap();
        let target = other.path().join("target");
        fs::write(&target, "keep").unwrap();
        symlink(&target, home.path().join(".config/user-dirs.dirs")).unwrap();
        fs::remove_dir(home.path().join("Documentos")).unwrap();
        symlink(other.path(), home.path().join("Documentos")).unwrap();
        assert_eq!(home.create(Some(c"es_ES.UTF-8")), -1);
        assert_eq!(fs::read_to_string(target).unwrap(), "keep");
        let link = other.path().join("linked-home");
        symlink(home.path(), &link).unwrap();
        let link = CString::new(link.as_os_str().as_bytes()).unwrap();
        assert_eq!(unsafe { homedirs_create(link.as_ptr(), libc::getuid(), libc::getgid(), ptr::null()) }, -1);
    }
    #[test]
    fn locale_is_bounded_and_does_not_require_utf8() {
        let home = Home::new();
        let locale = CString::new([b'p', b't', b'_', 0xff, b'@', b'x']).unwrap();
        assert_eq!(home.create(Some(&locale)), 0);
        assert_eq!(fs::read(home.path().join(".config/user-dirs.locale")).unwrap(), b"pt_\xff\n");
        let home = Home::new();
        let locale = CString::new(format!("en{}", "x".repeat(100))).unwrap();
        assert_eq!(home.create(Some(&locale)), 0);
        let bytes = fs::read(home.path().join(".config/user-dirs.locale")).unwrap();
        assert_eq!(bytes.len(), 64);
        assert_eq!(bytes[63], b'\n');
    }
}
