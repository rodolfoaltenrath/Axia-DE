//! Fractional and integer preferred-scale events through real Wayland sockets.
use std::{
    ffi::{c_int, c_void},
    io::{Read, Write},
    os::{fd::IntoRawFd, unix::net::UnixStream},
    ptr,
    time::Duration,
};
type Handle = c_void;
extern "C" {
    fn wl_display_create() -> *mut Handle;
    fn wl_display_destroy(display: *mut Handle);
    fn wl_display_destroy_clients(display: *mut Handle);
    fn wl_display_flush_clients(display: *mut Handle);
    fn wl_display_get_event_loop(display: *mut Handle) -> *mut Handle;
    fn wl_event_loop_dispatch(event_loop: *mut Handle, timeout: c_int) -> c_int;
    fn wl_client_create(display: *mut Handle, fd: c_int) -> *mut Handle;
    fn wl_client_destroy(client: *mut Handle);
    fn wl_client_get_object(client: *mut Handle, id: u32) -> *mut Handle;
    fn wl_resource_get_user_data(resource: *mut Handle) -> *mut Handle;
    fn axia_wl_bind_fractional(client: *mut Handle, data: *mut Handle, version: u32, id: u32);
    fn frac_fixture_new(client: *mut Handle, fallback: i32, version: i32) -> *mut Handle;
    fn frac_fixture_set(fixture: *mut Handle, percent: i32);
    fn frac_fixture_preferred(fixture: *mut Handle) -> i32;
    fn frac_fixture_has_object(fixture: *mut Handle) -> i32;
    fn frac_fixture_drop(fixture: *mut Handle);
    fn frac_fixture_free(fixture: *mut Handle);
    fn frac_fixture_free_allocations(fixture: *mut Handle);
}
fn send(peer: &mut UnixStream, object: u32, opcode: u16, args: &[u32]) {
    for word in [
        object,
        (((8 + args.len() * 4) as u32) << 16) | u32::from(opcode),
    ]
    .into_iter()
    .chain(args.iter().copied())
    {
        peer.write_all(&word.to_ne_bytes()).unwrap();
    }
}
unsafe fn dispatch(d: *mut Handle) {
    assert_eq!(wl_event_loop_dispatch(wl_display_get_event_loop(d), 100), 0);
}
fn event(peer: &mut UnixStream) -> (u32, u16, Vec<u8>) {
    loop {
        let mut h = [0; 8];
        peer.read_exact(&mut h).unwrap();
        let object = u32::from_ne_bytes(h[0..4].try_into().unwrap());
        let signature = u32::from_ne_bytes(h[4..8].try_into().unwrap());
        let len = (signature >> 16) as usize;
        assert!((8..=1024).contains(&len));
        let mut data = vec![0; len - 8];
        peer.read_exact(&mut data).unwrap();
        if object == 1 && signature as u16 == 1 {
            continue;
        }
        return (object, signature as u16, data);
    }
}
fn expect(peer: &mut UnixStream, object: u32, opcode: u16, value: u32) {
    let (actual, op, bytes) = event(peer);
    assert_eq!((actual, op, bytes.len()), (object, opcode, 4));
    assert_eq!(u32::from_ne_bytes(bytes.try_into().unwrap()), value);
}
fn no_data(peer: &mut UnixStream) {
    peer.set_nonblocking(true).unwrap();
    let mut byte = [0];
    assert!(
        matches!(peer.read(&mut byte), Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock)
    );
    peer.set_nonblocking(false).unwrap();
}
#[test]
fn preferred_scale_lifetime_and_duplicate_error() {
    unsafe {
        let display = wl_display_create();
        assert!(!display.is_null());
        let (server, mut peer) = UnixStream::pair().unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let client = wl_client_create(display, server.into_raw_fd());
        assert!(!client.is_null());
        axia_wl_bind_fractional(client, ptr::null_mut(), 1, 2);
        let fixture = frac_fixture_new(client, 125, 6);
        assert!(!fixture.is_null());
        send(&mut peer, 2, 1, &[4, 3]);
        dispatch(display);
        wl_display_flush_clients(display);
        expect(&mut peer, 4, 0, 150);
        assert_eq!(
            (
                frac_fixture_preferred(fixture),
                frac_fixture_has_object(fixture)
            ),
            (0, 1)
        );
        frac_fixture_set(fixture, 175);
        wl_display_flush_clients(display);
        expect(&mut peer, 4, 0, 210);
        expect(&mut peer, 3, 2, 2);
        assert_eq!(frac_fixture_preferred(fixture), 175);
        frac_fixture_set(fixture, 175);
        wl_display_flush_clients(display);
        no_data(&mut peer);
        frac_fixture_set(fixture, 133);
        wl_display_flush_clients(display);
        expect(&mut peer, 4, 0, 159);
        expect(&mut peer, 3, 2, 2);
        send(&mut peer, 4, 0, &[]);
        dispatch(display);
        assert_eq!(
            (
                frac_fixture_preferred(fixture),
                frac_fixture_has_object(fixture)
            ),
            (133, 0)
        );
        send(&mut peer, 2, 1, &[5, 3]);
        dispatch(display);
        wl_display_flush_clients(display);
        expect(&mut peer, 5, 0, 159);
        let scale = wl_client_get_object(client, 5);
        assert!(!scale.is_null());
        send(&mut peer, 2, 0, &[]);
        dispatch(display); // manager can go first
        frac_fixture_drop(fixture);
        assert!(wl_resource_get_user_data(scale).is_null());
        send(&mut peer, 5, 0, &[]);
        dispatch(display); // surface can go first
        frac_fixture_free(fixture);
        wl_client_destroy(client);
        wl_display_destroy(display);

        // Older surfaces must not receive the version-6 integer-scale event.
        let display = wl_display_create();
        let (server, mut peer) = UnixStream::pair().unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let client = wl_client_create(display, server.into_raw_fd());
        axia_wl_bind_fractional(client, ptr::null_mut(), 1, 2);
        let fixture = frac_fixture_new(client, 100, 1);
        send(&mut peer, 2, 1, &[4, 3]);
        dispatch(display);
        wl_display_flush_clients(display);
        expect(&mut peer, 4, 0, 120);
        frac_fixture_set(fixture, 150);
        wl_display_flush_clients(display);
        expect(&mut peer, 4, 0, 180);
        no_data(&mut peer);
        frac_fixture_free(fixture);
        wl_client_destroy(client);
        wl_display_destroy(display);

        // Only one fractional object may be associated with a surface.
        let display = wl_display_create();
        let (server, mut peer) = UnixStream::pair().unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let client = wl_client_create(display, server.into_raw_fd());
        axia_wl_bind_fractional(client, ptr::null_mut(), 1, 2);
        let fixture = frac_fixture_new(client, 100, 6);
        send(&mut peer, 2, 1, &[4, 3]);
        dispatch(display);
        wl_display_flush_clients(display);
        expect(&mut peer, 4, 0, 120);
        send(&mut peer, 2, 1, &[5, 3]);
        dispatch(display);
        wl_display_flush_clients(display);
        let (object, op, payload) = event(&mut peer);
        assert_eq!((object, op), (1, 0));
        assert_eq!(u32::from_ne_bytes(payload[0..4].try_into().unwrap()), 2);
        assert_eq!(u32::from_ne_bytes(payload[4..8].try_into().unwrap()), 0);
        wl_display_destroy_clients(display);
        frac_fixture_free_allocations(fixture);
        wl_display_destroy(display);
    }
}
