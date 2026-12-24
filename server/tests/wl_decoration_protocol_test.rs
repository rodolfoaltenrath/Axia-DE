//! XDG and KDE decoration negotiation over a real Wayland socket.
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
    fn axia_wl_bind_decoration(client: *mut Handle, data: *mut Handle, version: u32, id: u32);
    fn axia_wl_bind_kde_decoration(client: *mut Handle, data: *mut Handle, version: u32, id: u32);
    fn deco_fixture_new(client: *mut Handle) -> *mut Handle;
    fn deco_fixture_csd(f: *mut Handle) -> i32;
    fn deco_fixture_kde_ssd(f: *mut Handle) -> i32;
    fn deco_fixture_events() -> i32;
    fn deco_fixture_configured(f: *mut Handle, configured: i32);
    fn deco_fixture_drop_surface(f: *mut Handle);
    fn deco_fixture_free(f: *mut Handle);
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
#[test]
fn xdg_kde_precedence_reconfiguration_and_surface_lifetime() {
    unsafe {
        let display = wl_display_create();
        assert!(!display.is_null());
        let (server, mut peer) = UnixStream::pair().unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let client = wl_client_create(display, server.into_raw_fd());
        assert!(!client.is_null());
        axia_wl_bind_decoration(client, ptr::null_mut(), 1, 2);
        axia_wl_bind_kde_decoration(client, ptr::null_mut(), 1, 3);
        let f = deco_fixture_new(client);
        assert!(!f.is_null());
        wl_display_flush_clients(display);
        expect(&mut peer, 3, 0, &[2]);
        assert_eq!(
            (
                deco_fixture_csd(f),
                deco_fixture_kde_ssd(f),
                deco_fixture_events()
            ),
            (1, 0, 0)
        );
        send(&mut peer, 3, 0, &[7, 4]);
        dispatch(display);
        wl_display_flush_clients(display);
        expect(&mut peer, 7, 0, &[2]);
        send(&mut peer, 7, 1, &[2]);
        dispatch(display);
        wl_display_flush_clients(display);
        expect(&mut peer, 7, 0, &[2]);
        assert_eq!(
            (
                deco_fixture_csd(f),
                deco_fixture_kde_ssd(f),
                deco_fixture_events()
            ),
            (0, 1, 1)
        );
        send(&mut peer, 2, 1, &[8, 5]);
        dispatch(display);
        wl_display_flush_clients(display);
        expect(&mut peer, 8, 0, &[2]);
        send(&mut peer, 7, 1, &[1]);
        dispatch(display);
        wl_display_flush_clients(display);
        expect(&mut peer, 7, 0, &[1]);
        assert_eq!(
            (
                deco_fixture_csd(f),
                deco_fixture_kde_ssd(f),
                deco_fixture_events()
            ),
            (0, 0, 1)
        );
        send(&mut peer, 8, 1, &[1]);
        dispatch(display);
        wl_display_flush_clients(display);
        expect(&mut peer, 8, 0, &[1]);
        assert_eq!((deco_fixture_csd(f), deco_fixture_events()), (1, 2));
        deco_fixture_configured(f, 1);
        send(&mut peer, 8, 2, &[]);
        dispatch(display);
        wl_display_flush_clients(display);
        expect(&mut peer, 8, 0, &[2]);
        expect(&mut peer, 5, 0, &[640, 480, 0]);
        let (object, opcode, serial) = event(&mut peer);
        assert_eq!((object, opcode, serial.len()), (6, 0, 1));
        assert_ne!(serial[0], 0);
        assert_eq!((deco_fixture_csd(f), deco_fixture_events()), (0, 3));
        deco_fixture_configured(f, 0);
        send(&mut peer, 8, 1, &[999]);
        dispatch(display);
        wl_display_flush_clients(display);
        expect(&mut peer, 8, 0, &[2]);
        send(&mut peer, 8, 0, &[]);
        dispatch(display);
        assert_eq!((deco_fixture_csd(f), deco_fixture_events()), (1, 4));
        send(&mut peer, 7, 1, &[2]);
        dispatch(display);
        wl_display_flush_clients(display);
        expect(&mut peer, 7, 0, &[2]);
        assert_eq!(
            (
                deco_fixture_csd(f),
                deco_fixture_kde_ssd(f),
                deco_fixture_events()
            ),
            (0, 1, 5)
        );
        send(&mut peer, 2, 1, &[9, 5]);
        dispatch(display);
        wl_display_flush_clients(display);
        expect(&mut peer, 9, 0, &[2]);
        send(&mut peer, 9, 0, &[]);
        dispatch(display);
        assert_eq!((deco_fixture_csd(f), deco_fixture_events()), (0, 5));

        // Existing behaviour permits superseded objects: all must lose the surface safely.
        send(&mut peer, 2, 1, &[10, 5]);
        send(&mut peer, 2, 1, &[11, 5]);
        send(&mut peer, 3, 0, &[12, 4]);
        send(&mut peer, 3, 0, &[13, 4]);
        dispatch(display);
        wl_display_flush_clients(display);
        for id in [10, 11, 12, 13] {
            expect(&mut peer, id, 0, &[2]);
        }
        send(&mut peer, 10, 1, &[1]);
        dispatch(display);
        wl_display_flush_clients(display);
        expect(&mut peer, 10, 0, &[1]);
        send(&mut peer, 10, 0, &[]);
        dispatch(display);
        assert_eq!((deco_fixture_csd(f), deco_fixture_events()), (1, 6));
        send(&mut peer, 11, 1, &[2]);
        dispatch(display);
        wl_display_flush_clients(display);
        expect(&mut peer, 11, 0, &[2]);
        send(&mut peer, 2, 1, &[14, 5]);
        dispatch(display);
        wl_display_flush_clients(display);
        expect(&mut peer, 14, 0, &[2]);
        deco_fixture_drop_surface(f);
        send(&mut peer, 11, 1, &[1]);
        send(&mut peer, 14, 1, &[1]);
        for id in [7, 12, 13] {
            send(&mut peer, id, 1, &[1]);
        }
        dispatch(display);
        wl_display_flush_clients(display);
        for id in [11, 14, 7, 12, 13] {
            expect(&mut peer, id, 0, &[1]);
        }
        send(&mut peer, 2, 1, &[15, 5]);
        dispatch(display); // toplevel no longer has a surface
        wl_display_flush_clients(display);
        expect(&mut peer, 15, 0, &[2]);
        for id in [11, 14, 15, 7, 12, 13] {
            send(&mut peer, id, 0, &[]);
        }
        send(&mut peer, 2, 0, &[]);
        dispatch(display);
        deco_fixture_free(f);
        wl_client_destroy(client);
        wl_display_destroy(display);
    }
}
