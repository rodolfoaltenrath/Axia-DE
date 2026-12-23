//! Exercise the production notification service against a simulated session bus.
use std::{
    ffi::{c_char, c_int, c_void, CStr},
    io::{BufRead, BufReader, Read, Write},
    os::fd::IntoRawFd,
    os::unix::net::{UnixListener, UnixStream},
    path::PathBuf,
    process::{Child, Command, Stdio},
    ptr,
    sync::mpsc,
    time::{Duration, Instant},
};

#[repr(C)]
struct Conn {
    fd: c_int,
    serial: u32,
    unique: [c_char; 256],
    input: *mut u8,
    input_len: usize,
    input_cap: usize,
    output: *mut u8,
    output_len: usize,
    output_off: usize,
    output_cap: usize,
    dead: c_int,
}
#[repr(C)]
struct Buffer {
    data: *mut u8,
    len: usize,
    cap: usize,
    oom: c_int,
}
#[repr(C)]
struct Header {
    kind: u8,
    flags: u8,
    serial: u32,
    reply_serial: u32,
    path: *const c_char,
    iface: *const c_char,
    member: *const c_char,
    error: *const c_char,
    dest: *const c_char,
    sig: *const c_char,
    sender: *const c_char,
}
#[repr(C)]
struct Message {
    kind: u8,
    flags: u8,
    big_endian: u8,
    serial: u32,
    reply_serial: u32,
    path: *const c_char,
    iface: *const c_char,
    member: *const c_char,
    error: *const c_char,
    dest: *const c_char,
    sender: *const c_char,
    sig: *const c_char,
    body: *const u8,
    body_len: u32,
    raw: *mut u8,
    raw_len: usize,
}
#[repr(C)]
struct Reader {
    bytes: *const u8,
    len: usize,
    pos: usize,
    big_endian: c_int,
    err: c_int,
}
#[repr(C)]
struct PollFd {
    fd: c_int,
    events: i16,
    revents: i16,
}

#[link(name = "axia_codecs", kind = "static")]
extern "C" {
    fn fw_store_new() -> *mut c_void;
    fn fw_set_restricted(store: *mut c_void, app: *const c_char, flags: u32) -> c_int;
    fn restrict_set_store(store: *const c_void);
    fn notifyd_set_app_of_pid(f: unsafe extern "C" fn(u32, *mut c_char, usize) -> c_int);
    fn notifyd_start(f: unsafe extern "C" fn(*const c_char, *const c_char)) -> c_int;
    fn notifyd_fd() -> c_int;
    fn notifyd_wants_write() -> c_int;
    fn notifyd_dispatch();
    fn notifyd_tick();
}
extern "C" {
    fn poll(fds: *mut PollFd, count: usize, timeout: c_int) -> c_int;
    fn dw_init(w: *mut Buffer);
    fn dw_free(w: *mut Buffer);
    fn dw_str(w: *mut Buffer, value: *const c_char);
    fn dw_u32(w: *mut Buffer, value: u32);
    fn dw_i32(w: *mut Buffer, value: i32);
    fn dw_arr_begin(w: *mut Buffer, alignment: c_int) -> usize;
    fn dw_arr_end(w: *mut Buffer, mark: usize);
    fn dbus_send(c: *mut Conn, header: *mut Header, body: *const Buffer) -> u32;
    fn dbus_flush(c: *mut Conn) -> c_int;
    fn dbus_close(c: *mut Conn);
    fn dbus_next(c: *mut Conn, message: *mut Message) -> c_int;
    fn dbus_msg_free(message: *mut Message);
    fn dr_init(r: *mut Reader, message: *const Message);
    fn dr_u32(r: *mut Reader) -> u32;
}
#[no_mangle]
extern "C" fn brokersrv_revoke(_: *const c_char, _: *const c_char) {}

struct Writer(Buffer);
impl Writer {
    fn new() -> Self {
        let mut w = unsafe { std::mem::zeroed() };
        unsafe { dw_init(&mut w) };
        Self(w)
    }
    fn string(&mut self, s: &CStr) {
        unsafe { dw_str(&mut self.0, s.as_ptr()) }
    }
    fn number(&mut self, n: u32) {
        unsafe { dw_u32(&mut self.0, n) }
    }
    fn empty_array(&mut self, align: c_int) {
        unsafe {
            let mark = dw_arr_begin(&mut self.0, align);
            dw_arr_end(&mut self.0, mark);
        }
    }
}
impl Drop for Writer {
    fn drop(&mut self) {
        unsafe { dw_free(&mut self.0) }
    }
}
struct Received(Message);
impl Drop for Received {
    fn drop(&mut self) {
        unsafe { dbus_msg_free(&mut self.0) }
    }
}
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

unsafe extern "C" fn app_of_pid(pid: u32, out: *mut c_char, cap: usize) -> c_int {
    let name = match pid {
        100 => c"desktop:bad",
        200 => c"desktop:good",
        _ => return -1,
    };
    let bytes = name.to_bytes_with_nul();
    if out.is_null() || cap < bytes.len() {
        return -1;
    }
    ptr::copy_nonoverlapping(bytes.as_ptr(), out.cast(), bytes.len());
    0
}
unsafe extern "C" fn event(kind: *const c_char, json: *const c_char) {
    if kind.is_null() || json.is_null() {
        return;
    }
    if CStr::from_ptr(kind) == c"notify" {
        let mut out = std::io::stdout().lock();
        let _ = writeln!(out, "{}", CStr::from_ptr(json).to_string_lossy());
        let _ = out.flush();
    }
}
fn run_service() {
    unsafe {
        let store = fw_store_new();
        assert!(!store.is_null());
        assert_eq!(
            fw_set_restricted(store, c"desktop:bad".as_ptr(), 1 << 10),
            0
        );
        restrict_set_store(store);
        notifyd_set_app_of_pid(app_of_pid);
        assert_eq!(notifyd_start(event), 0);
        println!("ready");
        std::io::stdout().flush().unwrap();
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(20) {
            let mut fd = PollFd {
                fd: notifyd_fd(),
                events: 1 | if notifyd_wants_write() != 0 { 4 } else { 0 },
                revents: 0,
            };
            assert!(fd.fd >= 0);
            if poll(&mut fd, 1, 50) > 0 {
                notifyd_dispatch();
            }
            notifyd_tick();
        }
    }
}

fn read_line(socket: &mut UnixStream) -> Vec<u8> {
    let mut line = Vec::new();
    while line.len() < 256 {
        let mut c = [0];
        socket.read_exact(&mut c).expect("bus auth");
        line.push(c[0]);
        if line.ends_with(b"\r\n") {
            line.truncate(line.len() - 2);
            return line;
        }
    }
    panic!("bus auth line too long");
}
struct Bus {
    conn: Conn,
    serial: u32,
}
impl Bus {
    fn new(socket: UnixStream) -> Self {
        socket.set_nonblocking(true).unwrap();
        let mut conn: Conn = unsafe { std::mem::zeroed() };
        conn.fd = socket.into_raw_fd();
        Self { conn, serial: 100 }
    }
    fn send(&mut self, mut h: Header, body: Option<&Writer>) -> u32 {
        self.serial += 1;
        h.serial = self.serial;
        let b = body.map_or(ptr::null(), |w| &w.0);
        unsafe {
            assert_ne!(dbus_send(&mut self.conn, &mut h, b), 0);
            assert_eq!(dbus_flush(&mut self.conn), 0);
        }
        self.serial
    }
    fn next(&mut self, timeout: Duration) -> Option<Received> {
        let start = Instant::now();
        while start.elapsed() < timeout {
            let mut m: Message = unsafe { std::mem::zeroed() };
            let r = unsafe {
                dbus_flush(&mut self.conn);
                dbus_next(&mut self.conn, &mut m)
            };
            assert!(r >= 0, "bus disconnected or invalid message");
            if r == 1 {
                return Some(Received(m));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        None
    }
    fn reply(&mut self, serial: u32, sig: &CStr, body: &Writer, sender: &CStr) {
        let mut h: Header = unsafe { std::mem::zeroed() };
        h.kind = 2;
        h.reply_serial = serial;
        h.dest = c":1.1".as_ptr();
        h.sig = sig.as_ptr();
        h.sender = sender.as_ptr();
        self.send(h, Some(body));
    }
    fn notify(&mut self, title: &CStr) -> u32 {
        let mut body = Writer::new();
        body.string(c"test");
        body.number(0);
        body.string(c"");
        body.string(title);
        body.string(c"body");
        body.empty_array(4);
        body.empty_array(8);
        unsafe { dw_i32(&mut body.0, -1) };
        let mut h: Header = unsafe { std::mem::zeroed() };
        h.kind = 1;
        h.path = c"/org/freedesktop/Notifications".as_ptr();
        h.iface = c"org.freedesktop.Notifications".as_ptr();
        h.member = c"Notify".as_ptr();
        h.dest = c":1.1".as_ptr();
        h.sig = c"susssasa{sv}i".as_ptr();
        h.sender = c":1.9".as_ptr();
        self.send(h, Some(&body))
    }
    fn pid_question(&mut self) -> u32 {
        while let Some(m) = self.next(Duration::from_secs(2)) {
            if m.0.kind == 1
                && !m.0.member.is_null()
                && unsafe { CStr::from_ptr(m.0.member) } == c"GetConnectionUnixProcessID"
            {
                return m.0.serial;
            }
        }
        panic!("no PID request");
    }
    fn pid_answer(&mut self, serial: u32, pid: u32, sender: &CStr) {
        let mut body = Writer::new();
        body.number(pid);
        self.reply(serial, c"u", &body, sender);
    }
    fn answer(&mut self, serial: u32, timeout: Duration) -> u32 {
        let start = Instant::now();
        while let Some(m) = self.next(timeout.saturating_sub(start.elapsed())) {
            if m.0.reply_serial != serial || ![2, 3].contains(&m.0.kind) {
                continue;
            }
            assert_eq!(m.0.kind, 2, "unexpected D-Bus error");
            assert!(!m.0.sig.is_null() && unsafe { CStr::from_ptr(m.0.sig) } == c"u");
            let mut r: Reader = unsafe { std::mem::zeroed() };
            unsafe {
                dr_init(&mut r, &m.0);
                return dr_u32(&mut r);
            }
        }
        panic!("no notification answer");
    }
}
impl Drop for Bus {
    fn drop(&mut self) {
        unsafe { dbus_close(&mut self.conn) }
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--child") {
        run_service();
        return;
    }
    let scratch =
        Scratch(std::env::temp_dir().join(format!("axia-notifyd-test-{}", std::process::id())));
    std::fs::create_dir(&scratch.0).unwrap();
    let socket_path = scratch.0.join("bus");
    let listener = UnixListener::bind(&socket_path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let mut child = Process(
        Command::new(std::env::current_exe().unwrap())
            .arg("--child")
            .env(
                "DBUS_SESSION_BUS_ADDRESS",
                format!("unix:path={}", socket_path.display()),
            )
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap(),
    );
    let stdout = child.0.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            if tx.send(line.unwrap()).is_err() {
                break;
            }
        }
    });
    let start = Instant::now();
    let mut socket = loop {
        match listener.accept() {
            Ok((socket, _)) => break socket,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(
                    start.elapsed() < Duration::from_secs(5),
                    "service did not connect"
                );
                assert!(child.0.try_wait().unwrap().is_none(), "service exited");
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(e) => panic!("accept: {e}"),
        }
    };
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut nul = [1];
    socket.read_exact(&mut nul).unwrap();
    assert_eq!(nul, [0]);
    assert!(read_line(&mut socket).starts_with(b"AUTH EXTERNAL"));
    socket
        .write_all(b"OK 0123456789abcdef0123456789abcdef\r\n")
        .unwrap();
    assert_eq!(read_line(&mut socket), b"BEGIN");
    let mut bus = Bus::new(socket);
    for _ in 0..2 {
        let m = bus
            .next(Duration::from_secs(3))
            .expect("Hello or RequestName");
        assert!(!m.0.member.is_null());
        let member = unsafe { CStr::from_ptr(m.0.member) };
        let mut body = Writer::new();
        let sig = if member == c"Hello" {
            body.string(c":1.1");
            c"s"
        } else {
            assert_eq!(member, c"RequestName");
            body.number(1);
            c"u"
        };
        bus.reply(m.0.serial, sig, &body, c"org.freedesktop.DBus");
    }
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(3))
            .expect("service ready"),
        "ready"
    );
    let n = bus.notify(c"good");
    let q = bus.pid_question();
    bus.pid_answer(q, 200, c"org.freedesktop.DBus");
    assert!(bus.answer(n, Duration::from_secs(2)) > 0);
    let shown = rx
        .recv_timeout(Duration::from_secs(2))
        .expect("good notification");
    assert!(shown.contains("\"title\":\"good\""), "{shown}");
    let n = bus.notify(c"bad");
    let q = bus.pid_question();
    bus.pid_answer(q, 100, c"org.freedesktop.DBus");
    assert!(bus.answer(n, Duration::from_secs(2)) > 0);
    let n = bus.notify(c"spoof");
    let q = bus.pid_question();
    bus.pid_answer(q, 200, c":1.9");
    assert!(
        bus.next(Duration::from_millis(150)).is_none(),
        "forged sender produced a response"
    );
    bus.pid_answer(q, 100, c"org.freedesktop.DBus");
    assert!(bus.answer(n, Duration::from_secs(2)) > 0);
    let n = bus.notify(c"error");
    let q = bus.pid_question();
    let mut h: Header = unsafe { std::mem::zeroed() };
    h.kind = 3;
    h.reply_serial = q;
    h.dest = c":1.1".as_ptr();
    h.error = c"org.freedesktop.DBus.Error.NameHasNoOwner".as_ptr();
    h.sender = c"org.freedesktop.DBus".as_ptr();
    bus.send(h, None);
    assert!(bus.answer(n, Duration::from_secs(2)) > 0);
    let n = bus.notify(c"gone");
    let q = bus.pid_question();
    bus.pid_answer(q, 999, c"org.freedesktop.DBus");
    assert!(bus.answer(n, Duration::from_secs(2)) > 0);
    let n = bus.notify(c"silent");
    let _q = bus.pid_question();
    assert!(bus.answer(n, Duration::from_secs(5)) > 0);
    child.0.kill().unwrap();
    child.0.wait().unwrap();
    assert!(
        matches!(
            rx.recv_timeout(Duration::from_secs(2)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ),
        "a restricted, forged, unknown or timed-out notification was shown"
    );
    println!("notifyd-test: allowed, restricted, forged, error, unknown and timeout cases passed");
}
