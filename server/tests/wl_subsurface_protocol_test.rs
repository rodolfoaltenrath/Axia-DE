//! Real socket dispatch for subsurfaces, using the production C surface tree.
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
    fn axia_wl_bind_subcompositor(client: *mut Handle, data: *mut c_void, version: u32, id: u32);
    fn sub_fixture_new(client: *mut Handle) -> *mut Handle;
    fn sub_fixture_children(fixture: *mut Handle) -> c_int;
    fn sub_fixture_role(fixture: *mut Handle) -> c_int;
    fn sub_fixture_pending_x(fixture: *mut Handle) -> c_int;
    fn sub_fixture_pending_y(fixture: *mut Handle) -> c_int;
    fn sub_fixture_validate(fixture: *mut Handle, which: c_int) -> c_int;
    fn sub_fixture_drop_child(fixture: *mut Handle);
    fn sub_fixture_free(fixture: *mut Handle);
    fn sub_fixture_free_allocations(fixture: *mut Handle);
}
fn send(stream: &mut UnixStream, object: u32, opcode: u16, args: &[u32]) {
    for word in [
        object,
        (((8 + 4 * args.len()) as u32) << 16) | u32::from(opcode),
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
fn resource_lifetime_and_surface_tree() {
    unsafe {
        let display = wl_display_create();
        assert!(!display.is_null());
        let (server, mut peer) = UnixStream::pair().unwrap();
        let client = wl_client_create(display, server.into_raw_fd());
        assert!(!client.is_null());
        axia_wl_bind_subcompositor(client, ptr::null_mut(), 1, 2);
        let fixture = sub_fixture_new(client);
        assert!(!fixture.is_null());
        assert_eq!(sub_fixture_validate(fixture, 0), 0);
        assert_eq!(sub_fixture_validate(fixture, 1), 2);
        assert_eq!(sub_fixture_validate(fixture, 3), 3); // full parent
        send(&mut peer, 2, 1, &[5, 3, 4]);
        dispatch(display);
        let sub = wl_client_get_object(client, 5);
        assert!(!sub.is_null());
        assert_eq!(sub_fixture_children(fixture), 1);
        assert_eq!(sub_fixture_role(fixture), 3); // R_SUB
        assert_eq!(sub_fixture_validate(fixture, 0), 1); // already has role
        assert_eq!(sub_fixture_validate(fixture, 2), 2); // parent is a descendant
        send(&mut peer, 5, 1, &[(-23i32) as u32, 41]);
        send(&mut peer, 5, 4, &[]); // sync
        send(&mut peer, 5, 5, &[]); // desync
        dispatch(display);
        assert_eq!(
            (
                sub_fixture_pending_x(fixture),
                sub_fixture_pending_y(fixture)
            ),
            (-23, 41)
        );
        send(&mut peer, 5, 0, &[]);
        dispatch(display);
        assert_eq!(sub_fixture_children(fixture), 0);
        assert_eq!(sub_fixture_role(fixture), 0);
        send(&mut peer, 2, 1, &[6, 3, 4]);
        dispatch(display);
        let sub = wl_client_get_object(client, 6);
        assert!(!sub.is_null());
        assert!(!wl_resource_get_user_data(sub).is_null());
        sub_fixture_drop_child(fixture);
        assert!(wl_resource_get_user_data(sub).is_null());
        send(&mut peer, 6, 1, &[99, 88]);
        send(&mut peer, 6, 0, &[]);
        dispatch(display);
        sub_fixture_free(fixture);
        wl_client_destroy(client);
        wl_display_destroy(display);
        for case in 0..3 {
            verify_invalid_request(case);
        }
    }
}

unsafe fn verify_invalid_request(case: i32) {
    let display = wl_display_create();
    assert!(!display.is_null());
    let (server, mut peer) = UnixStream::pair().unwrap();
    peer.set_read_timeout(Some(std::time::Duration::from_secs(1)))
        .unwrap();
    let client = wl_client_create(display, server.into_raw_fd());
    assert!(!client.is_null());
    axia_wl_bind_subcompositor(client, ptr::null_mut(), 1, 2);
    let fixture = sub_fixture_new(client);
    assert!(!fixture.is_null());
    if case != 0 {
        send(&mut peer, 2, 1, &[5, 3, 4]);
        dispatch(display);
    }
    match case {
        0 => send(&mut peer, 2, 1, &[5, 4, 4]), // self parent
        1 => send(&mut peer, 2, 1, &[6, 3, 4]), // duplicate role
        _ => send(&mut peer, 2, 1, &[6, 4, 3]), // cycle
    }
    dispatch(display);
    wl_display_flush_clients(display);
    let mut header = [0; 8];
    peer.read_exact(&mut header).unwrap();
    assert_eq!(u32::from_ne_bytes(header[0..4].try_into().unwrap()), 1);
    let signature = u32::from_ne_bytes(header[4..8].try_into().unwrap());
    assert_eq!(signature & 0xffff, 0); // wl_display.error
    let length = (signature >> 16) as usize;
    assert!(length >= 20);
    let mut payload = vec![0; length - 8];
    peer.read_exact(&mut payload).unwrap();
    assert_eq!(u32::from_ne_bytes(payload[0..4].try_into().unwrap()), 2);
    assert_eq!(
        u32::from_ne_bytes(payload[4..8].try_into().unwrap()),
        if case == 1 { 0 } else { 1 }
    );
    wl_display_destroy_clients(display);
    sub_fixture_free_allocations(fixture);
    wl_display_destroy(display);
}
