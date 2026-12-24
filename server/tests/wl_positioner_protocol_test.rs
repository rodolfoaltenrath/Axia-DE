//! xdg_positioner requests and popup placement over a real Wayland socket.
use std::{
    ffi::{c_int, c_void},
    io::Write,
    os::{fd::IntoRawFd, unix::net::UnixStream},
};
type Handle = c_void;
extern "C" {
    fn wl_display_create() -> *mut Handle;
    fn wl_display_destroy(display: *mut Handle);
    fn wl_display_get_event_loop(display: *mut Handle) -> *mut Handle;
    fn wl_event_loop_dispatch(event_loop: *mut Handle, timeout: c_int) -> c_int;
    fn wl_client_create(display: *mut Handle, fd: c_int) -> *mut Handle;
    fn wl_client_destroy(client: *mut Handle);
    fn wl_client_get_object(client: *mut Handle, id: u32) -> *mut Handle;
    fn wl_resource_get_version(resource: *mut Handle) -> i32;
    fn position_fixture_bind(client: *mut Handle) -> i32;
    fn position_fixture_place(
        positioner: *mut Handle,
        has_parent: i32,
        px: i32,
        py: i32,
        gx: i32,
        gy: i32,
        has_output: i32,
        out: *mut i32,
    );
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
unsafe fn position(
    p: *mut Handle,
    parent: bool,
    x: i32,
    y: i32,
    gx: i32,
    gy: i32,
    output: bool,
) -> [i32; 4] {
    let mut result = [0; 4];
    position_fixture_place(
        p,
        i32::from(parent),
        x,
        y,
        gx,
        gy,
        i32::from(output),
        result.as_mut_ptr(),
    );
    result
}
#[test]
fn requests_position_flipping_sliding_and_lifetime() {
    unsafe {
        let display = wl_display_create();
        assert!(!display.is_null());
        let (server, mut peer) = UnixStream::pair().unwrap();
        let client = wl_client_create(display, server.into_raw_fd());
        assert!(!client.is_null());
        assert_eq!(position_fixture_bind(client), 1);
        send(&mut peer, 2, 1, &[3]);
        dispatch(display);
        let p = wl_client_get_object(client, 3);
        assert!(!p.is_null());
        assert_eq!(wl_resource_get_version(p), 6);
        assert_eq!(position(p, false, 0, 0, 0, 0, false), [0, 0, 0, 0]);
        send(&mut peer, 3, 1, &[100, 50]); // size
        send(&mut peer, 3, 2, &[10, 10, 20, 10]); // anchor rect
        send(&mut peer, 3, 3, &[8]);
        send(&mut peer, 3, 4, &[8]); // bottom right
        send(&mut peer, 3, 5, &[12]); // flip both axes
        dispatch(display);
        assert_eq!(position(p, false, 0, 0, 0, 0, false), [30, 20, 100, 50]);
        assert_eq!(
            position(p, true, 760, 570, 0, 0, false),
            [-90, -40, 100, 50]
        );
        assert_eq!(
            position(p, true, 750, 560, 10, 10, false),
            [-90, -40, 100, 50]
        );
        assert_eq!(
            position(p, true, 1760, 670, 0, 0, true),
            [-90, -40, 100, 50]
        );
        send(&mut peer, 3, 5, &[0]);
        dispatch(display);
        assert_eq!(
            position(p, true, 760, 570, 0, 0, false),
            [-60, -20, 100, 50]
        );
        assert_eq!(position(p, true, -30, -40, 0, 0, false), [30, 40, 100, 50]);
        send(&mut peer, 3, 6, &[(-3i32) as u32, 4]);
        dispatch(display);
        assert_eq!(position(p, false, 0, 0, 0, 0, false), [27, 24, 100, 50]);
        send(&mut peer, 3, 3, &[5]);
        send(&mut peer, 3, 4, &[5]);
        dispatch(display);
        assert_eq!(position(p, false, 0, 0, 0, 0, false), [-93, -36, 100, 50]);
        send(&mut peer, 3, 7, &[]);
        send(&mut peer, 3, 8, &[800, 600]);
        send(&mut peer, 3, 9, &[123]);
        dispatch(display); // preserved no-op requests
        assert_eq!(position(p, false, 0, 0, 0, 0, false), [-93, -36, 100, 50]);
        send(&mut peer, 2, 0, &[]);
        dispatch(display); // positioner outlives manager
        send(&mut peer, 3, 6, &[0, 0]);
        dispatch(display);
        assert_eq!(position(p, false, 0, 0, 0, 0, false), [-90, -40, 100, 50]);
        send(&mut peer, 3, 0, &[]);
        dispatch(display);
        assert!(wl_client_get_object(client, 3).is_null());
        wl_client_destroy(client);
        wl_display_destroy(display);
    }
}
