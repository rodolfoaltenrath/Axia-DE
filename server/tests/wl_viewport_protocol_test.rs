//! Real Wayland socket tests for cropping, scaling, commit and resource lifetime.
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
    fn axia_wl_bind_viewporter(client: *mut Handle, data: *mut c_void, version: u32, id: u32);
    fn viewport_fixture_new(client: *mut Handle) -> *mut Handle;
    fn viewport_fixture_commit(fixture: *mut Handle);
    fn viewport_fixture_recompute(fixture: *mut Handle);
    fn viewport_fixture_width(fixture: *mut Handle) -> c_int;
    fn viewport_fixture_height(fixture: *mut Handle) -> c_int;
    fn viewport_fixture_blocked(fixture: *mut Handle) -> c_int;
    fn viewport_fixture_source(fixture: *mut Handle, out: *mut f32);
    fn viewport_fixture_drop(fixture: *mut Handle);
    fn viewport_fixture_free(fixture: *mut Handle);
    fn viewport_fixture_free_allocations(fixture: *mut Handle);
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
unsafe fn size(f: *mut Handle) -> (i32, i32) {
    (viewport_fixture_width(f), viewport_fixture_height(f))
}
unsafe fn source(f: *mut Handle) -> [f32; 4] {
    let mut out = [0.; 4];
    viewport_fixture_source(f, out.as_mut_ptr());
    out
}
#[test]
fn crop_scale_pending_lifetime_and_errors() {
    unsafe {
        let display = wl_display_create();
        assert!(!display.is_null());
        let (server, mut peer) = UnixStream::pair().unwrap();
        let client = wl_client_create(display, server.into_raw_fd());
        assert!(!client.is_null());
        axia_wl_bind_viewporter(client, ptr::null_mut(), 1, 2);
        let fixture = viewport_fixture_new(client);
        assert!(!fixture.is_null());
        assert_eq!(size(fixture), (320, 240));
        assert_eq!(source(fixture), [0., 0., 640., 480.]);
        send(&mut peer, 2, 1, &[4, 3]);
        dispatch(display);
        send(&mut peer, 4, 1, &[384, 512, 25600, 12800]); // source 1.5, 2, 100, 50
        dispatch(display);
        assert_eq!(size(fixture), (320, 240));
        assert_eq!(source(fixture), [0., 0., 640., 480.]);
        viewport_fixture_recompute(fixture); // GPU recovery must not commit pending crop
        assert_eq!(size(fixture), (320, 240));
        viewport_fixture_commit(fixture);
        assert_eq!(size(fixture), (100, 50)); // crop without destination
        assert_eq!(source(fixture), [3., 4., 200., 100.]);
        send(&mut peer, 4, 2, &[300, 200]);
        dispatch(display);
        assert_eq!(size(fixture), (100, 50));
        viewport_fixture_commit(fixture);
        assert_eq!(size(fixture), (300, 200));
        assert_eq!(source(fixture), [3., 4., 200., 100.]);
        assert_eq!(viewport_fixture_blocked(fixture), 1);
        send(&mut peer, 4, 1, &[(-256i32) as u32; 4]);
        send(&mut peer, 4, 2, &[(-1i32) as u32; 2]);
        dispatch(display);
        assert_eq!(size(fixture), (300, 200));
        assert_eq!(source(fixture), [3., 4., 200., 100.]);
        viewport_fixture_commit(fixture);
        assert_eq!(size(fixture), (320, 240));
        assert_eq!(source(fixture), [0., 0., 640., 480.]);
        assert_eq!(viewport_fixture_blocked(fixture), 1); // object still exists
        send(&mut peer, 4, 2, &[300, 200]); // destination without crop
        dispatch(display);
        viewport_fixture_commit(fixture);
        assert_eq!(size(fixture), (300, 200));
        assert_eq!(source(fixture), [0., 0., 640., 480.]);
        send(&mut peer, 4, 2, &[(-1i32) as u32; 2]);
        dispatch(display);
        viewport_fixture_commit(fixture);
        assert_eq!(size(fixture), (320, 240));
        send(&mut peer, 4, 1, &[384, 512, 25600, 12800]);
        send(&mut peer, 4, 2, &[300, 200]);
        dispatch(display);
        viewport_fixture_commit(fixture);
        send(&mut peer, 4, 0, &[]);
        dispatch(display);
        assert_eq!(size(fixture), (300, 200));
        assert_eq!(source(fixture), [3., 4., 200., 100.]);
        assert_eq!(viewport_fixture_blocked(fixture), 1); // reset is pending
        viewport_fixture_recompute(fixture);
        assert_eq!(size(fixture), (300, 200));
        viewport_fixture_commit(fixture);
        assert_eq!(size(fixture), (320, 240));
        assert_eq!(source(fixture), [0., 0., 640., 480.]);
        assert_eq!(viewport_fixture_blocked(fixture), 0);
        send(&mut peer, 2, 1, &[5, 3]);
        dispatch(display);
        let viewport = wl_client_get_object(client, 5);
        assert!(!viewport.is_null());
        send(&mut peer, 2, 0, &[]);
        dispatch(display); // manager can be destroyed first
        viewport_fixture_drop(fixture);
        assert!(wl_resource_get_user_data(viewport).is_null());
        send(&mut peer, 5, 0, &[]);
        dispatch(display);
        viewport_fixture_free(fixture);
        wl_client_destroy(client);
        wl_display_destroy(display);
        for case in 0..4 {
            invalid_request(case);
        }
    }
}
unsafe fn invalid_request(case: i32) {
    let display = wl_display_create();
    assert!(!display.is_null());
    let (server, mut peer) = UnixStream::pair().unwrap();
    peer.set_read_timeout(Some(std::time::Duration::from_secs(1)))
        .unwrap();
    let client = wl_client_create(display, server.into_raw_fd());
    assert!(!client.is_null());
    axia_wl_bind_viewporter(client, ptr::null_mut(), 1, 2);
    let fixture = viewport_fixture_new(client);
    assert!(!fixture.is_null());
    send(&mut peer, 2, 1, &[4, 3]);
    dispatch(display);
    match case {
        0 => send(&mut peer, 2, 1, &[5, 3]), // duplicate
        1 => send(&mut peer, 4, 1, &[0, 0, (-256i32) as u32, 256]), // mixed reset
        2 => send(&mut peer, 4, 2, &[0, 10]),
        _ => {
            viewport_fixture_drop(fixture);
            send(&mut peer, 4, 2, &[10, 10]);
        }
    }
    dispatch(display);
    wl_display_flush_clients(display);
    let payload = loop {
        let mut header = [0; 8];
        peer.read_exact(&mut header).unwrap();
        assert_eq!(u32::from_ne_bytes(header[0..4].try_into().unwrap()), 1);
        let sig = u32::from_ne_bytes(header[4..8].try_into().unwrap());
        let len = (sig >> 16) as usize;
        assert!(len >= 8);
        let mut payload = vec![0; len - 8];
        peer.read_exact(&mut payload).unwrap();
        if sig & 0xffff == 0 {
            break payload;
        }
        assert_eq!(sig & 0xffff, 1); // wl_display.delete_id may precede the error
    };
    assert!(payload.len() >= 12);
    assert_eq!(
        u32::from_ne_bytes(payload[0..4].try_into().unwrap()),
        if case == 0 { 2 } else { 4 }
    );
    assert_eq!(
        u32::from_ne_bytes(payload[4..8].try_into().unwrap()),
        if case == 3 { 3 } else { 0 }
    );
    wl_display_destroy_clients(display);
    viewport_fixture_free_allocations(fixture);
    wl_display_destroy(display);
}
