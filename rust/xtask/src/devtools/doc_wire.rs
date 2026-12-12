//! Linux transport for the axia-doc SOCK_SEQPACKET protocol.
use std::fs::File;
use std::io::{self, Write};
use std::mem::{size_of, zeroed};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::fs::FileExt;

const INLINE_MAX: usize = 48 * 1024;
const JSON_MAX: u64 = 16 * 1024 * 1024;
const MAX_FDS: usize = 16;
const JSON_FD: u32 = 1;

#[derive(Debug)]
pub struct Message {
    pub op: u32,
    pub id: u32,
    pub json: Vec<u8>,
    pub fds: Vec<OwnedFd>,
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn sealed_json(json: &[u8]) -> io::Result<File> {
    if json.len() as u64 > JSON_MAX {
        return Err(invalid("JSON exceeds protocol limit"));
    }
    // SAFETY: the name is a valid C string and the returned descriptor is owned.
    let fd = unsafe {
        libc::memfd_create(
            c"axia-doc-json".as_ptr(),
            libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let mut file = unsafe { File::from_raw_fd(fd) };
    file.write_all(json)?;
    let seals = libc::F_SEAL_SHRINK | libc::F_SEAL_GROW | libc::F_SEAL_WRITE | libc::F_SEAL_SEAL;
    if unsafe { libc::fcntl(fd, libc::F_ADD_SEALS, seals) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(file)
}

pub fn send(socket: RawFd, op: u32, id: u32, json: &[u8], fds: &[RawFd]) -> io::Result<()> {
    // The C protocol reserves one descriptor for a possible JSON memfd.
    if fds.len() >= MAX_FDS {
        return Err(invalid("too many descriptors"));
    }
    let json_file = if json.len() > INLINE_MAX {
        Some(sealed_json(json)?)
    } else {
        None
    };
    let mut rights = Vec::with_capacity(fds.len() + 1);
    if let Some(file) = &json_file {
        rights.push(file.as_raw_fd());
    }
    rights.extend_from_slice(fds);
    let body = if json_file.is_some() { &[][..] } else { json };
    let flags = if json_file.is_some() { JSON_FD } else { 0 };
    let mut packet = Vec::with_capacity(16 + body.len());
    for word in [op, id, body.len() as u32, flags] {
        packet.extend_from_slice(&word.to_ne_bytes());
    }
    packet.extend_from_slice(body);
    let mut iov = libc::iovec {
        iov_base: packet.as_mut_ptr().cast(),
        iov_len: packet.len(),
    };
    // usize storage supplies the alignment required by cmsghdr.
    let bytes = unsafe { libc::CMSG_SPACE((rights.len() * size_of::<RawFd>()) as u32) } as usize;
    let mut control = vec![0usize; bytes.div_ceil(size_of::<usize>())];
    let mut msg: libc::msghdr = unsafe { zeroed() };
    msg.msg_iov = &mut iov;
    msg.msg_iovlen = 1;
    if !rights.is_empty() {
        msg.msg_control = control.as_mut_ptr().cast();
        msg.msg_controllen = bytes;
        unsafe {
            let c = libc::CMSG_FIRSTHDR(&msg);
            (*c).cmsg_level = libc::SOL_SOCKET;
            (*c).cmsg_type = libc::SCM_RIGHTS;
            (*c).cmsg_len = libc::CMSG_LEN((rights.len() * size_of::<RawFd>()) as u32) as usize;
            std::ptr::copy_nonoverlapping(
                rights.as_ptr().cast::<u8>(),
                libc::CMSG_DATA(c),
                rights.len() * size_of::<RawFd>(),
            );
        }
    }
    loop {
        let n = unsafe { libc::sendmsg(socket, &msg, libc::MSG_NOSIGNAL) };
        if n == packet.len() as isize {
            return Ok(());
        }
        if n >= 0 {
            return Err(io::Error::new(io::ErrorKind::WriteZero, "short packet"));
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    }
}

pub fn receive(socket: RawFd) -> io::Result<Message> {
    let mut packet = vec![0u8; 16 + INLINE_MAX];
    let bytes = unsafe { libc::CMSG_SPACE((MAX_FDS * size_of::<RawFd>()) as u32) } as usize;
    let mut control = vec![0usize; bytes.div_ceil(size_of::<usize>())];
    let mut iov = libc::iovec {
        iov_base: packet.as_mut_ptr().cast(),
        iov_len: packet.len(),
    };
    let mut msg: libc::msghdr = unsafe { zeroed() };
    msg.msg_iov = &mut iov;
    msg.msg_iovlen = 1;
    msg.msg_control = control.as_mut_ptr().cast();
    msg.msg_controllen = bytes;
    let n = loop {
        let n = unsafe { libc::recvmsg(socket, &mut msg, libc::MSG_CMSG_CLOEXEC) };
        if n >= 0 {
            break n as usize;
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    };
    let mut fds = Vec::new();
    // Own every received descriptor before checking the packet, including error paths.
    unsafe {
        let mut c = libc::CMSG_FIRSTHDR(&msg);
        while !c.is_null() {
            if (*c).cmsg_level == libc::SOL_SOCKET && (*c).cmsg_type == libc::SCM_RIGHTS {
                let count = ((*c).cmsg_len as usize).saturating_sub(libc::CMSG_LEN(0) as usize)
                    / size_of::<RawFd>();
                for i in 0..count {
                    let fd = std::ptr::read_unaligned(libc::CMSG_DATA(c).cast::<RawFd>().add(i));
                    fds.push(OwnedFd::from_raw_fd(fd));
                }
            }
            c = libc::CMSG_NXTHDR(&msg, c);
        }
    }
    if n < 16 || msg.msg_flags & (libc::MSG_TRUNC | libc::MSG_CTRUNC) != 0 {
        return Err(invalid("invalid or truncated packet"));
    }
    let word = |at| u32::from_ne_bytes(packet[at..at + 4].try_into().unwrap());
    let (op, id, len, flags) = (word(0), word(4), word(8) as usize, word(12));
    if flags & !JSON_FD != 0 || len != n - 16 {
        return Err(invalid("invalid packet header"));
    }
    let json = if flags & JSON_FD != 0 {
        if len != 0 || fds.is_empty() {
            return Err(invalid("missing JSON descriptor"));
        }
        let fd = fds.remove(0);
        let seals = unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_GET_SEALS) };
        let file = File::from(fd);
        let metadata = file.metadata()?;
        if seals < 0
            || seals & libc::F_SEAL_SHRINK == 0
            || !metadata.is_file()
            || metadata.len() > JSON_MAX
        {
            return Err(invalid("invalid JSON memfd"));
        }
        let mut json = vec![0; metadata.len() as usize];
        file.read_exact_at(&mut json, 0)?;
        json
    } else {
        packet[16..n].to_vec()
    };
    Ok(Message { op, id, json, fds })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pair() -> (OwnedFd, OwnedFd) {
        let mut fds = [0; 2];
        assert_eq!(
            unsafe {
                libc::socketpair(
                    libc::AF_UNIX,
                    libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC,
                    0,
                    fds.as_mut_ptr(),
                )
            },
            0
        );
        unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) }
    }
    #[test]
    fn inline_and_large_json_transfer_with_descriptors() {
        let (a, b) = pair();
        let file = File::open("/dev/null").unwrap();
        for json in [b"{\"ok\":true}".to_vec(), vec![b'x'; INLINE_MAX + 1]] {
            send(a.as_raw_fd(), 42, 7, &json, &[file.as_raw_fd()]).unwrap();
            let m = receive(b.as_raw_fd()).unwrap();
            assert_eq!((m.op, m.id, m.json), (42, 7, json));
            assert_eq!(m.fds.len(), 1);
            assert_ne!(
                unsafe { libc::fcntl(m.fds[0].as_raw_fd(), libc::F_GETFD) } & libc::FD_CLOEXEC,
                0
            );
        }
    }
    #[test]
    fn malformed_packets_and_missing_json_fd_are_rejected() {
        let (a, b) = pair();
        let bytes = [0u8; 8];
        assert_eq!(
            unsafe { libc::send(a.as_raw_fd(), bytes.as_ptr().cast(), bytes.len(), 0) },
            8
        );
        assert_eq!(
            receive(b.as_raw_fd()).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        let mut header = Vec::new();
        for word in [1u32, 0, 0, JSON_FD] {
            header.extend_from_slice(&word.to_ne_bytes());
        }
        assert_eq!(
            unsafe { libc::send(a.as_raw_fd(), header.as_ptr().cast(), header.len(), 0) },
            16
        );
        assert_eq!(
            receive(b.as_raw_fd()).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn json_descriptor_must_be_sealed_against_shrinking() {
        let (a, b) = pair();
        let file = File::open("/dev/null").unwrap();
        let mut packet = Vec::new();
        for word in [1u32, 0, 0, JSON_FD] {
            packet.extend_from_slice(&word.to_ne_bytes());
        }
        let mut iov = libc::iovec {
            iov_base: packet.as_mut_ptr().cast(),
            iov_len: packet.len(),
        };
        let len = unsafe { libc::CMSG_SPACE(size_of::<RawFd>() as u32) } as usize;
        let mut control = vec![0usize; len.div_ceil(size_of::<usize>())];
        let mut msg: libc::msghdr = unsafe { zeroed() };
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = control.as_mut_ptr().cast();
        msg.msg_controllen = len;
        unsafe {
            let c = libc::CMSG_FIRSTHDR(&msg);
            (*c).cmsg_level = libc::SOL_SOCKET;
            (*c).cmsg_type = libc::SCM_RIGHTS;
            (*c).cmsg_len = libc::CMSG_LEN(size_of::<RawFd>() as u32) as usize;
            std::ptr::write_unaligned(libc::CMSG_DATA(c).cast::<RawFd>(), file.as_raw_fd());
            assert_eq!(libc::sendmsg(a.as_raw_fd(), &msg, 0), 16);
        }
        assert_eq!(
            receive(b.as_raw_fd()).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}
