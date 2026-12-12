//! Exercise the actual C ABI shared with the compositor and standalone tools.
use axia_codecs as _;
use std::ffi::{c_char, c_int, CString};

unsafe extern "C" {
    fn axia_mail_policy_set_config(config: *const c_char, len: usize);
    fn axia_mail_policy_allowed(host: *const c_char, port: c_int) -> c_int;
    fn mail_endpoint_allowed(
        config: *const c_char,
        len: usize,
        host: *const c_char,
        port: c_int,
    ) -> c_int;
    fn axia_mail_policy_allow_hosts(urls: *const *const c_char, n: c_int, seconds: c_int);
    fn mail_addr_public(addr: *const libc::sockaddr) -> c_int;
}
#[test]
fn connector_abi_enforces_config_grants_and_resolved_addresses() {
    let config = br#"{"accounts":[{"imap":{"host":"imap.example.com","port":993},"url":"https://caldav.example.com"}]}"#;
    let imap = CString::new("IMAP.EXAMPLE.COM").unwrap();
    let image = CString::new("images.example.net").unwrap();
    let url = CString::new("https://images.example.net/photo.png").unwrap();
    unsafe {
        axia_mail_policy_set_config(config.as_ptr().cast(), config.len());
        assert_eq!(
            mail_endpoint_allowed(config.as_ptr().cast(), config.len(), imap.as_ptr(), 993),
            1
        );
        assert_eq!(axia_mail_policy_allowed(imap.as_ptr(), 993), 1);
        assert_eq!(axia_mail_policy_allowed(image.as_ptr(), 443), 0);
        let urls = [url.as_ptr()];
        axia_mail_policy_allow_hosts(urls.as_ptr(), 1, 600);
        assert_eq!(axia_mail_policy_allowed(image.as_ptr(), 443), 2);
        assert_eq!(axia_mail_policy_allowed(image.as_ptr(), 80), 0);
        let mut addr: libc::sockaddr_in = std::mem::zeroed();
        addr.sin_family = libc::AF_INET as _;
        addr.sin_addr.s_addr = u32::from_ne_bytes([10, 0, 0, 1]);
        assert_eq!(
            mail_addr_public((&addr as *const libc::sockaddr_in).cast()),
            0
        );
        addr.sin_addr.s_addr = u32::from_ne_bytes([1, 1, 1, 1]);
        assert_eq!(
            mail_addr_public((&addr as *const libc::sockaddr_in).cast()),
            1
        );
        axia_mail_policy_set_config(std::ptr::null(), 0);
        assert_eq!(axia_mail_policy_allowed(imap.as_ptr(), 993), 0);
    }
}
