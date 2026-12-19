//! JSON inside axia-vault, without the libc heap: a reader that marks tokens over the text (no copy),
//! a writer that grows in the secrets arena, and base64. The C ABI of server/src/vault/vjson.h, which
//! this replaced (vjson.c).
//!
//! The reader is strict (RFC 8259) with a depth limit of 64. Everything allocated (the token array,
//! the writer's buffer, the strings and byte blocks handed out) comes from `sm_*`, the arena of
//! server/src/vault/smem.c, and is wiped when freed.
//!
//! The behaviour is the C code's, quirks included, because the vault protocol, the vault payload and
//! the importers all go through it: a backslash followed by a NUL byte is accepted as an escape (C's
//! `strchr` finds the terminator), `\u0000` and lone surrogates become U+FFFD, a number is read with
//! `strtod` and non-finite values become the default, and the writer replaces stray bytes with U+FFFD.
use std::ffi::{c_char, c_int, c_void, CStr};
use std::{mem, ptr};

unsafe extern "C" {
    fn sm_alloc(n: usize) -> *mut c_void;
    fn sm_realloc(p: *mut c_void, n: usize) -> *mut c_void;
    fn sm_free(p: *mut c_void);
}

pub(crate) const VJ_OBJ: c_int = 1;
pub(crate) const VJ_ARR: c_int = 2;
pub(crate) const VJ_STR: c_int = 3;
pub(crate) const VJ_NUM: c_int = 4;
pub(crate) const VJ_TRUE: c_int = 5;
pub(crate) const VJ_FALSE: c_int = 6;
pub(crate) const VJ_NULL: c_int = 7;

const MAX_DEPTH: i32 = 64;
const MAX_TOKENS: c_int = 1 << 24;

/// One token: `start`/`end` are byte offsets (a string without its quotes), `next` the index of the
/// token after this subtree, `count` the number of children of an object or array.
#[repr(C)]
pub(crate) struct VjTok {
    pub(crate) typ: u8,
    pub(crate) start: u32,
    pub(crate) end: u32,
    pub(crate) next: c_int,
    pub(crate) count: c_int,
}

#[repr(C)]
pub(crate) struct Vj {
    pub(crate) s: *const c_char,
    pub(crate) len: usize,
    pub(crate) t: *mut VjTok,
    pub(crate) n: c_int,
    pub(crate) cap: c_int,
}

/// The writer: a growing NUL-terminated buffer and, per nesting level, whether a comma is due.
#[repr(C)]
pub struct VjB {
    p: *mut c_char,
    n: usize,
    cap: usize,
    oom: c_int,
    first: [u8; 64],
    depth: c_int,
}

// the layout the C side compiles with (sizeof/offsetof of vjson.h)
const _: () = {
    assert!(mem::size_of::<VjTok>() == 20);
    assert!(mem::offset_of!(VjTok, start) == 4);
    assert!(mem::offset_of!(VjTok, end) == 8);
    assert!(mem::offset_of!(VjTok, next) == 12);
    assert!(mem::offset_of!(VjTok, count) == 16);
    assert!(mem::size_of::<Vj>() == 32);
    assert!(mem::size_of::<VjB>() == 96);
    assert!(mem::offset_of!(VjB, oom) == 24);
    assert!(mem::offset_of!(VjB, first) == 28);
    assert!(mem::offset_of!(VjB, depth) == 92);
};

impl Vj {
    pub(crate) fn zero() -> Vj {
        Vj { s: ptr::null(), len: 0, t: ptr::null_mut(), n: 0, cap: 0 }
    }
    /// The token's child count (`t[tok].count`).
    pub(crate) unsafe fn count(&self, tok: c_int) -> c_int {
        (*self.t.add(tok as usize)).count
    }
    unsafe fn byte(&self, i: usize) -> u8 {
        *(self.s as *const u8).add(i)
    }
    unsafe fn tok(&self, i: c_int) -> &mut VjTok {
        &mut *self.t.add(i as usize)
    }
}

// ================= reader =================

struct P {
    j: *mut Vj,
    p: usize,
    depth: i32,
}

impl P {
    unsafe fn ws(&mut self) {
        let j = &*self.j;
        while self.p < j.len && matches!(j.byte(self.p), b' ' | b'\t' | b'\n' | b'\r') {
            self.p += 1;
        }
    }

    /// A new token of `typ` starting at the cursor; -1 if the array cannot grow.
    unsafe fn tok_new(&mut self, typ: c_int) -> c_int {
        let j = &mut *self.j;
        if j.n == j.cap {
            let nc = if j.cap != 0 { j.cap * 2 } else { 64 };
            if nc > MAX_TOKENS {
                return -1;
            }
            let t = sm_realloc(j.t.cast(), mem::size_of::<VjTok>() * nc as usize).cast::<VjTok>();
            if t.is_null() {
                return -1;
            }
            j.t = t;
            j.cap = nc;
        }
        let t = j.t.add(j.n as usize);
        ptr::write_bytes(t, 0, 1);
        (*t).typ = typ as u8;
        (*t).start = self.p as u32;
        j.n += 1;
        j.n - 1
    }

    unsafe fn string(&mut self) -> c_int {
        let len = (*self.j).len;
        self.p += 1; // quote
        let k = self.tok_new(VJ_STR);
        if k < 0 {
            return -1;
        }
        while self.p < len {
            let c = (*self.j).byte(self.p);
            if c == b'"' {
                let t = (*self.j).tok(k);
                t.end = self.p as u32;
                self.p += 1;
                t.next = k + 1;
                return 0;
            }
            if c < 0x20 {
                return -1;
            }
            if c == b'\\' {
                if self.p + 1 >= len {
                    return -1;
                }
                let e = (*self.j).byte(self.p + 1);
                if e == b'u' {
                    if self.p + 6 > len {
                        return -1;
                    }
                    for i in 2..6 {
                        if hexv((*self.j).byte(self.p + i)) < 0 {
                            return -1;
                        }
                    }
                    self.p += 6;
                    continue;
                }
                // C's strchr("...", e) also matches the terminator: `\` + NUL is accepted
                if !b"\"\\/bfnrt\0".contains(&e) {
                    return -1;
                }
                self.p += 2;
                continue;
            }
            self.p += 1;
        }
        -1
    }

    unsafe fn number(&mut self) -> c_int {
        let j = &*self.j;
        let len = j.len;
        let mut p = self.p;
        let k = self.tok_new(VJ_NUM);
        if k < 0 {
            return -1;
        }
        let digit = |p: usize| p < len && j.byte(p).is_ascii_digit();
        if p < len && j.byte(p) == b'-' {
            p += 1;
        }
        if p >= len {
            return -1;
        }
        if j.byte(p) == b'0' {
            p += 1;
        } else if (b'1'..=b'9').contains(&j.byte(p)) {
            while digit(p) {
                p += 1;
            }
        } else {
            return -1;
        }
        if p < len && j.byte(p) == b'.' {
            p += 1;
            if !digit(p) {
                return -1;
            }
            while digit(p) {
                p += 1;
            }
        }
        if p < len && matches!(j.byte(p), b'e' | b'E') {
            p += 1;
            if p < len && matches!(j.byte(p), b'+' | b'-') {
                p += 1;
            }
            if !digit(p) {
                return -1;
            }
            while digit(p) {
                p += 1;
            }
        }
        let t = (*self.j).tok(k);
        t.end = p as u32;
        t.next = k + 1;
        self.p = p;
        0
    }

    unsafe fn lit(&mut self, w: &[u8], typ: c_int) -> c_int {
        let j = &*self.j;
        if self.p + w.len() > j.len {
            return -1;
        }
        for (i, b) in w.iter().enumerate() {
            if j.byte(self.p + i) != *b {
                return -1;
            }
        }
        let k = self.tok_new(typ);
        if k < 0 {
            return -1;
        }
        self.p += w.len();
        let t = (*self.j).tok(k);
        t.end = self.p as u32;
        t.next = k + 1;
        0
    }

    unsafe fn container(&mut self, obj: bool) -> c_int {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return -1;
        }
        let k = self.tok_new(if obj { VJ_OBJ } else { VJ_ARR });
        if k < 0 {
            return -1;
        }
        self.p += 1;
        self.ws();
        let mut count = 0;
        let close = if obj { b'}' } else { b']' };
        let len = (*self.j).len;
        if self.p < len && (*self.j).byte(self.p) == close {
            self.p += 1;
        } else {
            loop {
                self.ws();
                if obj {
                    if self.p >= len || (*self.j).byte(self.p) != b'"' {
                        return -1;
                    }
                    if self.string() != 0 {
                        return -1;
                    }
                    self.ws();
                    if self.p >= len || (*self.j).byte(self.p) != b':' {
                        return -1;
                    }
                    self.p += 1;
                    self.ws();
                }
                if self.value() != 0 {
                    return -1;
                }
                count += 1;
                self.ws();
                if self.p >= len {
                    return -1;
                }
                let c = (*self.j).byte(self.p);
                self.p += 1;
                if c == b',' {
                    continue;
                }
                if c == close {
                    break;
                }
                return -1;
            }
        }
        let n = (*self.j).n;
        let t = (*self.j).tok(k);
        t.end = self.p as u32;
        t.count = count;
        t.next = n;
        self.depth -= 1;
        0
    }

    unsafe fn value(&mut self) -> c_int {
        self.ws();
        if self.p >= (*self.j).len {
            return -1;
        }
        match (*self.j).byte(self.p) {
            b'{' => self.container(true),
            b'[' => self.container(false),
            b'"' => self.string(),
            b't' => self.lit(b"true", VJ_TRUE),
            b'f' => self.lit(b"false", VJ_FALSE),
            b'n' => self.lit(b"null", VJ_NULL),
            _ => self.number(),
        }
    }
}

fn hexv(c: u8) -> i32 {
    match c {
        b'0'..=b'9' => (c - b'0') as i32,
        b'a'..=b'f' => (c - b'a') as i32 + 10,
        b'A'..=b'F' => (c - b'A') as i32 + 10,
        _ => -1,
    }
}

/// Parses `len` bytes at `s` into `j`; 0 on success (the tokens are in the arena), -1 on any error.
///
/// # Safety
/// `j` is writable and `s` covers `len` bytes, which outlive `j`.
#[no_mangle]
pub unsafe extern "C" fn vj_parse(j: *mut Vj, s: *const c_char, len: usize) -> c_int {
    *j = Vj::zero();
    (*j).s = s;
    (*j).len = len;
    let mut q = P { j, p: 0, depth: 0 };
    if q.value() != 0 {
        vj_free(j);
        (*j).s = s;
        (*j).len = len;
        return -1;
    }
    q.ws();
    if q.p != len {
        vj_free(j);
        return -1;
    }
    0
}

/// Frees the token array (wiped).
///
/// # Safety
/// `j` was filled by `vj_parse` (or is zeroed).
#[no_mangle]
pub unsafe extern "C" fn vj_free(j: *mut Vj) {
    sm_free((*j).t.cast());
    (*j).t = ptr::null_mut();
    (*j).n = 0;
    (*j).cap = 0;
}

/// The token's type (`VJ_*`), 0 if `tok` is out of range.
///
/// # Safety
/// `j` was filled by `vj_parse`.
#[no_mangle]
pub unsafe extern "C" fn vj_type(j: *const Vj, tok: c_int) -> c_int {
    if tok >= 0 && tok < (*j).n {
        (*(*j).t.add(tok as usize)).typ as c_int
    } else {
        0
    }
}

/// 1 if the token is a string equal to `s` (after unescaping).
///
/// # Safety
/// `j` was filled by `vj_parse`; `s` is NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn vj_streq(j: *const Vj, tok: c_int, s: *const c_char) -> c_int {
    if vj_type(j, tok) != VJ_STR {
        return 0;
    }
    let j = &*j;
    let t = j.tok(tok);
    let want = CStr::from_ptr(s).to_bytes();
    let raw = std::slice::from_raw_parts((j.s as *const u8).add(t.start as usize), (t.end - t.start) as usize);
    // fast comparison if there are no escapes
    if raw.len() == want.len() && !raw.contains(&b'\\') {
        return (raw == want) as c_int;
    }
    let d = vj_str(j, tok);
    if d.is_null() {
        return 0;
    }
    let r = CStr::from_ptr(d).to_bytes() == want;
    sm_free(d.cast());
    r as c_int
}

/// The value token of `key` in an object, or -1.
///
/// # Safety
/// `j` was filled by `vj_parse`; `key` is NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn vj_get(j: *const Vj, obj: c_int, key: *const c_char) -> c_int {
    if vj_type(j, obj) != VJ_OBJ {
        return -1;
    }
    let jr = &*j;
    let end = jr.tok(obj).next;
    let mut k = obj + 1;
    while k < end {
        if vj_streq(j, k, key) != 0 {
            return k + 1;
        }
        k = jr.tok(k + 1).next;
    }
    -1
}

/// The i-th element of an array, or -1.
///
/// # Safety
/// `j` was filled by `vj_parse`.
#[no_mangle]
pub unsafe extern "C" fn vj_at(j: *const Vj, arr: c_int, i: c_int) -> c_int {
    if vj_type(j, arr) != VJ_ARR || i < 0 || i >= (*j).tok(arr).count {
        return -1;
    }
    let mut k = arr + 1;
    for _ in 0..i {
        k = (*j).tok(k).next;
    }
    k
}

fn put_utf8(d: &mut [u8], cp: u32) -> usize {
    if cp < 0x80 {
        d[0] = cp as u8;
        1
    } else if cp < 0x800 {
        d[0] = (0xc0 | cp >> 6) as u8;
        d[1] = (0x80 | (cp & 63)) as u8;
        2
    } else if cp < 0x10000 {
        d[0] = (0xe0 | cp >> 12) as u8;
        d[1] = (0x80 | ((cp >> 6) & 63)) as u8;
        d[2] = (0x80 | (cp & 63)) as u8;
        3
    } else {
        d[0] = (0xf0 | cp >> 18) as u8;
        d[1] = (0x80 | ((cp >> 12) & 63)) as u8;
        d[2] = (0x80 | ((cp >> 6) & 63)) as u8;
        d[3] = (0x80 | (cp & 63)) as u8;
        4
    }
}

/// Unescapes `s` (a string token's text) into `d`, which has room for `s.len()` bytes; returns the
/// length written.
fn unescape(s: &[u8], d: &mut [u8]) -> usize {
    let hex = |i: usize| hexv(s[i]) as u32; // -1 wraps like the C cast
    let b = s.len();
    let mut o = 0;
    let mut i = 0;
    while i < b {
        if s[i] != b'\\' {
            d[o] = s[i];
            o += 1;
            i += 1;
            continue;
        }
        i += 1;
        let e = s[i];
        match e {
            b'b' => {
                d[o] = 8;
                o += 1;
            }
            b'f' => {
                d[o] = 12;
                o += 1;
            }
            b'n' => {
                d[o] = b'\n';
                o += 1;
            }
            b'r' => {
                d[o] = b'\r';
                o += 1;
            }
            b't' => {
                d[o] = b'\t';
                o += 1;
            }
            b'u' => {
                let mut cp = 0u32;
                for k in 1..=4 {
                    cp = cp << 4 | hex(i + k);
                }
                i += 4;
                if (0xd800..0xdc00).contains(&cp) && i + 6 < b && s[i + 1] == b'\\' && s[i + 2] == b'u' {
                    let mut lo = 0u32;
                    for k in 3..=6 {
                        lo = lo << 4 | hex(i + k);
                    }
                    if (0xdc00..0xe000).contains(&lo) {
                        cp = 0x10000 + ((cp - 0xd800) << 10) + (lo - 0xdc00);
                        i += 6;
                    } else {
                        cp = 0xfffd;
                    }
                } else if (0xd800..0xe000).contains(&cp) {
                    cp = 0xfffd;
                }
                if cp == 0 {
                    cp = 0xfffd; // no NUL inside texts
                }
                o += put_utf8(&mut d[o..], cp);
            }
            _ => {
                d[o] = e;
                o += 1;
            }
        }
        i += 1;
    }
    o
}

/// The text of a string token without escapes, in the arena (NULL if not a string).
///
/// # Safety
/// `j` was filled by `vj_parse`. The caller frees the result with `sm_free`.
#[no_mangle]
pub unsafe extern "C" fn vj_str(j: *const Vj, tok: c_int) -> *mut c_char {
    if vj_type(j, tok) != VJ_STR {
        return ptr::null_mut();
    }
    let jr = &*j;
    let t = jr.tok(tok);
    let n = (t.end - t.start) as usize;
    let d = sm_alloc(n + 1).cast::<u8>();
    if d.is_null() {
        return ptr::null_mut();
    }
    let src = std::slice::from_raw_parts((jr.s as *const u8).add(t.start as usize), n);
    let out = std::slice::from_raw_parts_mut(d, n + 1);
    let w = unescape(src, out);
    out[w] = 0;
    d.cast()
}

/// A bounded copy of a string token (cut on a UTF-8 boundary); returns the length.
///
/// # Safety
/// `j` was filled by `vj_parse`; `buf` has room for `n` bytes.
#[no_mangle]
pub unsafe extern "C" fn vj_strbuf(j: *const Vj, tok: c_int, buf: *mut c_char, n: usize) -> usize {
    if n == 0 {
        return 0;
    }
    *buf = 0;
    let d = vj_str(j, tok);
    if d.is_null() {
        return 0;
    }
    let bytes = CStr::from_ptr(d).to_bytes();
    let mut l = bytes.len();
    if l >= n {
        // truncate without splitting a UTF-8 character
        l = n - 1;
        while l > 0 && bytes[l] & 0xc0 == 0x80 {
            l -= 1;
        }
    }
    ptr::copy_nonoverlapping(bytes.as_ptr(), buf.cast::<u8>(), l);
    *buf.add(l) = 0;
    sm_free(d.cast());
    l
}

/// The number of a NUM token, `def` for anything else (or a value that is not finite).
///
/// # Safety
/// `j` was filled by `vj_parse`.
#[no_mangle]
pub unsafe extern "C" fn vj_num(j: *const Vj, tok: c_int, def: f64) -> f64 {
    if vj_type(j, tok) != VJ_NUM {
        return def;
    }
    let jr = &*j;
    let t = jr.tok(tok);
    let n = (t.end - t.start) as usize;
    let mut b = [0u8; 64];
    if n >= b.len() {
        return def;
    }
    ptr::copy_nonoverlapping((jr.s as *const u8).add(t.start as usize), b.as_mut_ptr(), n);
    let v = libc::strtod(b.as_ptr().cast(), ptr::null_mut());
    if v.is_finite() {
        v
    } else {
        def
    }
}

/// The boolean of a TRUE/FALSE token, `def` for anything else.
///
/// # Safety
/// `j` was filled by `vj_parse`.
#[no_mangle]
pub unsafe extern "C" fn vj_bool(j: *const Vj, tok: c_int, def: c_int) -> c_int {
    match vj_type(j, tok) {
        VJ_TRUE => 1,
        VJ_FALSE => 0,
        _ => def,
    }
}

/// `vj_str` of the value of `key`.
///
/// # Safety
/// As `vj_get` and `vj_str`.
#[no_mangle]
pub unsafe extern "C" fn vj_gets(j: *const Vj, obj: c_int, key: *const c_char) -> *mut c_char {
    vj_str(j, vj_get(j, obj, key))
}

/// `vj_strbuf` of the value of `key` (an empty string if there is none).
///
/// # Safety
/// As `vj_get` and `vj_strbuf`.
#[no_mangle]
pub unsafe extern "C" fn vj_getsbuf(j: *const Vj, obj: c_int, key: *const c_char, buf: *mut c_char, n: usize) -> usize {
    let k = vj_get(j, obj, key);
    if k < 0 {
        if n != 0 {
            *buf = 0;
        }
        return 0;
    }
    vj_strbuf(j, k, buf, n)
}

/// `vj_num` of the value of `key`.
///
/// # Safety
/// As `vj_get` and `vj_num`.
#[no_mangle]
pub unsafe extern "C" fn vj_getn(j: *const Vj, obj: c_int, key: *const c_char, def: f64) -> f64 {
    vj_num(j, vj_get(j, obj, key), def)
}

/// `vj_bool` of the value of `key`.
///
/// # Safety
/// As `vj_get` and `vj_bool`.
#[no_mangle]
pub unsafe extern "C" fn vj_getb(j: *const Vj, obj: c_int, key: *const c_char, def: c_int) -> c_int {
    vj_bool(j, vj_get(j, obj, key), def)
}

// ================= writer =================

/// # Safety
/// `b` is writable.
#[no_mangle]
pub unsafe extern "C" fn vb_init(b: *mut VjB) {
    ptr::write_bytes(b, 0, 1);
    (*b).first[0] = 1;
}

/// Wipes and frees the buffer.
///
/// # Safety
/// `b` was initialized with `vb_init`.
#[no_mangle]
pub unsafe extern "C" fn vb_free(b: *mut VjB) {
    sm_free((*b).p.cast());
    ptr::write_bytes(b, 0, 1);
}

unsafe fn grow(b: *mut VjB, extra: usize) -> bool {
    let b = &mut *b;
    if b.oom != 0 {
        return false;
    }
    if b.n + extra + 1 <= b.cap {
        return true;
    }
    let mut nc = if b.cap != 0 { b.cap } else { 256 };
    while nc < b.n + extra + 1 {
        nc *= 2;
    }
    let p = sm_realloc(b.p.cast(), nc).cast::<c_char>();
    if p.is_null() {
        b.oom = 1;
        return false;
    }
    b.p = p;
    b.cap = nc;
    true
}

/// Appends `n` raw bytes.
///
/// # Safety
/// `b` was initialized; `s` covers `n` bytes.
#[no_mangle]
pub unsafe extern "C" fn vb_rawn(b: *mut VjB, s: *const c_char, n: usize) {
    if !grow(b, n) {
        return;
    }
    if n != 0 {
        ptr::copy_nonoverlapping(s, (*b).p.add((*b).n), n);
    }
    (*b).n += n;
    *(*b).p.add((*b).n) = 0;
}

/// Appends a NUL-terminated string as is.
///
/// # Safety
/// As `vb_rawn`; `s` is NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn vb_raw(b: *mut VjB, s: *const c_char) {
    vb_rawn(b, s, libc::strlen(s));
}

/// Appends `n` bytes as a JSON string (escaped; stray bytes become U+FFFD); NULL gives `null`.
///
/// # Safety
/// As `vb_rawn`; `s` may be NULL.
#[no_mangle]
pub unsafe extern "C" fn vb_strn(b: *mut VjB, s: *const c_char, n: usize) {
    if s.is_null() {
        vb_raw(b, c"null".as_ptr());
        return;
    }
    if !grow(b, n * 6 + 2) {
        return;
    }
    let src = std::slice::from_raw_parts(s as *const u8, n);
    let mut d = (*b).p.add((*b).n) as *mut u8;
    let mut put = |bytes: &[u8]| {
        ptr::copy_nonoverlapping(bytes.as_ptr(), d, bytes.len());
        d = d.add(bytes.len());
    };
    put(b"\"");
    let mut i = 0;
    while i < n {
        let c = src[i];
        if c == b'"' || c == b'\\' {
            put(&[b'\\', c]);
        } else if c == b'\n' {
            put(b"\\n");
        } else if c == b'\r' {
            put(b"\\r");
        } else if c == b'\t' {
            put(b"\\t");
        } else if c < 0x20 || c == 0x7f {
            const HEX: &[u8; 16] = b"0123456789abcdef";
            put(&[b'\\', b'u', b'0', b'0', HEX[(c >> 4) as usize], HEX[(c & 15) as usize]]);
        } else if c >= 0x80 {
            // valid UTF-8 passes through as-is; a stray byte is replaced by U+FFFD
            let len = if (0xf0..0xf5).contains(&c) {
                4
            } else if c >= 0xe0 {
                3
            } else if (0xc2..0xe0).contains(&c) {
                2
            } else {
                0
            };
            let mut ok = len != 0 && i + len <= n;
            let mut k = 1;
            while ok && k < len {
                if src[i + k] & 0xc0 != 0x80 {
                    ok = false;
                }
                k += 1;
            }
            if ok {
                put(&src[i..i + len]);
                i += len - 1;
            } else {
                put(b"\xef\xbf\xbd");
            }
        } else {
            put(&[c]);
        }
        i += 1;
    }
    put(b"\"");
    (*b).n = d.offset_from((*b).p as *mut u8) as usize;
    *(*b).p.add((*b).n) = 0;
}

/// `vb_strn` of a NUL-terminated string (NULL gives `null`).
///
/// # Safety
/// As `vb_strn`.
#[no_mangle]
pub unsafe extern "C" fn vb_str(b: *mut VjB, s: *const c_char) {
    vb_strn(b, s, if s.is_null() { 0 } else { libc::strlen(s) });
}

/// A number: an integer when it is one (and small), else `%.17g`; non-finite values are 0.
///
/// # Safety
/// `b` was initialized.
#[no_mangle]
pub unsafe extern "C" fn vb_num(b: *mut VjB, v: f64) {
    let mut t = [0 as c_char; 40];
    let v = if v.is_finite() { v } else { 0.0 };
    if v == (v as i64) as f64 && v.abs() < 9e15 {
        libc::snprintf(t.as_mut_ptr(), t.len(), c"%lld".as_ptr(), v as i64 as libc::c_longlong);
    } else {
        libc::snprintf(t.as_mut_ptr(), t.len(), c"%.17g".as_ptr(), v);
    }
    vb_raw(b, t.as_ptr());
}

/// # Safety
/// `b` was initialized.
#[no_mangle]
pub unsafe extern "C" fn vb_int(b: *mut VjB, v: i64) {
    let mut t = [0 as c_char; 24];
    libc::snprintf(t.as_mut_ptr(), t.len(), c"%lld".as_ptr(), v as libc::c_longlong);
    vb_raw(b, t.as_ptr());
}

/// A comma, unless this is the first item of the level.
///
/// # Safety
/// `b` was initialized.
#[no_mangle]
pub unsafe extern "C" fn vb_sep(b: *mut VjB) {
    let d = if (*b).depth < 63 { (*b).depth } else { 63 } as usize;
    if (*b).first[d] == 0 {
        vb_raw(b, c",".as_ptr());
    }
    (*b).first[d] = 0;
}

/// Opens `{` or `[` and starts a level.
///
/// # Safety
/// `b` was initialized.
#[no_mangle]
pub unsafe extern "C" fn vb_open(b: *mut VjB, c: c_char) {
    let s = [c, 0];
    vb_raw(b, s.as_ptr());
    if (*b).depth < 63 {
        (*b).depth += 1;
    }
    (*b).first[(*b).depth as usize] = 1;
}

/// Closes `}` or `]` and ends the level.
///
/// # Safety
/// `b` was initialized.
#[no_mangle]
pub unsafe extern "C" fn vb_close(b: *mut VjB, c: c_char) {
    let s = [c, 0];
    vb_raw(b, s.as_ptr());
    if (*b).depth > 0 {
        (*b).depth -= 1;
    }
}

/// `vb_sep`, the key as a string and a colon.
///
/// # Safety
/// As `vb_str`.
#[no_mangle]
pub unsafe extern "C" fn vb_key(b: *mut VjB, k: *const c_char) {
    vb_sep(b);
    vb_str(b, k);
    vb_raw(b, c":".as_ptr());
}

/// # Safety
/// As `vb_key` and `vb_str`.
#[no_mangle]
pub unsafe extern "C" fn vb_ks(b: *mut VjB, k: *const c_char, v: *const c_char) {
    vb_key(b, k);
    vb_str(b, v);
}

/// # Safety
/// As `vb_key` and `vb_num`.
#[no_mangle]
pub unsafe extern "C" fn vb_kn(b: *mut VjB, k: *const c_char, v: f64) {
    vb_key(b, k);
    vb_num(b, v);
}

/// # Safety
/// As `vb_key` and `vb_int`.
#[no_mangle]
pub unsafe extern "C" fn vb_ki(b: *mut VjB, k: *const c_char, v: i64) {
    vb_key(b, k);
    vb_int(b, v);
}

/// # Safety
/// As `vb_key`.
#[no_mangle]
pub unsafe extern "C" fn vb_kb(b: *mut VjB, k: *const c_char, v: c_int) {
    vb_key(b, k);
    vb_raw(b, if v != 0 { c"true".as_ptr() } else { c"false".as_ptr() });
}

// ================= base64 =================

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Base64 (RFC 4648, padded) of `n` bytes, NUL-terminated, in the arena.
///
/// # Safety
/// `input` covers `n` bytes. The caller frees the result with `sm_free`.
#[no_mangle]
pub unsafe extern "C" fn b64_encode(input: *const u8, n: usize) -> *mut c_char {
    let o = sm_alloc(n.div_ceil(3) * 4 + 1).cast::<u8>();
    if o.is_null() {
        return ptr::null_mut();
    }
    let inp = if n == 0 { &[][..] } else { std::slice::from_raw_parts(input, n) };
    let mut k = 0;
    let mut i = 0;
    while i < n {
        let v = (inp[i] as u32) << 16
            | if i + 1 < n { (inp[i + 1] as u32) << 8 } else { 0 }
            | if i + 2 < n { inp[i + 2] as u32 } else { 0 };
        *o.add(k) = B64[(v >> 18 & 63) as usize];
        *o.add(k + 1) = B64[(v >> 12 & 63) as usize];
        *o.add(k + 2) = if i + 1 < n { B64[(v >> 6 & 63) as usize] } else { b'=' };
        *o.add(k + 3) = if i + 2 < n { B64[(v & 63) as usize] } else { b'=' };
        k += 4;
        i += 3;
    }
    *o.add(k) = 0;
    o.cast()
}

/// Decodes base64 (also base64url; white space and `=` are skipped); NULL on any other character.
///
/// # Safety
/// `input` covers `n` bytes; `outlen` is writable. The caller frees the result with `sm_free`.
#[no_mangle]
pub unsafe extern "C" fn b64_decode(input: *const c_char, n: usize, outlen: *mut usize) -> *mut u8 {
    let o = sm_alloc(n / 4 * 3 + 3).cast::<u8>();
    if o.is_null() {
        return ptr::null_mut();
    }
    let inp = if n == 0 { &[][..] } else { std::slice::from_raw_parts(input as *const u8, n) };
    let mut acc = 0u32;
    let mut bits = 0;
    let mut k = 0;
    for &c in inp {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => {
                sm_free(o.cast());
                return ptr::null_mut();
            }
        };
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            *o.add(k) = (acc >> bits) as u8;
            k += 1;
        }
    }
    *outlen = k;
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    struct Doc(Vj);
    impl Doc {
        fn new(s: &[u8]) -> Option<Doc> {
            let mut j = Vj::zero();
            (unsafe { vj_parse(&mut j, s.as_ptr().cast(), s.len()) } == 0).then_some(Doc(j))
        }
        fn get(&self, obj: c_int, key: &str) -> c_int {
            let k = CString::new(key).unwrap();
            unsafe { vj_get(&self.0, obj, k.as_ptr()) }
        }
        fn text(&self, tok: c_int) -> Option<Vec<u8>> {
            unsafe {
                let p = vj_str(&self.0, tok);
                if p.is_null() {
                    return None;
                }
                let v = CStr::from_ptr(p).to_bytes().to_vec();
                sm_free(p.cast());
                Some(v)
            }
        }
    }
    impl Drop for Doc {
        fn drop(&mut self) {
            unsafe { vj_free(&mut self.0) }
        }
    }

    #[test]
    fn walks_objects_and_arrays() {
        let d = Doc::new(br#" {"a":1,"b":[10,20,{"c":"d"}],"e":null,"f":true,"g":false} "#).unwrap();
        assert_eq!(unsafe { vj_type(&d.0, 0) }, VJ_OBJ);
        let b = d.get(0, "b");
        assert_eq!(unsafe { vj_type(&d.0, b) }, VJ_ARR);
        assert_eq!(unsafe { d.0.count(b) }, 3);
        let third = unsafe { vj_at(&d.0, b, 2) };
        assert_eq!(d.text(d.get(third, "c")).unwrap(), b"d");
        assert_eq!(unsafe { vj_at(&d.0, b, 3) }, -1);
        assert_eq!(unsafe { vj_at(&d.0, b, -1) }, -1);
        assert_eq!(d.get(0, "zz"), -1);
        assert_eq!(unsafe { vj_type(&d.0, d.get(0, "e")) }, VJ_NULL);
        let f = CString::new("f").unwrap();
        let g = CString::new("g").unwrap();
        let e = CString::new("e").unwrap();
        unsafe {
            assert_eq!(vj_getb(&d.0, 0, f.as_ptr(), 9), 1);
            assert_eq!(vj_getb(&d.0, 0, g.as_ptr(), 9), 0);
            assert_eq!(vj_getb(&d.0, 0, e.as_ptr(), 9), 9);
            assert_eq!(vj_getn(&d.0, 0, c"a".as_ptr(), -1.0), 1.0);
            assert_eq!(vj_getn(&d.0, 0, c"f".as_ptr(), -1.0), -1.0);
            assert_eq!(vj_type(&d.0, -1), 0);
            assert_eq!(vj_type(&d.0, 999), 0);
        }
    }

    #[test]
    fn strings_are_unescaped() {
        let d = Doc::new(br#"["a\nb\"\\\/\b\f\r\t", "\u00e9\u20ac\ud83d\ude00", "\ud800", "\ud800x", "\udc00", "\u0000"]"#).unwrap();
        let at = |i| unsafe { vj_at(&d.0, 0, i) };
        assert_eq!(d.text(at(0)).unwrap(), b"a\nb\"\\/\x08\x0c\r\t");
        assert_eq!(d.text(at(1)).unwrap(), "é€😀".as_bytes());
        assert_eq!(d.text(at(2)).unwrap(), "\u{fffd}".as_bytes()); // lone high surrogate
        assert_eq!(d.text(at(3)).unwrap(), "\u{fffd}x".as_bytes());
        assert_eq!(d.text(at(4)).unwrap(), "\u{fffd}".as_bytes()); // lone low surrogate
        assert_eq!(d.text(at(5)).unwrap(), "\u{fffd}".as_bytes()); // no NUL inside texts
        assert!(d.text(0).is_none()); // not a string
    }

    #[test]
    fn a_backslash_before_a_nul_is_accepted_like_the_c_reader_does() {
        // strchr("...", 0) finds the terminator, so the C parser took `\` + NUL as an escape
        let d = Doc::new(b"[\"a\\\0b\"]").unwrap();
        assert_eq!(d.text(1).unwrap(), b"a"); // the NUL ends the C string
    }

    #[test]
    fn key_comparison_sees_through_escapes() {
        let d = Doc::new(br#"{"k\u0065y":"v","key":"w"}"#).unwrap();
        let k = d.get(0, "key");
        assert_eq!(d.text(k).unwrap(), b"v"); // the first match wins
        assert_eq!(unsafe { vj_streq(&d.0, 1, c"key".as_ptr()) }, 1);
        assert_eq!(unsafe { vj_streq(&d.0, 1, c"ke".as_ptr()) }, 0);
        assert_eq!(unsafe { vj_streq(&d.0, 0, c"key".as_ptr()) }, 0); // not a string
    }

    #[test]
    fn strict_syntax_is_enforced() {
        for bad in [
            &b""[..], b"[1,]", b"{\"a\":}", b"{a:1}", b"[01]", b"[1.]", b"[1e]", b"[-]", b"\"\\x\"", b"\"\\u12\"",
            b"\"a\nb\"", b"[1] 2", b"nul", b"tru", b"{\"a\" 1}", b"[1 2]", b"'a'", b"\"abc", b"+1",
        ] {
            assert!(Doc::new(bad).is_none(), "{:?}", String::from_utf8_lossy(bad));
        }
        for good in [&b"0"[..], b"-0", b"1.5e+10", b"  [ ]  ", b"{ }", b"\"\"", b"[[],{}]"] {
            assert!(Doc::new(good).is_some(), "{:?}", String::from_utf8_lossy(good));
        }
    }

    #[test]
    fn nesting_is_limited_to_64_levels() {
        let nest = |d: usize| [vec![b'['; d], vec![b']'; d]].concat();
        assert!(Doc::new(&nest(64)).is_some());
        assert!(Doc::new(&nest(65)).is_none());
    }

    #[test]
    fn a_failed_parse_leaves_nothing_allocated() {
        let mut j = Vj::zero();
        let bad = b"[1,2,";
        assert_eq!(unsafe { vj_parse(&mut j, bad.as_ptr().cast(), bad.len()) }, -1);
        assert!(j.t.is_null() && j.n == 0 && j.cap == 0);
        assert_eq!(j.len, bad.len());
    }

    #[test]
    fn many_tokens_grow_the_array() {
        let mut s = String::from("[");
        for i in 0..5000 {
            s.push_str(&format!("{i},"));
        }
        s.push_str("0]");
        let d = Doc::new(s.as_bytes()).unwrap();
        assert_eq!(d.0.n, 5002);
        assert_eq!(unsafe { d.0.count(0) }, 5001);
    }

    #[test]
    fn bounded_copies_never_split_a_character() {
        let d = Doc::new("\"aé€\"".as_bytes()).unwrap();
        let mut buf = [0x55 as c_char; 16];
        let mut cut = |n: usize| unsafe {
            let l = vj_strbuf(&d.0, 0, buf.as_mut_ptr(), n);
            (l, CStr::from_ptr(buf.as_ptr()).to_bytes().to_vec())
        };
        assert_eq!(cut(0).0, 0);
        assert_eq!(cut(1), (0, b"".to_vec()));
        assert_eq!(cut(2), (1, b"a".to_vec()));
        assert_eq!(cut(3), (1, b"a".to_vec())); // "é" needs 2 bytes
        assert_eq!(cut(4), (3, "aé".as_bytes().to_vec()));
        assert_eq!(cut(5), (3, "aé".as_bytes().to_vec())); // "€" needs 3
        assert_eq!(cut(8), (6, "aé€".as_bytes().to_vec()));
    }

    #[test]
    fn numbers_fall_back_to_the_default_when_not_finite_or_long() {
        let d = Doc::new(br#"[1e999, 12.5, -3, 1234567890123456789012345678901234567890123456789012345678901234567890]"#).unwrap();
        let num = |i| unsafe { vj_num(&d.0, vj_at(&d.0, 0, i), -7.0) };
        assert_eq!(num(0), -7.0);
        assert_eq!(num(1), 12.5);
        assert_eq!(num(2), -3.0);
        assert_eq!(num(3), -7.0); // 70 characters: over the 63 it copies
        assert_eq!(unsafe { vj_num(&d.0, 0, 5.0) }, 5.0); // an array is not a number
    }

    fn written(f: impl FnOnce(*mut VjB)) -> String {
        unsafe {
            let mut b: VjB = mem::zeroed();
            vb_init(&mut b);
            f(&mut b);
            let s = if b.p.is_null() { String::new() } else { CStr::from_ptr(b.p).to_string_lossy().into_owned() };
            vb_free(&mut b);
            assert!(b.p.is_null() && b.n == 0 && b.cap == 0);
            s
        }
    }

    #[test]
    fn the_writer_places_commas() {
        let s = written(|b| unsafe {
            vb_open(b, b'{' as c_char);
            vb_ks(b, c"a".as_ptr(), c"x".as_ptr());
            vb_ki(b, c"b".as_ptr(), -5);
            vb_kn(b, c"c".as_ptr(), 1.5);
            vb_kb(b, c"d".as_ptr(), 2);
            vb_key(b, c"e".as_ptr());
            vb_open(b, b'[' as c_char);
            vb_sep(b);
            vb_int(b, 1);
            vb_sep(b);
            vb_str(b, ptr::null());
            vb_close(b, b']' as c_char);
            vb_close(b, b'}' as c_char);
        });
        assert_eq!(s, r#"{"a":"x","b":-5,"c":1.5,"d":true,"e":[1,null]}"#);
    }

    #[test]
    fn writer_escapes_and_replaces_stray_bytes() {
        let s = written(|b| unsafe {
            let raw = b"q\"\\\n\r\t\x01\x7f\xc3\xa9\xe2\x82\xac\xf0\x9f\x98\x80 \xff \xc3 \xe2\x82 \xc0\x80";
            vb_strn(b, raw.as_ptr().cast(), raw.len());
        });
        assert_eq!(
            s,
            "\"q\\\"\\\\\\n\\r\\t\\u0001\\u007fé€😀 \u{fffd} \u{fffd} \u{fffd}\u{fffd} \u{fffd}\u{fffd}\""
        );
    }

    #[test]
    fn writer_numbers() {
        let n = |v: f64| written(|b| unsafe { vb_num(b, v) });
        assert_eq!(n(0.0), "0");
        assert_eq!(n(-42.0), "-42");
        assert_eq!(n(1e15), "1000000000000000");
        assert_eq!(n(9e15), "9000000000000000");
        assert_eq!(n(0.1), "0.10000000000000001");
        assert_eq!(n(f64::NAN), "0");
        assert_eq!(n(f64::INFINITY), "0");
        assert_eq!(n(1e300), "1.0000000000000001e+300");
    }

    #[test]
    fn nesting_deeper_than_the_table_does_not_overflow() {
        let s = written(|b| unsafe {
            for _ in 0..100 {
                vb_open(b, b'[' as c_char);
            }
            vb_int(b, 1);
            for _ in 0..100 {
                vb_close(b, b']' as c_char);
            }
        });
        assert_eq!(s.matches('[').count(), 100);
    }

    #[test]
    fn writer_grows_past_its_first_block() {
        let s = written(|b| unsafe {
            let big = vec![b'x'; 5000];
            vb_strn(b, big.as_ptr().cast(), big.len());
        });
        assert_eq!(s.len(), 5002);
    }

    #[test]
    fn base64_round_trips_and_accepts_the_url_alphabet() {
        unsafe {
            for n in 0..40usize {
                let data: Vec<u8> = (0..n).map(|i| (i * 37 + 11) as u8).collect();
                let e = b64_encode(data.as_ptr(), n);
                let enc = CStr::from_ptr(e).to_bytes().to_vec();
                assert_eq!(enc.len(), n.div_ceil(3) * 4);
                let mut l = 0usize;
                let d = b64_decode(e, enc.len(), &mut l);
                assert_eq!(std::slice::from_raw_parts(d, l), &data[..]);
                sm_free(e.cast());
                sm_free(d.cast());
            }
            let e = b64_encode(b"Man".as_ptr(), 3);
            assert_eq!(CStr::from_ptr(e).to_bytes(), b"TWFu");
            sm_free(e.cast());
            let e = b64_encode(b"Ma".as_ptr(), 2);
            assert_eq!(CStr::from_ptr(e).to_bytes(), b"TWE=");
            sm_free(e.cast());
            let mut l = 0usize;
            let url = b"-_-_ \n=";
            let d = b64_decode(url.as_ptr().cast(), url.len(), &mut l);
            assert_eq!(std::slice::from_raw_parts(d, l), &[0xfb, 0xff, 0xbf]);
            sm_free(d.cast());
            assert!(b64_decode(b"ab!d".as_ptr().cast(), 4, &mut l).is_null());
        }
    }
}
