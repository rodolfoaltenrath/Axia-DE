//! Real Wayland socket tests for cropping, scaling, commit and resource lifetime.
use std::{
    ffi::{c_char, c_int, c_void},
    io::{Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd},
        unix::net::UnixStream,
    },
    ptr,
};
type Handle = c_void;
extern "C" {
    fn wl_display_create() -> *mut Handle;
    fn wl_display_destroy(display: *mut Handle);
    fn wl_display_init_shm(display: *mut Handle) -> c_int;
    fn wl_display_destroy_clients(display: *mut Handle);
    fn wl_display_flush_clients(display: *mut Handle);
    fn wl_display_get_event_loop(display: *mut Handle) -> *mut Handle;
    fn wl_event_loop_dispatch(event_loop: *mut Handle, timeout: c_int) -> c_int;
    fn wl_client_create(display: *mut Handle, fd: c_int) -> *mut Handle;
    fn wl_client_destroy(client: *mut Handle);
    fn wl_client_get_object(client: *mut Handle, id: u32) -> *mut Handle;
    fn wl_resource_get_user_data(resource: *mut Handle) -> *mut c_void;
    fn axia_wl_bind_viewporter(client: *mut Handle, data: *mut c_void, version: u32, id: u32);
    fn axia_wl_bind_presentation(client: *mut Handle, data: *mut c_void, version: u32, id: u32);
    fn viewport_fixture_new(client: *mut Handle) -> *mut Handle;
    fn viewport_fixture_commit(fixture: *mut Handle) -> c_int;
    fn viewport_fixture_presentation_unseen(fixture: *mut Handle) -> c_int;
    fn viewport_fixture_validate(fixture: *mut Handle) -> c_int;
    fn viewport_fixture_transform(fixture: *mut Handle, transform: c_int);
    fn viewport_fixture_pending_empty_input(fixture: *mut Handle) -> c_int;
    fn viewport_fixture_input_pending(fixture: *mut Handle) -> c_int;
    fn viewport_fixture_input_accepts(fixture: *mut Handle) -> c_int;
    fn viewport_fixture_pending_shm(fixture: *mut Handle, buffer: *mut Handle) -> c_int;
    fn memfd_create(name: *const c_char, flags: u32) -> c_int;
    fn ftruncate(fd: c_int, length: i64) -> c_int;
    fn sendmsg(fd: c_int, message: *const MsgHdr, flags: c_int) -> isize;
    fn viewport_fixture_pending_buffer(fixture: *mut Handle, w: c_int, h: c_int) -> c_int;
    fn viewport_fixture_clear_pending_buffer(fixture: *mut Handle);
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
        assert_eq!(viewport_fixture_commit(fixture), 1);
        assert_eq!(size(fixture), (100, 50)); // crop without destination
        assert_eq!(source(fixture), [3., 4., 200., 100.]);
        send(&mut peer, 4, 2, &[300, 200]);
        dispatch(display);
        assert_eq!(size(fixture), (100, 50));
        assert_eq!(viewport_fixture_commit(fixture), 1);
        assert_eq!(size(fixture), (300, 200));
        assert_eq!(source(fixture), [3., 4., 200., 100.]);
        assert_eq!(viewport_fixture_blocked(fixture), 1);
        send(&mut peer, 4, 1, &[(-256i32) as u32; 4]);
        send(&mut peer, 4, 2, &[(-1i32) as u32; 2]);
        dispatch(display);
        assert_eq!(size(fixture), (300, 200));
        assert_eq!(source(fixture), [3., 4., 200., 100.]);
        assert_eq!(viewport_fixture_commit(fixture), 1);
        assert_eq!(size(fixture), (320, 240));
        assert_eq!(source(fixture), [0., 0., 640., 480.]);
        assert_eq!(viewport_fixture_blocked(fixture), 1); // object still exists
        send(&mut peer, 4, 2, &[300, 200]); // destination without crop
        dispatch(display);
        assert_eq!(viewport_fixture_commit(fixture), 1);
        assert_eq!(size(fixture), (300, 200));
        assert_eq!(source(fixture), [0., 0., 640., 480.]);
        send(&mut peer, 4, 2, &[(-1i32) as u32; 2]);
        dispatch(display);
        assert_eq!(viewport_fixture_commit(fixture), 1);
        assert_eq!(size(fixture), (320, 240));
        send(&mut peer, 4, 1, &[384, 512, 25600, 12800]);
        send(&mut peer, 4, 2, &[300, 200]);
        dispatch(display);
        assert_eq!(viewport_fixture_commit(fixture), 1);
        send(&mut peer, 4, 0, &[]);
        dispatch(display);
        assert_eq!(size(fixture), (300, 200));
        assert_eq!(source(fixture), [3., 4., 200., 100.]);
        assert_eq!(viewport_fixture_blocked(fixture), 1); // reset is pending
        viewport_fixture_recompute(fixture);
        assert_eq!(size(fixture), (300, 200));
        assert_eq!(viewport_fixture_commit(fixture), 1);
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
        for case in 0..9 {
            invalid_request(case);
        }
        pending_buffer_validation();
        real_shm_buffer_validation();
        presentation_uses_real_surface_commit();
    }
}
unsafe fn presentation_uses_real_surface_commit() {
    let display = wl_display_create();
    let (server, mut peer) = UnixStream::pair().unwrap();
    peer.set_read_timeout(Some(std::time::Duration::from_secs(1)))
        .unwrap();
    let client = wl_client_create(display, server.into_raw_fd());
    axia_wl_bind_presentation(client, ptr::null_mut(), 1, 2);
    let fixture = viewport_fixture_new(client);
    assert!(!fixture.is_null());
    wl_display_flush_clients(display);
    let mut clock = [0; 12];
    peer.read_exact(&mut clock).unwrap();
    assert_eq!(u32::from_ne_bytes(clock[0..4].try_into().unwrap()), 2);
    send(&mut peer, 2, 1, &[3, 4]);
    dispatch(display);
    assert_eq!(viewport_fixture_presentation_unseen(fixture), 0);
    assert_eq!(viewport_fixture_commit(fixture), 1); // real wl_surface commit
    assert_eq!(viewport_fixture_presentation_unseen(fixture), 1);
    wl_display_flush_clients(display);
    let mut discarded = [0; 8];
    peer.read_exact(&mut discarded).unwrap();
    assert_eq!(u32::from_ne_bytes(discarded[0..4].try_into().unwrap()), 4);
    assert_eq!(
        u32::from_ne_bytes(discarded[4..8].try_into().unwrap()),
        (8 << 16) | 2
    );
    viewport_fixture_free(fixture);
    wl_client_destroy(client);
    wl_display_destroy(display);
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
        3 => {
            viewport_fixture_drop(fixture);
            send(&mut peer, 4, 2, &[10, 10]);
        }
        4 => send(&mut peer, 4, 1, &[0, 0, 257, 256]), // fractional source without destination
        5 => send(&mut peer, 4, 1, &[76800, 0, 5376, 256]), // past current buffer
        6 => {
            assert_eq!(viewport_fixture_pending_buffer(fixture, 32, 32), 1);
            send(&mut peer, 4, 1, &[0, 0, 5120, 256]); // pending buffer is only 16 logical pixels wide
        }
        7 => {
            assert_eq!(viewport_fixture_pending_buffer(fixture, 0, 0), 1);
            send(&mut peer, 4, 1, &[0, 0, 257, 256]); // no buffer does not bypass bad_size
        }
        _ => {
            viewport_fixture_transform(fixture, 1); // 90 degrees: logical width is 240
            send(&mut peer, 4, 1, &[58880, 0, 5120, 256]); // 230 + 20 exceeds 240
        }
    }
    dispatch(display);
    if case >= 4 {
        assert_eq!(viewport_fixture_pending_empty_input(fixture), 1);
        assert_eq!(viewport_fixture_commit(fixture), 0); // leave current state unchanged
        assert_eq!(viewport_fixture_input_pending(fixture), 1);
        assert_eq!(viewport_fixture_input_accepts(fixture), 1);
        assert_eq!(size(fixture), (320, 240));
        assert_eq!(source(fixture), [0., 0., 640., 480.]);
    }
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
        match case {
            3 => 3,
            4 | 7 => 1,
            5 | 6 | 8 => 2,
            _ => 0,
        }
    );
    wl_display_destroy_clients(display);
    viewport_fixture_free_allocations(fixture);
    wl_display_destroy(display);
}

unsafe fn pending_buffer_validation() {
    let display = wl_display_create();
    assert!(!display.is_null());
    let (server, mut peer) = UnixStream::pair().unwrap();
    let client = wl_client_create(display, server.into_raw_fd());
    assert!(!client.is_null());
    axia_wl_bind_viewporter(client, ptr::null_mut(), 1, 2);
    let fixture = viewport_fixture_new(client);
    assert!(!fixture.is_null());
    send(&mut peer, 2, 1, &[4, 3]);
    dispatch(display);
    viewport_fixture_transform(fixture, 1); // 90 degrees: logical height is 320
    send(&mut peer, 4, 1, &[0, 76544, 256, 5120]); // y=299, height=20
    dispatch(display);
    assert_eq!(viewport_fixture_validate(fixture), 1);
    viewport_fixture_transform(fixture, 0);
    send(&mut peer, 4, 1, &[76800, 0, 5376, 256]);
    dispatch(display);
    // This crop exceeds the current 640px buffer but fits the pending 1280px buffer.
    assert_eq!(viewport_fixture_pending_buffer(fixture, 1280, 960), 1);
    assert_eq!(viewport_fixture_validate(fixture), 1);
    // Detaching the buffer skips only the out-of-buffer check.
    assert_eq!(viewport_fixture_pending_buffer(fixture, 0, 0), 1);
    assert_eq!(viewport_fixture_validate(fixture), 1);
    viewport_fixture_clear_pending_buffer(fixture);
    viewport_fixture_free(fixture);
    wl_client_destroy(client);
    wl_display_destroy(display);
}

#[repr(C)]
struct IoVec {
    base: *mut c_void,
    len: usize,
}
#[repr(C)]
struct MsgHdr {
    name: *mut c_void,
    name_len: u32,
    iov: *mut IoVec,
    iov_len: usize,
    control: *mut c_void,
    control_len: usize,
    flags: c_int,
}
#[repr(C)]
struct CMsgHdr {
    len: usize,
    level: c_int,
    kind: c_int,
}
fn aligned(n: usize) -> usize {
    (n + std::mem::size_of::<usize>() - 1) & !(std::mem::size_of::<usize>() - 1)
}
unsafe fn send_with_fd(stream: &UnixStream, object: u32, opcode: u16, args: &[u32], fd: c_int) {
    let mut bytes = Vec::new();
    for word in [
        object,
        (((8 + args.len() * 4) as u32) << 16) | u32::from(opcode),
    ]
    .into_iter()
    .chain(args.iter().copied())
    {
        bytes.extend_from_slice(&word.to_ne_bytes());
    }
    let mut iov = IoVec {
        base: bytes.as_mut_ptr().cast(),
        len: bytes.len(),
    };
    let mut control = [0usize; 6];
    let header = control.as_mut_ptr().cast::<CMsgHdr>();
    (*header).len = aligned(std::mem::size_of::<CMsgHdr>()) + std::mem::size_of::<c_int>();
    (*header).level = 1; // SOL_SOCKET
    (*header).kind = 1; // SCM_RIGHTS
    let data = control
        .as_mut_ptr()
        .cast::<u8>()
        .add(aligned(std::mem::size_of::<CMsgHdr>()))
        .cast::<c_int>();
    data.write(fd);
    let msg = MsgHdr {
        name: ptr::null_mut(),
        name_len: 0,
        iov: &mut iov,
        iov_len: 1,
        control: control.as_mut_ptr().cast(),
        control_len: aligned((*header).len),
        flags: 0,
    };
    assert_eq!(sendmsg(stream.as_raw_fd(), &msg, 0), bytes.len() as isize);
}
unsafe fn real_shm_buffer_validation() {
    let display = wl_display_create();
    assert!(!display.is_null());
    assert_eq!(wl_display_init_shm(display), 0);
    let (server, mut peer) = UnixStream::pair().unwrap();
    peer.set_read_timeout(Some(std::time::Duration::from_secs(1)))
        .unwrap();
    let client = wl_client_create(display, server.into_raw_fd());
    assert!(!client.is_null());
    axia_wl_bind_viewporter(client, ptr::null_mut(), 1, 2);
    let fixture = viewport_fixture_new(client);
    assert!(!fixture.is_null());
    send(&mut peer, 2, 1, &[4, 3]); // viewport
    send(&mut peer, 1, 1, &[5]); // wl_display.get_registry
    dispatch(display);
    wl_display_flush_clients(display);
    let mut header = [0; 8];
    peer.read_exact(&mut header).unwrap();
    assert_eq!(u32::from_ne_bytes(header[0..4].try_into().unwrap()), 5);
    let sig = u32::from_ne_bytes(header[4..8].try_into().unwrap());
    assert_eq!(sig & 0xffff, 0); // wl_registry.global
    let len = (sig >> 16) as usize;
    assert!(len >= 24);
    let mut payload = vec![0; len - 8];
    peer.read_exact(&mut payload).unwrap();
    let global = u32::from_ne_bytes(payload[0..4].try_into().unwrap());
    assert_eq!(u32::from_ne_bytes(payload[4..8].try_into().unwrap()), 7);
    assert_eq!(&payload[8..15], b"wl_shm\0");
    let a = u32::from_ne_bytes(*b"wl_s");
    let b = u32::from_ne_bytes(*b"hm\0\0");
    send(&mut peer, 5, 0, &[global, 7, a, b, 1, 6]); // bind wl_shm
    dispatch(display);
    let size = 1280 * 960 * 4;
    let raw = memfd_create(c"axia-viewport-test".as_ptr(), 1);
    assert!(raw >= 0);
    let fd = OwnedFd::from_raw_fd(raw);
    assert_eq!(ftruncate(fd.as_raw_fd(), i64::from(size)), 0);
    send_with_fd(&peer, 6, 0, &[7, size as u32], fd.as_raw_fd()); // create_pool
    send(&mut peer, 7, 0, &[8, 0, 1280, 960, 5120, 0]); // shm buffer, ARGB8888
    dispatch(display);
    let buffer = wl_client_get_object(client, 8);
    assert!(!buffer.is_null());
    assert_eq!(viewport_fixture_pending_shm(fixture, buffer), 1);
    send(&mut peer, 4, 1, &[76800, 0, 5376, 256]);
    dispatch(display);
    assert_eq!(viewport_fixture_validate(fixture), 1); // fits pending 1280px, not current 640px
    send(&mut peer, 7, 0, &[9, 0, 32, 32, 128, 0]);
    dispatch(display);
    let small = wl_client_get_object(client, 9);
    assert!(!small.is_null());
    assert_eq!(viewport_fixture_pending_shm(fixture, small), 1);
    assert_eq!(viewport_fixture_validate(fixture), 0); // does not fit the pending 32px buffer
    viewport_fixture_clear_pending_buffer(fixture);
    viewport_fixture_free(fixture);
    wl_client_destroy(client);
    wl_display_destroy(display);
}
