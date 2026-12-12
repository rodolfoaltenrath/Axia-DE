use super::*;
use std::ffi::CString;

fn abbr(info: &TzInfo) -> &CStr {
    unsafe { CStr::from_ptr(info.abbr.as_ptr()) }
}

#[test]
fn posix_transition_boundaries_and_ffi_validation() {
    let cases = [
        ("CET-1CEST,M3.5.0,M10.5.0/3", 1774745999, 3600, "CET"),
        ("CET-1CEST,M3.5.0,M10.5.0/3", 1774746000, 7200, "CEST"),
        ("CET-1CEST,M3.5.0,M10.5.0/3", 1792889999, 7200, "CEST"),
        ("CET-1CEST,M3.5.0,M10.5.0/3", 1792890000, 3600, "CET"),
        ("AEST-10AEDT,M10.1.0,M4.1.0/3", 1775318399, 39600, "AEDT"),
        ("AEST-10AEDT,M10.1.0,M4.1.0/3", 1775318400, 36000, "AEST"),
        ("AEST-10AEDT,M10.1.0,M4.1.0/3", 1791043199, 36000, "AEST"),
        ("AEST-10AEDT,M10.1.0,M4.1.0/3", 1791043200, 39600, "AEDT"),
        ("AEST-10AEDT,M10.1.0,M4.1.0/3", 1768478400, 39600, "AEDT"),
        ("EST5EDT,M3.2.0,M11.1.0", 1772953199, -18000, "EST"),
        ("EST5EDT,M3.2.0,M11.1.0", 1772953200, -14400, "EDT"),
        ("EST5EDT,M3.2.0,M11.1.0", 1793512799, -14400, "EDT"),
        ("EST5EDT,M3.2.0,M11.1.0", 1793512800, -18000, "EST"),
        ("EST5EDT", 1772953200, -14400, "EDT"),
        ("<-03>3", 1768478400, -10800, "-03"),
        ("<+0545>-5:45", 1768478400, 20700, "+0545"),
        ("UTC0", 0, 0, "UTC"),
    ];
    for (rule, t, offset, expected) in cases {
        let rule = CString::new(rule).unwrap();
        let mut result = TzInfo::new(0, false, b"");
        assert_eq!(
            unsafe { tz_posix(rule.as_ptr(), t, &mut result) },
            0,
            "{rule:?} at {t}"
        );
        assert_eq!(
            (result.utoff, abbr(&result).to_bytes()),
            (offset, expected.as_bytes()),
            "{rule:?} at {t}"
        );
    }
    let mut out = TzInfo::new(0, false, b"");
    unsafe {
        assert_eq!(tz_posix(std::ptr::null(), 0, &mut out), -1);
        assert_eq!(tz_posix(c"UTC0".as_ptr(), 0, std::ptr::null_mut()), -1);
        assert_eq!(tzif_lookup(std::ptr::null(), 0, 0, &mut out), -1);
        assert_eq!(tz_zone_valid(c"../etc/passwd".as_ptr()), 0);
        assert_eq!(tz_zone_valid(c"/etc/localtime".as_ptr()), 0);
        assert_eq!(tz_zone_valid(c"America/Argentina/Buenos_Aires".as_ptr()), 1);
        assert_eq!(tz_zone_offset(c"Nowhere/Nothing".as_ptr(), 0, &mut out), -1);
    }
}

fn fixture() -> Vec<u8> {
    let mut f = Vec::new();
    for wide in [false, true] {
        f.extend(b"TZif2");
        f.extend([0; 15]);
        for n in [0u32, 0, 0, 2, 2, 8] {
            f.extend(n.to_be_bytes());
        }
        for t in [1000i64, 2000] {
            if wide {
                f.extend(t.to_be_bytes());
            } else {
                f.extend((t as i32).to_be_bytes());
            }
        }
        f.extend([1, 0]);
        f.extend(3600i32.to_be_bytes());
        f.extend([0, 0]);
        f.extend(7200i32.to_be_bytes());
        f.extend([1, 4]);
        f.extend(b"AAA\0BBB\0");
    }
    f.extend(b"\nAAA-1\n");
    f
}

#[test]
fn synthetic_tzif_transitions_and_every_truncated_prefix() {
    let bytes = fixture();
    for (t, offset, dst, name) in [
        (0, 3600, 0, "AAA"),
        (1000, 7200, 1, "BBB"),
        (1999, 7200, 1, "BBB"),
        (5000, 3600, 0, "AAA"),
    ] {
        let mut out = TzInfo::new(0, false, b"");
        assert_eq!(
            unsafe { tzif_lookup(bytes.as_ptr(), bytes.len(), t, &mut out) },
            0
        );
        assert_eq!(
            (out.utoff, out.isdst, abbr(&out).to_bytes()),
            (offset, dst, name.as_bytes())
        );
    }
    for n in 0..bytes.len() - 7 {
        let cut = bytes[..n].to_vec().into_boxed_slice();
        let mut out = TzInfo::new(0, false, b"");
        assert_eq!(
            unsafe { tzif_lookup(cut.as_ptr(), cut.len(), 1500, &mut out) },
            -1,
            "prefix {n}"
        );
    }
    let mut invalid = bytes.clone();
    let second_header = 44 + 2 * 4 + 2 + 12 + 8;
    invalid[second_header + 44 + 16] = 9;
    assert!(lookup(&invalid, 1500).is_none());
    assert!(lookup(b"TZiX", 0).is_none());
}

// TZ is process-global in libc. Run each zone in a separate child, so parallel Rust
// tests never race on the environment or libc's timezone state.
#[test]
fn zoneinfo_matches_libc_in_isolated_processes() {
    const CHILD: &str = "AXIA_TZIF_TEST_ZONE";
    if let Some(zone) = std::env::var_os(CHILD) {
        unsafe extern "C" {
            fn tzset();
        }
        unsafe { tzset() };
        let zone = zone.to_str().unwrap();
        let mut checked = 0usize;
        for t in (0i64..2_366_841_600).step_by(86400 * 3 + 3607) {
            let raw = t as libc::time_t;
            let mut tm = std::mem::MaybeUninit::<libc::tm>::uninit();
            if unsafe { libc::localtime_r(&raw, tm.as_mut_ptr()) }.is_null() {
                continue;
            }
            let tm = unsafe { tm.assume_init() };
            let result =
                zone_offset(zone.as_bytes(), t).unwrap_or_else(|| panic!("cannot read {zone}"));
            let libc_name = unsafe { CStr::from_ptr(tm.tm_zone) };
            assert_eq!(
                (i64::from(result.utoff), abbr(&result)),
                (tm.tm_gmtoff as i64, libc_name),
                "{zone} at {t}"
            );
            checked += 1;
        }
        assert!(checked > 0, "no instants checked for {zone}");
        return;
    }
    if !std::path::Path::new("/usr/share/zoneinfo/Europe/Madrid").exists() {
        eprintln!("tzdata absent; libc comparison skipped");
        return;
    }
    let zones = [
        "UTC",
        "Europe/Madrid",
        "Europe/London",
        "Europe/Moscow",
        "America/Argentina/Buenos_Aires",
        "America/New_York",
        "America/Los_Angeles",
        "America/Sao_Paulo",
        "America/Santiago",
        "America/Mexico_City",
        "Asia/Tokyo",
        "Asia/Kolkata",
        "Asia/Kathmandu",
        "Asia/Tehran",
        "Australia/Sydney",
        "Australia/Lord_Howe",
        "Pacific/Auckland",
        "Pacific/Chatham",
        "Africa/Casablanca",
        "Asia/Gaza",
        "America/St_Johns",
        "Pacific/Kiritimati",
        "Atlantic/Azores",
        "Europe/Dublin",
    ];
    for zone in zones {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "tzif::migration_tests::zoneinfo_matches_libc_in_isolated_processes",
                "--nocapture",
            ])
            .env(CHILD, zone)
            .env("TZ", format!(":{zone}"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{zone}: {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
