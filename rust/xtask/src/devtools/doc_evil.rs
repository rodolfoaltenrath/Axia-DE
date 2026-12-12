//! Malicious archive inputs for the document extractor regression test.
//! The XZ special-file archive and deflated ZIP are fixed fixtures from the
//! previous generator, preserving compression and unusual member types.
use flate2::{write::GzEncoder, Compression};
use std::{fs, io::Write, path::Path, process::ExitCode};

struct Member<'a> {
    name: &'a str,
    data: &'a [u8],
    kind: u8,
    link: &'a str,
    mode: u32,
}
fn file<'a>(name: &'a str, data: &'a [u8]) -> Member<'a> {
    Member {
        name,
        data,
        kind: b'0',
        link: "",
        mode: 0o644,
    }
}
fn link<'a>(name: &'a str, target: &'a str, kind: u8) -> Member<'a> {
    Member {
        name,
        data: b"",
        kind,
        link: target,
        mode: 0o644,
    }
}
fn octal(field: &mut [u8], n: u64) {
    let s = format!("{:0width$o}\0", n, width = field.len() - 1);
    field.copy_from_slice(s.as_bytes());
}
fn tar(members: &[Member<'_>]) -> Vec<u8> {
    let mut out = Vec::new();
    for m in members {
        let mut h = [0u8; 512];
        h[..m.name.len()].copy_from_slice(m.name.as_bytes());
        octal(&mut h[100..108], m.mode.into());
        octal(&mut h[108..116], 0);
        octal(&mut h[116..124], 0);
        octal(&mut h[124..136], m.data.len() as u64);
        octal(&mut h[136..148], 0);
        h[148..156].fill(b' ');
        h[156] = m.kind;
        h[157..157 + m.link.len()].copy_from_slice(m.link.as_bytes());
        h[257..263].copy_from_slice(b"ustar\0");
        h[263..265].copy_from_slice(b"00");
        let sum = h.iter().map(|&x| x as u64).sum();
        octal(&mut h[148..156], sum);
        out.extend_from_slice(&h);
        out.extend_from_slice(m.data);
        out.resize(out.len().next_multiple_of(512), 0);
    }
    out.resize(out.len() + 1024, 0);
    out
}
fn gzip(data: &[u8]) -> crate::Result<Vec<u8>> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(data).map_err(|e| e.to_string())?;
    encoder.finish().map_err(|e| e.to_string())
}
fn u16le(out: &mut Vec<u8>, value: u16) {
    out.extend(value.to_le_bytes());
}
fn u32le(out: &mut Vec<u8>, value: u32) {
    out.extend(value.to_le_bytes());
}
fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb88320 & (0u32.wrapping_sub(crc & 1)));
        }
    }
    !crc
}
// Stored ZIP entries keep UTF-8 names, duplicate/path traversal entries and directory markers intact.
fn zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for &(name, data) in entries {
        let n = name.as_bytes();
        let size = data.len() as u32;
        let crc = crc32(data);
        let offset = out.len() as u32;
        u32le(&mut out, 0x04034b50);
        u16le(&mut out, 20);
        u16le(&mut out, 0x800);
        u16le(&mut out, 0);
        u16le(&mut out, 0);
        u16le(&mut out, 0);
        u32le(&mut out, crc);
        u32le(&mut out, size);
        u32le(&mut out, size);
        u16le(&mut out, n.len() as u16);
        u16le(&mut out, 0);
        out.extend(n);
        out.extend(data);
        u32le(&mut central, 0x02014b50);
        u16le(&mut central, 20);
        u16le(&mut central, 20);
        u16le(&mut central, 0x800);
        u16le(&mut central, 0);
        u16le(&mut central, 0);
        u16le(&mut central, 0);
        u32le(&mut central, crc);
        u32le(&mut central, size);
        u32le(&mut central, size);
        u16le(&mut central, n.len() as u16);
        u16le(&mut central, 0);
        u16le(&mut central, 0);
        u16le(&mut central, 0);
        u16le(&mut central, 0);
        u32le(&mut central, if name.ends_with('/') { 0x10 } else { 0 });
        u32le(&mut central, offset);
        central.extend(n);
    }
    let start = out.len() as u32;
    out.extend(&central);
    u32le(&mut out, 0x06054b50);
    u16le(&mut out, 0);
    u16le(&mut out, 0);
    u16le(&mut out, entries.len() as u16);
    u16le(&mut out, entries.len() as u16);
    u32le(&mut out, central.len() as u32);
    u32le(&mut out, start);
    u16le(&mut out, 0);
    out
}
pub(super) fn generate(dir: &Path) -> crate::Result<()> {
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let x = b"x";
    let items: Vec<(&str, Vec<u8>)> = vec![
        (
            "slip.zip",
            zip(&[
                ("ok.txt", b"bien"),
                ("../FUERA-slip.txt", b"mal"),
                ("a/../../FUERA-slip2.txt", b"mal"),
            ]),
        ),
        (
            "absoluta.tar",
            tar(&[file("ok.txt", x), file("/tmp/FUERA-abs.txt", x)]),
        ),
        (
            "enlace.tar",
            tar(&[
                link("salida", "..", b'2'),
                file("salida/FUERA-link.txt", x),
                link("etc", "/etc", b'2'),
                file("etc/FUERA-etc.txt", x),
                file("ok.txt", x),
            ]),
        ),
        (
            "cadena.tar.gz",
            gzip(&tar(&[
                file("d/ok.txt", x),
                link("d/l1", "..", b'2'),
                link("d/l2", "l1/..", b'2'),
                file("d/l2/FUERA-chain.txt", x),
            ]))?,
        ),
        (
            "duro.tar",
            tar(&[
                link("passwd", "/etc/passwd", b'1'),
                link("p2", "../FUERA-hard", b'1'),
                file("ok.txt", x),
            ]),
        ),
        (
            "especiales.tar.xz",
            include_bytes!("fixtures/especiales.tar.xz").to_vec(),
        ),
        (
            "repetido.tar",
            tar(&[file("mismo.txt", b"uno"), file("mismo.txt", b"dos")]),
        ),
        ("sano.zip", include_bytes!("fixtures/sano.zip").to_vec()),
        ("basura.zip", vec![0x5a; 4096]),
        ("suelto.txt.gz", gzip(b"texto comprimido suelto\n")?),
    ];
    for (name, data) in items {
        let path = dir.join(name);
        fs::write(&path, data).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}
pub fn execute(args: &[String]) -> crate::Result<ExitCode> {
    if args.len() != 1 {
        return Err("usage: cargo xtask doc-evil-fixtures DIRECTORY".into());
    }
    generate(Path::new(&args[0]))?;
    Ok(ExitCode::SUCCESS)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zip_checksum_and_paths() {
        assert_eq!(crc32(b"123456789"), 0xcbf43926);
        let z = zip(&[("../escape", b"x")]);
        assert!(z.windows(9).any(|w| w == b"../escape"));
    }
    #[test]
    fn tar_keeps_traversal_and_link() {
        let t = tar(&[link("path", "../outside", b'2')]);
        assert_eq!(&t[157..167], b"../outside");
        assert_eq!(t[156], b'2');
        assert_eq!(t.len(), 1536);
    }
}
