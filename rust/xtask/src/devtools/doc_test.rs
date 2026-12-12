//! Command-line client for exercising the real axia-doc helper.
use super::doc_wire;
use serde_json::json;
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, ExitCode};
use std::time::Instant;

const DONE: u32 = 1;
const PROGRESS: u32 = 3;
const PART: u32 = 4;

struct Client {
    socket: Option<OwnedFd>,
    child: Child,
    next_id: u32,
}

impl Drop for Client {
    fn drop(&mut self) {
        drop(self.socket.take());
        let _ = self.child.wait();
    }
}

impl Client {
    fn start(helper: &str, mode: &str, files: &[(File, &str)]) -> crate::Result<Self> {
        let mut sockets = [-1; 2];
        if unsafe {
            libc::socketpair(
                libc::AF_UNIX,
                libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC,
                0,
                sockets.as_mut_ptr(),
            )
        } < 0
        {
            return Err(format!("socketpair: {}", std::io::Error::last_os_error()));
        }
        let parent = unsafe { OwnedFd::from_raw_fd(sockets[0]) };
        let peer = unsafe { OwnedFd::from_raw_fd(sockets[1]) };
        let peer_fd = peer.as_raw_fd();
        let mut command = Command::new(helper);
        // Only async-signal-safe syscalls are used between fork and exec. Clear CLOEXEC
        // even when the peer already occupies fd 3 (dup2(3, 3) would not clear it).
        unsafe {
            command.pre_exec(move || {
                if libc::dup2(peer_fd, 3) < 0 || libc::fcntl(3, libc::F_SETFD, 0) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = command.spawn().map_err(|e| format!("{helper}: {e}"))?;
        drop(peer);
        let client = Self {
            socket: Some(parent),
            child,
            next_id: 1,
        };
        for (file, role) in files {
            client.send(
                1,
                0,
                &json!({"role": role}).to_string(),
                &[file.as_raw_fd()],
            )?;
        }
        client.send(2, 0, &json!({"mode": mode}).to_string(), &[])?;
        let reply = doc_wire::receive(client.fd()).map_err(|e| format!("helper startup: {e}"))?;
        if reply.op != DONE || reply.id != 0 {
            return Err(format!(
                "helper did not start: {}",
                String::from_utf8_lossy(&reply.json)
            ));
        }
        Ok(client)
    }

    fn fd(&self) -> RawFd {
        self.socket.as_ref().unwrap().as_raw_fd()
    }

    fn send(&self, op: u32, id: u32, json: &str, fds: &[RawFd]) -> crate::Result<()> {
        doc_wire::send(self.fd(), op, id, json.as_bytes(), fds).map_err(|e| format!("send: {e}"))
    }

    fn call(&mut self, op: u32, json: &str, fds: &[RawFd], quiet: bool) -> crate::Result<u32> {
        let id = self.next_id;
        self.next_id = self.next_id.checked_add(1).ok_or("request ID exhausted")?;
        self.send(op, id, json, fds)?;
        loop {
            let reply =
                doc_wire::receive(self.fd()).map_err(|e| format!("helper response: {e}"))?;
            if reply.id != id {
                return Err(format!(
                    "unexpected response ID {} (expected {id})",
                    reply.id
                ));
            }
            let expected_fds = usize::from(reply.op == 5 || reply.op == 6);
            if !(1..=6).contains(&reply.op) || reply.fds.len() != expected_fds {
                return Err(format!(
                    "invalid response type or descriptor count: {} / {}",
                    reply.op,
                    reply.fds.len()
                ));
            }
            if !(reply.op == PROGRESS && quiet) {
                let name = match reply.op {
                    1 => "done",
                    2 => "err",
                    3 => "prog",
                    4 => "part",
                    5 => "img",
                    6 => "blob",
                    _ => "?",
                };
                println!("{name} {}", String::from_utf8_lossy(&reply.json));
            }
            if reply.op != PROGRESS && reply.op != PART {
                return Ok(reply.op);
            }
        }
    }
}

fn input(path: &str, directory: bool) -> crate::Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(if directory { libc::O_DIRECTORY } else { 0 })
        .open(path)
        .map_err(|e| format!("{path}: {e}"))
}

fn output(path: &str) -> crate::Result<File> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(path)
        .map_err(|e| format!("{path}: {e}"))
}

fn require_done(op: u32) -> crate::Result<()> {
    if op == DONE {
        Ok(())
    } else {
        Err("helper returned an error".into())
    }
}

pub fn execute(args: &[String]) -> crate::Result<ExitCode> {
    if args.len() < 2 {
        return Err("usage: cargo xtask doc-test <axia-doc> selftest|selftest-arc|list|extract|zip|pdf|thumb|save|font ...".into());
    }
    let helper = &args[0];
    let get = |index: usize| {
        args.get(index)
            .map(String::as_str)
            .ok_or_else(|| "missing command argument".to_string())
    };
    match args[1].as_str() {
        "selftest" => {
            let mut client = Client::start(helper, "pdf", &[])?;
            require_done(client.call(90, "", &[], false)?)?;
        }
        "selftest-arc" => {
            let mut client = Client::start(helper, "arc", &[(input(get(2)?, true)?, "rw")])?;
            require_done(client.call(90, "", &[], false)?)?;
        }
        "list" => {
            let mut client = Client::start(helper, "arc", &[(input(get(2)?, false)?, "file")])?;
            require_done(client.call(30, r#"{"slot":0}"#, &[], true)?)?;
        }
        "extract" => {
            let files = [
                (input(get(2)?, false)?, "file"),
                (input(get(3)?, true)?, "rw"),
            ];
            let mut client = Client::start(helper, "arc", &files)?;
            require_done(client.call(
                31,
                r#"{"slot":0,"dir":1,"rawname":"raw.bin"}"#,
                &[],
                true,
            )?)?;
        }
        "zip" => {
            let out = get(2)?;
            if args.len() < 4 {
                return Err("zip requires at least one input".into());
            }
            if args.len() - 2 > 256 {
                return Err("too many initial descriptors".into());
            }
            let mut files = Vec::new();
            let mut items = Vec::new();
            for path in &args[3..] {
                let file = input(path, false)?;
                let role = if file.metadata().map_err(|e| e.to_string())?.is_dir() {
                    "ro"
                } else {
                    "file"
                };
                let name = Path::new(path)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .ok_or("invalid item name")?;
                items.push(json!({"slot": files.len(), "name": name}));
                files.push((file, role));
            }
            let request = json!({"out": files.len(), "items": items}).to_string();
            files.push((output(out)?, "out"));
            let mut client = Client::start(helper, "arc", &files)?;
            require_done(client.call(32, &request, &[], true)?)?;
        }
        "pdf" => {
            let start = Instant::now();
            let mut client = Client::start(helper, "pdf", &[(input(get(2)?, false)?, "file")])?;
            let opened = Instant::now();
            require_done(client.call(10, r#"{"slot":0}"#, &[], false)?)?;
            let loaded = Instant::now();
            let width: u32 = args
                .get(3)
                .map(String::as_str)
                .unwrap_or("600")
                .parse()
                .map_err(|_| "invalid width")?;
            let render =
                client.call(11, &json!({"page":0,"width":width}).to_string(), &[], false)?;
            if render != 5 {
                return Err("render failed".into());
            }
            let rendered = Instant::now();
            require_done(client.call(14, "", &[], false)?)?;
            require_done(client.call(13, r#"{"text":"the"}"#, &[], false)?)?;
            println!("times: start+confinement {:.1} ms, open {:.1} ms, page 1 {:.1} ms, total until the image {:.1} ms", (opened-start).as_secs_f64()*1000.0, (loaded-opened).as_secs_f64()*1000.0, (rendered-loaded).as_secs_f64()*1000.0, (rendered-start).as_secs_f64()*1000.0);
        }
        "thumb" => {
            let mut client = Client::start(helper, "util", &[])?;
            let request = args
                .get(3)
                .map(String::as_str)
                .unwrap_or(r#"{"width":420,"height":420}"#);
            for n in 1..=3 {
                let file = input(get(2)?, false)?;
                let start = Instant::now();
                if client.call(22, request, &[file.as_raw_fd()], false)? != 5 {
                    return Err("thumbnail failed".into());
                }
                println!(
                    "miniatura {n}: {:.1} ms",
                    start.elapsed().as_secs_f64() * 1000.0
                );
            }
        }
        "save" => {
            let mut client = Client::start(helper, "pdf", &[(input(get(2)?, false)?, "file")])?;
            require_done(client.call(10, r#"{"slot":0,"quick":true}"#, &[], true)?)?;
            if args.len() > 4 {
                client.call(21, "", &[], true)?;
                for p in 0..10 {
                    client.call(11, &json!({"page":p,"width":800}).to_string(), &[], true)?;
                }
                client.call(13, r#"{"text":"linear memory"}"#, &[], true)?;
                client.call(
                    12,
                    r#"{"page":7,"x1":100,"y1":200,"x2":300,"y2":210}"#,
                    &[],
                    true,
                )?;
                client.call(15, r#"{"page":7}"#, &[], true)?;
            }
            for request in [r#"{"page":0,"type":"note","r":[50,50,22,22],"text":"hola"}"#.to_string(), r##"{"page":0,"type":"highlight","rects":[[60,100,200,14]],"color":"#ffd60a"}"##.to_string(), std::env::var("INK").unwrap_or_else(|_| r##"{"page":0,"type":"ink","strokes":[[100,300,150,280,200,320,250,290]],"color":"#ff6482","width":2.2}"##.to_string())] {
                require_done(client.call(17, &request, &[], false)?)?;
            }
            let path = get(3)?;
            let file = output(path)?;
            require_done(client.call(18, "{}", &[file.as_raw_fd()], false)?)?;
            drop(file);
            let mut saved = File::open(path).map_err(|e| e.to_string())?;
            let size = saved.metadata().map_err(|e| e.to_string())?.len();
            let mut tail = Vec::new();
            saved
                .seek(SeekFrom::End(-(size.min(8) as i64)))
                .map_err(|e| e.to_string())?;
            saved.read_to_end(&mut tail).map_err(|e| e.to_string())?;
            let complete = tail.windows(5).any(|w| w == b"%%EOF");
            println!(
                "copy saved: {size} bytes, {}",
                if complete { "complete" } else { "INCOMPLETE" }
            );
            if !complete {
                return Err("incomplete PDF".into());
            }
        }
        "font" => {
            let mut client = Client::start(helper, "util", &[])?;
            let file = input(get(2)?, false)?;
            require_done(client.call(50, "{}", &[file.as_raw_fd()], false)?)?;
            if client.call(
                51,
                r#"{"lines":[{"text":"Hola mundo","size":32}],"width":400}"#,
                &[file.as_raw_fd()],
                false,
            )? != 5
            {
                return Err("font render failed".into());
            }
        }
        _ => return Err("unknown doc-test command".into()),
    }
    Ok(ExitCode::SUCCESS)
}
