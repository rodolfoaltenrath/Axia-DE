//! Relative pointer protocol over real Wayland sockets; no display hardware used.
use std::{
    ffi::{c_int, c_void},
    io::{Read, Write},
    os::{fd::IntoRawFd, unix::net::UnixStream},
    ptr,
    sync::atomic::{AtomicPtr, Ordering},
    time::Duration,
};
type Handle = c_void;
#[repr(C)]
struct List {
    prev: *mut List,
    next: *mut List,
}
static FOCUS: AtomicPtr<Handle> = AtomicPtr::new(ptr::null_mut());
static mut POINTERS: List = List {
    prev: ptr::null_mut(),
    next: ptr::null_mut(),
};
#[no_mangle]
extern "C" fn wl__pointer_focus() -> *mut Handle {
    FOCUS.load(Ordering::SeqCst)
}
#[no_mangle]
extern "C" fn wl__pointers() -> *mut List {
    &raw mut POINTERS
}
extern "C" {
    static wl_pointer_interface: u8;
    static wl_surface_interface: u8;
    fn wl_display_create() -> *mut Handle;
    fn wl_display_destroy(display: *mut Handle);
    fn wl_display_flush_clients(display: *mut Handle);
    fn wl_display_get_event_loop(display: *mut Handle) -> *mut Handle;
    fn wl_event_loop_dispatch(event_loop: *mut Handle, timeout: c_int) -> c_int;
    fn wl_client_create(display: *mut Handle, fd: c_int) -> *mut Handle;
    fn wl_client_destroy(client: *mut Handle);
    fn wl_client_get_object(client: *mut Handle, id: u32) -> *mut Handle;
    fn wl_resource_destroy(resource: *mut Handle);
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
    fn wl_resource_get_link(resource: *mut Handle) -> *mut List;
    fn wl_list_init(list: *mut List);
    fn wl_list_insert(list: *mut List, element: *mut List);
    fn wl_list_remove(element: *mut List);
    fn axia_wl_bind_relative_pointer(client: *mut Handle, data: *mut c_void, version: u32, id: u32);
    fn wl_pointer_relative(dx: f64, dy: f64);
}
unsafe extern "C" fn pointer_gone(resource: *mut Handle) {
    wl_list_remove(wl_resource_get_link(resource));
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
unsafe fn dispatch(display: *mut Handle) {
    assert_eq!(
        wl_event_loop_dispatch(wl_display_get_event_loop(display), 100),
        0
    );
}
unsafe fn new_client(
    display: *mut Handle,
    pointer_version: i32,
) -> (*mut Handle, *mut Handle, UnixStream) {
    let (server, mut peer) = UnixStream::pair().unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
    let client = wl_client_create(display, server.into_raw_fd());
    assert!(!client.is_null());
    axia_wl_bind_relative_pointer(client, ptr::null_mut(), 1, 2);
    let pointer = wl_resource_create(client, &raw const wl_pointer_interface, pointer_version, 3);
    assert!(!pointer.is_null());
    wl_resource_set_implementation(pointer, ptr::null(), ptr::null_mut(), Some(pointer_gone));
    wl_list_insert(&raw mut POINTERS, wl_resource_get_link(pointer));
    let surface = wl_resource_create(client, &raw const wl_surface_interface, 1, 4);
    assert!(!surface.is_null());
    send(&mut peer, 2, 1, &[5, 3]);
    dispatch(display);
    (client, surface, peer)
}
fn event(peer: &mut UnixStream) -> (u32, u16, Vec<u8>) {
    loop {
        let mut header = [0; 8];
        peer.read_exact(&mut header).unwrap();
        let object = u32::from_ne_bytes(header[0..4].try_into().unwrap());
        let signature = u32::from_ne_bytes(header[4..8].try_into().unwrap());
        let len = (signature >> 16) as usize;
        assert!((8..=1024).contains(&len));
        let mut payload = vec![0; len - 8];
        peer.read_exact(&mut payload).unwrap();
        if object == 1 && signature as u16 == 1 {
            continue;
        } // delete_id
        return (object, signature as u16, payload);
    }
}
fn no_data(peer: &mut UnixStream) {
    peer.set_nonblocking(true).unwrap();
    let mut byte = [0];
    let result = peer.read(&mut byte);
    assert!(matches!(result, Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock));
    peer.set_nonblocking(false).unwrap();
}
fn motion(peer: &mut UnixStream, id: u32, dx: i32, dy: i32) -> u64 {
    let (object, opcode, bytes) = event(peer);
    assert_eq!((object, opcode, bytes.len()), (id, 0, 24));
    let words: Vec<u32> = bytes
        .chunks_exact(4)
        .map(|b| u32::from_ne_bytes(b.try_into().unwrap()))
        .collect();
    assert_eq!(
        (
            words[2] as i32,
            words[3] as i32,
            words[4] as i32,
            words[5] as i32
        ),
        (dx, dy, dx, dy)
    );
    (u64::from(words[0]) << 32) | u64::from(words[1])
}
fn frame(peer: &mut UnixStream) {
    let (object, opcode, bytes) = event(peer);
    assert_eq!((object, opcode, bytes.len()), (3, 5, 0));
}
#[test]
fn focus_frames_precision_and_resource_lifetime() {
    unsafe {
        wl_list_init(&raw mut POINTERS);
        let display = wl_display_create();
        assert!(!display.is_null());
        let (client1, surface1, mut peer1) = new_client(display, 5);
        let (client2, surface2, mut peer2) = new_client(display, 4);
        send(&mut peer1, 2, 1, &[6, 3]);
        dispatch(display); // second relative pointer
        FOCUS.store(surface1, Ordering::SeqCst);
        wl_pointer_relative(1.5, -0.25);
        wl_display_flush_clients(display);
        let t1 = motion(&mut peer1, 6, 384, -64);
        let t2 = motion(&mut peer1, 5, 384, -64);
        assert_eq!(t1, t2);
        assert_ne!(t1, 0);
        frame(&mut peer1);
        no_data(&mut peer2);
        wl_pointer_relative(0.0, 0.0);
        wl_display_flush_clients(display);
        no_data(&mut peer1);
        send(&mut peer1, 6, 0, &[]);
        dispatch(display);
        wl_pointer_relative(1.0 / 512.0, -1.0 / 512.0);
        wl_display_flush_clients(display);
        assert!(motion(&mut peer1, 5, 1, -1) >= t1);
        frame(&mut peer1);
        send(&mut peer1, 2, 0, &[]);
        dispatch(display); // manager destroyed, relative object survives
        wl_pointer_relative(-2.0, 0.5);
        wl_display_flush_clients(display);
        motion(&mut peer1, 5, -512, 128);
        frame(&mut peer1);
        let relative1 = wl_client_get_object(client1, 5);
        assert!(!relative1.is_null());
        wl_resource_destroy(relative1);
        wl_display_flush_clients(display);
        wl_pointer_relative(1.0, 1.0);
        wl_display_flush_clients(display);
        no_data(&mut peer1); // no frame when that client has no relative pointer
        FOCUS.store(surface2, Ordering::SeqCst);
        wl_pointer_relative(0.25, 0.5);
        wl_display_flush_clients(display);
        motion(&mut peer2, 5, 64, 128);
        no_data(&mut peer2);
        no_data(&mut peer1); // pointer v4 has no frame
        FOCUS.store(ptr::null_mut(), Ordering::SeqCst);
        wl_pointer_relative(1.0, 1.0);
        wl_display_flush_clients(display);
        no_data(&mut peer1);
        no_data(&mut peer2);
        wl_client_destroy(client1);
        FOCUS.store(surface2, Ordering::SeqCst);
        wl_pointer_relative(-0.5, 0.0);
        wl_display_flush_clients(display);
        motion(&mut peer2, 5, -128, 0);
        let pointer2 = wl_client_get_object(client2, 3);
        assert!(!pointer2.is_null());
        wl_resource_destroy(pointer2);
        wl_pointer_relative(0.0, -0.5);
        wl_display_flush_clients(display);
        motion(&mut peer2, 5, 0, -128); // relative object survives pointer destruction
        no_data(&mut peer2);
        FOCUS.store(ptr::null_mut(), Ordering::SeqCst);
        wl_client_destroy(client2);
        wl_display_destroy(display);
    }
}
