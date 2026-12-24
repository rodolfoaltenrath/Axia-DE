//! Pointer-constraint requests and events over an actual Wayland socket.
use std::{
    ffi::{c_char, c_int, c_void, CStr},
    io::{Read, Write},
    os::{fd::IntoRawFd, unix::net::UnixStream},
    ptr,
    sync::atomic::{AtomicI32, AtomicUsize, Ordering},
    time::Duration,
};
type Handle = c_void;
#[repr(C)]
struct Interface {
    name: *const c_char,
    version: i32,
    method_count: i32,
    methods: *const Message,
    event_count: i32,
    events: *const Message,
}
#[repr(C)]
struct Message {
    name: *const c_char,
    signature: *const c_char,
    types: *const *const Interface,
}
static POINTER_ON: AtomicI32 = AtomicI32::new(1);
static KEYBOARD_ON: AtomicI32 = AtomicI32::new(1);
static CURSOR_CHANGES: AtomicUsize = AtomicUsize::new(0);
#[no_mangle]
unsafe extern "C" fn axia_constraint_focus(_: *mut Handle, on: *mut i32, kb: *mut i32) {
    *on = POINTER_ON.load(Ordering::SeqCst);
    *kb = KEYBOARD_ON.load(Ordering::SeqCst);
}
#[no_mangle]
extern "C" fn axia_constraint_cursor_changed() {
    CURSOR_CHANGES.fetch_add(1, Ordering::SeqCst);
}
extern "C" {
    static wl_pointer_interface: u8;
    static wl_surface_interface: u8;
    static axia_pointer_constraints_interface: Interface;
    fn wl_display_create() -> *mut Handle;
    fn wl_display_destroy(display: *mut Handle);
    fn wl_display_destroy_clients(display: *mut Handle);
    fn wl_display_flush_clients(display: *mut Handle);
    fn wl_display_get_event_loop(display: *mut Handle) -> *mut Handle;
    fn wl_event_loop_dispatch(event_loop: *mut Handle, timeout: c_int) -> c_int;
    fn wl_client_create(display: *mut Handle, fd: c_int) -> *mut Handle;
    fn wl_client_destroy(client: *mut Handle);
    fn wl_resource_create(
        client: *mut Handle,
        interface: *const u8,
        version: c_int,
        id: u32,
    ) -> *mut Handle;
    fn wl_resource_set_implementation(
        resource: *mut Handle,
        implementation: *const c_void,
        data: *mut c_void,
        destroy: Option<unsafe extern "C" fn(*mut Handle)>,
    );
    fn axia_wl_bind_pointer_constraints(
        client: *mut Handle,
        data: *mut Handle,
        version: u32,
        id: u32,
    );
    fn axia_constraint_update();
    fn axia_constraint_escape();
    fn axia_constraint_surface_gone(surface: *mut Handle);
    fn axia_constraint_confined_surface() -> *mut Handle;
    fn wl_pointer_locked() -> i32;
}

#[test]
fn descriptors_match_the_wayland_protocol() {
    unsafe fn s(p: *const c_char) -> &'static str {
        CStr::from_ptr(p).to_str().unwrap()
    }
    unsafe fn check(i: &Interface, name: &str, requests: &[(&str, &str)], events: &[(&str, &str)]) {
        assert_eq!((s(i.name), i.version), (name, 1));
        assert_eq!(i.method_count as usize, requests.len());
        assert_eq!(i.event_count as usize, events.len());
        for (n, expected) in requests.iter().enumerate() {
            let m = &*i.methods.add(n);
            assert_eq!((s(m.name), s(m.signature)), *expected);
        }
        for (n, expected) in events.iter().enumerate() {
            let m = &*i.events.add(n);
            assert_eq!((s(m.name), s(m.signature)), *expected);
        }
    }
    unsafe {
        let manager = &axia_pointer_constraints_interface;
        check(
            manager,
            "zwp_pointer_constraints_v1",
            &[
                ("destroy", ""),
                ("lock_pointer", "noo?ou"),
                ("confine_pointer", "noo?ou"),
            ],
            &[],
        );
        for (index, name, requests, events) in [
            (
                1,
                "zwp_locked_pointer_v1",
                vec![
                    ("destroy", ""),
                    ("set_cursor_position_hint", "ff"),
                    ("set_region", "?o"),
                ],
                vec![("locked", ""), ("unlocked", "")],
            ),
            (
                2,
                "zwp_confined_pointer_v1",
                vec![("destroy", ""), ("set_region", "?o")],
                vec![("confined", ""), ("unconfined", "")],
            ),
        ] {
            let types = (*manager.methods.add(index)).types;
            let child = &**types;
            check(child, name, &requests, &events);
            assert_eq!(s((**types.add(1)).name), "wl_surface");
            assert_eq!(s((**types.add(2)).name), "wl_pointer");
            assert_eq!(s((**types.add(3)).name), "wl_region");
            assert!((*types.add(4)).is_null());
        }
    }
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
fn expect(peer: &mut UnixStream, id: u32, opcode: u16) {
    let (object, op, payload) = event(peer);
    assert_eq!((object, op, payload.len()), (id, opcode, 0));
}
fn no_data(peer: &mut UnixStream) {
    peer.set_nonblocking(true).unwrap();
    let mut buf = [0];
    assert!(
        matches!(peer.read(&mut buf), Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock)
    );
    peer.set_nonblocking(false).unwrap();
}
unsafe fn resource(client: *mut Handle, interface: *const u8, id: u32, data: *mut Handle) {
    let r = wl_resource_create(client, interface, 1, id);
    assert!(!r.is_null());
    wl_resource_set_implementation(r, ptr::null(), data, None);
}
#[test]
fn requests_focus_escape_replacement_and_resource_lifetimes() {
    unsafe {
        let display = wl_display_create();
        assert!(!display.is_null());
        let (server, mut peer) = UnixStream::pair().unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let client = wl_client_create(display, server.into_raw_fd());
        assert!(!client.is_null());
        axia_wl_bind_pointer_constraints(client, ptr::null_mut(), 1, 2);
        resource(client, &raw const wl_pointer_interface, 3, ptr::null_mut());
        let surface1 = 0x1111usize as *mut Handle;
        let surface2 = 0x2222usize as *mut Handle;
        resource(client, &raw const wl_surface_interface, 4, surface1);
        resource(client, &raw const wl_surface_interface, 5, surface2);
        send(&mut peer, 2, 1, &[6, 4, 3, 0, 2]);
        dispatch(display);
        wl_display_flush_clients(display);
        expect(&mut peer, 6, 0);
        assert_eq!(wl_pointer_locked(), 1);
        send(&mut peer, 6, 1, &[256, 512]); // hint
        send(&mut peer, 6, 2, &[0]); // null region
        dispatch(display);
        KEYBOARD_ON.store(0, Ordering::SeqCst);
        axia_constraint_update();
        wl_display_flush_clients(display);
        expect(&mut peer, 6, 1);
        assert_eq!(wl_pointer_locked(), 0);
        KEYBOARD_ON.store(1, Ordering::SeqCst);
        axia_constraint_update();
        wl_display_flush_clients(display);
        expect(&mut peer, 6, 0);
        send(&mut peer, 2, 2, &[7, 5, 3, 0, 2]);
        dispatch(display);
        wl_display_flush_clients(display);
        expect(&mut peer, 6, 1);
        expect(&mut peer, 7, 0);
        assert_eq!(wl_pointer_locked(), 0);
        assert_eq!(axia_constraint_confined_surface(), surface2);
        send(&mut peer, 6, 0, &[]);
        dispatch(display); // old resource does not clear new one
        assert_eq!(axia_constraint_confined_surface(), surface2);
        send(&mut peer, 7, 1, &[0]);
        dispatch(display);
        axia_constraint_surface_gone(surface2);
        assert!(axia_constraint_confined_surface().is_null());
        axia_constraint_update();
        send(&mut peer, 2, 1, &[8, 4, 3, 0, 1]);
        dispatch(display);
        wl_display_flush_clients(display);
        expect(&mut peer, 8, 0);
        POINTER_ON.store(0, Ordering::SeqCst);
        axia_constraint_update();
        wl_display_flush_clients(display);
        expect(&mut peer, 8, 1);
        POINTER_ON.store(1, Ordering::SeqCst);
        axia_constraint_update();
        wl_display_flush_clients(display);
        no_data(&mut peer); // one-shot cannot rearm
        send(&mut peer, 2, 2, &[9, 5, 3, 0, 2]);
        dispatch(display);
        wl_display_flush_clients(display);
        expect(&mut peer, 9, 0);
        axia_constraint_escape();
        wl_display_flush_clients(display);
        expect(&mut peer, 9, 1);
        axia_constraint_update();
        wl_display_flush_clients(display);
        no_data(&mut peer);
        assert!(axia_constraint_confined_surface().is_null());
        assert!(CURSOR_CHANGES.load(Ordering::SeqCst) >= 8);
        send(&mut peer, 2, 0, &[]);
        dispatch(display); // child can outlive manager
        send(&mut peer, 9, 0, &[]);
        dispatch(display);
        wl_client_destroy(client);
        wl_display_destroy(display);

        // Duplicate constraints on one surface are a fatal protocol error.
        let display = wl_display_create();
        let (server, mut peer) = UnixStream::pair().unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let client = wl_client_create(display, server.into_raw_fd());
        axia_wl_bind_pointer_constraints(client, ptr::null_mut(), 1, 2);
        resource(client, &raw const wl_pointer_interface, 3, ptr::null_mut());
        resource(client, &raw const wl_surface_interface, 4, surface1);
        send(&mut peer, 2, 1, &[5, 4, 3, 0, 2]);
        dispatch(display);
        wl_display_flush_clients(display);
        expect(&mut peer, 5, 0);
        send(&mut peer, 2, 2, &[6, 4, 3, 0, 2]);
        dispatch(display);
        wl_display_flush_clients(display);
        let (object, opcode, payload) = event(&mut peer);
        assert_eq!((object, opcode), (1, 0));
        assert_eq!(u32::from_ne_bytes(payload[0..4].try_into().unwrap()), 2);
        assert_eq!(u32::from_ne_bytes(payload[4..8].try_into().unwrap()), 1);
        wl_display_destroy_clients(display);
        assert_eq!(wl_pointer_locked(), 0);
        wl_display_destroy(display);
    }
}
