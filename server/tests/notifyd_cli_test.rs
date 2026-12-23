//! Exercise the notification test server against a private session bus.
use std::{
    io::{BufRead, BufReader},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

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

fn main() {
    let cli = std::env::args_os().nth(1).expect("notifyd-cli path");
    let scratch =
        Scratch(std::env::temp_dir().join(format!("axia-notify-cli-test-{}", std::process::id())));
    std::fs::create_dir(&scratch.0).unwrap();
    let socket = scratch.0.join("bus");
    let address = format!("unix:path={}", socket.display());
    let mut bus = Process(
        Command::new("dbus-daemon")
            .args(["--session", "--nofork", &format!("--address={address}")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while !socket.exists() {
        assert!(bus.0.try_wait().unwrap().is_none(), "private bus exited");
        assert!(Instant::now() < deadline, "private bus did not start");
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut server = Process(
        Command::new(cli)
            .arg("15")
            .env("HOME", &scratch.0)
            .env("DBUS_SESSION_BUS_ADDRESS", &address)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let stdout = server.0.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            if tx.send(line.unwrap()).is_err() {
                break;
            }
        }
    });
    let next = || {
        rx.recv_timeout(Duration::from_secs(5))
            .expect("notification server output")
    };
    assert_eq!(next(), "ready");
    let call = |method: &str, args: &[&str]| {
        let out = Command::new("gdbus")
            .args([
                "call",
                "--session",
                "--dest",
                "org.freedesktop.Notifications",
                "--object-path",
                "/org/freedesktop/Notifications",
                "--method",
            ])
            .arg(format!("org.freedesktop.Notifications.{method}"))
            .args(args)
            .env("DBUS_SESSION_BUS_ADDRESS", &address)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{method}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    };
    let result = call(
        "Notify",
        &[
            "'axia-test'",
            "uint32 0",
            "''",
            "'private-bus-title'",
            "'body'",
            "@as []",
            "@a{sv} {}",
            "int32 -1",
        ],
    );
    assert!(result.contains("uint32 1"), "{result}");
    let event = next();
    assert!(
        event.starts_with("notify ") && event.contains("\"title\":\"private-bus-title\""),
        "{event}"
    );
    assert!(call("CloseNotification", &["uint32 1"]).contains("()"));
    assert_eq!(next(), "notify-close {\"id\":1}");
    println!("notifyd-cli: private bus notification and close passed");
}
