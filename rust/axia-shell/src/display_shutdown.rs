//! Bounded drain of DRM flips before applying an unconfirmed-mode rollback.
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wait {
    Ready,
    Interrupted,
    Stopped,
}

fn drain(
    timeout: Duration,
    mut pending: impl FnMut() -> bool,
    mut wait: impl FnMut(Duration) -> Wait,
    mut dispatch: impl FnMut(),
    mut resync: impl FnMut(),
) -> bool {
    let deadline = Instant::now() + timeout;
    while pending() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return false;
        }
        match wait(remaining) {
            Wait::Ready => dispatch(),
            Wait::Interrupted => continue,
            Wait::Stopped => return false,
        }
    }
    resync();
    true
}

type Pending = unsafe extern "C" fn(*mut libc::c_void) -> libc::c_int;
type Action = unsafe extern "C" fn(*mut libc::c_void);
/// Called before the compositor releases DRM. Callbacks borrow its live server.
/// # Safety
/// The context and callbacks must remain valid for this call.
pub(crate) unsafe fn prepare(
    context: *mut libc::c_void,
    fd: libc::c_int,
    pending: Option<Pending>,
    dispatch: Option<Action>,
    resync: Option<Action>,
) -> i32 {
    let count = crate::native_view::services::prepare_display_shutdown();
    if count == 0 || fd < 0 {
        return count;
    }
    let (Some(pending), Some(dispatch), Some(resync)) = (pending, dispatch, resync) else {
        eprintln!("displays: shutdown rollback has no device callbacks");
        return count;
    };
    let ok = drain(
        Duration::from_millis(500),
        || pending(context) != 0,
        |remaining| {
            let mut pollfd = libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            let timeout = remaining.as_millis().clamp(1, i32::MAX as u128) as i32;
            let result = libc::poll(&mut pollfd, 1, timeout);
            if result < 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
                Wait::Interrupted
            } else if result > 0 && pollfd.revents & libc::POLLIN != 0 {
                Wait::Ready
            } else {
                Wait::Stopped
            }
        },
        || dispatch(context),
        || resync(context),
    );
    if !ok {
        eprintln!("displays: pending flip prevented shutdown rollback");
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    #[test]
    fn ffi_drain_dispatches_a_real_readable_fd_before_resync() {
        struct Device {
            pending: bool,
            fd: i32,
            dispatches: usize,
            syncs: usize,
            read_ok: bool,
        }
        unsafe extern "C" fn pending(ctx: *mut libc::c_void) -> i32 {
            i32::from((*(ctx as *mut Device)).pending)
        }
        unsafe extern "C" fn dispatch(ctx: *mut libc::c_void) {
            let device = &mut *(ctx as *mut Device);
            let mut byte = 0u8;
            device.read_ok = libc::read(device.fd, (&mut byte as *mut u8).cast(), 1) == 1;
            device.pending = false;
            device.dispatches += 1;
        }
        unsafe extern "C" fn resync(ctx: *mut libc::c_void) {
            (*(ctx as *mut Device)).syncs += 1;
        }
        crate::display_confirm::test_platform(true);
        let session = crate::winmodel::Session::default();
        session.activate_services();
        let input = serde_json::json!({"action":"apply","current":{"id":1,"active":true,"mode":{"w":1920,"h":1080},"rotation":0,"scale":100},"mode":{"w":1280,"h":720}});
        assert_eq!(session.display_confirm_command(&input)["ok"], true);
        let mut pipe = [-1; 2];
        assert_eq!(unsafe { libc::pipe(pipe.as_mut_ptr()) }, 0);
        let byte = 1u8;
        assert_eq!(
            unsafe { libc::write(pipe[1], (&byte as *const u8).cast(), 1) },
            1
        );
        let mut device = Device {
            pending: true,
            fd: pipe[0],
            dispatches: 0,
            syncs: 0,
            read_ok: false,
        };
        let count = unsafe {
            prepare(
                (&mut device as *mut Device).cast(),
                pipe[0],
                Some(pending),
                Some(dispatch),
                Some(resync),
            )
        };
        assert_eq!(count, 1);
        assert_eq!((device.dispatches, device.syncs), (1, 1));
        assert!(device.read_ok);
        assert_eq!(crate::display_confirm::test_calls().0, 2);
        unsafe {
            libc::close(pipe[0]);
            libc::close(pipe[1]);
        }
        crate::native_view::services::tick(Instant::now());
        drop(session);
        crate::display_confirm::test_platform(false);
    }
    #[test]
    fn waits_for_all_flips_and_applies_once() {
        let remaining = Cell::new(2);
        let events = RefCell::new(vec![Wait::Interrupted, Wait::Ready, Wait::Ready].into_iter());
        let syncs = Cell::new(0);
        assert!(drain(
            Duration::from_secs(1),
            || remaining.get() > 0,
            |_| events.borrow_mut().next().unwrap(),
            || remaining.set(remaining.get() - 1),
            || syncs.set(syncs.get() + 1)
        ));
        assert_eq!(remaining.get(), 0);
        assert_eq!(syncs.get(), 1);
    }
    #[test]
    fn timeout_or_poll_failure_never_modesets_over_a_pending_flip() {
        for (duration, result) in [
            (Duration::ZERO, Wait::Ready),
            (Duration::from_secs(1), Wait::Stopped),
        ] {
            let syncs = Cell::new(0);
            assert!(!drain(
                duration,
                || true,
                |_| result,
                || panic!("unexpected dispatch"),
                || syncs.set(syncs.get() + 1)
            ));
            assert_eq!(syncs.get(), 0);
        }
        let syncs = Cell::new(0);
        assert!(drain(
            Duration::ZERO,
            || false,
            |_| panic!("unexpected poll"),
            || {},
            || syncs.set(syncs.get() + 1)
        ));
        assert_eq!(syncs.get(), 1);
    }
}
