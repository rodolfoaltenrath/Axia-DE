//! Real socket dispatch for the Rust tearing-control protocol and state.
use std::{
    ffi::{c_int, c_void},
    io::{Read, Write},
    os::{fd::IntoRawFd, unix::net::UnixStream},
    ptr,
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
    fn wl_resource_get_user_data(resource: *mut Handle) -> *mut c_void;
    fn axia_wl_bind_tearing(client: *mut Handle, data: *mut c_void, version: u32, id: u32);
    fn tear_fixture_new(client: *mut Handle) -> *mut Handle;
    fn tear_fixture_pending(fixture: *mut Handle) -> c_int;
    fn tear_fixture_current(fixture: *mut Handle) -> c_int;
    fn tear_fixture_commit(fixture: *mut Handle);
    fn tear_fixture_drop(fixture: *mut Handle);
    fn tear_fixture_free(fixture: *mut Handle);
    fn tear_fixture_free_allocations(fixture: *mut Handle);
}
fn send(stream: &mut UnixStream, object: u32, opcode: u16, args: &[u32]) {
    for word in [
        object,
        (((8 + args.len() * 4) as u32) << 16) | u32::from(opcode),
    ]
    .into_iter()
    .chain(args.iter().copied())
    {
        stream.write_all(&word.to_ne_bytes()).unwrap();
    }
}
unsafe fn dispatch(display: *mut Handle) {
    assert_eq!(
        wl_event_loop_dispatch(wl_display_get_event_loop(display), 100),
        0
    );
}
#[test]
fn commits_destroyed_surfaces_and_duplicate_controls() {
    unsafe {
        let display = wl_display_create();
        assert!(!display.is_null());
        let (server, mut peer) = UnixStream::pair().unwrap();
        let client = wl_client_create(display, server.into_raw_fd());
        assert!(!client.is_null());
        axia_wl_bind_tearing(client, ptr::null_mut(), 1, 2);
        let fixture = tear_fixture_new(client);
        assert!(!fixture.is_null());
        send(&mut peer, 2, 1, &[4, 3]);
        dispatch(display); // get_tearing_control
        let control = wl_client_get_object(client, 4);
        assert!(!control.is_null());
        assert_eq!(
            (tear_fixture_pending(fixture), tear_fixture_current(fixture)),
            (0, 0)
        );
        send(&mut peer, 4, 0, &[1]);
        dispatch(display); // async
        assert_eq!(
            (tear_fixture_pending(fixture), tear_fixture_current(fixture)),
            (1, 0)
        );
        tear_fixture_commit(fixture);
        assert_eq!(tear_fixture_current(fixture), 1);
        send(&mut peer, 4, 0, &[0]);
        dispatch(display); // vsync
        assert_eq!(
            (tear_fixture_pending(fixture), tear_fixture_current(fixture)),
            (0, 1)
        );
        send(&mut peer, 4, 0, &[1]);
        dispatch(display); // pending async must be reset by destroy
        assert_eq!(
            (tear_fixture_pending(fixture), tear_fixture_current(fixture)),
            (1, 1)
        );
        send(&mut peer, 4, 1, &[]);
        dispatch(display); // destroy control
        assert_eq!(
            (tear_fixture_pending(fixture), tear_fixture_current(fixture)),
            (0, 1)
        );
        tear_fixture_commit(fixture);
        assert_eq!(tear_fixture_current(fixture), 0);
        send(&mut peer, 2, 1, &[5, 3]);
        dispatch(display);
        let control = wl_client_get_object(client, 5);
        assert!(!control.is_null());
        send(&mut peer, 5, 0, &[1]);
        dispatch(display);
        tear_fixture_commit(fixture);
        assert_eq!(tear_fixture_current(fixture), 1);
        send(&mut peer, 2, 0, &[]);
        dispatch(display); // manager destruction leaves control alive
        assert!(!wl_resource_get_user_data(control).is_null());
        tear_fixture_drop(fixture);
        assert!(wl_resource_get_user_data(control).is_null());
        send(&mut peer, 5, 0, &[0]);
        send(&mut peer, 5, 1, &[]);
        dispatch(display);
        tear_fixture_free(fixture);
        wl_client_destroy(client);
        wl_display_destroy(display);
        duplicate_control_error();
    }
}
unsafe fn duplicate_control_error() {
    let display = wl_display_create();
    assert!(!display.is_null());
    let (server, mut peer) = UnixStream::pair().unwrap();
    peer.set_read_timeout(Some(std::time::Duration::from_secs(1)))
        .unwrap();
    let client = wl_client_create(display, server.into_raw_fd());
    assert!(!client.is_null());
    axia_wl_bind_tearing(client, ptr::null_mut(), 1, 2);
    let fixture = tear_fixture_new(client);
    assert!(!fixture.is_null());
    send(&mut peer, 2, 1, &[4, 3]);
    dispatch(display);
    send(&mut peer, 2, 1, &[5, 3]);
    dispatch(display);
    wl_display_flush_clients(display);
    let mut header = [0; 8];
    peer.read_exact(&mut header).unwrap();
    assert_eq!(u32::from_ne_bytes(header[0..4].try_into().unwrap()), 1);
    let signature = u32::from_ne_bytes(header[4..8].try_into().unwrap());
    assert_eq!(signature & 0xffff, 0);
    let length = (signature >> 16) as usize;
    assert!(length >= 20);
    let mut payload = vec![0; length - 8];
    peer.read_exact(&mut payload).unwrap();
    assert_eq!(u32::from_ne_bytes(payload[0..4].try_into().unwrap()), 2);
    assert_eq!(u32::from_ne_bytes(payload[4..8].try_into().unwrap()), 0);
    wl_display_destroy_clients(display);
    tear_fixture_free_allocations(fixture);
    wl_display_destroy(display);
}
