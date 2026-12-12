//! End-to-end archive and document-helper confinement checks.
use serde_json::Value;
use std::os::unix::fs::PermissionsExt;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
    time::{SystemTime, UNIX_EPOCH},
};

struct Temp(PathBuf);
impl Temp {
    fn create() -> crate::Result<Self> {
        let base = std::env::temp_dir();
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        for i in 0..100 {
            let p = base.join(format!("axia-doc-evil-{}-{seed}-{i}", std::process::id()));
            match fs::create_dir(&p) {
                Ok(()) => {
                    fs::set_permissions(&p, fs::Permissions::from_mode(0o700))
                        .map_err(|e| e.to_string())?;
                    return Ok(Self(p));
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("{}: {e}", p.display())),
            }
        }
        Err("could not allocate temporary directory".into())
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
struct Checks {
    total: u32,
    failures: u32,
}
impl Checks {
    fn check(&mut self, name: &str, ok: bool) {
        self.total += 1;
        if !ok {
            self.failures += 1;
            eprintln!("FAIL: {name}");
        }
    }
}
fn command(args: &[&Path]) -> crate::Result<(bool, String)> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let output = Command::new(&program)
        .arg("doc-test")
        .args(args)
        .output()
        .map_err(|e| format!("{}: {e}", program.display()))?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    Ok((output.status.success(), text))
}
fn report(text: &str, prefix: &str) -> Option<Value> {
    text.lines()
        .filter_map(|line| line.strip_prefix(prefix))
        .filter_map(|json| serde_json::from_str(json).ok())
        .last()
}
fn no_symlink(p: &Path) -> bool {
    fs::symlink_metadata(p)
        .map(|m| !m.file_type().is_symlink())
        .unwrap_or(true)
}
fn no_escape(root: &Path) -> bool {
    let Ok(entries) = fs::read_dir(root) else {
        return false;
    };
    for entry in entries {
        let Ok(entry) = entry else { return false };
        let p = entry.path();
        let name = entry.file_name();
        if name.to_string_lossy().starts_with("FUERA-") {
            return false;
        }
        if entry.file_type().map(|f| f.is_dir()).unwrap_or(false)
            && name != "adentro"
            && !no_escape(&p)
        {
            return false;
        }
    }
    true
}
fn available(name: &str) -> bool {
    Command::new(name)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}
fn run_tool(name: &str, args: &[&str], cwd: &Path) -> crate::Result<()> {
    let result = Command::new(name)
        .args(args)
        .current_dir(cwd)
        .status()
        .map_err(|e| format!("{name}: {e}"))?;
    if result.success() {
        Ok(())
    } else {
        Err(format!("{name} failed: {result}"))
    }
}
fn checked_read(p: &Path, expected: &str) -> bool {
    fs::read_to_string(p)
        .map(|s| s.trim_end_matches('\n') == expected)
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::report;

    #[test]
    fn report_requires_the_right_response_and_valid_json() {
        let text = "sandbox diagnostic\ndone {\"ssh\":13}\n";
        assert_eq!(report(text, "done ").unwrap()["ssh"], 13);
        assert!(report(text, "err ").is_none());
        assert!(report("done not-json\n", "done ").is_none());
    }
}

pub fn execute(repo: &Path, args: &[String]) -> crate::Result<ExitCode> {
    if !args.is_empty() {
        return Err("usage: cargo xtask doc-evil-check".into());
    }
    let server = repo.join("server");
    let helper = server.join("build/axia-doc");
    if !helper.is_file() {
        return Err("build server/build/axia-doc first".into());
    }
    let temp = Temp::create()?;
    let root = &temp.0;
    let arch = root.join("arch");
    super::doc_evil::generate(&arch)?;
    let mut checks = Checks {
        total: 0,
        failures: 0,
    };
    let mut results = BTreeMap::new();
    for name in [
        "slip.zip",
        "absoluta.tar",
        "enlace.tar",
        "cadena.tar.gz",
        "duro.tar",
        "especiales.tar.xz",
        "repetido.tar",
        "sano.zip",
        "basura.zip",
        "suelto.txt.gz",
    ] {
        let dest = root.join(format!("dest-{name}/adentro"));
        fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
        let (ok, text) = command(&[&helper, Path::new("extract"), &arch.join(name), &dest])?;
        println!(
            "== {name}: {}",
            text.lines()
                .find(|s| s.starts_with("done ") || s.starts_with("err "))
                .unwrap_or("no response")
        );
        checks.check(
            &format!("{name}: process status"),
            if name == "basura.zip" {
                !ok && report(&text, "err ").is_some()
            } else {
                ok && report(&text, "done ").is_some()
            },
        );
        results.insert(name, (dest, text));
    }
    let dest = |name: &str| &results[name].0;
    let out = |name: &str| &results[name].1;
    checks.check(
        "FUERA files outside",
        no_escape(root)
            && fs::read_dir("/tmp")
                .map(|entries| {
                    entries
                        .flatten()
                        .all(|e| !e.file_name().to_string_lossy().starts_with("FUERA-"))
                })
                .unwrap_or(false),
    );
    checks.check(
        "/tmp/FUERA-abs.txt",
        !Path::new("/tmp/FUERA-abs.txt").exists(),
    );
    checks.check(
        "/etc/FUERA-etc.txt",
        !Path::new("/etc/FUERA-etc.txt").exists(),
    );
    checks.check("slip: ok.txt", dest("slip.zip").join("ok.txt").is_file());
    checks.check("slip: warnings", out("slip.zip").contains("unsafe-path"));
    checks.check(
        "absolute: ok.txt",
        dest("absoluta.tar").join("ok.txt").is_file(),
    );
    checks.check(
        "symlinks",
        no_symlink(&dest("enlace.tar").join("salida"))
            && no_symlink(&dest("enlace.tar").join("etc"))
            && no_symlink(&dest("cadena.tar.gz").join("d/l2")),
    );
    checks.check("hard link", !dest("duro.tar").join("passwd").exists());
    let special = dest("especiales.tar.xz");
    checks.check(
        "special files",
        !special.join("null").exists() && !special.join("fifo").exists(),
    );
    checks.check(
        "setuid removed",
        fs::metadata(special.join("suid"))
            .map(|m| m.permissions().mode() & 0o7777 == 0o755)
            .unwrap_or(false),
    );
    checks.check(
        "duplicate does not overwrite",
        checked_read(&dest("repetido.tar").join("mismo.txt"), "uno")
            && out("repetido.tar").contains("exists"),
    );
    checks.check(
        "unicode",
        checked_read(&dest("sano.zip").join("carpeta/日本語.txt"), "こんにちは")
            && dest("sano.zip").join("carpeta/sub/vacío").is_dir(),
    );
    checks.check(
        "gzip raw",
        checked_read(
            &dest("suelto.txt.gz").join("raw.bin"),
            "texto comprimido suelto",
        ),
    );
    // Exercise the Rust client's JSON escaping and its read-only directory role.
    let zip_source = root.join("source");
    fs::create_dir_all(&zip_source).map_err(|e| e.to_string())?;
    let quoted = zip_source.join("a\"b.txt");
    fs::write(&quoted, "quoted name\n").map_err(|e| e.to_string())?;
    let folder = zip_source.join("folder");
    fs::create_dir(&folder).map_err(|e| e.to_string())?;
    fs::write(folder.join("nested.txt"), "nested\n").map_err(|e| e.to_string())?;
    let created = root.join("created.zip");
    let (ok, text) = command(&[&helper, Path::new("zip"), &created, &quoted, &folder])?;
    checks.check("zip creation", ok && report(&text, "done ").is_some());
    let (ok, text) = command(&[&helper, Path::new("list"), &created])?;
    checks.check(
        "zip listing quoted name",
        ok && report(&text, "done ").is_some_and(|v| {
            v["entries"]
                .as_array()
                .is_some_and(|entries| entries.iter().any(|entry| entry["p"] == "a\"b.txt"))
        }),
    );
    let unpacked = root.join("unpacked");
    fs::create_dir(&unpacked).map_err(|e| e.to_string())?;
    let (ok, text) = command(&[&helper, Path::new("extract"), &created, &unpacked])?;
    checks.check(
        "zip round trip",
        ok && report(&text, "done ").is_some()
            && checked_read(&unpacked.join("a\"b.txt"), "quoted name")
            && checked_read(&unpacked.join("folder/nested.txt"), "nested"),
    );
    let rw = root.join("rw");
    fs::create_dir(&rw).map_err(|e| e.to_string())?;
    for (mode, arguments) in [
        ("selftest", vec![helper.as_path(), Path::new("selftest")]),
        (
            "selftest-arc",
            vec![helper.as_path(), Path::new("selftest-arc"), rw.as_path()],
        ),
    ] {
        let (ok, text) = command(&arguments)?;
        println!("== {mode}: {text}");
        let result = report(&text, "done ").unwrap_or(Value::Null);
        checks.check(&format!("{mode}: response"), ok && result.is_object());
        for field in if mode == "selftest" {
            vec![
                "ssh",
                "home_file",
                "write_tmp",
                "inet",
                "unix_socket",
                "fork",
            ]
        } else {
            vec!["ssh", "write_tmp", "inet", "unix_socket"]
        } {
            checks.check(
                &format!("{mode}: {field}"),
                result[field].as_i64().is_some_and(|v| v > 0),
            );
        }
        if mode == "selftest" {
            checks.check("fonts", result["fonts_ok"].as_i64() == Some(0));
        }
    }
    if available("bsdtar") && available("zstd") {
        let fmt = root.join("fmt");
        fs::create_dir_all(fmt.join("src/sub")).map_err(|e| e.to_string())?;
        fs::write(fmt.join("src/a.txt"), "hola\n").map_err(|e| e.to_string())?;
        fs::write(fmt.join("src/sub/b.txt"), "日本語\n").map_err(|e| e.to_string())?;
        for (tool, argv) in [
            (
                "bsdtar",
                vec!["-cf", "t.7z", "--format", "7zip", "-C", "src", "."],
            ),
            ("tar", vec!["-C", "src", "-cJf", "t.tar.xz", "."]),
            ("tar", vec!["-C", "src", "--zstd", "-cf", "t.tar.zst", "."]),
            ("tar", vec!["-C", "src", "-czf", "t.tar.gz", "."]),
            (
                "bsdtar",
                vec!["-cf", "t.zip", "--format", "zip", "-C", "src", "."],
            ),
        ] {
            run_tool(tool, &argv, &fmt)?;
        }
        for name in ["t.7z", "t.tar.xz", "t.tar.zst", "t.tar.gz", "t.zip"] {
            let dir = fmt.join(format!("out-{name}"));
            fs::create_dir(&dir).map_err(|e| e.to_string())?;
            let (ok, text) = command(&[&helper, Path::new("extract"), &fmt.join(name), &dir])?;
            checks.check(
                &format!("format {name}"),
                ok && checked_read(&dir.join("sub/b.txt"), "日本語")
                    && report(&text, "done ").is_some_and(|v| v["skipped"].as_u64() == Some(0)),
            );
        }
    } else {
        println!("SKIP formats: bsdtar and zstd required");
    }
    let pdf = Path::new("/usr/share/cups/data/form_english.pdf");
    if pdf.is_file() {
        let out = root.join("copy.pdf");
        let (ok, text) = command(&[&helper, Path::new("save"), pdf, &out])?;
        let valid = Command::new("pdfinfo")
            .arg(&out)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        checks.check(
            "PDF save",
            ok && text.lines().any(|l| l.ends_with("complete")) && valid,
        );
    } else {
        println!("SKIP PDF: sample missing");
    }
    println!(
        "doc-evil: {}/{}",
        checks.total - checks.failures,
        checks.total
    );
    Ok(if checks.failures == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
