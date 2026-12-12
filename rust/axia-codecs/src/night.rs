//! Night Light math for Settings → Displays: color temperature → RGB gains, the
//! gamma ramp, sunrise/sunset and the schedule blend. No location services: the
//! coordinates come from the chosen time zone (zone1970.tab), never from the
//! network. C ABI of server/src/hw/night.h. The operations follow the C in the same
//! order (no fused multiply-add), so results are the same bits.
use crate::lanparse::cstr;
use std::{
    ffi::{c_char, c_int},
    io::Read,
    path::Path,
    sync::OnceLock,
};

const NIGHT_K_MAX: i32 = 6500;
const PI: f64 = 3.141_592_653_589_793_238_46;

/// Tanner Helland's fit of the blackbody curve (sRGB 0..255); only its ratios are used.
fn helland(kelvin: f64) -> (f64, f64, f64) {
    let t = kelvin / 100.0;
    let r = if t <= 66.0 { 255.0 } else { 329.698727446 * (t - 60.0).powf(-0.1332047592) };
    let g = if t <= 66.0 { 99.4708025861 * t.ln() - 161.1195681661 } else { 288.1221695283 * (t - 60.0).powf(-0.0755148492) };
    let b = if t >= 66.0 {
        255.0
    } else if t <= 19.0 {
        0.0
    } else {
        138.5177312231 * (t - 10.0).ln() - 305.0447927307
    };
    (r, g, b)
}

fn clamp01(v: f64) -> f64 {
    if v < 0.0 {
        0.0
    } else if v > 1.0 {
        1.0
    } else {
        v
    }
}

pub fn temp_rgb(kelvin: i32) -> (f64, f64, f64) {
    let kelvin = kelvin.clamp(1000, 10000);
    if kelvin == NIGHT_K_MAX {
        return (1.0, 1.0, 1.0);
    }
    let (r0, g0, b0) = helland(NIGHT_K_MAX as f64);
    let (r1, g1, b1) = helland(kelvin as f64);
    (clamp01(r1 / r0), clamp01(g1 / g0), clamp01(b1 / b0))
}

fn day_of_year(y: i32, m: i32, d: i32) -> i32 {
    const CUM: [i32; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    CUM[(m - 1).rem_euclid(12) as usize] + d + (leap && m > 2) as i32
}

/// C's fmod (truncated remainder, the sign of x): Rust's % on f64 is the same.
fn fmod360(v: f64) -> f64 {
    let v = v % 360.0;
    if v < 0.0 { v + 360.0 } else { v }
}
fn rad(d: f64) -> f64 {
    d * PI / 180.0
}
fn deg(r: f64) -> f64 {
    r * 180.0 / PI
}

/// "Almanac for Computers" (US Naval Observatory, 1990) sunrise algorithm, official
/// zenith 90°50', in minutes after midnight UTC.
fn sun_event(n: i32, lat: f64, lon: f64, rising: bool) -> Option<f64> {
    let lng_hour = lon / 15.0;
    let t = n as f64 + ((if rising { 6.0 } else { 18.0 }) - lng_hour) / 24.0;
    let m = 0.9856 * t - 3.289;
    let l = fmod360(m + 1.916 * rad(m).sin() + 0.020 * rad(2.0 * m).sin() + 282.634);
    let mut ra = fmod360(deg((0.91764 * rad(l).tan()).atan()));
    ra += (l / 90.0).floor() * 90.0 - (ra / 90.0).floor() * 90.0;
    ra /= 15.0;
    let sin_dec = 0.39782 * rad(l).sin();
    let cos_dec = sin_dec.asin().cos();
    let cos_h = (rad(90.833).cos() - sin_dec * rad(lat).sin()) / (cos_dec * rad(lat).cos());
    if cos_h > 1.0 || cos_h < -1.0 {
        return None;
    }
    let mut h = if rising { 360.0 - deg(cos_h.acos()) } else { deg(cos_h.acos()) };
    h /= 15.0;
    let local = h + ra - 0.06571 * t - 6.622;
    let mut ut = (local - lng_hour) % 24.0;
    if ut < 0.0 {
        ut += 24.0;
    }
    Some(ut * 60.0)
}

pub fn sun_times(y: i32, m: i32, d: i32, lat: f64, lon: f64) -> Option<(f64, f64)> {
    let n = day_of_year(y, m, d);
    Some((sun_event(n, lat, lon, true)?, sun_event(n, lat, lon, false)?))
}

pub fn amount(now: i32, from: i32, to: i32, fade: i32) -> f64 {
    let len = (to.wrapping_sub(from) % 1440 + 1440) % 1440;
    if len == 0 {
        return 0.0;
    }
    let d = (now.wrapping_sub(from) % 1440 + 1440) % 1440;
    if d >= len {
        return 0.0;
    }
    if fade <= 0 {
        return 1.0;
    }
    let (a, b) = (d as f64 / fade as f64, (len - d) as f64 / fade as f64);
    clamp01(if a < b { a } else { b })
}

/// ±DDMM[SS] (lat) or ±DDDMM[SS] (lon): deg_digits = 2 or 3.
fn coord(s: &[u8], deg_digits: usize) -> Option<f64> {
    let len = s.len();
    if len != 1 + deg_digits + 2 && len != 1 + deg_digits + 4 {
        return None;
    }
    if s[0] != b'+' && s[0] != b'-' {
        return None;
    }
    if !s[1..].iter().all(u8::is_ascii_digit) {
        return None;
    }
    let v = |i: usize| (s[i] - b'0') as i32;
    let dg = (1..=deg_digits).fold(0, |n, i| n * 10 + v(i));
    let mn = v(deg_digits + 1) * 10 + v(deg_digits + 2);
    let sc = if len > 1 + deg_digits + 2 { v(deg_digits + 3) * 10 + v(deg_digits + 4) } else { 0 };
    if mn > 59 || sc > 59 {
        return None;
    }
    let r = dg as f64 + mn as f64 / 60.0 + sc as f64 / 3600.0;
    Some(if s[0] == b'-' { -r } else { r })
}

/// ISO 6709 coordinates as in zone1970.tab ("+4230+00131" or "+404251-0740023").
pub fn parse_coords(s: &[u8]) -> Option<(f64, f64)> {
    let split = (1..s.len()).find(|&i| s[i] == b'+' || s[i] == b'-')?;
    let lat = coord(&s[..split], 2)?;
    let lon = coord(&s[split..], 3)?;
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return None;
    }
    Some((lat, lon))
}

/// Looks up a zone in a zone1970.tab text: codes \t coordinates \t TZ [\t comments].
pub fn zone_coords(tab: &[u8], zone: &[u8]) -> Option<(f64, f64)> {
    if zone.is_empty() {
        return None;
    }
    let mut lines: Vec<&[u8]> = tab.split(|&c| c == b'\n').collect();
    if tab.ends_with(b"\n") {
        lines.pop();
    }
    for line in lines {
        if line.is_empty() || line[0] == b'#' {
            continue;
        }
        let mut f = line.splitn(4, |&c| c == b'\t');
        let (Some(_), Some(c), Some(z)) = (f.next(), f.next(), f.next()) else { continue };
        if z == zone {
            if c.len() >= 24 {
                return None;
            }
            return parse_coords(c);
        }
    }
    None
}

// The compositor and native scheduler share the same bounded zone table. A
// failed read is not cached, so a later tzdata installation can be observed.
fn load_zone_table(paths: &[&Path]) -> Option<Vec<u8>> {
    for path in paths {
        if let Ok(file) = std::fs::File::open(path) {
            let mut bytes = Vec::new();
            let _ = file.take(65_535).read_to_end(&mut bytes);
            if !bytes.is_empty() {
                if let Some(end) = bytes.iter().position(|&byte| byte == 0) {
                    bytes.truncate(end);
                }
                return Some(bytes);
            }
        }
    }
    None
}
fn system_zone_table() -> Option<&'static [u8]> {
    static TABLE: OnceLock<Vec<u8>> = OnceLock::new();
    if let Some(table) = TABLE.get() {
        return Some(table);
    }
    let bytes = load_zone_table(&[
        Path::new("/usr/share/zoneinfo/zone1970.tab"),
        Path::new("/usr/share/zoneinfo/zone.tab"),
    ])?;
    let _ = TABLE.set(bytes);
    TABLE.get().map(Vec::as_slice)
}
fn sun_for_table(tab: &[u8], zone: &[u8], year: i32, month: i32, day: i32) -> Option<(f64, f64)> {
    let (lat, lon) = zone_coords(tab, zone)?;
    sun_times(year, month, day, lat, lon)
}
/// Sunrise and sunset in UTC minutes for a zone from the system tzdata table.
pub fn sun_for_zone(zone: &[u8], year: i32, month: i32, day: i32) -> Option<(f64, f64)> {
    sun_for_table(system_zone_table()?, zone, year, month, day)
}

// ---- C ABI ----

/// Compositor ABI for sunrise and sunset using the selected time zone.
/// # Safety
/// `zone` is null or a valid C string; `rise` and `set` point to writable doubles.
#[no_mangle]
pub unsafe extern "C" fn display_sun(
    zone: *const c_char,
    year: c_int,
    month: c_int,
    day: c_int,
    rise: *mut f64,
    set: *mut f64,
) -> c_int {
    if zone.is_null() || rise.is_null() || set.is_null() {
        return -1;
    }
    let Some(table) = system_zone_table() else { return -1 };
    let Some((lat, lon)) = zone_coords(table, cstr(zone)) else { return -1 };
    // Retain the existing ABI's partial output when only one event is available.
    night_sun_times(year, month, day, lat, lon, rise, set)
}

/// # Safety
/// The outs are valid pointers.
#[no_mangle]
pub unsafe extern "C" fn night_temp_rgb(kelvin: c_int, r: *mut f64, g: *mut f64, b: *mut f64) {
    let (x, y, z) = temp_rgb(kelvin);
    *r = x;
    *g = y;
    *b = z;
}

/// # Safety
/// red, green and blue have room for `n` entries.
#[no_mangle]
pub unsafe extern "C" fn night_ramp(n: c_int, r: f64, g: f64, b: f64, bright: f64, red: *mut u16, green: *mut u16, blue: *mut u16) {
    let bright = clamp01(bright);
    for i in 0..n.max(0) as usize {
        let v = if n > 1 { i as f64 / (n - 1) as f64 } else { 1.0 };
        let q = |c: f64| (clamp01(v * c * bright) * 65535.0 + 0.5) as u16;
        *red.add(i) = q(r);
        *green.add(i) = q(g);
        *blue.add(i) = q(b);
    }
}

/// # Safety
/// The outs are valid pointers.
#[no_mangle]
pub unsafe extern "C" fn night_sun_times(y: c_int, m: c_int, d: c_int, lat: f64, lon: f64, rise: *mut f64, set: *mut f64) -> c_int {
    // the C wrote sunrise before it knew whether sunset existed
    let n = day_of_year(y, m, d);
    let Some(r) = sun_event(n, lat, lon, true) else { return -1 };
    *rise = r;
    let Some(s) = sun_event(n, lat, lon, false) else { return -1 };
    *set = s;
    0
}

#[no_mangle]
pub extern "C" fn night_amount(now: c_int, from: c_int, to: c_int, fade: c_int) -> f64 {
    amount(now, from, to, fade)
}

/// # Safety
/// `s` is a C string; the outs are valid pointers.
#[no_mangle]
pub unsafe extern "C" fn night_parse_coords(s: *const c_char, lat: *mut f64, lon: *mut f64) -> c_int {
    coords_out(parse_coords_partial(cstr(s)), lat, lon)
}

/// # Safety
/// `tab` and `zone` are C strings; the outs are valid pointers.
#[no_mangle]
pub unsafe extern "C" fn night_zone_coords(tab: *const c_char, zone: *const c_char, lat: *mut f64, lon: *mut f64) -> c_int {
    let (tab, zone) = (cstr(tab), cstr(zone));
    if zone.is_empty() {
        return -1;
    }
    let mut lines: Vec<&[u8]> = tab.split(|&c| c == b'\n').collect();
    if tab.ends_with(b"\n") {
        lines.pop();
    }
    for line in lines {
        if line.is_empty() || line[0] == b'#' {
            continue;
        }
        let mut f = line.splitn(4, |&c| c == b'\t');
        let (Some(_), Some(c), Some(z)) = (f.next(), f.next(), f.next()) else { continue };
        if z == zone {
            if c.len() >= 24 {
                return -1;
            }
            return coords_out(parse_coords_partial(c), lat, lon);
        }
    }
    -1
}

/// What the C left in lat/lon: the latitude is written as soon as it parses, the
/// longitude too, before the range check.
fn parse_coords_partial(s: &[u8]) -> (Option<f64>, Option<f64>, bool) {
    let Some(split) = (1..s.len()).find(|&i| s[i] == b'+' || s[i] == b'-') else { return (None, None, false) };
    let Some(lat) = coord(&s[..split], 2) else { return (None, None, false) };
    let Some(lon) = coord(&s[split..], 3) else { return (Some(lat), None, false) };
    let ok = (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon);
    (Some(lat), Some(lon), ok)
}

unsafe fn coords_out((lat, lon, ok): (Option<f64>, Option<f64>, bool), plat: *mut f64, plon: *mut f64) -> c_int {
    if let Some(v) = lat {
        *plat = v;
    }
    if let Some(v) = lon {
        *plon = v;
    }
    if ok { 0 } else { -1 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    #[test]
    fn zone_table_fallback_limit_and_terminator() {
        let dir = std::env::temp_dir().join(format!("axia-zone-table-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let first = dir.join("first");
        let second = dir.join("second");
        assert!(load_zone_table(&[&first, &second]).is_none());
        std::fs::write(&first, []).unwrap();
        std::fs::write(&second, b"fallback\0ignored").unwrap();
        assert_eq!(load_zone_table(&[&first, &second]).unwrap(), b"fallback");
        std::fs::write(&first, vec![b'x'; 70_000]).unwrap();
        assert_eq!(load_zone_table(&[&first, &second]).unwrap().len(), 65_535);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn solar_zone_lookup_and_abi_failures() {
        let table = b"GB\t+513030-0000731\tEurope/London\nUS\t+404251-0740023\tAmerica/New_York\nSJ\t+7800+01600\tArctic/Longyearbyen\n";
        let (rise, set) = sun_for_table(table, b"Europe/London", 2026, 6, 21).unwrap();
        assert!((rise - 223.0).abs() < 4.0 && (set - 1221.0).abs() < 4.0);
        assert!(sun_for_table(table, b"America/New_York", 2026, 6, 21).is_some());
        assert!(sun_for_table(table, b"Arctic/Longyearbyen", 2026, 6, 21).is_none());
        assert!(sun_for_table(table, b"Mars/Olympus", 2026, 6, 21).is_none());
        let missing = CString::new("Mars/Olympus").unwrap();
        let (mut rise, mut set) = (12.0, 34.0);
        unsafe {
            assert_eq!(display_sun(missing.as_ptr(), 2026, 6, 21, &mut rise, &mut set), -1);
            assert_eq!(display_sun(std::ptr::null(), 2026, 6, 21, &mut rise, &mut set), -1);
            assert_eq!(display_sun(missing.as_ptr(), 2026, 6, 21, std::ptr::null_mut(), &mut set), -1);
        }
        assert_eq!((rise, set), (12.0, 34.0));
    }

    #[test]
    fn temperature_and_gamma_abi() {
        let (mut r, mut g, mut b) = (0.0, 0.0, 0.0);
        unsafe { night_temp_rgb(6500, &mut r, &mut g, &mut b) };
        assert_eq!((r, g, b), (1.0, 1.0, 1.0));
        unsafe { night_temp_rgb(3400, &mut r, &mut g, &mut b) };
        assert!(r == 1.0 && g < 1.0 && b < g && b > 0.4);
        let warm = (g, b);
        unsafe { night_temp_rgb(2700, &mut r, &mut g, &mut b) };
        assert!(g < warm.0 && b < warm.1);
        unsafe { night_temp_rgb(100, &mut r, &mut g, &mut b) };
        assert_eq!((r, g, b), temp_rgb(1000));
        assert_eq!(b, 0.0);

        let (mut red, mut green, mut blue) = ([0; 256], [0; 256], [0; 256]);
        unsafe {
            night_ramp(
                256,
                1.0,
                0.5,
                0.25,
                1.0,
                red.as_mut_ptr(),
                green.as_mut_ptr(),
                blue.as_mut_ptr(),
            )
        };
        assert_eq!((red[0], green[0], blue[0]), (0, 0, 0));
        assert_eq!((red[255], green[255], blue[255]), (65535, 32768, 16384));
        assert_eq!(red[128], (128.0_f64 / 255.0 * 65535.0 + 0.5) as u16);
        unsafe {
            night_ramp(
                256,
                1.0,
                1.0,
                1.0,
                0.5,
                red.as_mut_ptr(),
                green.as_mut_ptr(),
                blue.as_mut_ptr(),
            )
        };
        assert_eq!(red[255], 32768);
        unsafe {
            night_ramp(
                1,
                1.0,
                1.0,
                1.0,
                1.0,
                red.as_mut_ptr(),
                green.as_mut_ptr(),
                blue.as_mut_ptr(),
            )
        };
        assert_eq!(red[0], 65535);
    }

    #[test]
    fn schedule_and_sun_abi() {
        for (now, expected) in [
            (720, 0.0),
            (1320, 0.0),
            (1335, 0.5),
            (1380, 1.0),
            (180, 1.0),
            (405, 0.5),
            (420, 0.0),
        ] {
            assert_eq!(night_amount(now, 1320, 420, 30), expected);
        }
        assert_eq!(night_amount(180, 1320, 420, 0), 1.0);
        assert_eq!(night_amount(180, 600, 600, 30), 0.0);
        assert_eq!(night_amount(-60, 1320, 420, 0), 1.0);
        for (month, lat, lon, expected_rise, expected_set) in [
            (6, 51.5074, -0.1278, 223.0, 1221.0),
            (6, -34.6037, -58.3816, 660.0, 1250.0),
            (12, 35.6762, 139.6503, 1307.0, 452.0),
        ] {
            let (mut rise, mut set) = (0.0, 0.0);
            assert_eq!(
                unsafe { night_sun_times(2026, month, 21, lat, lon, &mut rise, &mut set) },
                0
            );
            assert!(
                (rise - expected_rise).abs() < 4.0 && (set - expected_set).abs() < 4.0,
                "{rise} {set}"
            );
        }
        let (mut rise, mut set) = (0.0, 0.0);
        assert_eq!(
            unsafe { night_sun_times(2026, 6, 21, 78.22, 15.65, &mut rise, &mut set) },
            -1
        );
    }

    #[test]
    fn coordinates_and_zone_lookup_abi() {
        let (mut lat, mut lon) = (0.0, 0.0);
        for (input, expected_lat, expected_lon) in [
            ("-3436-05827", -34.6, -58.45),
            ("+404251-0740023", 40.714167, -74.006389),
            ("+4230+00131", 42.5, 1.0 + 31.0 / 60.0),
        ] {
            let input = CString::new(input).unwrap();
            assert_eq!(
                unsafe { night_parse_coords(input.as_ptr(), &mut lat, &mut lon) },
                0
            );
            assert!((lat - expected_lat).abs() < 1e-5 && (lon - expected_lon).abs() < 1e-5);
        }
        for input in ["+4290+00131", "4230+00131", "+4230"] {
            let input = CString::new(input).unwrap();
            assert_ne!(
                unsafe { night_parse_coords(input.as_ptr(), &mut lat, &mut lon) },
                0
            );
        }
        let tab = CString::new("# comment\nAD\t+4230+00131\tEurope/Andorra\nAR\t-3436-05827\tAmerica/Argentina/Buenos_Aires\tBuenos Aires\nUS\t+404251-0740023\tAmerica/New_York\tEastern\n").unwrap();
        for (zone, expected) in [
            ("America/New_York", true),
            ("America/Argentina/Buenos_Aires", true),
            ("America/New", false),
            ("Mars/Olympus", false),
        ] {
            let zone = CString::new(zone).unwrap();
            assert_eq!(
                unsafe { night_zone_coords(tab.as_ptr(), zone.as_ptr(), &mut lat, &mut lon) } == 0,
                expected
            );
            if expected && zone.to_bytes() == b"America/New_York" {
                assert!(lat > 40.7 && lon < -74.0);
            }
            if expected && zone.to_bytes() == b"America/Argentina/Buenos_Aires" {
                assert!(lat < -34.0);
            }
        }
    }

    #[test]
    fn math() {
        assert_eq!(temp_rgb(6500), (1.0, 1.0, 1.0));
        let (r, g, b) = temp_rgb(3400);
        assert!(r == 1.0 && g < 1.0 && b < g);
        assert_eq!(amount(23 * 60, 22 * 60, 6 * 60, 60), 1.0);
        assert_eq!(amount(12 * 60, 22 * 60, 6 * 60, 60), 0.0);
        assert_eq!(amount(22 * 60 + 30, 22 * 60, 6 * 60, 60), 0.5);
        let (lat, lon) = parse_coords(b"-3436-05827").unwrap();
        assert!((lat + 34.6).abs() < 1e-9 && (lon + 58.45).abs() < 1e-9);
        assert!(parse_coords(b"+404251-0740023").is_some());
        assert!(parse_coords(b"+9930+00000").is_none());
        let tab = b"#c\nAR\t-3436-05827\tAmerica/Argentina/Buenos_Aires\tmost\n";
        assert!(zone_coords(tab, b"America/Argentina/Buenos_Aires").is_some());
        let (rise, set) = sun_times(2026, 6, 21, -34.6, -58.45).unwrap();
        assert!(
            rise > 600.0 && rise < 700.0 && set > 1200.0 && set < 1300.0,
            "{rise} {set}"
        );
        assert!(sun_times(2026, 6, 21, 80.0, 0.0).is_none());
    }
}
