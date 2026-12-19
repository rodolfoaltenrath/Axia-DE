//! Password importers and the CSV export of axia-vault: format detection, the CSVs of KeePassXC,
//! Bitwarden, Chrome, Firefox, the generic password-manager CSV and LordOS's own, the Bitwarden JSON,
//! and `exp_csv`. The C ABI of server/src/vault/vimport.h, which this replaced (vimport.c).
//!
//! Everything that is built (strings, arrays, the entries) is allocated by `sm_*`, the secrets arena
//! (server/src/vault/smem.c): `imp_free` wipes it. The result is handed to C as the same `ImpList` the
//! C code filled, so kdbx.c and vault.c keep using it unchanged. KDBX itself (`kdbx_is`, `kdbx_parse`)
//! and the JSON token reader (`vj_*`) are still C and are called through their own ABI until they are
//! ported too.
//!
//! The behaviour is the C code's, including its edges (what `sscanf` accepts in a date, which strings
//! become NULL, the limits on counts), because exported vaults of other managers are what is read here:
//! a stricter or looser reader would silently change what an import brings in.
use crate::csvp::{csv_col, csv_get, csv_init, csv_next, csv_row_free, Csv, CsvRow};
use std::ffi::{c_char, c_int, c_void, CStr};
use std::{mem, ptr, slice};

unsafe extern "C" {
    fn sm_alloc(n: usize) -> *mut c_void;
    fn sm_realloc(p: *mut c_void, n: usize) -> *mut c_void;
    fn sm_free(p: *mut c_void);
    fn sm_strdup(s: *const c_char) -> *mut c_char;
    fn sm_strndup(s: *const c_char, n: usize) -> *mut c_char;

    fn kdbx_is(d: *const u8, len: usize) -> c_int;
    fn kdbx_parse(d: *const u8, len: usize, password: *const c_char, keyfile: *const u8, kflen: usize, l: *mut ImpList) -> c_int;

    fn vj_parse(j: *mut Vj, s: *const c_char, len: usize) -> c_int;
    fn vj_free(j: *mut Vj);
    fn vj_get(j: *const Vj, obj: c_int, key: *const c_char) -> c_int;
    fn vj_at(j: *const Vj, arr: c_int, i: c_int) -> c_int;
    fn vj_type(j: *const Vj, tok: c_int) -> c_int;
    fn vj_strbuf(j: *const Vj, tok: c_int, buf: *mut c_char, n: usize) -> usize;
    fn vj_getn(j: *const Vj, obj: c_int, key: *const c_char, def: f64) -> f64;
    fn vj_getb(j: *const Vj, obj: c_int, key: *const c_char, def: c_int) -> c_int;
    fn vj_gets(j: *const Vj, obj: c_int, key: *const c_char) -> *mut c_char;
    fn vj_getsbuf(j: *const Vj, obj: c_int, key: *const c_char, buf: *mut c_char, n: usize) -> usize;
}

const MAX_INPUT: usize = 256 * 1024 * 1024;
const MAX_ENTRIES: c_int = 1_000_000;

// IMP_*: the format of a file
const IMP_UNKNOWN: c_int = 0;
const IMP_KDBX: c_int = 1;
const IMP_KEEPASSXC_CSV: c_int = 2;
const IMP_BITWARDEN_JSON: c_int = 3;
const IMP_BITWARDEN_CSV: c_int = 4;
const IMP_CHROME_CSV: c_int = 5;
const IMP_FIREFOX_CSV: c_int = 6;
const IMP_APPLE_CSV: c_int = 7;
const IMP_LORD_CSV: c_int = 8;
// IMPF_*: the type of an extra field
const IMPF_TEXT: c_int = 0;
const IMPF_HIDDEN: c_int = 1;
const IMPF_TOTP: c_int = 5;
// VJ_*: the token types of vjson.h
const VJ_OBJ: c_int = 1;
const VJ_ARR: c_int = 2;
const VJ_TRUE: c_int = 5;
const VJ_FALSE: c_int = 6;

#[repr(C)]
pub struct ImpField {
    key: *mut c_char,
    value: *mut c_char,
    typ: c_int,
}
#[repr(C)]
pub struct ImpAttach {
    name: *mut c_char,
    data: *mut u8,
    len: usize,
}
#[repr(C)]
pub struct ImpEntry {
    title: *mut c_char,
    username: *mut c_char,
    password: *mut c_char,
    url: *mut c_char,
    notes: *mut c_char,
    otp: *mut c_char,
    group: *mut c_char,
    kind: *mut c_char,
    tags: *mut *mut c_char,
    ntags: c_int,
    urls: *mut *mut c_char,
    nurls: c_int,
    fields: *mut ImpField,
    nfields: c_int,
    atts: *mut ImpAttach,
    natts: c_int,
    created: i64,
    modified: i64,
    favorite: c_int,
}
#[repr(C)]
pub struct ImpList {
    v: *mut ImpEntry,
    n: c_int,
    cap: c_int,
    groups: *mut *mut c_char,
    ngroups: c_int,
    err: [c_char; 160],
}
#[repr(C)]
struct VjTok {
    typ: u8,
    start: u32,
    end: u32,
    next: c_int,
    count: c_int,
}
#[repr(C)]
struct Vj {
    s: *const c_char,
    len: usize,
    t: *mut VjTok,
    n: c_int,
    cap: c_int,
}
// the layout the C side compiled with (checked against sizeof/offsetof of vimport.h and vjson.h)
const _: () = {
    assert!(mem::size_of::<ImpField>() == 24);
    assert!(mem::size_of::<ImpAttach>() == 24);
    assert!(mem::size_of::<ImpEntry>() == 152);
    assert!(mem::offset_of!(ImpEntry, created) == 128);
    assert!(mem::offset_of!(ImpEntry, favorite) == 144);
    assert!(mem::size_of::<ImpList>() == 192);
    assert!(mem::offset_of!(ImpList, err) == 28);
    assert!(mem::size_of::<VjTok>() == 20);
    assert!(mem::offset_of!(VjTok, next) == 12);
    assert!(mem::offset_of!(VjTok, count) == 16);
    assert!(mem::size_of::<Vj>() == 32);
};

impl Vj {
    fn zero() -> Vj {
        Vj { s: ptr::null(), len: 0, t: ptr::null_mut(), n: 0, cap: 0 }
    }
    /// The token's child count (`j.t[tok].count`).
    unsafe fn count(&self, tok: c_int) -> c_int {
        (*self.t.add(tok as usize)).count
    }
}

unsafe fn fail(l: *mut ImpList, code: &str) -> c_int {
    let err = &mut (*l).err;
    let n = code.len().min(err.len() - 1);
    for (i, b) in code.bytes().take(n).enumerate() {
        err[i] = b as c_char;
    }
    err[n] = 0;
    -1
}

/// `strdup` into the arena; NULL stays NULL.
///
/// # Safety
/// `s` is NULL or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn imp_strdup(s: *const c_char) -> *mut c_char {
    if s.is_null() {
        ptr::null_mut()
    } else {
        sm_strdup(s)
    }
}

/// A new zeroed entry at the end of the list, or NULL (full or out of memory).
///
/// # Safety
/// `l` is an `ImpList` that is zeroed or built by this module.
#[no_mangle]
pub unsafe extern "C" fn imp_add(l: *mut ImpList) -> *mut ImpEntry {
    let l = &mut *l;
    if l.n >= MAX_ENTRIES {
        return ptr::null_mut();
    }
    if l.n == l.cap {
        let nc = if l.cap != 0 { l.cap * 2 } else { 64 };
        let v = sm_realloc(l.v.cast(), mem::size_of::<ImpEntry>() * nc as usize).cast::<ImpEntry>();
        if v.is_null() {
            return ptr::null_mut();
        }
        l.v = v;
        l.cap = nc;
    }
    let e = l.v.add(l.n as usize);
    l.n += 1;
    ptr::write_bytes(e, 0, 1);
    e
}

unsafe fn free_strs(a: *mut *mut c_char, n: c_int) {
    for i in 0..n {
        sm_free((*a.add(i as usize)).cast());
    }
    sm_free(a.cast());
}

unsafe fn free_entry(e: *mut ImpEntry) {
    let e = &mut *e;
    for s in [e.title, e.username, e.password, e.url, e.notes, e.otp, e.group, e.kind] {
        sm_free(s.cast());
    }
    free_strs(e.tags, e.ntags);
    free_strs(e.urls, e.nurls);
    for k in 0..e.nfields {
        let f = &*e.fields.add(k as usize);
        sm_free(f.key.cast());
        sm_free(f.value.cast());
    }
    sm_free(e.fields.cast());
    for k in 0..e.natts {
        let a = &*e.atts.add(k as usize);
        sm_free(a.name.cast());
        sm_free(a.data.cast());
    }
    sm_free(e.atts.cast());
    ptr::write_bytes(e as *mut ImpEntry, 0, 1);
}

/// Removes the last entry (a row that is not imported).
unsafe fn drop_last(l: *mut ImpList) {
    if (*l).n != 0 {
        (*l).n -= 1;
        free_entry((*l).v.add((*l).n as usize));
    }
}

/// Wipes and frees everything, `v` included. The error code survives.
///
/// # Safety
/// `l` is an `ImpList` that is zeroed or built by this module.
#[no_mangle]
pub unsafe extern "C" fn imp_free(l: *mut ImpList) {
    for i in 0..(*l).n {
        free_entry((*l).v.add(i as usize));
    }
    sm_free((*l).v.cast());
    free_strs((*l).groups, (*l).ngroups);
    let err = (*l).err;
    ptr::write_bytes(l, 0, 1);
    (*l).err = err;
}

// ---- utilities ----

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = (y - era * 400) as u32;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + i64::from(doe) - 719468
}

/// What `sscanf("%<width>d")` reads at `s[at..]`: leading white space is skipped, then an optional
/// sign and up to `width` characters in all (the sign counts), at least one digit. Returns the value
/// and where it ended.
fn scan_int(s: &[u8], mut at: usize, width: usize) -> Option<(i32, usize)> {
    while at < s.len() && matches!(s[at], b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r') {
        at += 1;
    }
    let mut used = 0;
    let mut neg = false;
    if at < s.len() && (s[at] == b'-' || s[at] == b'+') {
        neg = s[at] == b'-';
        at += 1;
        used += 1;
    }
    let mut v: i32 = 0;
    let mut digits = 0;
    while used < width && at < s.len() && s[at].is_ascii_digit() {
        v = v * 10 + i32::from(s[at] - b'0');
        at += 1;
        used += 1;
        digits += 1;
    }
    (digits > 0).then(|| (if neg { -v } else { v }, at))
}

/// ISO 8601 ("2024-03-05T10:20:30Z", with a fraction or a local time taken as UTC; or just the date) to
/// Unix seconds; 0 if it is not understood.
pub fn parse_iso(text: &[u8]) -> i64 {
    let mut p = 0;
    while p < text.len() && text[p] == b' ' {
        p += 1;
    }
    let s = &text[p..];
    let at = |i: usize| s.get(i).copied().unwrap_or(0);
    let Some((y, i)) = scan_int(s, 0, 4) else { return 0 };
    if at(i) != b'-' {
        return 0;
    }
    let Some((mo, i)) = scan_int(s, i + 1, 2) else { return 0 };
    if at(i) != b'-' {
        return 0;
    }
    let Some((d, mut n)) = scan_int(s, i + 1, 2) else { return 0 };
    let (mut h, mut mi, mut se) = (0, 0, 0);
    if at(n) == b'T' || at(n) == b' ' {
        // sscanf("%2d:%2d") stores the hour as soon as it reads it, so an hour that is followed by
        // no minutes still counts; only both numbers make `n` move on
        if let Some((hh, j)) = scan_int(s, n + 1, 2) {
            h = hh;
            if at(j) == b':' {
                if let Some((mm, k)) = scan_int(s, j + 1, 2) {
                    mi = mm;
                    n = k;
                    if at(n) == b':' {
                        if let Some((ss, _)) = scan_int(s, n + 1, 2) {
                            se = ss;
                        }
                    }
                }
            }
        }
    }
    if !(1970..=9999).contains(&y) || !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || se > 60 {
        return 0;
    }
    days_from_civil(i64::from(y), mo as u32, d as u32) * 86400 + i64::from(h) * 3600 + i64::from(mi) * 60 + i64::from(se)
}

/// # Safety
/// `s` is NULL or a NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn imp_parse_iso(s: *const c_char) -> i64 {
    if s.is_null() {
        0
    } else {
        parse_iso(CStr::from_ptr(s).to_bytes())
    }
}

/// `*dst = v` (a copy), or NULL if `v` is NULL or empty. -1 if out of memory.
unsafe fn set(dst: &mut *mut c_char, v: *const c_char) -> c_int {
    sm_free((*dst).cast());
    *dst = ptr::null_mut();
    if v.is_null() || *v == 0 {
        return 0;
    }
    *dst = sm_strdup(v);
    if (*dst).is_null() {
        -1
    } else {
        0
    }
}

unsafe fn add_str(arr: &mut *mut *mut c_char, n: &mut c_int, s: *const c_char) -> c_int {
    if *n >= 10000 {
        return 0;
    }
    let a = sm_realloc((*arr).cast(), mem::size_of::<*mut c_char>() * (*n as usize + 1)).cast::<*mut c_char>();
    if a.is_null() {
        return -1;
    }
    *arr = a;
    *a.add(*n as usize) = sm_strdup(s);
    if (*a.add(*n as usize)).is_null() {
        return -1;
    }
    *n += 1;
    0
}

unsafe fn add_field(e: &mut ImpEntry, k: *const c_char, v: *const c_char, typ: c_int) -> c_int {
    if v.is_null() || *v == 0 || e.nfields >= 10000 {
        return 0;
    }
    let f = sm_realloc(e.fields.cast(), mem::size_of::<ImpField>() * (e.nfields as usize + 1)).cast::<ImpField>();
    if f.is_null() {
        return -1;
    }
    e.fields = f;
    let slot = &mut *f.add(e.nfields as usize);
    slot.key = sm_strdup(if !k.is_null() && *k != 0 { k } else { c"?".as_ptr() });
    slot.value = sm_strdup(v);
    slot.typ = typ;
    if slot.key.is_null() || slot.value.is_null() {
        sm_free(slot.key.cast());
        sm_free(slot.value.cast());
        return -1;
    }
    e.nfields += 1;
    0
}

/// Splits on any of `seps`, trims spaces, skips empties.
unsafe fn split_add(arr: &mut *mut *mut c_char, n: &mut c_int, s: *const c_char, seps: &[u8]) -> c_int {
    if s.is_null() {
        return 0;
    }
    let text = CStr::from_ptr(s).to_bytes();
    let mut i = 0;
    while i < text.len() {
        while i < text.len() && (seps.contains(&text[i]) || text[i] == b' ') {
            i += 1;
        }
        let a = i;
        while i < text.len() && !seps.contains(&text[i]) {
            i += 1;
        }
        let mut b = i;
        while b > a && matches!(text[b - 1], b' ' | b'\t' | b'\r') {
            b -= 1;
        }
        if b > a {
            let t = sm_strndup(text.as_ptr().add(a).cast(), b - a);
            if t.is_null() {
                return -1;
            }
            let r = add_str(arr, n, t);
            sm_free(t.cast());
            if r != 0 {
                return -1;
            }
        }
    }
    0
}

/// "https://www.example.com:8080/x" to "example.com" (the title for the browser CSVs).
unsafe fn host_of(url: *const c_char) -> *mut c_char {
    if url.is_null() || *url == 0 {
        return ptr::null_mut();
    }
    let u = CStr::from_ptr(url).to_bytes();
    let mut p = u.windows(3).position(|w| w == b"://").map_or(0, |i| i + 3);
    let mut at = None;
    let mut q = p;
    while q < u.len() && !matches!(u[q], b'/' | b'?' | b'#') {
        if u[q] == b'@' {
            at = Some(q);
        }
        q += 1;
    }
    if let Some(a) = at {
        p = a + 1;
    }
    if u.len() >= p + 4 && u[p..p + 4].eq_ignore_ascii_case(b"www.") {
        p += 4;
    }
    let mut n = 0;
    while p + n < u.len() && !matches!(u[p + n], b'/' | b':' | b'?' | b'#') {
        n += 1;
    }
    if n != 0 {
        sm_strndup(u.as_ptr().add(p).cast(), n)
    } else {
        sm_strdup(url)
    }
}

unsafe fn istrue(s: *const c_char) -> bool {
    if s.is_null() {
        return false;
    }
    let s = CStr::from_ptr(s).to_bytes();
    s == b"1" || s.eq_ignore_ascii_case(b"true") || s.eq_ignore_ascii_case(b"yes")
}

// ---- detection ----

unsafe fn csv_kind(h: *const CsvRow) -> c_int {
    let has = |name: &CStr| csv_col(h, name.as_ptr()) >= 0;
    if has(c"category") && has(c"title") && has(c"username") && has(c"password") && has(c"fields") {
        return IMP_LORD_CSV;
    }
    if has(c"group") && has(c"title") && has(c"username") && has(c"password") && (has(c"totp") || has(c"last modified")) {
        return IMP_KEEPASSXC_CSV;
    }
    if (has(c"folder") || has(c"collections")) && has(c"login_uri") && has(c"login_password") {
        return IMP_BITWARDEN_CSV;
    }
    if has(c"httprealm") && has(c"formactionorigin") && has(c"password") {
        return IMP_FIREFOX_CSV;
    }
    if has(c"otpauth") || (has(c"title") && has(c"url") && has(c"username") && has(c"password")) {
        return IMP_APPLE_CSV;
    }
    if has(c"name") && has(c"url") && has(c"username") && has(c"password") {
        return IMP_CHROME_CSV;
    }
    IMP_UNKNOWN
}

/// Guesses the format from the content.
///
/// # Safety
/// `data` covers `len` bytes (or is NULL).
#[no_mangle]
pub unsafe extern "C" fn imp_detect(data: *const u8, len: usize, _name_hint: *const c_char) -> c_int {
    if data.is_null() || len == 0 {
        return IMP_UNKNOWN;
    }
    if kdbx_is(data, len) != 0 {
        return IMP_KDBX;
    }
    let d = slice::from_raw_parts(data, len);
    let mut p = if d.starts_with(b"\xef\xbb\xbf") { 3 } else { 0 };
    while p < len && matches!(d[p], b' ' | b'\n' | b'\r' | b'\t') {
        p += 1;
    }
    if p < len && d[p] == b'{' {
        let lim = len.min(1 << 20);
        let find = |needle: &[u8]| !libc::memmem(data.cast(), lim, needle.as_ptr().cast(), needle.len()).is_null();
        return if find(b"\"items\"") || find(b"\"encrypted\"") { IMP_BITWARDEN_JSON } else { IMP_UNKNOWN };
    }
    let mut c: Csv = mem::zeroed();
    let mut h: CsvRow = mem::zeroed();
    csv_init(&mut c, data.cast(), len);
    let k = if csv_next(&mut c, &mut h) == 1 { csv_kind(&h) } else { IMP_UNKNOWN };
    csv_row_free(&mut h);
    k
}

// ---- CSV ----

struct Cols {
    group: c_int,
    title: c_int,
    user: c_int,
    pass: c_int,
    url: c_int,
    notes: c_int,
    totp: c_int,
    created: c_int,
    modified: c_int,
    tags: c_int,
    fav: c_int,
    fields: c_int,
    urls: c_int,
    kind: c_int,
    type_: c_int,
    folder: c_int,
}

unsafe fn parse_csv(kind: c_int, data: *const u8, len: usize, l: *mut ImpList) -> c_int {
    let mut c: Csv = mem::zeroed();
    let mut h: CsvRow = mem::zeroed();
    let mut r: CsvRow = mem::zeroed();
    csv_init(&mut c, data.cast(), len);
    if csv_next(&mut c, &mut h) != 1 {
        csv_row_free(&mut h);
        return fail(l, if c.bad != 0 { "corrupt" } else { "empty" });
    }
    if csv_kind(&h) == IMP_UNKNOWN {
        csv_row_free(&mut h);
        return fail(l, "corrupt");
    }
    let col = |name: &CStr| csv_col(&h, name.as_ptr());
    let mut k = Cols {
        group: -1,
        title: -1,
        user: -1,
        pass: -1,
        url: -1,
        notes: -1,
        totp: -1,
        created: -1,
        modified: -1,
        tags: -1,
        fav: -1,
        fields: -1,
        urls: -1,
        kind: -1,
        type_: -1,
        folder: -1,
    };
    match kind {
        IMP_KEEPASSXC_CSV => {
            k.group = col(c"group");
            k.title = col(c"title");
            k.user = col(c"username");
            k.pass = col(c"password");
            k.url = col(c"url");
            k.notes = col(c"notes");
            k.totp = col(c"totp");
            k.modified = col(c"last modified");
            k.created = col(c"created");
        }
        IMP_BITWARDEN_CSV => {
            k.folder = col(c"folder");
            if k.folder < 0 {
                k.folder = col(c"collections");
            }
            k.fav = col(c"favorite");
            k.type_ = col(c"type");
            k.title = col(c"name");
            k.notes = col(c"notes");
            k.fields = col(c"fields");
            k.url = col(c"login_uri");
            k.user = col(c"login_username");
            k.pass = col(c"login_password");
            k.totp = col(c"login_totp");
        }
        IMP_CHROME_CSV => {
            k.title = col(c"name");
            k.url = col(c"url");
            k.user = col(c"username");
            k.pass = col(c"password");
            k.notes = col(c"note");
            if k.notes < 0 {
                k.notes = col(c"notes");
            }
        }
        IMP_FIREFOX_CSV => {
            k.url = col(c"url");
            k.user = col(c"username");
            k.pass = col(c"password");
            k.created = col(c"timecreated");
            k.modified = col(c"timepasswordchanged");
        }
        IMP_APPLE_CSV => {
            k.title = col(c"title");
            k.url = col(c"url");
            k.user = col(c"username");
            k.pass = col(c"password");
            k.notes = col(c"notes");
            k.totp = col(c"otpauth");
        }
        IMP_LORD_CSV => {
            k.group = col(c"category");
            k.title = col(c"title");
            k.user = col(c"username");
            k.pass = col(c"password");
            k.url = col(c"url");
            k.notes = col(c"notes");
            k.totp = col(c"totp");
            k.tags = col(c"tags");
            k.fav = col(c"favorite");
            k.fields = col(c"fields");
            k.urls = col(c"urls");
            k.kind = col(c"kind");
            k.created = col(c"created");
            k.modified = col(c"modified");
        }
        _ => {
            csv_row_free(&mut h);
            return fail(l, "corrupt");
        }
    }
    let mut rc = 0;
    let mut nr;
    loop {
        nr = csv_next(&mut c, &mut r);
        if nr != 1 {
            break;
        }
        // a row with everything empty is not an entry
        let any = (0..r.n).any(|i| *csv_get(&r, i) != 0);
        if !any {
            continue;
        }
        let e = imp_add(l);
        if e.is_null() {
            rc = fail(l, if (*l).n >= MAX_ENTRIES { "too-big" } else { "memory" });
            break;
        }
        let e = &mut *e;
        let mut bad: c_int = 0;
        bad |= set(&mut e.title, csv_get(&r, k.title));
        bad |= set(&mut e.username, csv_get(&r, k.user));
        bad |= set(&mut e.password, csv_get(&r, k.pass));
        bad |= set(&mut e.notes, csv_get(&r, k.notes));
        bad |= set(&mut e.otp, csv_get(&r, k.totp));
        if kind == IMP_BITWARDEN_CSV {
            // several URIs separated by commas; the fields are "name: value" lines
            let mut u: *mut *mut c_char = ptr::null_mut();
            let mut nu: c_int = 0;
            bad |= split_add(&mut u, &mut nu, csv_get(&r, k.url), b",\n");
            if nu != 0 {
                bad |= set(&mut e.url, *u);
                for i in 1..nu {
                    bad |= add_str(&mut e.urls, &mut e.nurls, *u.add(i as usize));
                }
            }
            free_strs(u, nu);
            let mut f = csv_get(&r, k.fields);
            while *f != 0 {
                let eol = libc::strchr(f, b'\n' as c_int);
                let n = if eol.is_null() { libc::strlen(f) } else { eol.offset_from(f) as usize };
                let line = sm_strndup(f, n);
                if line.is_null() {
                    bad = 1;
                    break;
                }
                if n != 0 && *line.add(n - 1) == b'\r' as c_char {
                    *line.add(n - 1) = 0;
                }
                let colon = libc::strstr(line, c": ".as_ptr());
                if !colon.is_null() {
                    *colon = 0;
                    bad |= add_field(e, line, colon.add(2), IMPF_TEXT);
                } else if *line != 0 {
                    bad |= add_field(e, line, c"".as_ptr(), IMPF_TEXT);
                }
                sm_free(line.cast());
                f = f.add(n + usize::from(!eol.is_null()));
            }
            bad |= set(&mut e.group, csv_get(&r, k.folder));
            e.favorite = c_int::from(istrue(csv_get(&r, k.fav)));
            let ty = CStr::from_ptr(csv_get(&r, k.type_)).to_bytes();
            let kind_name = if ty.eq_ignore_ascii_case(b"note") {
                c"note"
            } else if ty.eq_ignore_ascii_case(b"card") {
                c"card"
            } else if ty.eq_ignore_ascii_case(b"identity") {
                c"identity"
            } else {
                c"login"
            };
            bad |= set(&mut e.kind, kind_name.as_ptr());
        } else {
            bad |= set(&mut e.url, csv_get(&r, k.url));
        }
        if kind == IMP_KEEPASSXC_CSV {
            // "Root/Internet/Banks": the first component is the root folder of the database
            let g = CStr::from_ptr(csv_get(&r, k.group)).to_bytes();
            let g = g.iter().position(|&b| b == b'/').map_or(&g[g.len()..], |i| &g[i + 1..]);
            if g == b"Recycle Bin" || g.starts_with(b"Recycle Bin/") || g == b"Papelera" || g.starts_with(b"Papelera/") {
                drop_last(l); // deleted items are not imported
                continue;
            }
            let group = csv_get(&r, k.group);
            let slash = libc::strchr(group, b'/' as c_int);
            bad |= set(&mut e.group, if slash.is_null() { c"".as_ptr() } else { slash.add(1) });
            e.created = imp_parse_iso(csv_get(&r, k.created));
            e.modified = imp_parse_iso(csv_get(&r, k.modified));
        }
        if kind == IMP_FIREFOX_CSV {
            // microseconds since the epoch; what does not fit is no date (as the C cast gave)
            let ms = |col: c_int| {
                let v = libc::strtod(csv_get(&r, col), ptr::null_mut()) / 1000.;
                if v >= -9.2e18 && v <= 9.2e18 {
                    (v as i64).max(0)
                } else {
                    0
                }
            };
            e.created = ms(k.created);
            e.modified = ms(k.modified);
            // Firefox "Never save" entries come without a password: they are imported anyway
        }
        if kind == IMP_LORD_CSV {
            bad |= set(&mut e.group, csv_get(&r, k.group));
            bad |= split_add(&mut e.tags, &mut e.ntags, csv_get(&r, k.tags), b";");
            e.favorite = c_int::from(istrue(csv_get(&r, k.fav)));
            bad |= split_add(&mut e.urls, &mut e.nurls, csv_get(&r, k.urls), b"\n");
            bad |= set(&mut e.kind, csv_get(&r, k.kind));
            e.created = libc::strtoll(csv_get(&r, k.created), ptr::null_mut(), 10);
            e.modified = libc::strtoll(csv_get(&r, k.modified), ptr::null_mut(), 10);
            let fj = csv_get(&r, k.fields);
            if *fj != 0 {
                let mut j = Vj::zero();
                if vj_parse(&mut j, fj, libc::strlen(fj)) == 0 {
                    let mut i = 0;
                    while vj_type(&j, 0) == VJ_ARR && i < j.count(0) {
                        let o = vj_at(&j, 0, i);
                        let fk = vj_gets(&j, o, c"k".as_ptr());
                        let fv = vj_gets(&j, o, c"v".as_ptr());
                        let mut ft = vj_getn(&j, o, c"t".as_ptr(), 0.) as c_int;
                        if !(IMPF_TEXT..=IMPF_TOTP).contains(&ft) {
                            ft = IMPF_TEXT;
                        }
                        if !fk.is_null() && !fv.is_null() {
                            bad |= add_field(e, fk, fv, ft);
                        }
                        sm_free(fk.cast());
                        sm_free(fv.cast());
                        i += 1;
                    }
                    vj_free(&mut j);
                } // unreadable fields: ignored
            }
        }
        if kind == IMP_CHROME_CSV || kind == IMP_FIREFOX_CSV {
            if e.title.is_null() {
                e.title = host_of(e.url);
            }
            bad |= set(&mut e.kind, c"login".as_ptr());
        }
        if kind == IMP_APPLE_CSV || kind == IMP_KEEPASSXC_CSV {
            bad |= set(&mut e.kind, c"login".as_ptr());
        }
        if bad != 0 {
            rc = fail(l, "memory");
            break;
        }
    }
    if nr < 0 && rc == 0 {
        rc = fail(l, "corrupt");
    }
    csv_row_free(&mut h);
    csv_row_free(&mut r);
    if rc == 0 && (*l).n == 0 {
        rc = fail(l, "empty");
    }
    rc
}

// ---- Bitwarden JSON ----

struct Folder {
    id: [c_char; 64],
    name: *mut c_char,
}

unsafe fn bw_folders(j: &Vj, key: &CStr, out: &mut *mut Folder, n: &mut c_int) -> c_int {
    let arr = vj_get(j, 0, key.as_ptr());
    if vj_type(j, arr) != VJ_ARR {
        return 0;
    }
    let cnt = j.count(arr);
    if cnt == 0 {
        return 0;
    }
    if cnt > 100_000 {
        return -1;
    }
    let f = sm_alloc(mem::size_of::<Folder>() * cnt as usize).cast::<Folder>();
    if f.is_null() {
        return -1;
    }
    for i in 0..cnt {
        let o = vj_at(j, arr, i);
        let slot = &mut *f.add(i as usize);
        vj_getsbuf(j, o, c"id".as_ptr(), slot.id.as_mut_ptr(), slot.id.len());
        slot.name = vj_gets(j, o, c"name".as_ptr());
    }
    *out = f;
    *n = cnt;
    0
}

unsafe fn folder_name(f: *const Folder, n: c_int, id: *const c_char) -> *const c_char {
    let mut i = 0;
    while *id != 0 && i < n {
        let fi = &*f.add(i as usize);
        if libc::strcmp(fi.id.as_ptr(), id) == 0 {
            return fi.name;
        }
        i += 1;
    }
    ptr::null()
}

/// A field of a Bitwarden subobject (card, identity, sshKey) as an extra field.
unsafe fn bw_sub(e: &mut ImpEntry, j: &Vj, o: c_int, bw: &CStr, key: &CStr, typ: c_int) -> c_int {
    let v = vj_gets(j, o, bw.as_ptr());
    let r = add_field(e, key.as_ptr(), v, typ);
    sm_free(v.cast());
    r
}

unsafe fn parse_bitwarden(data: *const u8, len: usize, l: *mut ImpList) -> c_int {
    let mut j = Vj::zero();
    if vj_parse(&mut j, data.cast(), len) != 0 {
        return fail(l, "corrupt");
    }
    if vj_type(&j, 0) != VJ_OBJ {
        vj_free(&mut j);
        return fail(l, "corrupt");
    }
    if vj_getb(&j, 0, c"encrypted".as_ptr(), 0) != 0 {
        vj_free(&mut j);
        return fail(l, "encrypted-export");
    }
    let items = vj_get(&j, 0, c"items".as_ptr());
    if vj_type(&j, items) != VJ_ARR {
        vj_free(&mut j);
        return fail(l, "corrupt");
    }
    let (mut fol, mut col): (*mut Folder, *mut Folder) = (ptr::null_mut(), ptr::null_mut());
    let (mut nfol, mut ncol): (c_int, c_int) = (0, 0);
    let mut rc = 0;
    'work: {
        if bw_folders(&j, c"folders", &mut fol, &mut nfol) != 0 || bw_folders(&j, c"collections", &mut col, &mut ncol) != 0 {
            rc = fail(l, "memory");
            break 'work;
        }
        for (list, n) in [(fol, nfol), (col, ncol)] {
            for i in 0..n {
                let name = (*list.add(i as usize)).name;
                if !name.is_null() && add_str(&mut (*l).groups, &mut (*l).ngroups, name) != 0 {
                    rc = fail(l, "memory");
                    break 'work;
                }
            }
        }
        let mut i = 0;
        while i < j.count(items) && rc == 0 {
            let it = vj_at(&j, items, i);
            i += 1;
            if vj_type(&j, it) != VJ_OBJ {
                continue;
            }
            let e = imp_add(l);
            if e.is_null() {
                rc = fail(l, if (*l).n >= MAX_ENTRIES { "too-big" } else { "memory" });
                break;
            }
            let e = &mut *e;
            let mut bad: c_int = 0;
            e.title = vj_gets(&j, it, c"name".as_ptr());
            e.notes = vj_gets(&j, it, c"notes".as_ptr());
            e.favorite = vj_getb(&j, it, c"favorite".as_ptr(), 0);
            let mut tb: [c_char; 40] = [0; 40];
            vj_getsbuf(&j, it, c"creationDate".as_ptr(), tb.as_mut_ptr(), tb.len());
            e.created = imp_parse_iso(tb.as_ptr());
            vj_getsbuf(&j, it, c"revisionDate".as_ptr(), tb.as_mut_ptr(), tb.len());
            e.modified = imp_parse_iso(tb.as_ptr());
            let mut fid: [c_char; 64] = [0; 64];
            vj_getsbuf(&j, it, c"folderId".as_ptr(), fid.as_mut_ptr(), fid.len());
            let mut g = folder_name(fol, nfol, fid.as_ptr());
            if g.is_null() {
                let cids = vj_get(&j, it, c"collectionIds".as_ptr());
                let mut cid: [c_char; 64] = [0; 64];
                if vj_type(&j, cids) == VJ_ARR && j.count(cids) != 0 {
                    vj_strbuf(&j, vj_at(&j, cids, 0), cid.as_mut_ptr(), cid.len());
                }
                g = folder_name(col, ncol, cid.as_ptr());
            }
            if !g.is_null() {
                bad |= set(&mut e.group, g);
            }
            let ty = vj_getn(&j, it, c"type".as_ptr(), 1.) as c_int;
            let kind = match ty {
                2 => c"note",
                3 => c"card",
                4 => c"identity",
                5 => c"ssh",
                _ => c"login",
            };
            bad |= set(&mut e.kind, kind.as_ptr());
            let lo = vj_get(&j, it, c"login".as_ptr());
            if vj_type(&j, lo) == VJ_OBJ {
                e.username = vj_gets(&j, lo, c"username".as_ptr());
                e.password = vj_gets(&j, lo, c"password".as_ptr());
                e.otp = vj_gets(&j, lo, c"totp".as_ptr());
                let uris = vj_get(&j, lo, c"uris".as_ptr());
                if vj_type(&j, uris) == VJ_ARR {
                    for u in 0..j.count(uris) {
                        let uri = vj_gets(&j, vj_at(&j, uris, u), c"uri".as_ptr());
                        let mut uri = uri;
                        if !uri.is_null() && *uri != 0 {
                            if e.url.is_null() {
                                e.url = uri;
                                uri = ptr::null_mut();
                            } else {
                                bad |= add_str(&mut e.urls, &mut e.nurls, uri);
                            }
                        }
                        sm_free(uri.cast());
                    }
                }
            }
            let card = vj_get(&j, it, c"card".as_ptr());
            if vj_type(&j, card) == VJ_OBJ {
                bad |= bw_sub(e, &j, card, c"cardholderName", c"holder", IMPF_TEXT);
                bad |= bw_sub(e, &j, card, c"brand", c"brand", IMPF_TEXT);
                bad |= bw_sub(e, &j, card, c"number", c"number", IMPF_HIDDEN);
                let mut mm: [c_char; 8] = [0; 8];
                let mut yy: [c_char; 8] = [0; 8];
                vj_getsbuf(&j, card, c"expMonth".as_ptr(), mm.as_mut_ptr(), mm.len());
                vj_getsbuf(&j, card, c"expYear".as_ptr(), yy.as_mut_ptr(), yy.len());
                if mm[0] != 0 || yy[0] != 0 {
                    let (m, y) = (CStr::from_ptr(mm.as_ptr()).to_bytes(), CStr::from_ptr(yy.as_ptr()).to_bytes());
                    let mut ex = Vec::with_capacity(24);
                    if m.len() == 1 {
                        ex.push(b'0');
                    }
                    ex.extend_from_slice(m);
                    ex.push(b'/');
                    ex.extend_from_slice(y);
                    ex.push(0);
                    bad |= add_field(e, c"expiry".as_ptr(), ex.as_ptr().cast(), IMPF_TEXT);
                }
                bad |= bw_sub(e, &j, card, c"code", c"cvv", IMPF_HIDDEN);
            }
            let id = vj_get(&j, it, c"identity".as_ptr());
            if vj_type(&j, id) == VJ_OBJ {
                const KEYS: [&CStr; 15] = [
                    c"title",
                    c"firstName",
                    c"middleName",
                    c"lastName",
                    c"address1",
                    c"address2",
                    c"address3",
                    c"city",
                    c"state",
                    c"postalCode",
                    c"country",
                    c"company",
                    c"email",
                    c"phone",
                    c"username",
                ];
                for key in KEYS {
                    bad |= bw_sub(e, &j, id, key, key, IMPF_TEXT);
                }
                bad |= bw_sub(e, &j, id, c"ssn", c"ssn", IMPF_HIDDEN);
                bad |= bw_sub(e, &j, id, c"passportNumber", c"passportNumber", IMPF_HIDDEN);
                bad |= bw_sub(e, &j, id, c"licenseNumber", c"licenseNumber", IMPF_HIDDEN);
            }
            let ssh = vj_get(&j, it, c"sshKey".as_ptr());
            if vj_type(&j, ssh) == VJ_OBJ {
                bad |= bw_sub(e, &j, ssh, c"privateKey", c"privateKey", IMPF_HIDDEN);
                bad |= bw_sub(e, &j, ssh, c"publicKey", c"publicKey", IMPF_TEXT);
                bad |= bw_sub(e, &j, ssh, c"keyFingerprint", c"keyFingerprint", IMPF_TEXT);
            }
            let fields = vj_get(&j, it, c"fields".as_ptr());
            if vj_type(&j, fields) == VJ_ARR {
                for f in 0..j.count(fields) {
                    let fo = vj_at(&j, fields, f);
                    let ft = vj_getn(&j, fo, c"type".as_ptr(), 0.) as c_int;
                    if ft == 3 {
                        continue; // "linked": points to another field
                    }
                    let fnm = vj_gets(&j, fo, c"name".as_ptr());
                    let mut fv = vj_gets(&j, fo, c"value".as_ptr());
                    if fv.is_null() {
                        let vt = vj_get(&j, fo, c"value".as_ptr());
                        if vj_type(&j, vt) == VJ_TRUE {
                            fv = sm_strdup(c"true".as_ptr());
                        } else if vj_type(&j, vt) == VJ_FALSE {
                            fv = sm_strdup(c"false".as_ptr());
                        }
                    }
                    bad |= add_field(e, fnm, fv, if ft == 1 { IMPF_HIDDEN } else { IMPF_TEXT });
                    sm_free(fnm.cast());
                    sm_free(fv.cast());
                }
            }
            // empties become NULL, as in the CSVs
            for s in [&mut e.title, &mut e.notes, &mut e.username, &mut e.password, &mut e.otp] {
                if !s.is_null() && **s == 0 {
                    sm_free((*s).cast());
                    *s = ptr::null_mut();
                }
            }
            if bad != 0 {
                rc = fail(l, "memory");
            }
        }
        if rc == 0 && (*l).n == 0 {
            rc = fail(l, "empty");
        }
    }
    for i in 0..nfol {
        sm_free((*fol.add(i as usize)).name.cast());
    }
    for i in 0..ncol {
        sm_free((*col.add(i as usize)).name.cast());
    }
    sm_free(fol.cast());
    sm_free(col.cast());
    vj_free(&mut j);
    rc
}

// ---- entry point ----

/// Reads a file. `password` and `keyfile` only for KDBX (NULL if none). 0 ok; -1 with `l->err` set.
///
/// # Safety
/// `data` covers `len` bytes, `keyfile` covers `kflen`, `password` is NULL or a NUL-terminated string
/// and `l` is writable.
#[no_mangle]
pub unsafe extern "C" fn imp_parse(
    kind: c_int,
    data: *const u8,
    len: usize,
    password: *const c_char,
    keyfile: *const u8,
    kflen: usize,
    l: *mut ImpList,
) -> c_int {
    ptr::write_bytes(l, 0, 1);
    if data.is_null() || len == 0 {
        return fail(l, "empty");
    }
    if len > MAX_INPUT {
        return fail(l, "too-big");
    }
    let kind = if kind == IMP_UNKNOWN { imp_detect(data, len, ptr::null()) } else { kind };
    let rc = match kind {
        IMP_KDBX => kdbx_parse(data, len, password, keyfile, kflen, l),
        IMP_BITWARDEN_JSON => parse_bitwarden(data, len, l),
        IMP_KEEPASSXC_CSV | IMP_BITWARDEN_CSV | IMP_CHROME_CSV | IMP_FIREFOX_CSV | IMP_APPLE_CSV | IMP_LORD_CSV => parse_csv(kind, data, len, l),
        _ => return fail(l, "unknown-format"),
    };
    if rc != 0 {
        imp_free(l); // nothing half-done; l->err stays
    }
    rc
}

// ---- export ----

/// A JSON string as vjson.c's `vb_str` writes it: `"` and `\` escaped, `\n \r \t`, `\u00xx` for the
/// other controls and DEL, UTF-8 as it is, and a byte that does not start a sequence as U+FFFD. (The
/// check of the continuation bytes is the C one: it does not reject overlong forms or surrogates.)
fn json_str(out: &mut Vec<u8>, s: &[u8]) {
    out.push(b'"');
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        match c {
            b'"' | b'\\' => out.extend_from_slice(&[b'\\', c]),
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\r' => out.extend_from_slice(b"\\r"),
            b'\t' => out.extend_from_slice(b"\\t"),
            _ if c < 0x20 || c == 0x7f => out.extend_from_slice(format!("\\u{c:04x}").as_bytes()),
            _ if c >= 0x80 => {
                let n = if (0xf0..0xf5).contains(&c) {
                    4
                } else if c >= 0xe0 {
                    3
                } else if (0xc2..0xe0).contains(&c) {
                    2
                } else {
                    0
                };
                let ok = n != 0 && i + n <= s.len() && s[i + 1..i + n].iter().all(|b| b & 0xc0 == 0x80);
                if ok {
                    out.extend_from_slice(&s[i..i + n]);
                    i += n - 1;
                } else {
                    out.extend_from_slice(b"\xef\xbf\xbd");
                }
            }
            _ => out.push(c),
        }
        i += 1;
    }
    out.push(b'"');
}

fn csv_field(out: &mut Vec<u8>, s: &[u8], last: bool) {
    let quote = s.iter().any(|b| matches!(b, b',' | b'"' | b'\r' | b'\n')) || (!s.is_empty() && (s[0] == b' ' || s[s.len() - 1] == b' '));
    if quote {
        out.push(b'"');
        for &b in s {
            if b == b'"' {
                out.push(b'"');
            }
            out.push(b);
        }
        out.push(b'"');
    } else {
        out.extend_from_slice(s);
    }
    out.extend_from_slice(if last { b"\r\n" } else { b"," });
}

unsafe fn text<'a>(p: *const c_char) -> &'a [u8] {
    if p.is_null() {
        b""
    } else {
        CStr::from_ptr(p).to_bytes()
    }
}

/// LordOS's own CSV with its header. `*out` is a NUL-terminated block of the arena (free it with
/// `sm_free`). 0 ok; -1 if out of memory.
///
/// # Safety
/// `l` was filled by `imp_parse` or kdbx.c, and `out` and `outlen` are writable.
#[no_mangle]
pub unsafe extern "C" fn exp_csv(l: *const ImpList, out: *mut *mut c_char, outlen: *mut usize) -> c_int {
    let l = &*l;
    let mut b: Vec<u8> = Vec::new();
    if b.try_reserve(256 + l.n as usize * 160).is_err() {
        return -1;
    }
    b.extend_from_slice(b"category,title,username,password,url,notes,totp,tags,favorite,fields,urls,kind,created,modified\r\n");
    for i in 0..l.n {
        let e = &*l.v.add(i as usize);
        csv_field(&mut b, text(e.group), false);
        csv_field(&mut b, text(e.title), false);
        csv_field(&mut b, text(e.username), false);
        csv_field(&mut b, text(e.password), false);
        csv_field(&mut b, text(e.url), false);
        csv_field(&mut b, text(e.notes), false);
        csv_field(&mut b, text(e.otp), false);
        let mut t = Vec::new();
        for k in 0..e.ntags {
            if k != 0 {
                t.push(b';');
            }
            t.extend_from_slice(text(*e.tags.add(k as usize)));
        }
        csv_field(&mut b, &t, false);
        csv_field(&mut b, if e.favorite != 0 { b"1" } else { b"0" }, false);
        let mut t = Vec::new();
        if e.nfields != 0 {
            t.push(b'[');
            for k in 0..e.nfields {
                let f = &*e.fields.add(k as usize);
                if k != 0 {
                    t.push(b',');
                }
                t.extend_from_slice(b"{\"k\":");
                json_str_or_null(&mut t, f.key);
                t.extend_from_slice(format!(",\"t\":{},\"v\":", f.typ).as_bytes());
                json_str_or_null(&mut t, f.value);
                t.push(b'}');
            }
            t.push(b']');
        }
        csv_field(&mut b, &t, false);
        let mut t = Vec::new();
        for k in 0..e.nurls {
            if k != 0 {
                t.push(b'\n');
            }
            t.extend_from_slice(text(*e.urls.add(k as usize)));
        }
        csv_field(&mut b, &t, false);
        csv_field(&mut b, text(e.kind), false);
        csv_field(&mut b, e.created.to_string().as_bytes(), false);
        csv_field(&mut b, e.modified.to_string().as_bytes(), true);
    }
    let p = sm_alloc(b.len() + 1).cast::<u8>();
    if p.is_null() {
        return -1;
    }
    ptr::copy_nonoverlapping(b.as_ptr(), p, b.len());
    *p.add(b.len()) = 0;
    *out = p.cast();
    *outlen = b.len();
    0
}

unsafe fn json_str_or_null(out: &mut Vec<u8>, s: *const c_char) {
    if s.is_null() {
        out.extend_from_slice(b"null");
    } else {
        json_str(out, text(s));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iso(s: &str) -> i64 {
        parse_iso(s.as_bytes())
    }

    #[test]
    fn dates_are_read_as_utc_and_the_rest_is_zero() {
        assert_eq!(iso("2024-03-05T10:20:30Z"), 1_709_634_030);
        assert_eq!(iso("2024-03-05T10:20:30.123Z"), 1_709_634_030);
        assert_eq!(iso("2024-03-05 10:20:30"), 1_709_634_030);
        assert_eq!(iso("2024-03-05T10:20"), 1_709_634_000);
        assert_eq!(iso("2024-03-05"), 1_709_596_800);
        assert_eq!(iso("  2024-03-05"), 1_709_596_800);
        assert_eq!(iso("1970-01-01"), 0);
        assert_eq!(iso("1970-01-02"), 86400);
        // not understood
        for bad in ["", "x", "2024", "2024-13-01", "2024-00-10", "2024-01-32", "1969-12-31", "10000-01-01", "2024-03-05T24:00", "2024-03-05T10:60"] {
            assert_eq!(iso(bad), 0, "{bad:?}");
        }
        // what sscanf does with a short month and day, and a time that cannot be read (the date stays)
        assert_eq!(iso("2024-3-5"), iso("2024-03-05"));
        assert_eq!(iso("2024-03-05Tjunk"), iso("2024-03-05"));
        // sscanf stores the hour before it looks for the minutes, so the hour counts (a quirk of the C reader, kept)
        assert_eq!(iso("2024-03-05T10"), iso("2024-03-05") + 10 * 3600);
        assert_eq!(iso("2024-03-05T10:xx"), iso("2024-03-05") + 10 * 3600);
        // seconds are optional and 60 (a leap second) is accepted
        assert_eq!(iso("2024-03-05T10:20:60"), 1_709_634_060);
    }

    #[test]
    fn scan_int_follows_sscanf() {
        assert_eq!(scan_int(b"2024-", 0, 4), Some((2024, 4)));
        assert_eq!(scan_int(b"20245", 0, 4), Some((2024, 4)));
        assert_eq!(scan_int(b"  7x", 0, 2), Some((7, 3)));
        assert_eq!(scan_int(b"-5", 0, 2), Some((-5, 2)));
        assert_eq!(scan_int(b"-12", 0, 2), Some((-1, 2)), "the sign counts in the width");
        assert_eq!(scan_int(b"+3", 0, 2), Some((3, 2)));
        assert_eq!(scan_int(b"x", 0, 2), None);
        assert_eq!(scan_int(b"-", 0, 2), None);
        assert_eq!(scan_int(b"", 0, 2), None);
    }

    #[test]
    fn civil_days_match_known_dates() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 2, 29), 11016);
        assert_eq!(days_from_civil(2024, 12, 31), 20088);
        assert_eq!(days_from_civil(9999, 12, 31), 2_932_896);
    }

    #[test]
    fn the_title_of_a_browser_row_is_the_host() {
        let host = |u: &str| unsafe {
            let c = std::ffi::CString::new(u).unwrap();
            let p = host_of(c.as_ptr());
            if p.is_null() {
                None
            } else {
                let s = CStr::from_ptr(p).to_str().unwrap().to_owned();
                sm_free(p.cast());
                Some(s)
            }
        };
        assert_eq!(host("https://www.example.com:8080/x").as_deref(), Some("example.com"));
        assert_eq!(host("http://user:pw@WWW.Example.org/a?b").as_deref(), Some("Example.org"));
        assert_eq!(host("example.net/path").as_deref(), Some("example.net"));
        assert_eq!(host("https://example.com?x=1").as_deref(), Some("example.com"));
        assert_eq!(host("https:///only-path").as_deref(), Some("https:///only-path"), "no host: the text itself");
        assert_eq!(host(""), None);
    }

    #[test]
    fn json_strings_are_written_as_the_vault_writes_them() {
        let j = |b: &[u8]| {
            let mut o = Vec::new();
            json_str(&mut o, b);
            String::from_utf8_lossy(&o).into_owned()
        };
        assert_eq!(j(b"a\"b\\c"), r#""a\"b\\c""#);
        assert_eq!(j(b"l1\nl2\r\tx"), r#""l1\nl2\r\tx""#);
        assert_eq!(j(b"\x01\x7f"), r#""\u0001\u007f""#);
        assert_eq!(j("ação ✓ 👍".as_bytes()), "\"ação ✓ 👍\"");
        assert_eq!(j(b"a\xffb"), "\"a\u{fffd}b\"", "a stray byte is U+FFFD");
        assert_eq!(j(b"\xe2\x82"), "\"\u{fffd}\u{fffd}\"", "a cut sequence is two replacements");
        // the C writer's own looseness, kept: a lead of 0xe0 or more takes two continuation bytes
        let mut raw = Vec::new();
        json_str(&mut raw, b"\xf8\x80\x80");
        assert_eq!(raw, b"\"\xf8\x80\x80\"");
    }

    // KDBX has its own tests in server/tests/import_test.c (it is still C); here it never matches
    #[no_mangle]
    extern "C" fn kdbx_is(_: *const u8, _: usize) -> c_int {
        0
    }
    #[no_mangle]
    extern "C" fn kdbx_parse(_: *const u8, _: usize, _: *const c_char, _: *const u8, _: usize, l: *mut ImpList) -> c_int {
        unsafe { fail(l, "unsupported-version") }
    }

    /// An entry as plain Rust values, for the asserts.
    #[derive(Debug, Default, Clone, PartialEq)]
    struct E {
        title: Option<String>,
        username: Option<String>,
        password: Option<String>,
        url: Option<String>,
        notes: Option<String>,
        otp: Option<String>,
        group: Option<String>,
        kind: Option<String>,
        tags: Vec<String>,
        urls: Vec<String>,
        fields: Vec<(String, String, c_int)>,
        created: i64,
        modified: i64,
        favorite: bool,
    }
    struct Parsed {
        entries: Vec<E>,
        groups: Vec<String>,
    }

    unsafe fn opt(p: *const c_char) -> Option<String> {
        (!p.is_null()).then(|| CStr::from_ptr(p).to_str().unwrap().to_owned())
    }
    unsafe fn arr(a: *mut *mut c_char, n: c_int) -> Vec<String> {
        (0..n).map(|i| opt(*a.add(i as usize)).unwrap()).collect()
    }
    unsafe fn snapshot(l: &ImpList) -> Parsed {
        let entries = (0..l.n)
            .map(|i| {
                let e = &*l.v.add(i as usize);
                E {
                    title: opt(e.title),
                    username: opt(e.username),
                    password: opt(e.password),
                    url: opt(e.url),
                    notes: opt(e.notes),
                    otp: opt(e.otp),
                    group: opt(e.group),
                    kind: opt(e.kind),
                    tags: arr(e.tags, e.ntags),
                    urls: arr(e.urls, e.nurls),
                    fields: (0..e.nfields)
                        .map(|k| {
                            let f = &*e.fields.add(k as usize);
                            (opt(f.key).unwrap(), opt(f.value).unwrap(), f.typ)
                        })
                        .collect(),
                    created: e.created,
                    modified: e.modified,
                    favorite: e.favorite != 0,
                }
            })
            .collect();
        Parsed { entries, groups: arr(l.groups, l.ngroups) }
    }

    fn sample(name: &str) -> Vec<u8> {
        let path = format!("{}/../../server/tests/import/{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"))
    }
    fn code(l: &ImpList) -> String {
        unsafe { CStr::from_ptr(l.err.as_ptr()).to_str().unwrap().to_owned() }
    }
    /// Parses `data` as `kind` (0: detect); Ok with the entries, or Err with the code the UI gets.
    fn read(kind: c_int, data: &[u8]) -> Result<Parsed, String> {
        unsafe {
            let mut l: ImpList = mem::zeroed();
            let rc = imp_parse(kind, data.as_ptr(), data.len(), ptr::null(), ptr::null(), 0, &mut l);
            let out = if rc == 0 { Ok(snapshot(&l)) } else { Err(code(&l)) };
            imp_free(&mut l);
            out
        }
    }
    fn detect(data: &[u8]) -> c_int {
        unsafe { imp_detect(data.as_ptr(), data.len(), ptr::null()) }
    }
    fn find<'a>(p: &'a Parsed, title: &str) -> &'a E {
        p.entries.iter().find(|e| e.title.as_deref() == Some(title)).unwrap_or_else(|| panic!("no entry {title:?}"))
    }
    fn field<'a>(e: &'a E, key: &str) -> Option<&'a (String, String, c_int)> {
        e.fields.iter().find(|f| f.0 == key)
    }

    #[test]
    fn every_sample_is_recognised() {
        for (file, kind) in [
            ("chrome.csv", IMP_CHROME_CSV),
            ("firefox.csv", IMP_FIREFOX_CSV),
            ("apple.csv", IMP_APPLE_CSV),
            ("bitwarden.csv", IMP_BITWARDEN_CSV),
            ("bitwarden.json", IMP_BITWARDEN_JSON),
            ("keepassxc.csv", IMP_KEEPASSXC_CSV),
            ("kdbx-sample.xml", IMP_UNKNOWN),
        ] {
            assert_eq!(detect(&sample(file)), kind, "{file}");
        }
        assert_eq!(detect(b""), IMP_UNKNOWN);
        assert_eq!(detect(b"\xef\xbb\xbf  {\"items\":[]}"), IMP_BITWARDEN_JSON, "a BOM and white space before the brace");
        assert_eq!(detect(b"{\"other\":1}"), IMP_UNKNOWN);
        assert_eq!(detect(b"just text"), IMP_UNKNOWN);
    }

    #[test]
    fn chrome_csv() {
        let p = read(0, &sample("chrome.csv")).unwrap();
        assert_eq!(p.entries.len(), 3);
        let e = find(&p, "ejemplo.com");
        assert_eq!(e.password.as_deref(), Some("pa,ss\"word"));
        assert_eq!(e.username.as_deref(), Some("ana@ejemplo.com"));
        assert_eq!(e.url.as_deref(), Some("https://ejemplo.com/login"));
        assert_eq!(e.notes, None);
        assert_eq!(e.kind.as_deref(), Some("login"));
        let e = find(&p, "banco.example");
        assert_eq!(e.password.as_deref(), Some("ñandú-€-123"));
        assert_eq!(e.notes.as_deref(), Some("nota con\nsalto de línea"));
        find(&p, "sin-nombre.example.org"); // the title comes from the URL
    }

    #[test]
    fn firefox_csv() {
        let p = read(0, &sample("firefox.csv")).unwrap();
        assert_eq!(p.entries.len(), 2);
        let e = find(&p, "mozilla.org");
        assert_eq!((e.password.as_deref(), e.created, e.modified), (Some("r3d\"panda"), 1_700_000_000, 1_700_000_600));
        let e = find(&p, "accounts.example.com");
        assert_eq!((e.username.as_deref(), e.password.as_deref()), (None, Some("only-pass")));
    }

    #[test]
    fn generic_csv() {
        let p = read(0, &sample("apple.csv")).unwrap();
        assert_eq!(p.entries.len(), 2);
        let e = find(&p, "example.com (ana)");
        assert_eq!(e.password.as_deref(), Some("x,y"));
        assert!(e.otp.as_deref().unwrap().starts_with("otpauth://totp/example.com:ana?secret=JBSWY3DPEHPK3PXP"));
        let e = find(&p, "GitHub");
        assert_eq!(e.notes.as_deref(), Some("Nota \"importante\""));
        assert_eq!(e.otp, None);
    }

    #[test]
    fn bitwarden_csv() {
        let p = read(0, &sample("bitwarden.csv")).unwrap();
        assert_eq!(p.entries.len(), 2);
        let e = find(&p, "Twitter");
        assert!(e.favorite);
        assert_eq!(e.group.as_deref(), Some("Redes Sociales"));
        assert_eq!(e.url.as_deref(), Some("https://twitter.com"));
        assert_eq!(e.urls, ["https://x.com"]);
        assert_eq!(field(e, "PIN").map(|f| f.1.as_str()), Some("1234"));
        assert_eq!(field(e, "campo1").map(|f| f.1.as_str()), Some("valor1"));
        assert_eq!(e.otp.as_deref(), Some("JBSWY3DPEHPK3PXP"));
        let e = find(&p, "Nota secreta");
        assert_eq!((e.kind.as_deref(), e.notes.as_deref(), e.group.as_deref()), (Some("note"), Some("Contenido de la nota"), None));
    }

    #[test]
    fn bitwarden_json() {
        let p = read(0, &sample("bitwarden.json")).unwrap();
        assert_eq!(p.entries.len(), 4);
        assert_eq!(p.groups.len(), 2, "the folders, the empty one too");
        let e = find(&p, "Banco Ñandú");
        assert!(e.favorite);
        assert_eq!(e.group.as_deref(), Some("Finanzas"));
        assert_eq!((e.username.as_deref(), e.password.as_deref()), (Some("juan"), Some("p@\"ss\\w0rd")));
        assert_eq!((e.url.as_deref(), e.urls.len()), (Some("https://banco.example.com"), 1));
        assert_eq!(e.notes.as_deref(), Some("línea1\nlínea2"));
        assert!(e.otp.is_some());
        assert_eq!((e.created, e.modified), (1_704_164_645, 1_738_555_506));
        let pin = field(e, "PIN").unwrap();
        assert_eq!((pin.1.as_str(), pin.2), ("9876", IMPF_HIDDEN));
        assert_eq!(field(e, "Cliente").map(|f| f.1.as_str()), Some("000123"));
        assert_eq!(field(e, "Activo").map(|f| f.1.as_str()), Some("true"), "a boolean value");
        assert!(field(e, "Vinculado").is_none(), "a linked field points elsewhere");
        let e = find(&p, "Visa");
        assert_eq!(e.kind.as_deref(), Some("card"));
        assert_eq!(field(e, "holder").map(|f| f.1.as_str()), Some("Juan Pérez"));
        let number = field(e, "number").unwrap();
        assert_eq!((number.1.as_str(), number.2), ("4111111111111111", IMPF_HIDDEN));
        assert_eq!(field(e, "expiry").map(|f| f.1.as_str()), Some("07/2029"), "a one digit month is padded");
        assert_eq!(field(e, "cvv").map(|f| f.1.as_str()), Some("123"));
        assert_eq!(e.group.as_deref(), Some("Finanzas"));
        let e = find(&p, "Yo");
        assert_eq!(e.kind.as_deref(), Some("identity"));
        assert_eq!(field(e, "lastName").map(|f| f.1.as_str()), Some("Pérez"));
        assert_eq!(field(e, "passportNumber").map(|f| f.1.as_str()), Some("AAA123"));
        assert!(field(e, "middleName").is_none(), "empty values are not fields");
        let e = find(&p, "Nota");
        assert_eq!((e.kind.as_deref(), e.notes.as_deref()), (Some("note"), Some("texto secreto \u{1f511}")), "surrogate pairs");
    }

    #[test]
    fn keepassxc_csv_leaves_the_trash_out() {
        let p = read(0, &sample("keepassxc.csv")).unwrap();
        assert_eq!(p.entries.len(), 4);
        let e = find(&p, "Banco Ñandú");
        assert_eq!(e.group.as_deref(), Some("Internet/Bancos"), "the root folder is dropped");
        assert_eq!(e.password.as_deref(), Some("s3cr3t&\"<€"));
        assert_eq!(e.notes.as_deref(), Some("línea 1\nlínea 2"));
        assert!(e.otp.is_some());
        assert_eq!((e.created, e.modified), (1_709_634_030, 1_735_787_045));
        assert_eq!(find(&p, "Raíz suelta").group, None);
        assert!(p.entries.iter().all(|e| e.kind.as_deref() == Some("login")));
    }

    #[test]
    fn what_cannot_be_read_says_why() {
        assert_eq!(read(0, b"").err().as_deref(), Some("empty"));
        assert_eq!(read(0, b"just text, not a password file").err().as_deref(), Some("unknown-format"));
        assert_eq!(read(IMP_CHROME_CSV, b"a,b\n1,2\n").err().as_deref(), Some("corrupt"), "a header of another kind");
        assert_eq!(read(IMP_CHROME_CSV, b"name,url,username,password\n").err().as_deref(), Some("empty"));
        assert_eq!(read(IMP_CHROME_CSV, b"name,url,username,password\n,,,\n").err().as_deref(), Some("empty"), "empty rows are skipped");
        assert_eq!(read(IMP_BITWARDEN_JSON, b"[1,2]").err().as_deref(), Some("corrupt"));
        assert_eq!(read(IMP_BITWARDEN_JSON, b"{\"items\":[]}").err().as_deref(), Some("empty"));
        assert_eq!(read(IMP_BITWARDEN_JSON, b"{\"items\":[").err().as_deref(), Some("corrupt"));
        assert_eq!(read(0, &sample("bitwarden-encrypted.json")).err().as_deref(), Some("encrypted-export"));
        assert_eq!(read(IMP_CHROME_CSV, b"name,url,username,password\n\"x,y,z\n").err().as_deref(), Some("corrupt"), "unclosed quotes");
        assert_eq!(read(99, b"x").err().as_deref(), Some("unknown-format"));
    }

    #[test]
    fn dates_of_the_browser_csvs() {
        // Firefox: microseconds; negative and absurd values are no date
        let csv = |a: &str, b: &str| format!("url,username,password,httpRealm,formActionOrigin,guid,timeCreated,timeLastUsed,timePasswordChanged\nhttps://a.example,u,p,,,,{a},,{b}\n");
        let p = read(0, csv("1700000000000", "1700000600000").as_bytes()).unwrap();
        assert_eq!((p.entries[0].created, p.entries[0].modified), (1_700_000_000, 1_700_000_600));
        let p = read(0, csv("-5", "1e300").as_bytes()).unwrap();
        assert_eq!((p.entries[0].created, p.entries[0].modified), (0, 0));
        let p = read(0, csv("inf", "nan").as_bytes()).unwrap();
        assert_eq!((p.entries[0].created, p.entries[0].modified), (0, 0));
    }

    #[test]
    fn our_own_csv_comes_back_identical() {
        unsafe {
            let mut a: ImpList = mem::zeroed();
            let json = sample("bitwarden.json");
            assert_eq!(imp_parse(0, json.as_ptr(), json.len(), ptr::null(), ptr::null(), 0, &mut a), 0);
            // tags, which Bitwarden JSON does not bring
            let e = &mut *a.v;
            e.tags = sm_alloc(2 * mem::size_of::<*mut c_char>()).cast();
            *e.tags = sm_strdup(c"uno".as_ptr());
            *e.tags.add(1) = sm_strdup(c"dos tres".as_ptr());
            e.ntags = 2;
            let (mut csv, mut n) = (ptr::null_mut(), 0);
            assert_eq!(exp_csv(&a, &mut csv, &mut n), 0);
            let data = slice::from_raw_parts(csv.cast::<u8>(), n).to_vec();
            assert_eq!(*csv.add(n), 0, "NUL-terminated for the C callers");
            sm_free(csv.cast());
            assert!(data.starts_with(b"category,title,username,password,url,notes,totp,tags,favorite,fields,urls,kind,created,modified\r\n"));
            assert_eq!(detect(&data), IMP_LORD_CSV);
            let before = snapshot(&a);
            let after = read(0, &data).unwrap();
            imp_free(&mut a);
            assert_eq!(before.entries, after.entries);
        }
    }

    #[test]
    fn the_export_of_an_empty_list_is_just_the_header() {
        unsafe {
            let a: ImpList = mem::zeroed();
            let (mut csv, mut n) = (ptr::null_mut(), 0);
            assert_eq!(exp_csv(&a, &mut csv, &mut n), 0);
            let text = CStr::from_ptr(csv).to_str().unwrap().to_owned();
            sm_free(csv.cast());
            assert_eq!(n, text.len());
            assert!(text.ends_with("modified\r\n") && text.matches('\n').count() == 1);
        }
    }

    #[test]
    fn imp_free_keeps_the_error_code_and_wipes_the_rest() {
        unsafe {
            let mut l: ImpList = mem::zeroed();
            assert_eq!(imp_parse(IMP_CHROME_CSV, c"x".as_ptr().cast(), 1, ptr::null(), ptr::null(), 0, &mut l), -1);
            assert_eq!(code(&l), "corrupt");
            assert!(l.v.is_null() && l.n == 0 && l.groups.is_null());
            imp_free(&mut l);
            assert_eq!(code(&l), "corrupt");
        }
    }

    #[test]
    fn a_list_stops_at_the_entry_limit_and_counts_grow_by_doubling() {
        unsafe {
            let mut l: ImpList = mem::zeroed();
            for i in 0..130 {
                let e = imp_add(&mut l);
                assert!(!e.is_null());
                assert!((*e).title.is_null(), "zeroed");
                (*e).title = imp_strdup(c"t".as_ptr());
                assert_eq!(l.n, i + 1);
            }
            assert_eq!(l.cap, 256);
            imp_free(&mut l);
            assert_eq!((l.n, l.cap), (0, 0));
            assert!(imp_strdup(ptr::null()).is_null());
        }
    }

    #[test]
    fn csv_fields_are_quoted_only_when_needed() {
        let f = |s: &str, last| {
            let mut o = Vec::new();
            csv_field(&mut o, s.as_bytes(), last);
            String::from_utf8(o).unwrap()
        };
        assert_eq!(f("plain", false), "plain,");
        assert_eq!(f("", false), ",");
        assert_eq!(f("a,b", false), "\"a,b\",");
        assert_eq!(f("say \"hi\"", true), "\"say \"\"hi\"\"\"\r\n");
        assert_eq!(f("two\nlines", false), "\"two\nlines\",");
        assert_eq!(f(" lead", false), "\" lead\",");
        assert_eq!(f("trail ", false), "\"trail \",");
        assert_eq!(f("in side", false), "in side,");
    }
}
