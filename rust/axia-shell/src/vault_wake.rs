//! Readiness only: decrypted vault payloads stay in the existing zeroed buffers.
use std::{
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
    sync::OnceLock,
};

struct Wake(OwnedFd);
impl Wake {
    fn new() -> Option<Self> {
        let fd = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
        (fd >= 0).then(|| Self(unsafe { OwnedFd::from_raw_fd(fd) }))
    }
    fn fd(&self) -> i32 {
        self.0.as_raw_fd()
    }
    fn signal(&self) {
        let n = 1u64;
        loop {
            let rc = unsafe { libc::write(self.fd(), (&n as *const u64).cast(), 8) };
            if rc >= 0 || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted
            {
                break;
            }
        }
    }
    fn clear(&self) {
        let mut n = 0u64;
        loop {
            let rc = unsafe { libc::read(self.fd(), (&mut n as *mut u64).cast(), 8) };
            if rc >= 0 || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted
            {
                break;
            }
        }
    }
}
static WAKE: OnceLock<Option<Wake>> = OnceLock::new();
fn wake() -> Option<&'static Wake> {
    WAKE.get_or_init(Wake::new).as_ref()
}
#[no_mangle]
pub extern "C" fn axia_vault_wake_fd() -> i32 {
    wake().map_or(-1, Wake::fd)
}
#[no_mangle]
pub extern "C" fn axia_vault_wake_signal() {
    if let Some(wake) = wake() {
        wake.signal();
    }
}
#[no_mangle]
pub extern "C" fn axia_vault_wake_clear() {
    if let Some(wake) = wake() {
        wake.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    fn readable(w: &Wake) -> bool {
        let mut fd = libc::pollfd {
            fd: w.fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        unsafe { libc::poll(&mut fd, 1, 0) == 1 }
    }
    #[test]
    fn concurrent_wakes_coalesce_and_rearm() {
        let w = Arc::new(Wake::new().unwrap());
        assert!(!readable(&w));
        let workers: Vec<_> = (0..8)
            .map(|_| {
                let w = w.clone();
                std::thread::spawn(move || {
                    for _ in 0..500 {
                        w.signal();
                    }
                })
            })
            .collect();
        for worker in workers {
            worker.join().unwrap();
        }
        assert!(readable(&w));
        w.clear();
        assert!(!readable(&w));
        w.signal();
        assert!(readable(&w));
        w.clear();
        assert!(!readable(&w));
    }
    #[test]
    fn a_later_signal_survives_acknowledgement() {
        let w = Wake::new().unwrap();
        w.signal();
        w.clear();
        w.signal();
        assert!(readable(&w));
        w.clear();
        assert!(!readable(&w));
    }
}
