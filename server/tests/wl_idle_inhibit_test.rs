//! Idle inhibitors and surface destruction over a real Wayland socket.
use std::{
    ffi::{c_char, c_int, c_void, CStr},
    io::Write,
    os::{fd::IntoRawFd, unix::net::UnixStream},
    ptr,
    sync::atomic::{AtomicPtr, Ordering},
};
type Handle = c_void;
static MAPPED: AtomicPtr<Handle> = AtomicPtr::new(ptr::null_mut());
#[no_mangle]
extern "C" fn axia_idle_surface_mapped(surface: *mut Handle) -> i32 {
    i32::from(surface == MAPPED.load(Ordering::SeqCst))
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
    static axia_idle_inhibit_manager_interface: Interface;
    fn wl_display_create() -> *mut Handle;
    fn wl_display_destroy(display: *mut Handle);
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
    fn axia_wl_bind_idle_inhibit(client: *mut Handle, data: *mut Handle, version: u32, id: u32);
    fn wl_idle_inhibited() -> i32;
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
unsafe fn name(p: *const c_char) -> &'static str {
    CStr::from_ptr(p).to_str().unwrap()
}
#[test]
fn descriptor_matches_protocol() {
    unsafe {
        let i = &axia_idle_inhibit_manager_interface;
        assert_eq!(
            (name(i.name), i.version, i.method_count, i.event_count),
            ("zwp_idle_inhibit_manager_v1", 1, 2, 0)
        );
        let m = &*i.methods.add(1);
        assert_eq!(
            (name(m.name), name(m.signature)),
            ("create_inhibitor", "no")
        );
        let child = &**m.types;
        assert_eq!(
            (
                name(child.name),
                child.version,
                child.method_count,
                child.event_count
            ),
            ("zwp_idle_inhibitor_v1", 1, 1, 0)
        );
        assert_eq!(name((**m.types.add(1)).name), "wl_surface");
    }
}
#[test]
fn inhibitors_follow_mapping_and_both_destruction_orders() {
    unsafe {
        assert_eq!(wl_idle_inhibited(), 0);
        let display = wl_display_create();
        assert!(!display.is_null());
        let (server, mut peer) = UnixStream::pair().unwrap();
        let client = wl_client_create(display, server.into_raw_fd());
        assert!(!client.is_null());
        axia_wl_bind_idle_inhibit(client, ptr::null_mut(), 1, 2);
        let surface1 = wl_resource_create(client, &raw const wl_surface_interface, 1, 3);
        let surface2 = wl_resource_create(client, &raw const wl_surface_interface, 1, 4);
        assert!(!surface1.is_null() && !surface2.is_null());
        send(&mut peer, 2, 1, &[5, 3]);
        send(&mut peer, 2, 1, &[6, 3]);
        send(&mut peer, 2, 1, &[7, 4]);
        dispatch(display);
        assert!(!wl_client_get_object(client, 7).is_null());
        assert_eq!(wl_idle_inhibited(), 0);
        MAPPED.store(surface1, Ordering::SeqCst);
        assert_eq!(wl_idle_inhibited(), 1);
        send(&mut peer, 5, 0, &[]);
        dispatch(display); // detach one listener first
        assert_eq!(wl_idle_inhibited(), 1);
        MAPPED.store(ptr::null_mut(), Ordering::SeqCst);
        assert_eq!(wl_idle_inhibited(), 0); // unmapped
        MAPPED.store(surface2, Ordering::SeqCst);
        assert_eq!(wl_idle_inhibited(), 1);
        MAPPED.store(surface1, Ordering::SeqCst);
        wl_resource_destroy(surface1); // other inhibitor remains alive
        assert_eq!(wl_idle_inhibited(), 0); // stale address must not match reused memory
        MAPPED.store(surface2, Ordering::SeqCst);
        assert_eq!(wl_idle_inhibited(), 1);
        send(&mut peer, 2, 0, &[]);
        dispatch(display); // manager can be destroyed first
        assert_eq!(wl_idle_inhibited(), 1);
        wl_resource_destroy(surface2);
        assert_eq!(wl_idle_inhibited(), 0);
        send(&mut peer, 6, 0, &[]);
        send(&mut peer, 7, 0, &[]);
        dispatch(display); // listener already detached by surface destruction
        wl_client_destroy(client);

        // Connection teardown must clean up both live objects in either order.
        let (server2, mut peer2) = UnixStream::pair().unwrap();
        let client2 = wl_client_create(display, server2.into_raw_fd());
        axia_wl_bind_idle_inhibit(client2, ptr::null_mut(), 1, 2);
        let surface3 = wl_resource_create(client2, &raw const wl_surface_interface, 1, 3);
        send(&mut peer2, 2, 1, &[4, 3]);
        dispatch(display);
        MAPPED.store(surface3, Ordering::SeqCst);
        assert_eq!(wl_idle_inhibited(), 1);
        wl_client_destroy(client2);
        assert_eq!(wl_idle_inhibited(), 0);
        wl_display_destroy(display);
        assert_eq!(wl_idle_inhibited(), 0);
        MAPPED.store(ptr::null_mut(), Ordering::SeqCst);
    }
}
