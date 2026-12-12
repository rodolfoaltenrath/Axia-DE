//! Sample CPU time of the desktop and its media helpers from Linux procfs.
use crate::Result;
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

#[derive(Debug, PartialEq)]
struct Stat {
    ticks: u64,
    start_time: u64,
}

fn parse_stat(text: &str) -> Option<Stat> {
    // comm is parenthesized and can itself contain spaces or closing parentheses.
    let fields: Vec<_> = text.rsplit_once(')')?.1.split_whitespace().collect();
    Some(Stat {
        ticks: fields
            .get(11)?
            .parse::<u64>()
            .ok()?
            .checked_add(fields.get(12)?.parse().ok()?)?,
        start_time: fields.get(19)?.parse().ok()?,
    })
}

fn parse_uid(status: &str) -> Option<u32> {
    status.lines().find_map(|line| {
        line.strip_prefix("Uid:")
            .and_then(|s| s.split_whitespace().next()?.parse().ok())
    })
}

struct Process {
    pid: u32,
    name: String,
    stat: Stat,
}

fn processes(proc: &Path, uid: u32) -> std::io::Result<Vec<Process>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(proc)? {
        let entry = entry?;
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|s| s.parse::<u32>().ok())
        else {
            continue;
        };
        let path = entry.path();
        let read = || -> Option<Process> {
            if parse_uid(&fs::read_to_string(path.join("status")).ok()?)? != uid {
                return None;
            }
            let name = fs::read_to_string(path.join("comm"))
                .ok()?
                .trim_end()
                .to_owned();
            if name != "axia-server" && name != "axia-media" {
                return None;
            }
            let cmdline = fs::read(path.join("cmdline")).ok()?;
            if cmdline
                .split(|b| *b == 0)
                .any(|arg| arg == b"--greeter" || arg == b"--term-holder")
            {
                return None;
            }
            let stat = parse_stat(&fs::read_to_string(path.join("stat")).ok()?)?;
            Some(Process { pid, name, stat })
        };
        if let Some(process) = read() {
            found.push(process);
        }
    }
    found.sort_by_key(|p| p.pid);
    Ok(found)
}

pub fn execute(args: &[String]) -> Result<()> {
    if args.is_empty() || args.len() > 3 || (args.len() != 1 && args.len() != 3) {
        return Err("usage: cargo xtask media-cpu SECONDS [--uid UID]".into());
    }
    let seconds: f64 = args[0]
        .parse()
        .map_err(|_| "SECONDS must be a positive number")?;
    if !seconds.is_finite() || seconds <= 0.0 || seconds > 86400.0 {
        return Err("SECONDS must be greater than zero and at most 86400".into());
    }
    let uid = if args.len() == 3 {
        if args[1] != "--uid" {
            return Err(format!("unknown option: {}", args[1]));
        }
        args[2]
            .parse()
            .map_err(|_| "UID must be an unsigned integer")?
    } else {
        unsafe { libc::getuid() }
    };
    let ticks_per_second = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    if ticks_per_second <= 0 {
        return Err("cannot determine clock ticks per second".into());
    }
    let proc = Path::new("/proc");
    let before = processes(proc, uid).map_err(|e| format!("/proc: {e}"))?;
    let started = Instant::now();
    std::thread::sleep(Duration::from_secs_f64(seconds));
    let elapsed = started.elapsed().as_secs_f64();
    for process in before {
        let after = fs::read_to_string(proc.join(process.pid.to_string()).join("stat"))
            .ok()
            .and_then(|s| parse_stat(&s));
        match after
            .filter(|s| s.start_time == process.stat.start_time)
            .and_then(|s| s.ticks.checked_sub(process.stat.ticks))
        {
            Some(ticks) => println!(
                "{} {}: {:.1} % of one core",
                process.name,
                process.pid,
                100.0 * ticks as f64 / ticks_per_second as f64 / elapsed
            ),
            None => println!("{} {}: exited or unavailable", process.name, process.pid),
        }
    }
    println!("sampled {elapsed:.1} s");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stat_handles_spaces_and_parentheses_in_command() {
        let stat = "12 (a ) tricky name) S 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19";
        assert_eq!(
            parse_stat(stat),
            Some(Stat {
                ticks: 23,
                start_time: 19
            })
        );
        assert_eq!(parse_stat("12 (short) S 1"), None);
    }

    #[test]
    fn uid_uses_real_uid() {
        assert_eq!(
            parse_uid("Name:\taxia\nUid:\t1001\t1002\t1002\t1002\n"),
            Some(1001)
        );
        assert_eq!(parse_uid("Name:\taxia\n"), None);
    }

    #[test]
    fn excludes_other_users_and_special_server_processes() {
        let dir = crate::TestDir::new("media-cpu");
        for (pid, uid, name, args) in [
            (1, 1000, "axia-server", "axia-server\0"),
            (2, 1000, "axia-media", "axia-media\0"),
            (3, 1000, "axia-server", "axia-server\0--greeter\0"),
            (4, 2000, "axia-media", "axia-media\0"),
            (5, 1000, "axia-server", "axia-server\0--term-holder\0"),
        ] {
            let path = dir.0.join(pid.to_string());
            fs::create_dir(&path).unwrap();
            fs::write(path.join("status"), format!("Uid:\t{uid}\t{uid}\n")).unwrap();
            fs::write(path.join("comm"), name).unwrap();
            fs::write(path.join("cmdline"), args).unwrap();
            fs::write(
                path.join("stat"),
                format!("{pid} (name) S 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19"),
            )
            .unwrap();
        }
        let found = processes(&dir.0, 1000).unwrap();
        assert_eq!(found.iter().map(|p| p.pid).collect::<Vec<_>>(), vec![1, 2]);
    }
}
