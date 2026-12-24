//! wl_surface frame callbacks and real commits over a Wayland socket.
use std::{
    ffi::{c_int, c_void},
    io::{Read, Write},
    os::{fd::IntoRawFd, unix::net::UnixStream},
    time::Duration,
};
type Handle = c_void;
extern "C" {
    static wl_compositor_interface: u8;
    fn wl_display_create() -> *mut Handle;
    fn wl_display_destroy(display: *mut Handle);
    fn wl_display_flush_clients(display: *mut Handle);
    fn wl_display_get_event_loop(display: *mut Handle) -> *mut Handle;
    fn wl_event_loop_dispatch(event_loop: *mut Handle, timeout: c_int) -> c_int;
    fn wl_client_create(display: *mut Handle, fd: c_int) -> *mut Handle;
    fn wl_client_destroy(client: *mut Handle);
    fn wl_client_get_object(client: *mut Handle, id: u32) -> *mut Handle;
    fn wl_resource_create(
        client: *mut Handle,
        interface: *const u8,
        version: c_int,
        id: u32,
    ) -> *mut Handle;
    fn wl_resource_destroy(resource: *mut Handle);
    fn viewport_fixture_new(client: *mut Handle) -> *mut Handle;
    fn viewport_fixture_enable_frame(fixture: *mut Handle);
    fn viewport_fixture_frames_done(fixture: *mut Handle, time: u32) -> i32;
    fn viewport_fixture_drop(fixture: *mut Handle);
    fn viewport_fixture_free(fixture: *mut Handle);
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
fn event(peer: &mut UnixStream) -> (u32, u16, Vec<u32>) {
    loop {
        let mut h = [0; 8];
        peer.read_exact(&mut h).unwrap();
        let object = u32::from_ne_bytes(h[0..4].try_into().unwrap());
        let signature = u32::from_ne_bytes(h[4..8].try_into().unwrap());
        let len = (signature >> 16) as usize;
        assert!((8..=1024).contains(&len) && len % 4 == 0);
        let mut bytes = vec![0; len - 8];
        peer.read_exact(&mut bytes).unwrap();
        if object == 1 && signature as u16 == 1 {
            continue;
        }
        let words = bytes
            .chunks_exact(4)
            .map(|b| u32::from_ne_bytes(b.try_into().unwrap()))
            .collect();
        return (object, signature as u16, words);
    }
}
fn expect_done(peer: &mut UnixStream, object: u32, time: u32) {
    assert_eq!(event(peer), (object, 0, vec![time]));
}
fn no_pending_event(peer: &mut UnixStream) {
    peer.set_nonblocking(true).unwrap();
    let mut byte = [0];
    assert!(
        matches!(peer.read(&mut byte), Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock)
    );
    peer.set_nonblocking(false).unwrap();
}
fn only_delete_ids(peer: &mut UnixStream) {
    peer.set_nonblocking(true).unwrap();
    loop {
        let mut header = [0; 8];
        match peer.read_exact(&mut header) {
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
            Err(e) => panic!("reading event header: {e}"),
            Ok(()) => {}
        }
        assert_eq!(u32::from_ne_bytes(header[0..4].try_into().unwrap()), 1);
        assert_eq!(
            u32::from_ne_bytes(header[4..8].try_into().unwrap()),
            (12 << 16) | 1
        );
        let mut id = [0; 4];
        peer.read_exact(&mut id).unwrap();
    }
    peer.set_nonblocking(false).unwrap();
}
#[test]
fn callbacks_follow_real_commits_and_surface_lifetime() {
    unsafe {
        let display = wl_display_create();
        assert!(!display.is_null());
        let (server, mut peer) = UnixStream::pair().unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let client = wl_client_create(display, server.into_raw_fd());
        assert!(!client.is_null());
        assert!(!wl_resource_create(client, &raw const wl_compositor_interface, 1, 2).is_null());
        let fixture = viewport_fixture_new(client);
        assert!(!fixture.is_null());
        viewport_fixture_enable_frame(fixture);
        send(&mut peer, 3, 3, &[4]);
        send(&mut peer, 3, 3, &[5]);
        dispatch(display);
        assert_eq!(viewport_fixture_frames_done(fixture, 42), 0);
        wl_display_flush_clients(display);
        no_pending_event(&mut peer);
        send(&mut peer, 3, 6, &[]);
        dispatch(display); // real surface commit
        assert_eq!(viewport_fixture_frames_done(fixture, 42), 1);
        wl_display_flush_clients(display);
        expect_done(&mut peer, 4, 42);
        expect_done(&mut peer, 5, 42);
        assert_eq!(viewport_fixture_frames_done(fixture, 42), 0);

        send(&mut peer, 3, 3, &[6]);
        send(&mut peer, 3, 6, &[]);
        send(&mut peer, 3, 3, &[7]);
        send(&mut peer, 3, 6, &[]);
        send(&mut peer, 3, 3, &[8]);
        dispatch(display);
        assert_eq!(viewport_fixture_frames_done(fixture, u32::MAX), 1);
        wl_display_flush_clients(display);
        expect_done(&mut peer, 6, u32::MAX);
        expect_done(&mut peer, 7, u32::MAX);
        assert_eq!(viewport_fixture_frames_done(fixture, 7), 0); // 8 is pending
        send(&mut peer, 3, 6, &[]);
        dispatch(display);
        let committed = wl_client_get_object(client, 8);
        assert!(!committed.is_null());
        wl_resource_destroy(committed); // client teardown can remove a committed callback
        assert_eq!(viewport_fixture_frames_done(fixture, 7), 0);
        send(&mut peer, 3, 3, &[9]);
        dispatch(display);
        let pending = wl_client_get_object(client, 9);
        assert!(!pending.is_null());
        wl_resource_destroy(pending);
        send(&mut peer, 3, 6, &[]);
        dispatch(display);
        assert_eq!(viewport_fixture_frames_done(fixture, 7), 0);
        send(&mut peer, 3, 3, &[10]);
        send(&mut peer, 3, 6, &[]);
        send(&mut peer, 3, 3, &[11]);
        dispatch(display);
        viewport_fixture_drop(fixture); // pending and committed callbacks are destroyed silently
        assert!(wl_client_get_object(client, 10).is_null());
        assert!(wl_client_get_object(client, 11).is_null());
        wl_display_flush_clients(display);
        only_delete_ids(&mut peer);
        viewport_fixture_free(fixture);
        wl_client_destroy(client);
        wl_display_destroy(display);
    }
}
