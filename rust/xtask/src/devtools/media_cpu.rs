use std::process::ExitCode;

#[cfg(target_os = "linux")]
mod linux {
    use std::{
        fs,
        path::Path,
        time::{Duration, Instant},
    };

    #[derive(Debug, PartialEq)]
    struct Stat {
        ticks: u64,
        start: u64,
    }

    fn parse_stat(line: &str) -> Option<Stat> {
        // comm is parenthesized and may itself contain spaces or ')'.
        let fields: Vec<_> = line.rsplit_once(')')?.1.split_whitespace().collect();
        Some(Stat {
            ticks: fields
                .get(11)?
                .parse::<u64>()
                .ok()?
                .checked_add(fields.get(12)?.parse().ok()?)?,
            start: fields.get(19)?.parse().ok()?,
        })
    }

    fn eligible(name: &str, status: &str, cmd: &[u8], uid: u32) -> bool {
        let real_uid = status.lines().find_map(|line| {
            line.strip_prefix("Uid:")
                .and_then(|s| s.split_whitespace().next())
                .and_then(|s| s.parse::<u32>().ok())
        });
        real_uid == Some(uid)
            && matches!(name.trim(), "axia-server" | "axia-media")
            && !cmd
                .split(|b| *b == 0)
                .any(|arg| arg == b"--greeter" || arg == b"--term-holder")
    }

    fn stat(path: &Path) -> Option<Stat> {
        parse_stat(&fs::read_to_string(path.join("stat")).ok()?)
    }

    pub fn execute(args: &[String]) -> crate::Result<()> {
        if args.is_empty() || args.len() > 2 {
            return Err("usage: cargo xtask media-cpu SECONDS [UID]".into());
        }
        let seconds: f64 = args[0]
            .parse()
            .map_err(|_| "SECONDS must be a positive finite number")?;
        if !seconds.is_finite() || seconds <= 0.0 || seconds > 86400.0 {
            return Err("SECONDS must be positive and at most 86400".into());
        }
        let uid: u32 = if let Some(value) = args.get(1) {
            value
                .parse()
                .map_err(|_| "UID must be an unsigned integer")?
        } else {
            1000
        };
        let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
        if hz <= 0 {
            return Err("could not determine clock ticks per second".into());
        }
        let mut processes = Vec::new();
        for entry in fs::read_dir("/proc")
            .map_err(|e| format!("/proc: {e}"))?
            .flatten()
        {
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|s| s.parse::<u32>().ok())
            else {
                continue;
            };
            let path = entry.path();
            let (Ok(name), Ok(status), Ok(cmd)) = (
                fs::read_to_string(path.join("comm")),
                fs::read_to_string(path.join("status")),
                fs::read(path.join("cmdline")),
            ) else {
                continue;
            };
            if eligible(&name, &status, &cmd, uid) {
                if let Some(initial) = stat(&path) {
                    processes.push((pid, name.trim().to_owned(), path, initial));
                }
            }
        }
        processes.sort_by_key(|p| p.0);
        let start = Instant::now();
        std::thread::sleep(Duration::from_secs_f64(seconds));
        let elapsed = start.elapsed().as_secs_f64();
        for (pid, name, path, initial) in processes {
            match stat(&path).filter(|s| s.start == initial.start && s.ticks >= initial.ticks) {
                Some(end) => println!(
                    "{name} {pid}: {:.1} % of one core",
                    100.0 * (end.ticks - initial.ticks) as f64 / hz as f64 / elapsed
                ),
                None => println!("{name} {pid}: exited"),
            }
        }
        println!("sampled {elapsed:.1} s");
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn parses_stat_with_parentheses_in_name() {
            let line =
                "123 (name ) with spaces) S 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20";
            assert_eq!(
                parse_stat(line),
                Some(Stat {
                    ticks: 23,
                    start: 19
                })
            );
            assert_eq!(parse_stat("123 (broken) S"), None);
        }
        #[test]
        fn filters_uid_and_exact_arguments() {
            let status = "Name:\taxia-server\nUid:\t1000\t1000\t1000\t1000\n";
            assert!(eligible(
                "axia-server\n",
                status,
                b"axia-server\0--greeter-config\0",
                1000
            ));
            assert!(!eligible(
                "axia-server",
                status,
                b"axia-server\0--greeter\0",
                1000
            ));
            assert!(!eligible(
                "axia-media",
                status,
                b"axia-media\0--term-holder\0",
                1000
            ));
            assert!(!eligible("axia-media", status, b"axia-media\0", 1001));
            assert!(!eligible("other", status, b"", 1000));
        }
    }
}

pub fn execute(args: &[String]) -> crate::Result<ExitCode> {
    #[cfg(target_os = "linux")]
    {
        linux::execute(args)?;
        Ok(ExitCode::SUCCESS)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = args;
        Err("media-cpu requires Linux /proc".into())
    }
}
