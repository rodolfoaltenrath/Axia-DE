//! Mail connector policy: configured account servers, temporary image grants,
//! and public-address checks for DNS answers. Shared by the shell and C tools.
use crate::json::{self, Json};
use std::{
    ffi::{c_char, c_int, CStr},
    ptr, slice,
    sync::{Mutex, OnceLock},
};

const MAX_ALLOW: usize = 128;
const MAX_GRANTS: usize = 64;

#[derive(Clone, Debug)]
struct Endpoint {
    host: Vec<u8>,
    port: u16,
    suffix: bool,
}
#[derive(Clone, Debug)]
struct Grant {
    host: Vec<u8>,
    port: u16,
    until: i64,
}
#[derive(Default)]
struct Policy {
    allow: Vec<Endpoint>,
    grants: Vec<Grant>,
}

fn host_ok(host: &[u8]) -> bool {
    !host.is_empty()
        && host.len() <= 253
        && host
            .iter()
            .all(|c| c.is_ascii_alphanumeric() || b"-.:[]".contains(c))
}
fn lowercase(host: &[u8]) -> Vec<u8> {
    host.iter().map(u8::to_ascii_lowercase).collect()
}
fn parse_port(text: &[u8]) -> Option<u16> {
    // Match the existing connector's decimal prefix handling, but reject overflow.
    let text = text.trim_ascii_start();
    let text = text.strip_prefix(b"+").unwrap_or(text);
    let digits = text.iter().take_while(|b| b.is_ascii_digit()).count();
    if digits == 0 {
        return None;
    }
    std::str::from_utf8(&text[..digits])
        .ok()?
        .parse::<u16>()
        .ok()
        .filter(|&p| p != 0)
}
fn url_host(url: &[u8]) -> Option<(Vec<u8>, u16)> {
    let (rest, default) = if url
        .get(..8)
        .is_some_and(|s| s.eq_ignore_ascii_case(b"https://"))
    {
        (&url[8..], 443)
    } else if url
        .get(..7)
        .is_some_and(|s| s.eq_ignore_ascii_case(b"http://"))
    {
        (&url[7..], 80)
    } else {
        return None;
    };
    let end = rest
        .iter()
        .position(|c| b"/?#".contains(c))
        .unwrap_or(rest.len());
    let authority = &rest[..end];
    let authority = match authority.iter().position(|&c| c == b'@') {
        Some(i) => &authority[i + 1..],
        None => authority,
    };
    let colon = if authority.first() == Some(&b'[') {
        let close = authority.iter().position(|&c| c == b']')?;
        if authority.get(close + 1) == Some(&b':') {
            Some(close + 1)
        } else {
            None
        }
    } else {
        authority.iter().position(|&c| c == b':')
    };
    let host = &authority[..colon.unwrap_or(authority.len())];
    if !host_ok(host) {
        return None;
    }
    let port = match colon {
        Some(i) => parse_port(&authority[i + 1..])?,
        None => default,
    };
    Some((lowercase(host), port))
}
fn add(list: &mut Vec<Endpoint>, host: &[u8], port: i32, suffix: bool) {
    if list.len() < MAX_ALLOW && host_ok(host) && (1..=65535).contains(&port) {
        list.push(Endpoint {
            host: lowercase(host),
            port: port as u16,
            suffix,
        });
    }
}
fn string<'a>(value: Option<&'a Json>) -> Option<&'a [u8]> {
    if let Some(Json::Str(s)) = value {
        Some(s)
    } else {
        None
    }
}
fn config_endpoints(raw: &[u8]) -> Vec<Endpoint> {
    let mut list = Vec::new();
    let Ok(json) = json::parse(raw) else {
        return list;
    };
    let Some(Json::Arr(accounts)) = json.get(b"accounts") else {
        return list;
    };
    for account in accounts {
        for key in [b"imap".as_slice(), b"smtp"] {
            if let Some(server) = account.get(key) {
                if let (Some(host), Some(Json::Num(port))) =
                    (string(server.get(b"host")), server.get(b"port"))
                {
                    add(&mut list, host, *port as i32, false);
                }
            }
        }
        for key in [b"url".as_slice(), b"caldav", b"carddav"] {
            let Some((host, port)) = string(account.get(key)).and_then(url_host) else {
                continue;
            };
            add(&mut list, &host, port as i32, false);
            if let Some(last) = host.iter().rposition(|&c| c == b'.') {
                let dot2 = host[..last]
                    .iter()
                    .rposition(|&c| c == b'.')
                    .map(|i| i + 1)
                    .unwrap_or(0);
                if dot2 > 0 && host.iter().position(|&c| c == b'.') != Some(last) {
                    add(&mut list, &host[dot2..], 443, true);
                }
            }
        }
    }
    list
}
fn matches(endpoint: &Endpoint, host: &[u8], port: i32) -> bool {
    if endpoint.port as i32 != port {
        return false;
    }
    if endpoint.host.eq_ignore_ascii_case(host) {
        return true;
    }
    endpoint.suffix
        && host.len() > endpoint.host.len()
        && host[host.len() - endpoint.host.len() - 1] == b'.'
        && host[host.len() - endpoint.host.len()..].eq_ignore_ascii_case(&endpoint.host)
}
impl Policy {
    fn set_config(&mut self, config: &[u8]) {
        self.allow = config_endpoints(config);
    }
    fn grant(&mut self, url: &[u8], seconds: i32, now: i64) {
        let Some((host, port)) = url_host(url) else {
            return;
        };
        if port != 80 && port != 443 {
            return;
        }
        let until = now.saturating_add(if seconds > 0 && seconds < 3600 {
            seconds as i64
        } else {
            600
        });
        let index = self
            .grants
            .iter()
            .position(|g| g.host == host && g.port == port)
            .or_else(|| self.grants.iter().position(|g| g.until < now));
        if let Some(i) = index {
            self.grants[i] = Grant { host, port, until };
        } else if self.grants.len() < MAX_GRANTS {
            self.grants.push(Grant { host, port, until });
        } else {
            self.grants[0] = Grant { host, port, until };
        }
    }
    // 1 is an account server; 2 is a temporary image grant requiring a public DNS result.
    fn allowed(&self, host: &[u8], port: i32, now: i64) -> i32 {
        if !host_ok(host) || !(1..=65535).contains(&port) {
            return 0;
        }
        if self.allow.iter().any(|e| matches(e, host, port)) {
            return 1;
        }
        if self
            .grants
            .iter()
            .any(|g| g.port as i32 == port && g.until >= now && g.host.eq_ignore_ascii_case(host))
        {
            return 2;
        }
        0
    }
}
fn policy() -> &'static Mutex<Policy> {
    static STATE: OnceLock<Mutex<Policy>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(Policy::default()))
}
fn now() -> i64 {
    unsafe { libc::time(ptr::null_mut()) as i64 }
}
unsafe fn input<'a>(ptr: *const c_char, len: usize) -> Option<&'a [u8]> {
    if len == 0 {
        Some(&[])
    } else if ptr.is_null() || len > isize::MAX as usize {
        None
    } else {
        Some(slice::from_raw_parts(ptr.cast(), len))
    }
}
#[no_mangle]
unsafe extern "C" fn mail_endpoint_allowed(
    config: *const c_char,
    len: usize,
    host: *const c_char,
    port: c_int,
) -> c_int {
    if host.is_null() {
        return 0;
    }
    let Some(config) = input(config, len) else {
        return 0;
    };
    let host = CStr::from_ptr(host).to_bytes();
    i32::from(
        config_endpoints(config)
            .iter()
            .any(|e| matches(e, host, port)),
    )
}
#[no_mangle]
unsafe extern "C" fn axia_mail_policy_set_config(config: *const c_char, len: usize) {
    let raw = input(config, len).unwrap_or(&[]);
    policy()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .set_config(raw);
}
#[no_mangle]
unsafe extern "C" fn axia_mail_policy_allow_hosts(urls: *const *const c_char, n: c_int, seconds: c_int) {
    if urls.is_null() || n <= 0 {
        return;
    }
    let mut state = policy().lock().unwrap_or_else(|e| e.into_inner());
    let time = now();
    for i in 0..n as usize {
        let url = *urls.add(i);
        if !url.is_null() {
            state.grant(CStr::from_ptr(url).to_bytes(), seconds, time);
        }
    }
}
#[no_mangle]
unsafe extern "C" fn axia_mail_policy_allowed(host: *const c_char, port: c_int) -> c_int {
    if host.is_null() {
        return 0;
    }
    policy().lock().unwrap_or_else(|e| e.into_inner()).allowed(
        CStr::from_ptr(host).to_bytes(),
        port,
        now(),
    )
}

fn public_v4(b: [u8; 4]) -> bool {
    let [a, b, c, _] = b;
    !(a == 0
        || a == 10
        || a == 127
        || (a == 100 && (b & 0xc0) == 64)
        || (a == 169 && b == 254)
        || (a == 172 && (b & 0xf0) == 16)
        || (a == 192 && b == 168)
        || (a == 192 && b == 0 && c == 0)
        || (a == 198 && (b & 0xfe) == 18)
        || a >= 224)
}
fn public_v6(b: [u8; 16]) -> bool {
    if b == [0; 16]
        || (b[..15] == [0; 15] && b[15] == 1)
        || (b[0] == 0xfe && (b[1] & 0xc0) >= 0x80)
        || (b[0] & 0xfe) == 0xfc
        || b[0] == 0xff
    {
        return false;
    }
    let v4 = [b[12], b[13], b[14], b[15]];
    if b[..10] == [0; 10] && b[10..12] == [0xff, 0xff] {
        return public_v4(v4);
    }
    if b[..12] == [0; 12] {
        return false;
    }
    if b[..4] == [0, 0x64, 0xff, 0x9b] {
        return b[4..6] != [0, 1] && public_v4(v4);
    }
    if b[..4] == [0x20, 0x01, 0x0d, 0xb8] {
        return false;
    }
    if b[..2] == [0x20, 0x02] {
        return public_v4([b[2], b[3], b[4], b[5]]);
    }
    true
}
#[no_mangle]
unsafe extern "C" fn mail_addr_public(addr: *const libc::sockaddr) -> c_int {
    if addr.is_null() {
        return 0;
    }
    match (*addr).sa_family as c_int {
        libc::AF_INET => {
            let a = ptr::read_unaligned(addr.cast::<libc::sockaddr_in>());
            i32::from(public_v4(a.sin_addr.s_addr.to_ne_bytes()))
        }
        libc::AF_INET6 => {
            let a = ptr::read_unaligned(addr.cast::<libc::sockaddr_in6>());
            i32::from(public_v6(a.sin6_addr.s6_addr))
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::IpAddr;
    const CONFIG: &[u8] = br#"{"accounts":[{"id":"a","kind":"mail","imap":{"host":"IMAP.Example.com","port":993},"smtp":{"host":"smtp.example.com","port":587}},{"id":"d","kind":"dav","url":"https://caldav.icloud.com/"}]}"#;
    fn public(ip: &str) -> bool {
        match ip.parse::<IpAddr>().unwrap() {
            IpAddr::V4(a) => public_v4(a.octets()),
            IpAddr::V6(a) => public_v6(a.octets()),
        }
    }
    #[test]
    fn configured_accounts_and_discovery_are_scoped_by_host_and_port() {
        let mut p = Policy::default();
        p.set_config(CONFIG);
        for (host, port, expected) in [
            ("imap.example.com", 993, 1),
            ("IMAP.EXAMPLE.COM", 993, 1),
            ("imap.example.com", 143, 0),
            ("smtp.example.com", 587, 1),
            ("evil.example.com", 993, 0),
            ("example.com", 993, 0),
            ("caldav.icloud.com", 443, 1),
            ("p42-caldav.icloud.com", 443, 1),
            ("p42-caldav.icloud.com", 80, 0),
            ("icloud.com.evil.net", 443, 0),
            ("evilicloud.com", 443, 0),
        ] {
            assert_eq!(
                p.allowed(host.as_bytes(), port, 0),
                expected,
                "{host}:{port}"
            );
        }
        p.set_config(b"not json");
        assert_eq!(p.allowed(b"imap.example.com", 993, 0), 0);
    }
    #[test]
    fn private_and_embedded_addresses_are_denied() {
        for ip in [
            "0.0.0.0",
            "0.1.2.3",
            "10.0.0.1",
            "10.255.255.255",
            "127.0.0.1",
            "127.8.9.10",
            "100.64.0.1",
            "100.127.255.254",
            "169.254.169.254",
            "169.254.0.1",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.0.1",
            "192.168.255.255",
            "192.0.0.8",
            "198.18.0.1",
            "224.0.0.1",
            "239.255.255.250",
            "240.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "fe80::1",
            "febf::1",
            "fec0::1",
            "fc00::1",
            "fd12:3456::1",
            "ff02::1",
            "ff05::2",
            "::ffff:127.0.0.1",
            "::ffff:10.1.2.3",
            "::ffff:169.254.169.254",
            "::ffff:192.168.1.1",
            "::127.0.0.1",
            "64:ff9b::a00:1",
            "64:ff9b::7f00:1",
            "64:ff9b:1::1",
            "2001:db8::1",
            "2002:c0a8:0101::1",
            "2002:7f00:1::1",
        ] {
            assert!(!public(ip), "{ip}");
        }
    }
    #[test]
    fn public_and_public_embedded_addresses_are_allowed() {
        for ip in [
            "1.1.1.1",
            "8.8.8.8",
            "9.255.255.255",
            "11.0.0.1",
            "100.63.255.255",
            "100.128.0.1",
            "172.15.255.255",
            "172.32.0.1",
            "169.253.1.1",
            "192.167.1.1",
            "192.169.1.1",
            "223.255.255.254",
            "93.184.216.34",
            "2606:4700::1111",
            "2a00:1450:4001::200e",
            "::ffff:8.8.8.8",
            "64:ff9b::808:808",
            "2002:0808:0808::1",
        ] {
            assert!(public(ip), "{ip}");
        }
    }
    #[test]
    fn temporary_grants_expire_and_never_override_account_servers() {
        let mut p = Policy::default();
        p.set_config(CONFIG);
        p.grant(b"https://Images.Example.org/a", 10, 100);
        assert_eq!(p.allowed(b"images.example.org", 443, 110), 2);
        assert_eq!(p.allowed(b"images.example.org", 443, 111), 0);
        assert_eq!(p.allowed(b"images.example.org", 80, 105), 0);
        p.grant(b"http://images.example.org:8080/a", 100, 100);
        assert_eq!(p.allowed(b"images.example.org", 8080, 101), 0);
        p.grant(b"https://imap.example.com:993/a", 10, 100);
        assert_eq!(p.allowed(b"imap.example.com", 993, 101), 1);
        p.grant(b"http://cdn.example.org/a", 0, 100);
        assert_eq!(p.allowed(b"cdn.example.org", 80, 700), 2);
        assert_eq!(p.allowed(b"cdn.example.org", 80, 701), 0);
    }
    #[test]
    fn grants_are_bounded_reused_and_refreshable() {
        let mut p = Policy::default();
        for i in 0..MAX_GRANTS {
            p.grant(format!("https://img{i}.example.org").as_bytes(), 10, 100);
        }
        assert_eq!(p.grants.len(), MAX_GRANTS);
        p.grant(b"https://img1.example.org", 30, 105);
        assert_eq!(p.allowed(b"img1.example.org", 443, 125), 2);
        p.grant(b"https://replacement.example.org", 10, 105);
        assert_eq!(p.allowed(b"img0.example.org", 443, 105), 0);
        assert_eq!(p.allowed(b"replacement.example.org", 443, 105), 2);
        p.grant(b"https://after-expiry.example.org", 10, 120);
        assert_eq!(p.allowed(b"after-expiry.example.org", 443, 120), 2);
        assert_eq!(p.grants.len(), MAX_GRANTS);
    }
    #[test]
    fn url_and_config_input_limits_reject_malformed_values() {
        assert_eq!(
            url_host(b"HTTPS://user@Example.com:443/path").unwrap(),
            (b"example.com".to_vec(), 443)
        );
        assert_eq!(url_host(b"http://example.com").unwrap().1, 80);
        assert_eq!(url_host(b"https://[::1]:443/").unwrap().0, b"[::1]");
        for url in [
            b"ftp://example.com".as_slice(),
            b"https://",
            b"https://bad!host",
            b"https://example.com:0",
            b"https://example.com:65536",
            b"https://[::1",
            b"https://a b/",
        ] {
            assert!(url_host(url).is_none(), "{url:?}");
        }
        assert!(
            config_endpoints(br#"{"accounts":[{"imap":{"host":"x","port":993,"port":143}}]}"#)
                .is_empty()
        );
        let long = "x".repeat(254);
        assert!(!host_ok(long.as_bytes()));
    }
    #[test]
    fn ffi_sockaddr_handles_real_layouts_and_unknown_families() {
        let mut v4: libc::sockaddr_in = unsafe { std::mem::zeroed() };
        v4.sin_family = libc::AF_INET as _;
        v4.sin_addr.s_addr = u32::from_ne_bytes([127, 0, 0, 1]);
        assert_eq!(
            unsafe { mail_addr_public((&v4 as *const libc::sockaddr_in).cast()) },
            0
        );
        v4.sin_addr.s_addr = u32::from_ne_bytes([8, 8, 8, 8]);
        assert_eq!(
            unsafe { mail_addr_public((&v4 as *const libc::sockaddr_in).cast()) },
            1
        );
        let mut v6: libc::sockaddr_in6 = unsafe { std::mem::zeroed() };
        v6.sin6_family = libc::AF_INET6 as _;
        v6.sin6_addr.s6_addr = "::ffff:10.0.0.1"
            .parse::<std::net::Ipv6Addr>()
            .unwrap()
            .octets();
        assert_eq!(
            unsafe { mail_addr_public((&v6 as *const libc::sockaddr_in6).cast()) },
            0
        );
        v6.sin6_family = libc::AF_UNIX as _;
        assert_eq!(
            unsafe { mail_addr_public((&v6 as *const libc::sockaddr_in6).cast()) },
            0
        );
        assert_eq!(unsafe { mail_addr_public(ptr::null()) }, 0);
    }
}
