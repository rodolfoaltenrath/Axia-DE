//! Own the print preview's confined PDF session for path and blob sources.
use serde_json::Value;
use std::{fs::{self,File,OpenOptions},os::{fd::AsRawFd,unix::fs::OpenOptionsExt},path::Path};
use crate::files::policy::Policy;
#[cfg(not(test))] use std::{ffi::c_char,os::fd::{FromRawFd,IntoRawFd}};
#[cfg(not(test))] #[repr(C)] struct InitFd {fd:i32,role:*const c_char}

fn input(path:&str,policy:&Policy)->Result<File,&'static str> {
    if path.is_empty() {return Err("fs.outsideHome");}
    let real=fs::canonicalize(policy.absolute(Path::new(path))).map_err(|_|"fs.openFailed")?;
    if !policy.allowed(&real) {return Err("fs.outsideHome");}
    let file=OpenOptions::new().read(true).custom_flags(libc::O_CLOEXEC|libc::O_NOCTTY|libc::O_NONBLOCK).open(real).map_err(|_|"fs.openFailed")?;
    if !file.metadata().map_err(|_|"fs.openFailed")?.is_file() {return Err("fs.openFailed");}
    let flags=unsafe {libc::fcntl(file.as_raw_fd(),libc::F_GETFL)};
    if flags>=0 {unsafe {libc::fcntl(file.as_raw_fd(),libc::F_SETFL,flags & !libc::O_NONBLOCK);}}
    Ok(file)
}

pub(super) struct Session { sid:i32, pending:Option<(i32,i32)> }
impl Session {
    #[cfg(test)] pub(super) fn fake_open(sid:i32)->Self {Self {sid,pending:None}}
    pub(super) fn open(path:&str)->Result<Self,&'static str> {
        let file=input(path,&crate::files::policy::current())?;
        Self::start(file)
    }
    pub(super) fn open_blob(blob:i32)->Result<Self,&'static str> {
        if blob<=0 {return Err("doc.badBlob");}
        #[cfg(test)] {let _=blob;Err("doc.badBlob")}
        #[cfg(not(test))] {
            extern "C" {fn doc_blob_dup(id:i32,len:*mut usize)->i32;}
            let fd=unsafe {doc_blob_dup(blob,std::ptr::null_mut())};
            if fd<0 {return Err("doc.badBlob");}
            Self::start(unsafe {File::from_raw_fd(fd)})
        }
    }
    fn start(file:File)->Result<Self,&'static str> {
        #[cfg(test)] {let _=file;Err("doc.noHelper")}
        #[cfg(not(test))] {
            extern "C" {fn doc_session(mode:*const c_char,fds:*mut InitFd,n:i32)->i32;fn doc_close(sid:i32);}
            let mut init=InitFd {fd:file.into_raw_fd(),role:c"file".as_ptr()};
            let sid=unsafe {doc_session(c"pdf".as_ptr(),&mut init,1)};
            if sid<=0 {return Err("doc.noHelper");}
            let Some(pending)=crate::doc_events::open_pdf(sid) else {unsafe {doc_close(sid)};return Err("doc.noHelper");};
            Ok(Self {sid,pending:Some(pending)})
        }
    }
    pub(super) fn ready(&self)->bool {self.pending.is_some_and(crate::doc_events::ready)}
    pub(super) fn opened(&self)->bool {self.pending.is_none()}
    pub(super) fn result(&mut self)->Option<Result<Value,()>> {
        let key=self.pending?;
        let events=crate::doc_events::take(key)?;self.pending=None;
        let mut result=Err(());
        for event in events {
            if event["type"]=="done" && event["data"].is_object() {result=Ok(event["data"].clone());}
            crate::doc_events::release_resources(&event);
        }
        Some(result)
    }
    pub(super) fn sid(&self)->i32 {self.sid}
}
impl Drop for Session {
    fn drop(&mut self) {
        if let Some(key)=self.pending.take() {crate::doc_events::abandon(key);}
        #[cfg(not(test))] {extern "C" {fn doc_close(sid:i32);} unsafe {doc_close(self.sid);}}
    }
}

/// Utility sessions belong to this request; existing PDF sessions remain borrowed.
pub(super) struct Preparation { #[cfg_attr(test,allow(dead_code))] sid:i32, #[cfg_attr(test,allow(dead_code))] owned:bool, pending:Option<(i32,i32)> }
pub(super) struct Blob(pub(super) i32);
impl Drop for Blob {
    fn drop(&mut self) {
        #[cfg(not(test))] {extern "C" {fn doc_blob_release(id:i32);} unsafe {doc_blob_release(self.0);}}
    }
}
impl Preparation {
    pub(super) fn start(source:&Value)->Result<Self,&'static str> {
        if source["kind"]=="document" {
            let sid=source["sid"].as_i64().and_then(|v|i32::try_from(v).ok()).filter(|v|*v>0).ok_or("doc.badSession")?;
            let pending=crate::doc_events::request_with_file(sid,19,serde_json::json!({}),6,60000,None).ok_or("doc.noHelper")?;
            return Ok(Self {sid,owned:false,pending:Some(pending)});
        }
        let (op,args,file)=match source["kind"].as_str() {
            Some("text")=>(70,serde_json::json!({"text":source["text"],"title":source["title"],"mono":source["mono"],"paper":source["paper"]}),None),
            Some("image")=>(71,serde_json::json!({"paper":source["paper"],"fill":false}),Some(input(source["path"].as_str().unwrap_or(""),&crate::files::policy::current())?)),
            _=>return Err("doc.badSource"),
        };
        #[cfg(not(test))]
        let sid={extern "C" {fn doc_session(mode:*const c_char,fds:*mut InitFd,n:i32)->i32;} unsafe {doc_session(c"util".as_ptr(),std::ptr::null_mut(),0)}};
        #[cfg(test)] let sid=0;
        if sid<=0 {return Err("doc.noHelper");}
        let Some(pending)=crate::doc_events::request_with_file(sid,op,args,0,60000,file) else {
            #[cfg(not(test))] {extern "C" {fn doc_close(sid:i32);} unsafe {doc_close(sid);}}
            return Err("doc.noHelper");
        };
        Ok(Self {sid,owned:true,pending:Some(pending)})
    }
    pub(super) fn ready(&self)->bool {self.pending.is_some_and(crate::doc_events::ready)}
    pub(super) fn result(&mut self)->Option<Result<Blob,()>> {
        let key=self.pending?;
        let events=crate::doc_events::take(key)?;self.pending=None;
        let mut blob=None;
        for event in events {
            if event["type"]=="blob" {
                if let Some(id)=event["blob"].as_i64().and_then(|v|i32::try_from(v).ok()).filter(|id|*id>0) {blob=Some(Blob(id));continue;}
            }
            crate::doc_events::release_resources(&event);
        }
        Some(blob.ok_or(()))
    }
}
impl Drop for Preparation {
    fn drop(&mut self) {
        if let Some(key)=self.pending.take() {crate::doc_events::abandon(key);}
        #[cfg(not(test))] if self.owned {extern "C" {fn doc_close(sid:i32);} unsafe {doc_close(self.sid);}}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pdf_inputs_stay_inside_allowed_roots_and_are_regular_files() {
        use std::os::unix::fs::symlink;
        let home=std::env::temp_dir().join(format!("axia-print-open-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&home).unwrap();fs::write(home.join("document.pdf"),b"not a PDF yet").unwrap();
        symlink("/etc/passwd",home.join("outside")).unwrap();
        let policy=Policy::new(&home,"axia-test");
        assert!(input("document.pdf",&policy).is_ok(),"the helper validates PDF contents");
        for name in ["outside","","missing","."] {assert!(input(name,&policy).is_err(),"{name}");}
        fs::remove_dir_all(home).unwrap();
    }
    #[test]
    fn document_snapshot_rejects_invalid_session_handles() {
        for id in [serde_json::json!(0),serde_json::json!(-1),serde_json::json!(4294967297u64),serde_json::json!(1.5),serde_json::Value::Null] {
            assert!(matches!(Preparation::start(&serde_json::json!({"kind":"document","sid":id})),Err("doc.badSession")));
        }
    }
}
