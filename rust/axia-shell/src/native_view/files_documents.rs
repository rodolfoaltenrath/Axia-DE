//! Confined document previews for session-owned Files views.
//! The helper remains the existing isolated axia-doc process; native requests
//! have a separate completion queue from requests made by the JS SDK.
use serde_json::{json, Value};
use std::{cell::RefCell, collections::{HashMap, HashSet}, fs::{self, OpenOptions},
    os::{fd::AsRawFd, unix::fs::{DirBuilderExt, OpenOptionsExt}}, path::{Path, PathBuf}, sync::OnceLock};
#[cfg(not(test))]
use std::{ffi::{c_char,CStr,CString},os::fd::IntoRawFd};

const PDF_THUMB: u32 = 22;
#[cfg(not(test))]
const ARC_LIST: u32 = 30;
#[cfg(not(test))]
const ARC_EXTRACT: u32 = 31;
#[cfg(not(test))]
const ARC_CREATE: u32 = 32;
const FONT_RENDER: u32 = 51;
struct Wake(i32);
impl Wake {
    fn new() -> Self { Self(unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) }) }
    fn signal(&self) {
        if self.0 < 0 { return; }
        let value=1u64;
        loop { if unsafe { libc::write(self.0,(&value as *const u64).cast(),8) } >= 0 || std::io::Error::last_os_error().kind()!=std::io::ErrorKind::Interrupted { break; } }
    }
    fn ack(&self) {
        if self.0 < 0 { return; }
        let mut value=0u64;
        loop { if unsafe { libc::read(self.0,(&mut value as *mut u64).cast(),8) } >= 0 || std::io::Error::last_os_error().kind()!=std::io::ErrorKind::Interrupted { break; } }
    }
}
impl Drop for Wake { fn drop(&mut self) { if self.0>=0 { unsafe { libc::close(self.0); } } } }
static WAKE: OnceLock<Wake> = OnceLock::new();
pub(super) fn fd() -> i32 { WAKE.get().map_or(-1,|wake|wake.0) }
pub(super) fn ack() { if let Some(wake)=WAKE.get() { wake.ack(); } }
#[no_mangle]
pub extern "C" fn axia_files_doc_notify() { if let Some(wake)=WAKE.get() { wake.signal(); } }

#[cfg(not(test))]
extern "C" {
    fn doc_native_session(mode:*const c_char, fds:*mut libc::c_void, count:i32)->i32;
    fn doc_request(sid:i32, op:u32, json:*const c_char, len:usize, fds:*mut i32, nfds:i32, prio:i32, timeout:i32)->i32;
    fn doc_native_poll()->*mut c_char;
    fn doc_alive(sid:i32)->i32;
    fn doc_close(sid:i32);
    fn doc_cancel(sid:i32, req:i32)->i32;
    fn doc_image_release(id:i32);
    fn doc_blob_release(id:i32);
}
fn release_image(id:i32) {
    #[cfg(not(test))] unsafe { doc_image_release(id); }
    #[cfg(test)] RELEASED.with(|released|released.borrow_mut().push(("image",id)));
}
fn release_blob(id:i32) {
    #[cfg(not(test))] unsafe { doc_blob_release(id); }
    #[cfg(test)] RELEASED.with(|released|released.borrow_mut().push(("blob",id)));
}
#[cfg(test)] thread_local! { static RELEASED:RefCell<Vec<(&'static str,i32)>>=const { RefCell::new(Vec::new()) }; }
fn id(value:&Value)->Option<i32> { value.as_i64().and_then(|n|i32::try_from(n).ok()).filter(|n|*n>0) }
fn release(event:&Value) {
    if let Some(image)=id(&event["image"]) { release_image(image); }
    if let Some(blob)=id(&event["blob"]) { release_blob(blob); }
}
#[derive(Default)]
struct Manager {
    #[cfg(not(test))] sid:i32,
    #[cfg(not(test))] next:u64,
    pending:HashMap<(i32,i32),Option<u64>>,
    complete:HashMap<u64,Value>,
    archives:HashSet<i32>,
    background:HashSet<i32>,
    extracted:HashMap<u64,String>,
}
impl Manager {
    fn event(&mut self, event:&Value) {
        let Some(sid)=id(&event["sid"]) else { release(event); return; };
        let Some(req)=id(&event["req"]) else { release(event); return; };
        let kind=event["type"].as_str().unwrap_or("");
        if matches!(kind,"prog"|"part") { return; }
        let token=self.pending.remove(&(sid,req)).flatten();
        self.background.remove(&sid);
        if self.archives.remove(&sid) { close_session(sid); }
        let Some(token)=token else { release(event); return; };
        let path=self.extracted.remove(&token);
        let reply=if kind=="done" && path.is_some() {
            json!({"path":path.unwrap()})
        } else if kind=="img" && id(&event["image"]).is_some() {
            json!({"result":{"id":event["image"],"w":event["w"],"h":event["h"]}})
        } else if kind=="done" {
            json!({"result":event["data"].clone()})
        } else {
            release(event);
            json!({"docError":event["data"]["error"].as_str().unwrap_or("unavailable")})
        };
        self.complete.insert(token,reply);
    }
    fn abandon(&mut self, token:u64) {
        self.extracted.remove(&token);
        if let Some(reply)=self.complete.remove(&token) {
            if let Some(image)=id(&reply["result"]["id"]) { release_image(image); }
        }
        if let Some((&(sid,req),value))=self.pending.iter_mut().find(|(_,value)|**value==Some(token)) {
            *value=None;
            if self.background.contains(&sid) { return; }
            if self.archives.remove(&sid) {
                self.pending.remove(&(sid,req));
                close_session(sid);
                return;
            }
            #[cfg(not(test))]
            if unsafe { doc_cancel(sid,req) } != 0 { self.pending.remove(&(sid,req)); }
            #[cfg(test)] let _=(sid,req);
        }
    }
}
fn close_session(sid:i32) {
    #[cfg(not(test))] unsafe { doc_close(sid); }
    #[cfg(test)] let _=sid;
}
thread_local! { static MANAGER:RefCell<Manager>=RefCell::new(Manager::default()); }

fn path_allowed(policy:&crate::files::policy::Policy,real:&Path,font:bool,assets:&str)->bool {
    let font_root=font && (real.starts_with("/usr/share/fonts") || real.starts_with("/usr/local/share/fonts")
        || fs::canonicalize(Path::new(assets).join("fonts")).ok().is_some_and(|root|real.starts_with(root)));
    policy.allowed(real) || font_root
}
fn allowed_path(path:&str, font:bool, assets:&str)->Result<PathBuf,&'static str> {
    let policy=crate::files::policy::current();
    let real=fs::canonicalize(policy.absolute(Path::new(path))).map_err(|_|"fs.openFailed")?;
    if !path_allowed(&policy,&real,font,assets) { return Err("fs.outsideHome"); }
    Ok(real)
}
fn open_file(path:&str, font:bool, assets:&str)->Result<std::fs::File,&'static str> {
    let path=allowed_path(path,font,assets)?;
    let file=OpenOptions::new().read(true).custom_flags(libc::O_CLOEXEC|libc::O_NONBLOCK|libc::O_NOCTTY).open(path).map_err(|_|"fs.openFailed")?;
    if !file.metadata().map_err(|_|"fs.openFailed")?.is_file() { return Err("fs.openFailed"); }
    let flags=unsafe { libc::fcntl(file.as_raw_fd(),libc::F_GETFL) };
    if flags<0 || unsafe { libc::fcntl(file.as_raw_fd(),libc::F_SETFL,flags & !libc::O_NONBLOCK) }<0 { return Err("fs.openFailed"); }
    Ok(file)
}
/// Start a PDF thumbnail or preview, or a font preview; result is owned by the caller.
pub(super) fn start(kind:&str, format:&str, path:&str, paths:&Value, destination:&str, entry:&str, assets:&str)->Result<u64,&'static str> {
    if kind=="archiveList" { return start_archive_list(path,assets); }
    if kind=="archiveExtract" { return start_archive_extract(path,destination,None,assets); }
    if matches!(kind,"archivePreview"|"archiveOpen") {
        let clean=axia_codecs::arcpath::clean_path(entry.as_bytes(),4001).and_then(|v|String::from_utf8(v).ok()).ok_or("sys.badArgument")?;
        let destination=preview_destination()?;
        return start_archive_extract(path,&destination,Some(&clean),assets);
    }
    if kind=="archiveCreate" { return start_archive_create(paths,destination,assets); }
    let (op,args,timeout,font)=match (kind,format) {
        ("pdfThumbnail",_) => (PDF_THUMB,json!({"width":128,"height":176,"invert":false}),20000,false),
        ("documentPreview","pdf") => (PDF_THUMB,json!({"width":600,"height":500,"invert":false}),20000,false),
        ("documentPreview","font") => (FONT_RENDER,json!({"index":0,"width":600,"fg":"#000000","bg":"#ffffff","lines":[{"text":"Axia","size":24},{"text":"Aa Bb Cc 0123456789","size":24}]}),15000,true),
        _ => return Err("sys.badArgument"),
    };
    let file=open_file(path,font,assets)?;
    WAKE.get_or_init(Wake::new);
    #[cfg(test)] { let _=(op,args,timeout,file); return Err("doc.noHelper"); }
    #[cfg(not(test))]
    MANAGER.with(|manager| {
        let mut manager=manager.borrow_mut();
        if manager.sid<=0 || unsafe { doc_alive(manager.sid) }==0 {
            if manager.sid>0 { unsafe { doc_close(manager.sid); } }
            manager.sid=unsafe { doc_native_session(c"util".as_ptr(),std::ptr::null_mut(),0) };
        }
        if manager.sid<=0 { return Err("doc.noHelper"); }
        let payload=CString::new(args.to_string()).map_err(|_|"sys.badArgument")?;
        let mut file=file.into_raw_fd();
        let req=unsafe { doc_request(manager.sid,op,payload.as_ptr(),payload.as_bytes().len(),&mut file,1,0,timeout) };
        if req<=0 { return Err("doc.noHelper"); }
        manager.next=manager.next.checked_add(1).expect("document token exhausted");
        let token=manager.next;
        let sid=manager.sid;
        manager.pending.insert((sid,req),Some(token));
        Ok(token)
    })
}
fn start_archive_create(paths:&Value,destination:&str,assets:&str)->Result<u64,&'static str> {
    let paths=paths.as_array().filter(|paths|!paths.is_empty() && paths.len()<=255).ok_or("doc.itemCount")?;
    let mut files=Vec::with_capacity(paths.len()+1);
    let mut items=Vec::with_capacity(paths.len());
    let mut roles=Vec::with_capacity(paths.len()+1);
    for path in paths {
        let real=allowed_path(path.as_str().ok_or("sys.badArgument")?,false,assets)?;
        let file=OpenOptions::new().read(true).custom_flags(libc::O_CLOEXEC|libc::O_NONBLOCK|libc::O_NOCTTY).open(&real).map_err(|_|"fs.openFailed")?;
        let meta=file.metadata().map_err(|_|"fs.openFailed")?;
        if !meta.is_file() && !meta.is_dir() { return Err("fs.openFailed"); }
        roles.push(if meta.is_dir() {"ro"} else {"file"});
        items.push(json!({"slot":files.len(),"name":real.file_name().and_then(|name|name.to_str()).unwrap_or("x")}));
        files.push(file);
    }
    let policy=crate::files::policy::current();
    let target=policy.target(Path::new(destination),false).map_err(|_|"fs.outsideHome")?;
    let out=OpenOptions::new().write(true).create_new(true).mode(0o644).custom_flags(libc::O_NOFOLLOW|libc::O_CLOEXEC).open(target)
        .map_err(|error|if error.kind()==std::io::ErrorKind::AlreadyExists {"fs.exists"} else {"fs.outsideHome"})?;
    let args=json!({"out":files.len(),"format":"zip","items":items});
    files.push(out); roles.push("out");
    WAKE.get_or_init(Wake::new);
    #[cfg(test)] { let _=(files,roles,args); Err("doc.noHelper") }
    #[cfg(not(test))]
    MANAGER.with(|manager| {
        let mut init:Vec<_>=files.into_iter().zip(roles).map(|(file,role)|InitFd {fd:file.into_raw_fd(),role:match role {"ro"=>c"ro".as_ptr(),"file"=>c"file".as_ptr(),_=>c"out".as_ptr()}}).collect();
        let sid=unsafe { doc_native_session(c"arc".as_ptr(),init.as_mut_ptr().cast(),init.len() as i32) };
        if sid<=0 { return Err("doc.noHelper"); }
        let payload=CString::new(args.to_string()).map_err(|_|"sys.badArgument")?;
        let req=unsafe { doc_request(sid,ARC_CREATE,payload.as_ptr(),payload.as_bytes().len(),std::ptr::null_mut(),0,0,0) };
        if req<=0 { close_session(sid); return Err("doc.noHelper"); }
        let mut manager=manager.borrow_mut();
        manager.next=manager.next.checked_add(1).expect("document token exhausted");
        let token=manager.next;
        manager.pending.insert((sid,req),Some(token)); manager.archives.insert(sid); manager.background.insert(sid);
        Ok(token)
    })
}
fn raw_name(path:&str)->Option<&str> {
    let name=Path::new(path).file_name()?.to_str()?;
    let lower=name.to_ascii_lowercase();
    [".gz",".xz",".zst",".bz2"].iter().find_map(|ext|lower.strip_suffix(ext).filter(|stem|!stem.ends_with(".tar")).map(|stem|&name[..stem.len()]))
}
fn preview_destination()->Result<String,&'static str> {
    use std::sync::atomic::{AtomicU64,Ordering};
    static NEXT:AtomicU64=AtomicU64::new(0);
    let policy=crate::files::policy::current();
    let mut parent=policy.home.clone();
    for part in [".cache","axia","files","extract"] {
        let target=policy.target(&parent.join(part),false).map_err(|_|"fs.outsideHome")?;
        match fs::create_dir(&target) { Ok(())=>(), Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>(), Err(_)=>return Err("sys.errno") }
        parent=fs::canonicalize(target).map_err(|_|"fs.openFailed")?;
        if !policy.allowed(&parent) || !parent.is_dir() { return Err("fs.outsideHome"); }
    }
    let id=NEXT.fetch_add(1,Ordering::Relaxed);
    let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    Ok(parent.join(format!("{}-{now}-{id}",std::process::id())).to_string_lossy().into_owned())
}
fn start_archive_extract(path:&str,destination:&str,entry:Option<&str>,assets:&str)->Result<u64,&'static str> {
    let file=open_file(path,false,assets)?;
    let policy=crate::files::policy::current();
    let target=policy.target(Path::new(destination),false).map_err(|_|"fs.outsideHome")?;
    fs::DirBuilder::new().mode(0o755).create(&target).map_err(|error|if error.kind()==std::io::ErrorKind::AlreadyExists {"fs.exists"} else {"sys.errno"})?;
    let dir=OpenOptions::new().read(true).custom_flags(libc::O_DIRECTORY|libc::O_NOFOLLOW|libc::O_CLOEXEC).open(&target).map_err(|_|"sys.errno")?;
    let mut args=json!({"slot":0,"dir":1});
    if let Some(name)=raw_name(path) { args["rawname"]=json!(name); }
    if let Some(entry)=entry { args["only"]=json!([entry]); }
    WAKE.get_or_init(Wake::new);
    #[cfg(test)] { let _=(file,dir,args); Err("doc.noHelper") }
    #[cfg(not(test))]
    MANAGER.with(|manager| {
        let mut init=[InitFd {fd:file.into_raw_fd(),role:c"file".as_ptr()},InitFd {fd:dir.into_raw_fd(),role:c"rw".as_ptr()}];
        let sid=unsafe { doc_native_session(c"arc".as_ptr(),init.as_mut_ptr().cast(),2) };
        if sid<=0 { return Err("doc.noHelper"); }
        let payload=CString::new(args.to_string()).map_err(|_|"sys.badArgument")?;
        let req=unsafe { doc_request(sid,ARC_EXTRACT,payload.as_ptr(),payload.as_bytes().len(),std::ptr::null_mut(),0,0,0) };
        if req<=0 { close_session(sid); return Err("doc.noHelper"); }
        let mut manager=manager.borrow_mut();
        manager.next=manager.next.checked_add(1).expect("document token exhausted");
        let token=manager.next;
        manager.pending.insert((sid,req),Some(token));
        manager.archives.insert(sid);
        if let Some(entry)=entry { manager.extracted.insert(token,target.join(entry).to_string_lossy().into_owned()); }
        else { manager.background.insert(sid); }
        Ok(token)
    })
}
#[cfg(not(test))]
#[repr(C)]
struct InitFd { fd:i32, role:*const c_char }
fn start_archive_list(path:&str,assets:&str)->Result<u64,&'static str> {
    let file=open_file(path,false,assets)?;
    WAKE.get_or_init(Wake::new);
    #[cfg(test)] { let _=file; Err("doc.noHelper") }
    #[cfg(not(test))]
    MANAGER.with(|manager| {
        let mut init=InitFd { fd:file.into_raw_fd(),role:c"file".as_ptr() };
        let sid=unsafe { doc_native_session(c"arc".as_ptr(),(&mut init as *mut InitFd).cast(),1) };
        if sid<=0 { return Err("doc.noHelper"); }
        let payload=c"{\"slot\":0}";
        let req=unsafe { doc_request(sid,ARC_LIST,payload.as_ptr(),payload.to_bytes().len(),std::ptr::null_mut(),0,0,0) };
        if req<=0 { close_session(sid); return Err("doc.noHelper"); }
        let mut manager=manager.borrow_mut();
        manager.next=manager.next.checked_add(1).expect("document token exhausted");
        let token=manager.next;
        manager.pending.insert((sid,req),Some(token));
        manager.archives.insert(sid);
        Ok(token)
    })
}
pub(super) fn ready(token:u64)->bool { MANAGER.with(|manager|manager.borrow().complete.contains_key(&token)) }
pub(super) fn take(token:u64)->Option<Value> { MANAGER.with(|manager|manager.borrow_mut().complete.remove(&token)) }
pub(super) fn abandon(token:u64) { MANAGER.with(|manager|manager.borrow_mut().abandon(token)); }
/// Drain the native-only queue on the compositor thread, including orphaned results.
pub(super) fn pump() {
    #[cfg(not(test))]
    unsafe {
        let raw=doc_native_poll();
        if raw.is_null() { return; }
        let parsed=serde_json::from_slice::<Value>(CStr::from_ptr(raw).to_bytes());
        libc::free(raw.cast());
        if let Ok(Value::Array(events))=parsed { MANAGER.with(|manager| { let mut manager=manager.borrow_mut(); for event in events { manager.event(&event); } }); }
    }
}
pub(super) fn fallback() -> Option<f64> {
    (fd()<0 && MANAGER.with(|manager|!manager.borrow().pending.is_empty())).then_some(80.)
}

pub(super) trait Backend {
    fn start(&mut self, kind:&str, format:&str, path:&str, paths:&Value, destination:&str, entry:&str, assets:&str)->Result<u64,&'static str>;
    fn ready(&self, token:u64)->bool;
    fn take(&mut self, token:u64)->Option<Value>;
    fn abandon(&mut self, token:u64);
}
pub(super) struct System;
impl Backend for System {
    fn start(&mut self,kind:&str,format:&str,path:&str,paths:&Value,destination:&str,entry:&str,assets:&str)->Result<u64,&'static str> { start(kind,format,path,paths,destination,entry,assets) }
    fn ready(&self,token:u64)->bool { ready(token) }
    fn take(&mut self,token:u64)->Option<Value> { take(token) }
    fn abandon(&mut self,token:u64) { abandon(token); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interleaved_requests_keep_their_owner_and_release_orphans() {
        RELEASED.with(|released|released.borrow_mut().clear());
        let mut manager=Manager::default();
        manager.pending.insert((7,11),Some(1));
        manager.pending.insert((7,12),Some(2));
        manager.pending.insert((8,11),Some(3));
        manager.event(&json!({"sid":7,"req":0,"type":"ready"}));
        manager.event(&json!({"sid":7,"req":11,"type":"prog"}));
        assert_eq!(manager.pending.len(),3);
        manager.abandon(2);
        manager.event(&json!({"sid":7,"req":12,"type":"img","image":42,"w":1,"h":2}));
        manager.event(&json!({"sid":8,"req":11,"type":"err","data":{"error":"corrupt"}}));
        manager.event(&json!({"sid":7,"req":11,"type":"img","image":41,"w":128,"h":176}));
        assert!(manager.pending.is_empty());
        assert_eq!(manager.complete[&1],json!({"result":{"id":41,"w":128,"h":176}}));
        assert_eq!(manager.complete[&3],json!({"docError":"corrupt"}));
        manager.abandon(1);
        manager.event(&json!({"sid":99,"req":3,"type":"blob","blob":43}));
        RELEASED.with(|released|assert_eq!(&*released.borrow(),&[("image",42),("image",41),("blob",43)]));
    }
    #[test]
    fn archive_results_and_abandoned_sessions_are_isolated() {
        let mut manager=Manager::default();
        manager.pending.insert((9,10),Some(1)); manager.archives.insert(9);
        manager.pending.insert((11,12),Some(2)); manager.archives.insert(11);
        manager.event(&json!({"sid":9,"req":10,"type":"done","data":{"entries":[{"p":"hello.txt","s":4}]}}));
        assert_eq!(manager.complete[&1]["result"]["entries"][0]["p"],"hello.txt");
        assert!(!manager.archives.contains(&9));
        manager.abandon(2);
        assert!(manager.pending.is_empty()); assert!(manager.archives.is_empty());
        manager.event(&json!({"sid":11,"req":12,"type":"err","data":{"error":"cancelled"}}));
        assert!(!manager.complete.contains_key(&2));
    }
    #[test]
    fn extraction_keeps_running_after_its_view_closes() {
        let mut manager=Manager::default();
        manager.pending.insert((9,10),Some(1)); manager.archives.insert(9); manager.background.insert(9);
        manager.abandon(1);
        assert_eq!(manager.pending[&(9,10)],None);
        manager.event(&json!({"sid":9,"req":10,"type":"done","data":{"files":1}}));
        assert!(manager.pending.is_empty()); assert!(manager.archives.is_empty()); assert!(manager.background.is_empty());
        assert!(manager.complete.is_empty());
    }
    #[test]
    fn archive_item_returns_extracted_path_only_for_success() {
        let mut manager=Manager::default();
        manager.pending.insert((9,10),Some(1)); manager.archives.insert(9);
        manager.extracted.insert(1,"/cache/note.txt".into());
        manager.event(&json!({"sid":9,"req":10,"type":"done","data":{"files":1}}));
        assert_eq!(manager.complete[&1],json!({"path":"/cache/note.txt"}));
        manager.pending.insert((11,12),Some(2)); manager.archives.insert(11);
        manager.extracted.insert(2,"/cache/missing.txt".into());
        manager.event(&json!({"sid":11,"req":12,"type":"err","data":{"error":"invalid"}}));
        assert_eq!(manager.complete[&2],json!({"docError":"invalid"}));
        assert!(manager.extracted.is_empty());
    }
    #[test]
    fn compressed_single_file_uses_original_basename() {
        assert_eq!(raw_name("/x/Music.GZ"),Some("Music"));
        assert_eq!(raw_name("/x/Music.tar.gz"),None);
        assert_eq!(raw_name("/x/Music.zip"),None);
        assert_eq!(raw_name("/x/a.tar.foo.gz"),Some("a.tar.foo"));
    }
    #[test]
    fn archive_creation_rejects_invalid_item_counts_before_opening_output() {
        assert_eq!(start_archive_create(&json!([]),"/unused/output.zip",""),Err("doc.itemCount"));
        assert_eq!(start_archive_create(&json!(vec!["x";256]),"/unused/output.zip",""),Err("doc.itemCount"));
        assert_eq!(start_archive_create(&json!([null]),"/unused/output.zip",""),Err("sys.badArgument"));
    }
    #[test]
    fn eventfd_wakes_and_acknowledges_coalesced_results() {
        let wake=Wake::new(); assert!(wake.0>=0);
        let fd=wake.0;
        let poller=std::thread::spawn(move || { let mut p=libc::pollfd {fd,events:libc::POLLIN,revents:0}; unsafe { libc::poll(&mut p,1,1000) } });
        wake.signal(); wake.signal(); assert_eq!(poller.join().unwrap(),1);
        wake.ack(); let mut p=libc::pollfd {fd:wake.0,events:libc::POLLIN,revents:0};
        assert_eq!(unsafe { libc::poll(&mut p,1,0) },0);
    }
    #[test]
    fn path_policy_checks_real_targets_and_system_fonts() {
        use std::os::unix::fs::symlink;
        let home=std::env::temp_dir().join(format!("axia-doc-policy-{}",std::process::id()));
        let outside=std::env::temp_dir().join(format!("axia-doc-outside-{}",std::process::id()));
        fs::create_dir_all(&home).unwrap(); fs::create_dir_all(&outside).unwrap();
        fs::write(home.join("ok.pdf"),b"pdf").unwrap(); fs::write(outside.join("outside.pdf"),b"pdf").unwrap();
        symlink(outside.join("outside.pdf"),home.join("link.pdf")).unwrap();
        // Test the policy locally without changing the process-wide Files roots.
        let policy=crate::files::policy::Policy::new(&home,"test");
        let inside=fs::canonicalize(home.join("ok.pdf")).unwrap();
        let escaped=fs::canonicalize(home.join("link.pdf")).unwrap();
        assert!(path_allowed(&policy,&inside,false,"")); assert!(!path_allowed(&policy,&escaped,false,""));
        let font=Path::new("/usr/share/fonts/family/font.ttf");
        assert!(path_allowed(&policy,font,true,""));
        assert!(!path_allowed(&policy,font,false,""));
        assert!(!path_allowed(&policy,Path::new("/usr/share/fonts-evil/font.ttf"),true,""));
        fs::remove_dir_all(home).unwrap(); fs::remove_dir_all(outside).unwrap();
    }
}
