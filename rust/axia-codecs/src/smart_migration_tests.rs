use super::*;
use std::ffi::CStr;
use std::mem::MaybeUninit;
use std::ptr;

fn attr(d: &mut [u8; 512], i: usize, id: u8, flags: u16, value: u8, worst: u8, raw: u64) {
    let a = &mut d[2 + i * 12..][..12];
    a[0] = id;
    a[1..3].copy_from_slice(&flags.to_le_bytes());
    a[3] = value;
    a[4] = worst;
    a[5..11].copy_from_slice(&raw.to_le_bytes()[..6]);
}

fn threshold(t: &mut [u8; 512], i: usize, id: u8, value: u8) {
    t[2 + i * 12] = id;
    t[3 + i * 12] = value;
}

fn checksum(d: &mut [u8; 512]) {
    d[511] = 0u8.wrapping_sub(d[..511].iter().fold(0u8, |s, b| s.wrapping_add(*b)));
}

fn base() -> ([u8; 512], [u8; 512]) {
    let (mut d, mut t) = ([0; 512], [0; 512]);
    d[0] = 0x10;
    for (i, id, flags, value, worst, raw) in [
        (0, 1, 0x000b, 100, 100, 0),
        (1, 5, 0x0033, 100, 100, 0),
        (2, 9, 0x0032, 99, 99, 12345),
        (3, 12, 0x0032, 100, 100, 678),
        (4, 194, 0x0022, 64, 50, 0x0000002a00140024),
        (5, 197, 0x0012, 100, 100, 0),
        (6, 198, 0x0010, 100, 100, 0),
    ] {
        attr(&mut d, i, id, flags, value, worst, raw);
    }
    for (i, id, value) in [(0, 1, 6), (1, 5, 36), (2, 9, 0), (3, 12, 0), (4, 194, 0)] {
        threshold(&mut t, i, id, value);
    }
    checksum(&mut d);
    checksum(&mut t);
    (d, t)
}

fn ata_report(d: &[u8; 512], t: Option<&[u8; 512]>, status: i32) -> (i32, SmartReport) {
    let mut r = MaybeUninit::<SmartReport>::uninit();
    let result = unsafe {
        smart_ata_parse(
            d.as_ptr(),
            t.map_or(ptr::null(), |t| t.as_ptr()),
            status,
            r.as_mut_ptr(),
        )
    };
    (result, unsafe { r.assume_init() })
}

fn nvme_report(d: &[u8; 512]) -> SmartReport {
    let mut r = MaybeUninit::<SmartReport>::uninit();
    assert_eq!(unsafe { smart_nvme_parse(d.as_ptr(), r.as_mut_ptr()) }, 0);
    unsafe { r.assume_init() }
}

fn json(r: &SmartReport) -> String {
    let mut out = [0i8; 1024];
    assert_eq!(
        unsafe { smart_summary_json(r, out.as_mut_ptr(), out.len()) },
        0
    );
    unsafe { CStr::from_ptr(out.as_ptr()) }
        .to_str()
        .unwrap()
        .to_owned()
}

#[test]
fn ata_healthy_and_missing_thresholds() {
    let (d, t) = base();
    let (result, r) = ata_report(&d, Some(&t), 1);
    assert_eq!(
        (result, r.kind, r.nattr, r.checksum_ok, r.health),
        (0, SMART_ATA, 7, 1, SMART_OK)
    );
    assert_eq!(
        (r.temp_c, r.power_on_hours, r.power_cycles),
        (36, 12345, 678)
    );
    assert_eq!((r.reallocated, r.pending, r.uncorrectable), (0, 0, 0));
    assert_eq!(
        (
            r.attr[1].id,
            r.attr[1].thresh,
            r.attr[1].failing,
            r.attr[1].flags & 1
        ),
        (5, 36, 0, 1)
    );
    let summary = json(&r);
    assert!(summary.contains("\"health\":\"ok\"") && summary.contains("\"temp\":36"));
    let mut out = [0i8; 1024];
    assert_eq!(
        unsafe { smart_attr_json(&r.attr[2], out.as_mut_ptr(), out.len()) },
        0
    );
    let s = unsafe { CStr::from_ptr(out.as_ptr()) }.to_str().unwrap();
    assert!(s.contains("\"raw\":12345") && s.contains("\"prefail\":false"));
    let (result, r) = ata_report(&d, None, -1);
    assert_eq!((result, r.health, r.attr[1].thresh), (0, SMART_OK, 0));
}

#[test]
fn ata_health_transitions_and_invalid_data() {
    let (mut d, mut t) = base();
    attr(&mut d, 1, 5, 0x33, 98, 98, 24);
    attr(&mut d, 5, 197, 0x12, 100, 100, 3);
    checksum(&mut d);
    let (_, r) = ata_report(&d, Some(&t), 1);
    assert_eq!((r.health, r.reallocated, r.pending), (SMART_WARN, 24, 3));
    let (mut d, _) = base();
    attr(&mut d, 1, 5, 0x33, 30, 30, 4000);
    checksum(&mut d);
    let (_, r) = ata_report(&d, Some(&t), 1);
    assert_eq!((r.health, r.attr[1].failing), (SMART_FAIL, 1));
    let (mut d, _) = base();
    attr(&mut d, 3, 12, 0x32, 1, 1, 9);
    threshold(&mut t, 3, 12, 20);
    checksum(&mut d);
    checksum(&mut t);
    let (_, r) = ata_report(&d, Some(&t), 1);
    assert_eq!((r.health, r.attr[3].failing), (SMART_OK, 1));
    let (mut d, t) = base();
    assert_eq!(ata_report(&d, Some(&t), 0).1.health, SMART_FAIL);
    d[100] ^= 0x55;
    let (_, r) = ata_report(&d, Some(&t), -1);
    assert_eq!((r.checksum_ok, r.health), (0, SMART_WARN));
    let (mut d, t) = base();
    attr(&mut d, 4, 190, 0x22, 60, 50, 40);
    checksum(&mut d);
    assert_eq!(ata_report(&d, Some(&t), 1).1.temp_c, 40);
    let (result, r) = ata_report(&[0; 512], None, -1);
    assert_eq!((result, r.health), (-1, SMART_UNKNOWN));
}

#[test]
fn nvme_health_counters_and_saturation() {
    let mut n = [0u8; 512];
    n[1..3].copy_from_slice(&310u16.to_le_bytes());
    n[3..6].copy_from_slice(&[100, 10, 3]);
    n[32..34].copy_from_slice(&10000u16.to_le_bytes());
    n[48..50].copy_from_slice(&5000u16.to_le_bytes());
    n[112] = 42;
    n[128..130].copy_from_slice(&1337u16.to_le_bytes());
    n[144] = 7;
    let r = nvme_report(&n);
    assert_eq!(
        (r.kind, r.health, r.temp_c, r.spare, r.used_pct),
        (SMART_NVME, SMART_OK, 37, 100, 3)
    );
    assert_eq!(
        (r.data_read, r.data_written),
        (10000 * 512000, 5000 * 512000)
    );
    assert_eq!(
        (
            r.power_cycles,
            r.power_on_hours,
            r.unsafe_shutdowns,
            r.media_errors
        ),
        (42, 1337, 7, 0)
    );
    let summary = json(&r);
    assert!(summary.contains("\"kind\":\"nvme\"") && summary.contains("\"hours\":1337"));
    n[3] = 5;
    assert_eq!(nvme_report(&n).health, SMART_WARN);
    n[3] = 100;
    n[0] = 4;
    assert_eq!(nvme_report(&n).health, SMART_FAIL);
    n[0] = 2;
    assert_eq!(nvme_report(&n).health, SMART_WARN);
    n[0] = 0;
    n[160] = 1;
    let r = nvme_report(&n);
    assert_eq!((r.health, r.media_errors), (SMART_WARN, 1));
    n[160] = 0;
    n[41] = 1;
    assert_eq!(nvme_report(&n).data_read, u64::MAX);
}
