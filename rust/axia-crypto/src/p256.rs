//! Rust port of `server/src/vault/p256.c` with the C ABI of `p256.h`: NIST P-256 reduced to what
//! CTAP2 needs — the ECDH of PIN protocol 1 and of the hmac-secret extension. There is no ECDSA.
//!
//! The arithmetic is the C one, step by step, so the results are bit-identical: Montgomery
//! multiplication with 32-bit words (for the prime p), projective coordinates with the complete
//! formulas of Renes–Costello–Batina (2016, algorithm 4, a = -3: no special cases for infinity
//! or P = Q) and a Montgomery ladder with a branch-free conditional swap. Scalars and
//! coordinates are 32-byte big-endian.
//!
//! Nothing here allocates and there is no global state: the Montgomery constants are rebuilt on
//! the stack for every call (about 512 additions, noise next to the 256 ladder steps). Secrets
//! (the private scalar's working copy, the ladder points, the shared point) are wiped on exit.
use crate::vcrypto::vc_random;
use std::os::raw::{c_int, c_void};
use std::slice;
use zeroize::Zeroize;

/// A 256-bit integer, little-endian 32-bit words.
type Fe = [u32; 8];

const P_WORDS: Fe = [0xffffffff, 0xffffffff, 0xffffffff, 0x00000000, 0x00000000, 0x00000000, 0x00000001, 0xffffffff];
const N_WORDS: Fe = [0xfc632551, 0xf3b9cac2, 0xa7179e84, 0xbce6faad, 0xffffffff, 0xffffffff, 0x00000000, 0xffffffff];
const B_BYTES: [u8; 32] = [
    0x5a, 0xc6, 0x35, 0xd8, 0xaa, 0x3a, 0x93, 0xe7, 0xb3, 0xeb, 0xbd, 0x55, 0x76, 0x98, 0x86, 0xbc,
    0x65, 0x1d, 0x06, 0xb0, 0xcc, 0x53, 0xb0, 0xf6, 0x3b, 0xce, 0x3c, 0x3e, 0x27, 0xd2, 0x60, 0x4b,
];
const GX: [u8; 32] = [
    0x6b, 0x17, 0xd1, 0xf2, 0xe1, 0x2c, 0x42, 0x47, 0xf8, 0xbc, 0xe6, 0xe5, 0x63, 0xa4, 0x40, 0xf2,
    0x77, 0x03, 0x7d, 0x81, 0x2d, 0xeb, 0x33, 0xa0, 0xf4, 0xa1, 0x39, 0x45, 0xd8, 0x98, 0xc2, 0x96,
];
const GY: [u8; 32] = [
    0x4f, 0xe3, 0x42, 0xe2, 0xfe, 0x1a, 0x7f, 0x9b, 0x8e, 0xe7, 0xeb, 0x4a, 0x7c, 0x0f, 0x9e, 0x16,
    0x2b, 0xce, 0x33, 0x57, 0x6b, 0x31, 0x5e, 0xce, 0xcb, 0xb6, 0x40, 0x68, 0x37, 0xbf, 0x51, 0xf5,
];

fn from_bytes(b: &[u8; 32]) -> Fe {
    let mut r = [0u32; 8];
    for (i, w) in r.iter_mut().enumerate() {
        let o = 28 - 4 * i;
        *w = u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    }
    r
}

fn to_bytes(a: &Fe) -> [u8; 32] {
    let mut b = [0u8; 32];
    for (i, w) in a.iter().enumerate() {
        let o = 28 - 4 * i;
        b[o..o + 4].copy_from_slice(&w.to_be_bytes());
    }
    b
}

/// r = a - b; returns the borrow (0 or 1).
fn sub_raw(r: &mut Fe, a: &Fe, b: &Fe) -> u32 {
    let mut borrow = 0u64;
    for i in 0..8 {
        let d = (a[i] as u64).wrapping_sub(b[i] as u64).wrapping_sub(borrow);
        r[i] = d as u32;
        borrow = (d >> 63) & 1;
    }
    borrow as u32
}

fn add_raw(r: &mut Fe, a: &Fe, b: &Fe) -> u32 {
    let mut c = 0u64;
    for i in 0..8 {
        c += a[i] as u64 + b[i] as u64;
        r[i] = c as u32;
        c >>= 32;
    }
    c as u32
}

/// r = sel ? a : b, branch-free.
fn cmov(r: &mut Fe, a: &Fe, b: &Fe, sel: u32) {
    let m = 0u32.wrapping_sub(sel & 1);
    for i in 0..8 {
        r[i] = (a[i] & m) | (b[i] & !m);
    }
}

/// The field of the prime p with its Montgomery constants (R = 2^256).
struct Field {
    m: Fe,
    minv: u32,
    r2: Fe,
    one: Fe,
    /// The curve's b, in Montgomery form.
    b: Fe,
}

impl Field {
    fn new() -> Field {
        let m = P_WORDS;
        let mut inv = 1u32;
        for _ in 0..5 {
            inv = inv.wrapping_mul(2u32.wrapping_sub(m[0].wrapping_mul(inv)));
        }
        let mut f = Field { m, minv: 0u32.wrapping_sub(inv), r2: [0; 8], one: [0; 8], b: [0; 8] };
        let mut x: Fe = [1, 0, 0, 0, 0, 0, 0, 0];
        for _ in 0..512 {
            let y = x;
            x = f.add(&x, &y); // 2^512 mod m = R^2
        }
        f.r2 = x;
        f.one = f.mul(&[1, 0, 0, 0, 0, 0, 0, 0], &f.r2); // R mod m
        let b = from_bytes(&B_BYTES);
        f.b = f.mul(&b, &f.r2);
        f
    }

    fn add(&self, a: &Fe, b: &Fe) -> Fe {
        let (mut s, mut t, mut r) = ([0; 8], [0; 8], [0; 8]);
        let c = add_raw(&mut s, a, b);
        let br = sub_raw(&mut t, &s, &self.m);
        cmov(&mut r, &t, &s, c | (br ^ 1));
        r
    }

    fn sub(&self, a: &Fe, b: &Fe) -> Fe {
        let (mut s, mut t, mut r) = ([0; 8], [0; 8], [0; 8]);
        let br = sub_raw(&mut s, a, b);
        add_raw(&mut t, &s, &self.m);
        cmov(&mut r, &t, &s, br);
        r
    }

    /// Montgomery multiplication (CIOS): a*b*R^-1 mod m.
    fn mul(&self, a: &Fe, b: &Fe) -> Fe {
        let mut t = [0u32; 10];
        for &bi in b.iter() {
            let mut c = 0u64;
            for j in 0..8 {
                c = t[j] as u64 + a[j] as u64 * bi as u64 + (c >> 32);
                t[j] = c as u32;
            }
            c = t[8] as u64 + (c >> 32);
            t[8] = c as u32;
            t[9] = (c >> 32) as u32;
            let mq = t[0].wrapping_mul(self.minv);
            c = t[0] as u64 + mq as u64 * self.m[0] as u64;
            for j in 1..8 {
                c = t[j] as u64 + mq as u64 * self.m[j] as u64 + (c >> 32);
                t[j - 1] = c as u32;
            }
            c = t[8] as u64 + (c >> 32);
            t[7] = c as u32;
            t[8] = t[9].wrapping_add((c >> 32) as u32);
        }
        let lo: Fe = [t[0], t[1], t[2], t[3], t[4], t[5], t[6], t[7]];
        let mut u = [0u32; 8];
        let br = sub_raw(&mut u, &lo, &self.m);
        let mut r = [0u32; 8];
        cmov(&mut r, &u, &lo, t[8] | (br ^ 1));
        t.zeroize();
        r
    }

    fn to_mont(&self, a: &Fe) -> Fe {
        self.mul(a, &self.r2)
    }
    fn from_mont(&self, a: &Fe) -> Fe {
        self.mul(a, &[1, 0, 0, 0, 0, 0, 0, 0])
    }

    /// a^(p-2) (the exponent is public).
    fn inv(&self, a: &Fe) -> Fe {
        let mut e = [0u32; 8];
        sub_raw(&mut e, &P_WORDS, &[2, 0, 0, 0, 0, 0, 0, 0]);
        let mut acc = self.one;
        for i in (0..256).rev() {
            acc = self.mul(&acc, &acc);
            if (e[i / 32] >> (i % 32)) & 1 != 0 {
                acc = self.mul(&acc, a);
            }
        }
        acc
    }
}

fn is_zero(a: &Fe) -> bool {
    a.iter().fold(0u32, |z, w| z | w) == 0
}

/// 1 if a < m.
fn lt(a: &Fe, m: &Fe) -> bool {
    let mut t = [0u32; 8];
    sub_raw(&mut t, a, m) != 0
}

/// A projective point (X:Y:Z), Montgomery form.
#[derive(Clone, Copy)]
struct Pt {
    x: Fe,
    y: Fe,
    z: Fe,
}

impl Zeroize for Pt {
    fn zeroize(&mut self) {
        self.x.zeroize();
        self.y.zeroize();
        self.z.zeroize();
    }
}

/// Complete addition (RCB 2016, algorithm 4), the same sequence of operations as the C code.
fn pt_add(f: &Field, p1: &Pt, p2: &Pt) -> Pt {
    let t0 = f.mul(&p1.x, &p2.x);
    let t1 = f.mul(&p1.y, &p2.y);
    let t2 = f.mul(&p1.z, &p2.z);
    let t3 = f.add(&p1.x, &p1.y);
    let t4 = f.add(&p2.x, &p2.y);
    let t3 = f.mul(&t3, &t4);
    let t4 = f.add(&t0, &t1);
    let t3 = f.sub(&t3, &t4);
    let t4 = f.add(&p1.y, &p1.z);
    let x3 = f.add(&p2.y, &p2.z);
    let t4 = f.mul(&t4, &x3);
    let x3 = f.add(&t1, &t2);
    let t4 = f.sub(&t4, &x3);
    let x3 = f.add(&p1.x, &p1.z);
    let y3 = f.add(&p2.x, &p2.z);
    let x3 = f.mul(&x3, &y3);
    let y3 = f.add(&t0, &t2);
    let y3 = f.sub(&x3, &y3);
    let z3 = f.mul(&f.b, &t2);
    let x3 = f.sub(&y3, &z3);
    let z3 = f.add(&x3, &x3);
    let x3 = f.add(&x3, &z3);
    let z3 = f.sub(&t1, &x3);
    let x3 = f.add(&t1, &x3);
    let y3 = f.mul(&f.b, &y3);
    let t1 = f.add(&t2, &t2);
    let t2 = f.add(&t1, &t2);
    let y3 = f.sub(&y3, &t2);
    let y3 = f.sub(&y3, &t0);
    let t1 = f.add(&y3, &y3);
    let y3 = f.add(&t1, &y3);
    let t1 = f.add(&t0, &t0);
    let t0 = f.add(&t1, &t0);
    let t0 = f.sub(&t0, &t2);
    let t1 = f.mul(&t4, &y3);
    let t2 = f.mul(&t0, &y3);
    let y3 = f.mul(&x3, &z3);
    let y3 = f.add(&y3, &t2);
    let x3 = f.mul(&t3, &x3);
    let x3 = f.sub(&x3, &t1);
    let z3 = f.mul(&t4, &z3);
    let t1 = f.mul(&t3, &t0);
    let z3 = f.add(&z3, &t1);
    Pt { x: x3, y: y3, z: z3 }
}

fn pt_cswap(a: &mut Pt, b: &mut Pt, bit: u32) {
    let m = 0u32.wrapping_sub(bit & 1);
    for (wa, wb) in a.x.iter_mut().chain(a.y.iter_mut()).chain(a.z.iter_mut()).zip(
        b.x.iter_mut().chain(b.y.iter_mut()).chain(b.z.iter_mut()),
    ) {
        let t = (*wa ^ *wb) & m;
        *wa ^= t;
        *wb ^= t;
    }
}

/// k * p (k big-endian, 256 bits), Montgomery ladder.
fn pt_mul(f: &Field, k: &[u8; 32], p: &Pt) -> Pt {
    let mut r0 = Pt { x: [0; 8], y: f.one, z: [0; 8] }; // infinity (0:1:0)
    let mut r1 = *p;
    for i in (0..256).rev() {
        let bit = ((k[31 - i / 8] >> (i % 8)) & 1) as u32;
        pt_cswap(&mut r0, &mut r1, bit);
        r1 = pt_add(f, &r0, &r1);
        r0 = pt_add(f, &r0, &r0);
        pt_cswap(&mut r0, &mut r1, bit);
    }
    r1.zeroize();
    r0
}

/// Affine coordinates; `None` for infinity.
fn pt_affine(f: &Field, p: &Pt) -> Option<([u8; 32], [u8; 32])> {
    if is_zero(&p.z) {
        return None;
    }
    let zi = f.inv(&p.z);
    let ax = f.from_mont(&f.mul(&p.x, &zi));
    let ay = f.from_mont(&f.mul(&p.y, &zi));
    Some((to_bytes(&ax), to_bytes(&ay)))
}

/// (x, y) in affine form (bytes) → validated point.
fn pt_load(f: &Field, xb: &[u8; 32], yb: &[u8; 32]) -> Option<Pt> {
    let x = from_bytes(xb);
    let y = from_bytes(yb);
    if !lt(&x, &P_WORDS) || !lt(&y, &P_WORDS) {
        return None;
    }
    let xm = f.to_mont(&x);
    let ym = f.to_mont(&y);
    let l = f.mul(&ym, &ym); // y^2
    let t = f.mul(&xm, &xm);
    let rr = f.mul(&t, &xm); // x^3
    let t = f.add(&xm, &xm);
    let t = f.add(&t, &xm); // 3x
    let rr = f.sub(&rr, &t);
    let rr = f.add(&rr, &f.b); // x^3 - 3x + b
    let d = (0..8).fold(0u32, |d, i| d | (l[i] ^ rr[i]));
    if d != 0 {
        return None;
    }
    Some(Pt { x: xm, y: ym, z: f.one })
}

fn scalar_ok(k: &[u8; 32]) -> bool {
    let s = from_bytes(k);
    !is_zero(&s) && lt(&s, &N_WORDS)
}

// ---- safe API ----

/// True if (x, y) is a point on the curve (with x, y < p).
pub fn on_curve(x: &[u8; 32], y: &[u8; 32]) -> bool {
    pt_load(&Field::new(), x, y).is_some()
}

/// k * G in affine form; `None` for infinity. k may be any 256-bit number.
pub fn mul_base(k: &[u8; 32]) -> Option<([u8; 32], [u8; 32])> {
    let f = Field::new();
    let g = pt_load(&f, &GX, &GY)?;
    let mut r = pt_mul(&f, k, &g);
    let out = pt_affine(&f, &r);
    r.zeroize();
    out
}

/// Public key of `priv_key` (1 <= priv_key < n).
pub fn public(priv_key: &[u8; 32]) -> Option<([u8; 32], [u8; 32])> {
    if !scalar_ok(priv_key) {
        return None;
    }
    mul_base(priv_key)
}

/// x of priv_key * (px, py); `None` if the point is not on the curve or the result is infinity.
pub fn ecdh(priv_key: &[u8; 32], px: &[u8; 32], py: &[u8; 32]) -> Option<[u8; 32]> {
    if !scalar_ok(priv_key) {
        return None;
    }
    let f = Field::new();
    let q = pt_load(&f, px, py)?;
    let mut r = pt_mul(&f, priv_key, &q);
    let out = pt_affine(&f, &r).map(|(x, mut y)| {
        y.zeroize();
        x
    });
    r.zeroize();
    out
}

// ---- C ABI (server/src/vault/p256.h) ----

unsafe fn arr<'a>(p: *const u8) -> &'a [u8; 32] {
    &*(p as *const [u8; 32])
}

unsafe fn put(out: *mut u8, v: &[u8; 32]) {
    if !out.is_null() {
        slice::from_raw_parts_mut(out, 32).copy_from_slice(v);
    }
}

/// Random key pair (getrandom). 0 = ok.
#[no_mangle]
pub unsafe extern "C" fn p256_keypair(priv_key: *mut u8, x: *mut u8, y: *mut u8) -> c_int {
    if priv_key.is_null() {
        return -1;
    }
    for _ in 0..64 {
        if vc_random(priv_key as *mut c_void, 32) != 0 {
            return -1;
        }
        if scalar_ok(arr(priv_key)) {
            return p256_public(priv_key, x, y);
        }
    }
    -1
}

/// Public key of priv (1 <= priv < n). 0 = ok, -1 if priv is invalid.
#[no_mangle]
pub unsafe extern "C" fn p256_public(priv_key: *const u8, x: *mut u8, y: *mut u8) -> c_int {
    if priv_key.is_null() || !scalar_ok(arr(priv_key)) {
        return -1;
    }
    p256_mul_base(priv_key, x, y)
}

/// x of priv * (px, py). -1 if the point is not on the curve or the result is infinity.
#[no_mangle]
pub unsafe extern "C" fn p256_ecdh(priv_key: *const u8, px: *const u8, py: *const u8, shared_x: *mut u8) -> c_int {
    if priv_key.is_null() || px.is_null() || py.is_null() {
        return -1;
    }
    match ecdh(arr(priv_key), arr(px), arr(py)) {
        Some(mut z) => {
            put(shared_x, &z);
            z.zeroize();
            0
        }
        None => -1,
    }
}

/// 1 if (x, y) is a point on the curve (with x, y < p).
#[no_mangle]
pub unsafe extern "C" fn p256_on_curve(x: *const u8, y: *const u8) -> c_int {
    if x.is_null() || y.is_null() {
        return 0;
    }
    on_curve(arr(x), arr(y)) as c_int
}

/// For tests: k * G in affine form; -1 if it yields infinity.
#[no_mangle]
pub unsafe extern "C" fn p256_mul_base(k: *const u8, x: *mut u8, y: *mut u8) -> c_int {
    if k.is_null() {
        return -1;
    }
    match mul_base(arr(k)) {
        Some((ax, ay)) => {
            put(x, &ax);
            put(y, &ay);
            0
        }
        None => -1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(s: &str) -> [u8; 32] {
        let mut o = [0u8; 32];
        assert_eq!(s.len(), 64);
        for i in 0..32 {
            o[i] = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap();
        }
        o
    }

    // Same vectors as server/tests/ctap_test.c (test_p256).
    const ECDH: [[&str; 7]; 5] = [
        ["e7345e4dfe1500181b1d2863b7db19dcf358d41af25bef24707a70424007d218", "a39179a9978bfcad4ab237b97d403b60f1d4df456936364bbc91ae8d1f77da7c", "57aa5b7d0b3a282f791e8d4e96ad9a31c4cf585640b8458a6efefa201cdb1766", "97299f68bc9efa27f90a5934e0d8e4c0e34099c0b02f2f9d18478594a007ef88", "07b16bd47246dc0a286b5be8d2d17822deae2c577548f02d0f84a7b7be749e7e", "bb58e26c09249a6a4f12e08ce1a14af47f70cd3c604e5cc579b44d63fe394c82", "359761009157477986a649f762b8ea8520960e23a12e333b70e984544d313c05"],
        ["88779a5bebc8071c03709c424f7722adbd6d963944ff1893e4e5f6b2cc83cd4c", "ae1ba8d225f82bf1172839f2021f031a5aef6af3344a74add21535e3cb4ba3e2", "388291c4f877963b0e08b58977be5effffbbc474f4e79012b3238f41fb772f6b", "a09141d187f8020e0fbb77a5764f7238bf9f02bf36608d645f4471a7a6b016c4", "90455db08fa7bcc634aecce1c89359bd0395100068a84b66503badca1c3aee45", "c2d1f2b1570b2ab6e068f2d1a1633d159104da0fb3e450618c6ced013d0d5d9b", "e64e6b865a3448efa2db76a9152a2a32c8bd9ce4bbe613edcd27e7c9383f22ff"],
        ["39c0f8cfa669ddc5ae75504b1853bf2f4403858ed6665de4fd5f5c8c06c9172e", "2b1b84837d67df87db12151bb5d2470f2265fa5de46982059b3e9ff5bea1d9cb", "26e67fe5cd5c6e03f8b18f315552d19edddaed7932d826eddb64b9a60476d49c", "700a7460a08955011d5ee41f18a028db62fcf2b71a606d13251507564fd17a3b", "47ea7461b4866d3011004de45a456c8127555c18afb81007992ed59307a7bc2e", "a92d2ee9650a9ea6aa49f46b654e4709038716b37b2ff643c0ea6df03a7af388", "0182d5e3f79b20bb1f8b1d154cf515941c426595e8fb701b498a612865c18211"],
        ["445f594d88b97690aee0916af051ee3a1768eeaab487c24322b6fba2ef6b613d", "d8e485d0da3cbf25280f429db8a0789ec4ac7fd2d01443f6a5909d26ae5c2a79", "f7139e54ee36dde90bf790f2f124800fc8a201a8700812e0754684a63d0ff9b5", "e90457b0aadab4521e91199f2ae67b424073bed5421612c60343fa069e50c9fd", "46e090c156c0ea047f6ed220642ebbae035a62257be5178f0e641410274d2779", "98a09366effad2502e77756b3d17557a975d35c70098ccf467586d2a39922e70", "2170619bca2e2049c16d5b6f4fefc6cc980cec7a7f1b16a8543b1d90854688ba"],
        ["8053f76fbf6338546aeecdc79fa9eb033421020232d5704af92fe96afeca9850", "35f6bffba82c1d928309471e57a1ff3e61b2c2236732455cb62e93c00189c19b", "0c74adf6819e9c26ee1d9395b2de4423c5e42d1f60205499c0219ae4f0d3b3d4", "3cc2eee3f4fe18944138e575a8b0db96e1f591d7094fbb183f94f0b8ffc61722", "47995a06d15d53885aa051b9a28d06f18dc6ed3d9d9d9990412369552d34f703", "99ae6e453fab3050a046b87a5c4d019d1a75f9705a07958f3ba470bf8d0d419f", "8c5a576d201a574f15ce6d1596f5048a0d9463bebf7e2725b23177e3fce62d86"],
    ];
    const BASE: [[&str; 3]; 5] = [
        ["0000000000000000000000000000000000000000000000000000000000000001", "6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296", "4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5"],
        ["0000000000000000000000000000000000000000000000000000000000000002", "7cf27b188d034f7e8a52380304b51ac3c08969e277f21b35a60b48fc47669978", "07775510db8ed040293d9ac69f7430dbba7dade63ce982299e04b79d227873d1"],
        ["0000000000000000000000000000000000000000000000000000000000000003", "5ecbe4d1a6330a44c8f7ef951d4bf165e6c6b721efada985fb41661bc6e7fd6c", "8734640c4998ff7e374b06ce1a64a2ecd82ab036384fb83d9a79b127a27d5032"],
        ["ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632550", "6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296", "b01cbd1c01e58065711814b583f061e9d431cca994cea1313449bf97c840ae0a"],
        ["00000000000000000000000000000000000000000000000000000000deadbeef", "b487d183dc4806058eb31a29bedefd7bcca987b77a381a3684871d8449c18394", "2a122cc711a80453678c3032de4b6fff2c86342e82d1e7adb617c4165c43ce5e"],
    ];

    const N_HEX: &str = "ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551";

    #[test]
    fn k_times_g_known_answers() {
        for v in BASE {
            let (x, y) = mul_base(&h(v[0])).expect("finite");
            assert_eq!(x, h(v[1]));
            assert_eq!(y, h(v[2]));
        }
    }

    #[test]
    fn n_times_g_is_infinity_and_bad_scalars_are_refused() {
        assert!(mul_base(&h(N_HEX)).is_none());
        assert!(public(&h(N_HEX)).is_none());
        assert!(public(&[0; 32]).is_none());
        assert!(mul_base(&[0; 32]).is_none());
        assert!(public(&[0xff; 32]).is_none());
        // n - 1 is the largest valid private key
        let mut nm1 = h(N_HEX);
        nm1[31] -= 1;
        assert!(public(&nm1).is_some());
    }

    #[test]
    fn ecdh_known_answers() {
        for v in ECDH {
            let (d1, d2) = (h(v[0]), h(v[1]));
            let (x1, y1) = public(&d1).unwrap();
            let (x2, y2) = public(&d2).unwrap();
            assert_eq!((x1, y1), (h(v[2]), h(v[3])));
            assert_eq!((x2, y2), (h(v[4]), h(v[5])));
            assert_eq!(ecdh(&d1, &x2, &y2), Some(h(v[6])));
            assert_eq!(ecdh(&d2, &x1, &y1), Some(h(v[6])));
            assert!(on_curve(&x1, &y1));
            let mut bad = y1;
            bad[31] ^= 1;
            assert!(!on_curve(&x1, &bad));
            assert_eq!(ecdh(&d2, &x1, &bad), None);
        }
    }

    #[test]
    fn coordinates_at_or_above_p_are_refused() {
        assert!(!on_curve(&[0xff; 32], &[0xff; 32]));
        // x = p + Gx would satisfy the equation mod p but is not a canonical coordinate
        let mut x = [0u8; 32];
        x.copy_from_slice(&h("ffffffff00000001000000000000000000000000ffffffffffffffffffffffff"));
        assert!(!on_curve(&x, &GY));
        assert!(on_curve(&GX, &GY));
    }

    #[test]
    fn the_origin_is_not_on_the_curve() {
        // (0, 0) is not on the curve (b != 0)
        assert!(!on_curve(&[0; 32], &[0; 32]));
        let d = h(ECDH[0][0]);
        assert_eq!(ecdh(&d, &[0; 32], &[0; 32]), None);
    }

    #[test]
    fn c_abi_round_trip_and_null_outputs() {
        unsafe {
            let (mut a, mut ax, mut ay) = ([0u8; 32], [0u8; 32], [0u8; 32]);
            let (mut b, mut bx, mut by) = ([0u8; 32], [0u8; 32], [0u8; 32]);
            for _ in 0..8 {
                assert_eq!(p256_keypair(a.as_mut_ptr(), ax.as_mut_ptr(), ay.as_mut_ptr()), 0);
                assert_eq!(p256_keypair(b.as_mut_ptr(), bx.as_mut_ptr(), by.as_mut_ptr()), 0);
                let (mut z1, mut z2) = ([0u8; 32], [0u8; 32]);
                assert_eq!(p256_ecdh(a.as_ptr(), bx.as_ptr(), by.as_ptr(), z1.as_mut_ptr()), 0);
                assert_eq!(p256_ecdh(b.as_ptr(), ax.as_ptr(), ay.as_ptr(), z2.as_mut_ptr()), 0);
                assert_eq!(z1, z2);
                assert_eq!(p256_on_curve(ax.as_ptr(), ay.as_ptr()), 1);
            }
            // the C code accepts NULL for the outputs it does not need
            let k = h(BASE[0][0]);
            assert_eq!(p256_mul_base(k.as_ptr(), std::ptr::null_mut(), std::ptr::null_mut()), 0);
            // and refuses NULL inputs instead of crashing
            assert_eq!(p256_public(std::ptr::null(), ax.as_mut_ptr(), ay.as_mut_ptr()), -1);
            assert_eq!(p256_on_curve(std::ptr::null(), ay.as_ptr()), 0);
        }
    }

    #[test]
    fn keypair_writes_a_valid_private_key() {
        let (mut p, mut x, mut y) = ([0u8; 32], [0u8; 32], [0u8; 32]);
        unsafe { assert_eq!(p256_keypair(p.as_mut_ptr(), x.as_mut_ptr(), y.as_mut_ptr()), 0) };
        assert!(scalar_ok(&p));
        assert_eq!(public(&p), Some((x, y)));
    }
}
