//! Save a prepared print document without blocking the compositor.
use axia_print::{tasks::DocFd,Fail,Reply};
use serde_json::json;
use std::{fs::{self,File,OpenOptions},io::{self,Write},os::unix::fs::{FileExt,OpenOptionsExt},path::PathBuf};
use crate::files::policy::Policy;

fn basename(title:&str,untitled:&str)->String {
    let title=if title.is_empty() {untitled} else {title};
    let stem=match title.rfind('.') {Some(i) if i+1<title.len()=>&title[..i],_=>title};
    let mut out=String::new();let mut units=0;
    for ch in stem.chars().map(|c|if c=='/' || c=='\\' || c<='\u{1f}' {'_'} else {c}) {
        let next=units+ch.len_utf16();if next>80 {break;}units=next;out.push(ch);
    }
    if out.is_empty() {"pdf".into()} else {out}
}
fn directory(policy:&Policy)->Result<PathBuf,&'static str> {
    for name in ["Documentos","Documents"] {
        if let Ok(real)=fs::canonicalize(policy.home.join(name)) {
            if policy.allowed(&real) && real.is_dir() {return Ok(real);}
        }
    }
    let home=fs::canonicalize(&policy.home).map_err(|_|"fs.outsideHome")?;
    if !policy.allowed(&home) || !home.is_dir() {return Err("fs.outsideHome");}
    Ok(home)
}
fn copy_document(doc:DocFd,output:&mut File)->io::Result<()> {
    let input:File=doc.fd.into();let mut offset=0usize;let mut buffer=[0u8;64*1024];
    while offset<doc.len {
        let amount=(doc.len-offset).min(buffer.len());
        let read=loop {match input.read_at(&mut buffer[..amount],offset as u64) {
            Err(e) if e.kind()==io::ErrorKind::Interrupted=>continue,other=>break other?,
        }};
        if read==0 {return Err(io::Error::new(io::ErrorKind::UnexpectedEof,"PDF changed during save"));}
        output.write_all(&buffer[..read])?;offset+=read;
    }
    output.sync_all()
}
fn failure(code:&str)->Fail {Fail::new(code,"")}

/// Reserves a unique name atomically; a failed write removes its incomplete file.
pub(super) fn save(doc:DocFd,policy:Policy,title:&str,untitled:&str)->Reply {
    let folder=directory(&policy).map_err(failure)?;
    let base=basename(title,untitled);
    for number in 1..500 {
        let name=if number==1 {format!("{base}.pdf")} else {format!("{base} {number}.pdf")};
        let path=policy.target(&folder.join(name),false).map_err(|_|failure("fs.outsideHome"))?;
        let mut out=match OpenOptions::new().write(true).create_new(true).mode(0o644)
            .custom_flags(libc::O_NOFOLLOW|libc::O_CLOEXEC).open(&path) {
            Ok(file)=>file,Err(e) if e.kind()==io::ErrorKind::AlreadyExists=>continue,
            Err(_)=>return Err(failure("fs.outsideHome")),
        };
        if copy_document(doc,&mut out).is_err() {
            drop(out);let _=fs::remove_file(&path);return Err(failure("sys.unknown"));
        }
        return Ok(json!({"saved":path.to_string_lossy()}));
    }
    Err(failure("fs.exists"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    fn doc(path:&Path,len:usize)->DocFd {DocFd {fd:File::open(path).unwrap().into(),len}}
    #[test]
    fn save_copies_exact_bytes_without_replacing_names_and_removes_failed_output() {
        let root=std::env::temp_dir().join(format!("axia-save-pdf-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir_all(root.join("Documentos")).unwrap();
        let src=root.join("source.pdf");fs::write(&src,b"%PDF-1").unwrap();
        fs::write(root.join("Documentos/Report.pdf"),b"existing").unwrap();
        let policy=Policy::new(&root,"axia-test");
        let saved=save(doc(&src,6),policy.clone(),"Report.txt","Untitled").unwrap();
        assert_eq!(Path::new(saved["saved"].as_str().unwrap()),root.join("Documentos/Report 2.pdf"));
        assert_eq!(fs::read(root.join("Documentos/Report.pdf")).unwrap(),b"existing");
        assert_eq!(fs::read(root.join("Documentos/Report 2.pdf")).unwrap(),b"%PDF-1");
        assert!(save(doc(&src,7),policy,"broken.pdf","Untitled").is_err());
        assert!(!root.join("Documentos/broken.pdf").exists());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn names_are_sanitized_and_bounded_on_unicode_boundaries() {
        assert_eq!(basename("../A\\B.pdf","Untitled"),".._A_B");
        assert_eq!(basename(".pdf","Untitled"),"pdf");
        assert_eq!(basename("","Untitled"),"Untitled");
        assert_eq!(basename(&format!("{}x.txt","😀".repeat(40)),"Untitled"),"😀".repeat(40));
    }
    #[test]
    fn simultaneous_saves_reserve_distinct_names() {
        let root=std::env::temp_dir().join(format!("axia-save-race-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&root).unwrap();let src=root.join("src.pdf");fs::write(&src,b"%PDF-1").unwrap();
        let policy=Policy::new(&root,"axia-test");let barrier=std::sync::Arc::new(std::sync::Barrier::new(2));
        let jobs:Vec<_>=(0..2).map(|_|{let input=doc(&src,6);let policy=policy.clone();let barrier=barrier.clone();
            std::thread::spawn(move ||{barrier.wait();save(input,policy,"Report","Untitled").unwrap()["saved"].as_str().unwrap().to_owned()})}).collect();
        let paths:Vec<_>=jobs.into_iter().map(|job|job.join().unwrap()).collect();
        assert_ne!(paths[0],paths[1]);for path in paths {assert_eq!(fs::read(path).unwrap(),b"%PDF-1");}
        fs::remove_dir_all(root).unwrap();
    }
}
