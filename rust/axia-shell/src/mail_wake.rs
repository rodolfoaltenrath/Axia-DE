//! A readiness signal for the session's mail queue. Payloads stay in the
//! existing transport until the session models are migrated.
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::sync::OnceLock;

struct Wake(OwnedFd);
impl Wake {
    fn new() -> Option<Self> {
        let fd = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
        (fd >= 0).then(|| Self(unsafe { OwnedFd::from_raw_fd(fd) }))
    }
    fn fd(&self) -> RawFd { self.0.as_raw_fd() }
    fn signal(&self) {
        let n: u64 = 1;
        loop {
            let result = unsafe { libc::write(self.fd(), (&n as *const u64).cast(), std::mem::size_of_val(&n)) };
            if result >= 0 || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted { break; }
        }
    }
    fn clear(&self) {
        let mut n: u64 = 0;
        loop {
            let result = unsafe { libc::read(self.fd(), (&mut n as *mut u64).cast(), std::mem::size_of_val(&n)) };
            if result >= 0 || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted { break; }
        }
    }
}
static READY: OnceLock<Option<Wake>> = OnceLock::new();
fn ready() -> Option<&'static Wake> { READY.get_or_init(Wake::new).as_ref() }

#[no_mangle]
pub extern "C" fn axia_mail_wake_fd() -> libc::c_int { ready().map_or(-1, Wake::fd) }
#[no_mangle]
pub extern "C" fn axia_mail_wake_signal() { if let Some(wake) = ready() { wake.signal(); } }
#[no_mangle]
pub extern "C" fn axia_mail_wake_clear() { if let Some(wake) = ready() { wake.clear(); } }

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn readable(wake: &Wake) -> bool {
        let mut fd = libc::pollfd { fd: wake.fd(), events: libc::POLLIN, revents: 0 };
        assert_eq!(unsafe { libc::poll(&mut fd, 1, 0) }, i32::from(fd.revents != 0));
        fd.revents & libc::POLLIN != 0
    }
    #[test]
    fn concurrent_signals_coalesce_and_rearm_without_idle_wakeups() {
        let wake = Arc::new(Wake::new().unwrap());
        assert!(!readable(&wake));
        let threads: Vec<_> = (0..8).map(|_| {
            let wake = wake.clone();
            std::thread::spawn(move || for _ in 0..1000 { wake.signal(); })
        }).collect();
        for thread in threads { thread.join().unwrap(); }
        assert!(readable(&wake));
        wake.clear();
        assert!(!readable(&wake));
        wake.signal();
        assert!(readable(&wake));
        wake.clear();
        wake.clear();
        assert!(!readable(&wake));
    }

    #[test]
    fn acknowledgement_before_queue_drain_cannot_hide_a_later_delivery() {
        let wake = Wake::new().unwrap();
        let mut queue = vec![1];
        wake.signal();
        wake.clear();
        // A producer arrives between the acknowledgement and the queue drain.
        queue.push(2);
        wake.signal();
        assert_eq!(std::mem::take(&mut queue), vec![1, 2]);
        assert!(readable(&wake), "the extra signal may cause an empty drain, but not a lost message");
        wake.clear();
        queue.push(3);
        wake.signal();
        assert!(readable(&wake));
        wake.clear();
        assert_eq!(queue, vec![3]);
        assert!(!readable(&wake));
    }
}
