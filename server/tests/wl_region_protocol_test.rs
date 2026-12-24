//! Exercise wl_region requests through a real libwayland socket, without a desktop.
use std::{
    ffi::{c_int, c_void},
    io::Write,
    os::fd::IntoRawFd,
    os::unix::net::UnixStream,
    ptr,
};

type Handle = c_void;
extern "C" {
    static wl_compositor_interface: u8;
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
    fn wl_resource_set_implementation(
        resource: *mut Handle,
        implementation: *const c_void,
        data: *mut c_void,
        destroy: Option<unsafe extern "C" fn(*mut Handle)>,
    );
    fn wl_resource_get_user_data(resource: *mut Handle) -> *mut c_void;
    fn axia_wl_region_create(client: *mut Handle, compositor: *mut Handle, id: u32);
    fn input_region_contains(region: *const c_void, x: f32, y: f32) -> c_int;
    fn input_region_copy(region: *const c_void) -> *mut c_void;
    fn input_region_free(region: *mut c_void);
    fn region_fixture_new(client: *mut Handle) -> *mut Handle;
    fn region_fixture_set(fixture: *mut Handle, client: *mut Handle, region: *mut Handle);
    fn region_fixture_commit(fixture: *mut Handle);
    fn region_fixture_hit(fixture: *mut Handle, x: f32, y: f32) -> c_int;
    fn region_fixture_empty_parent(fixture: *mut Handle) -> c_int;
    fn region_fixture_free(fixture: *mut Handle);
}
#[repr(C)]
struct Compositor {
    surface: unsafe extern "C" fn(*mut Handle, *mut Handle, u32),
    region: unsafe extern "C" fn(*mut Handle, *mut Handle, u32),
}
unsafe extern "C" fn unused_surface(_: *mut Handle, _: *mut Handle, _: u32) {}
static IMPLEMENTATION: Compositor = Compositor {
    surface: unused_surface,
    region: axia_wl_region_create,
};

fn send(stream: &mut UnixStream, object: u32, opcode: u16, args: &[u32]) {
    let length = (8 + 4 * args.len()) as u32;
    for word in [object, (length << 16) | u32::from(opcode)]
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

#[test]
fn region_requests_are_dispatched_and_snapshots_survive_destruction() {
    unsafe {
        let display = wl_display_create();
        assert!(!display.is_null());
        let (server, mut peer) = UnixStream::pair().unwrap();
        let client = wl_client_create(display, server.into_raw_fd());
        assert!(!client.is_null());
        let compositor = wl_resource_create(client, &raw const wl_compositor_interface, 4, 2);
        assert!(!compositor.is_null());
        wl_resource_set_implementation(
            compositor,
            (&IMPLEMENTATION as *const Compositor).cast(),
            ptr::null_mut(),
            None,
        );
        send(&mut peer, 2, 1, &[3]); // create_region
        dispatch(display);
        let resource = wl_client_get_object(client, 3);
        assert!(!resource.is_null());
        let region = wl_resource_get_user_data(resource);
        assert!(!region.is_null());
        assert_eq!(input_region_contains(region, 0., 0.), 0);

        send(&mut peer, 3, 1, &[(-5i32) as u32, (-5i32) as u32, 20, 20]);
        send(&mut peer, 3, 2, &[0, 0, 10, 10]);
        dispatch(display);
        for y in -7..17 {
            for x in -7..17 {
                let expected = x >= -5
                    && x < 15
                    && y >= -5
                    && y < 15
                    && !(x >= 0 && x < 10 && y >= 0 && y < 10);
                assert_eq!(
                    input_region_contains(region, x as f32, y as f32) != 0,
                    expected
                );
            }
        }
        let snapshot = input_region_copy(region);
        assert!(!snapshot.is_null());
        send(&mut peer, 3, 1, &[2, 2, 2, 2]);
        send(&mut peer, 3, 1, &[(i32::MAX - 1) as u32, 0, 10, 10]);
        send(&mut peer, 3, 1, &[50, 50, 0, 10]);
        send(&mut peer, 3, 2, &[2, 2, 5, (-1i32) as u32]); // nonpositive sizes are ignored
        dispatch(display);
        assert_eq!(input_region_contains(region, 2., 2.), 1);
        assert_eq!(input_region_contains(region, 50., 50.), 0);
        assert_eq!(input_region_contains(snapshot, 2., 2.), 0);
        assert_eq!(input_region_contains(region, 2147483648.0, 1.), 1);
        let fixture = region_fixture_new(client);
        assert!(!fixture.is_null());
        assert_eq!(region_fixture_hit(fixture, 50., 50.), 2);
        send(&mut peer, 2, 1, &[4]);
        dispatch(display);
        let empty = wl_client_get_object(client, 4);
        assert!(!empty.is_null());
        region_fixture_set(fixture, client, empty);
        assert_eq!(region_fixture_hit(fixture, 50., 50.), 2); // pending until commit
        send(&mut peer, 4, 1, &[0, 0, 100, 100]);
        send(&mut peer, 4, 0, &[]);
        dispatch(display);
        region_fixture_commit(fixture);
        assert_eq!(region_fixture_hit(fixture, 50., 50.), 1); // pending copy stayed empty
        region_fixture_commit(fixture);
        assert_eq!(region_fixture_hit(fixture, 50., 50.), 1);
        region_fixture_set(fixture, client, resource);
        send(&mut peer, 3, 0, &[]);
        dispatch(display);
        region_fixture_commit(fixture);
        assert_eq!(region_fixture_hit(fixture, 2., 2.), 2);
        assert_eq!(region_fixture_hit(fixture, 5., 5.), 1);
        assert_eq!(region_fixture_empty_parent(fixture), 1);
        assert_eq!(region_fixture_hit(fixture, 2., 2.), 2); // parent does not clip child
        assert_eq!(region_fixture_hit(fixture, 50., 50.), 0);
        region_fixture_set(fixture, client, ptr::null_mut());
        assert_eq!(region_fixture_hit(fixture, 50., 50.), 0);
        region_fixture_commit(fixture);
        assert_eq!(region_fixture_hit(fixture, 50., 50.), 2);
        assert_eq!(region_fixture_hit(fixture, 100., 50.), 0);
        region_fixture_free(fixture);
        assert!(wl_client_get_object(client, 3).is_null());
        assert_eq!(input_region_contains(snapshot, -1., -1.), 1);
        input_region_free(snapshot);
        wl_client_destroy(client);
        wl_display_destroy(display);
    }
}
