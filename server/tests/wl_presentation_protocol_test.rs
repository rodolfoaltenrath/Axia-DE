//! Presentation feedback queue ordering and events over a real Wayland socket.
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
    fn wl_display_flush_clients(display: *mut Handle);
    fn wl_display_get_event_loop(display: *mut Handle) -> *mut Handle;
    fn wl_event_loop_dispatch(event_loop: *mut Handle, timeout: c_int) -> c_int;
    fn wl_client_create(display: *mut Handle, fd: c_int) -> *mut Handle;
    fn wl_client_destroy(client: *mut Handle);
    fn axia_wl_bind_presentation(client: *mut Handle, data: *mut Handle, version: u32, id: u32);
    fn present_fixture_new(client: *mut Handle) -> *mut Handle;
    fn present_fixture_foreign_output(client: *mut Handle) -> i32;
    fn present_fixture_commit(f: *mut Handle);
    fn present_fixture_frame(f: *mut Handle);
    fn present_fixture_unseen(f: *mut Handle) -> i32;
    fn present_fixture_show(f: *mut Handle, ns: u64, seq: u32, refresh: u32);
    fn present_fixture_clear(f: *mut Handle);
    fn present_fixture_free(f: *mut Handle);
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
fn expect(peer: &mut UnixStream, object: u32, opcode: u16, args: &[u32]) {
    assert_eq!(event(peer), (object, opcode, args.to_vec()));
}
fn no_data(peer: &mut UnixStream) {
    peer.set_nonblocking(true).unwrap();
    let mut b = [0];
    assert!(matches!(peer.read(&mut b), Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock));
    peer.set_nonblocking(false).unwrap();
}
#[test]
fn feedback_follows_commit_frame_and_presentation_order() {
    unsafe {
        let display = wl_display_create();
        assert!(!display.is_null());
        let (server, mut peer) = UnixStream::pair().unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let client = wl_client_create(display, server.into_raw_fd());
        assert!(!client.is_null());
        axia_wl_bind_presentation(client, ptr::null_mut(), 1, 2);
        let fixture = present_fixture_new(client);
        assert!(!fixture.is_null());
        let (server2, _peer2) = UnixStream::pair().unwrap();
        let foreign = wl_client_create(display, server2.into_raw_fd());
        assert!(!foreign.is_null());
        assert_eq!(present_fixture_foreign_output(foreign), 1);
        wl_display_flush_clients(display);
        expect(&mut peer, 2, 0, &[1]); // CLOCK_MONOTONIC
        send(&mut peer, 2, 1, &[3, 6]);
        send(&mut peer, 2, 1, &[3, 7]);
        dispatch(display);
        present_fixture_frame(fixture);
        assert_eq!(present_fixture_unseen(fixture), 0); // uncommitted requests stay pending
        present_fixture_show(fixture, 0, 0, 0);
        wl_display_flush_clients(display);
        no_data(&mut peer);
        present_fixture_commit(fixture);
        assert_eq!(present_fixture_unseen(fixture), 1);
        wl_display_flush_clients(display);
        expect(&mut peer, 6, 2, &[]);
        expect(&mut peer, 7, 2, &[]);

        send(&mut peer, 2, 1, &[3, 8]);
        send(&mut peer, 2, 1, &[3, 9]);
        dispatch(display);
        present_fixture_commit(fixture);
        present_fixture_frame(fixture);
        send(&mut peer, 2, 1, &[3, 10]);
        dispatch(display); // remains pending
        let sec = 0x1_0000_0005_u64;
        let ns = sec * 1_000_000_000 + 123;
        present_fixture_show(fixture, ns, 12345, 16_666_666);
        wl_display_flush_clients(display);
        for id in [8, 9] {
            expect(&mut peer, id, 0, &[4]);
            expect(&mut peer, id, 0, &[5]);
            expect(&mut peer, id, 1, &[1, 5, 123, 16_666_666, 0, 12345, 7]);
        }
        present_fixture_commit(fixture);
        present_fixture_frame(fixture); // 10 is sent
        send(&mut peer, 2, 1, &[3, 11]);
        send(&mut peer, 2, 1, &[3, 12]);
        dispatch(display);
        present_fixture_commit(fixture); // 11 and 12 are committed
        send(&mut peer, 2, 1, &[3, 13]);
        dispatch(display); // 13 is pending
        send(&mut peer, 2, 0, &[]);
        dispatch(display); // feedback objects outlive manager
        assert_eq!(present_fixture_unseen(fixture), 1);
        wl_display_flush_clients(display);
        for id in [11, 12, 10] {
            expect(&mut peer, id, 2, &[]);
        }
        present_fixture_clear(fixture);
        wl_display_flush_clients(display);
        expect(&mut peer, 13, 2, &[]);
        assert_eq!(present_fixture_unseen(fixture), 0);
        wl_client_destroy(foreign);
        present_fixture_free(fixture);
        wl_client_destroy(client);
        wl_display_destroy(display);
    }
}
