//! Cursor-shape requests over Wayland sockets with independently focused clients.
use std::{
    ffi::{c_char, c_int, c_void, CStr},
    io::{Read, Write},
    os::{fd::IntoRawFd, unix::net::UnixStream},
    ptr,
    sync::atomic::{AtomicPtr, AtomicU32, Ordering},
    time::Duration,
};
type Handle = c_void;
static FOCUS: AtomicPtr<Handle> = AtomicPtr::new(ptr::null_mut());
static SHAPE: AtomicU32 = AtomicU32::new(0);
static APPLIED: AtomicU32 = AtomicU32::new(0);
#[no_mangle]
extern "C" fn wl__pointer_focus() -> *mut Handle {
    FOCUS.load(Ordering::SeqCst)
}
#[no_mangle]
extern "C" fn axia_cursor_shape_apply(shape: u32) {
    SHAPE.store(shape, Ordering::SeqCst);
    APPLIED.fetch_add(1, Ordering::SeqCst);
}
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
extern "C" {
    static wl_surface_interface: u8;
    static wl_pointer_interface: u8;
    static zwp_tablet_tool_v2_interface: u8;
    static axia_cursor_shape_manager_interface: Interface;
    fn wl_display_create() -> *mut Handle;
    fn wl_display_destroy(display: *mut Handle);
    fn wl_display_destroy_clients(display: *mut Handle);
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
    fn axia_wl_bind_cursor_shape(client: *mut Handle, data: *mut Handle, version: u32, id: u32);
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
unsafe fn client(display: *mut Handle, tablet: bool) -> (*mut Handle, *mut Handle, UnixStream) {
    let (server, peer) = UnixStream::pair().unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let client = wl_client_create(display, server.into_raw_fd());
    assert!(!client.is_null());
    axia_wl_bind_cursor_shape(client, ptr::null_mut(), 1, 2);
    assert!(!wl_resource_create(client, &raw const wl_pointer_interface, 1, 3).is_null());
    let surface = wl_resource_create(client, &raw const wl_surface_interface, 1, 4);
    assert!(!surface.is_null());
    if tablet {
        assert!(
            !wl_resource_create(client, &raw const zwp_tablet_tool_v2_interface, 1, 5).is_null()
        );
    }
    (client, surface, peer)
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
unsafe fn name(p: *const c_char) -> &'static str {
    CStr::from_ptr(p).to_str().unwrap()
}
#[test]
fn descriptor_matches_protocol() {
    unsafe {
        let manager = &axia_cursor_shape_manager_interface;
        assert_eq!(
            (
                name(manager.name),
                manager.version,
                manager.method_count,
                manager.event_count
            ),
            ("wp_cursor_shape_manager_v1", 2, 3, 0)
        );
        for (index, request, typ) in [
            (1, "get_pointer", "wl_pointer"),
            (2, "get_tablet_tool_v2", "zwp_tablet_tool_v2"),
        ] {
            let m = &*manager.methods.add(index);
            assert_eq!((name(m.name), name(m.signature)), (request, "no"));
            assert_eq!(name((**m.types.add(1)).name), typ);
            let child = &**m.types;
            assert_eq!(
                (
                    name(child.name),
                    child.version,
                    child.method_count,
                    child.event_count
                ),
                ("wp_cursor_shape_device_v1", 2, 2, 0)
            );
            let set = &*child.methods.add(1);
            assert_eq!((name(set.name), name(set.signature)), ("set_shape", "uu"));
        }
    }
}
#[test]
fn focus_device_lifetime_and_invalid_shapes() {
    unsafe {
        let display = wl_display_create();
        assert!(!display.is_null());
        let (client1, surface1, mut peer1) = client(display, true);
        let (client2, surface2, mut peer2) = client(display, false);
        send(&mut peer1, 2, 1, &[6, 3]);
        send(&mut peer1, 2, 2, &[7, 5]);
        send(&mut peer2, 2, 1, &[5, 3]);
        dispatch(display);
        assert!(!wl_client_get_object(client1, 6).is_null());
        assert!(!wl_client_get_object(client1, 7).is_null());
        assert!(!wl_client_get_object(client2, 5).is_null());
        send(&mut peer1, 6, 1, &[123, 1]);
        dispatch(display);
        assert_eq!(APPLIED.load(Ordering::SeqCst), 0); // no focus
        FOCUS.store(surface1, Ordering::SeqCst);
        send(&mut peer1, 6, 1, &[123, 1]);
        send(&mut peer1, 7, 1, &[456, 36]);
        dispatch(display);
        assert_eq!(
            (SHAPE.load(Ordering::SeqCst), APPLIED.load(Ordering::SeqCst)),
            (36, 2)
        );
        FOCUS.store(surface2, Ordering::SeqCst);
        send(&mut peer1, 6, 1, &[789, 9]);
        send(&mut peer2, 5, 1, &[789, 4]);
        dispatch(display);
        assert_eq!(
            (SHAPE.load(Ordering::SeqCst), APPLIED.load(Ordering::SeqCst)),
            (4, 3)
        );
        send(&mut peer1, 2, 0, &[]);
        dispatch(display); // device survives manager
        FOCUS.store(surface1, Ordering::SeqCst);
        send(&mut peer1, 6, 1, &[0, 34]);
        dispatch(display);
        assert_eq!(
            (SHAPE.load(Ordering::SeqCst), APPLIED.load(Ordering::SeqCst)),
            (34, 4)
        );
        send(&mut peer1, 6, 0, &[]);
        send(&mut peer1, 7, 0, &[]);
        dispatch(display);
        FOCUS.store(ptr::null_mut(), Ordering::SeqCst);
        wl_client_destroy(client1);
        wl_client_destroy(client2);
        wl_display_destroy(display);

        // Validation happens before the focus check and reports the device object.
        for invalid in [0, 37, u32::MAX] {
            let display = wl_display_create();
            let (_client, _surface, mut peer) = client(display, false);
            send(&mut peer, 2, 1, &[5, 3]);
            dispatch(display);
            send(&mut peer, 5, 1, &[0, invalid]);
            dispatch(display);
            wl_display_flush_clients(display);
            let (object, opcode, payload) = event(&mut peer);
            assert_eq!((object, opcode), (1, 0));
            assert_eq!(u32::from_ne_bytes(payload[0..4].try_into().unwrap()), 5);
            assert_eq!(u32::from_ne_bytes(payload[4..8].try_into().unwrap()), 1);
            assert_eq!(APPLIED.load(Ordering::SeqCst), 4);
            wl_display_destroy_clients(display);
            wl_display_destroy(display);
        }
    }
}
