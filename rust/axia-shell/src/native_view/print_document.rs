//! Own the print preview's confined PDF session for path and blob sources.
use serde_json::Value;
use std::{fs::{self,File,OpenOptions},os::{fd::AsRawFd,unix::fs::OpenOptionsExt},path::Path};
use crate::files::policy::Policy;
#[cfg(not(test))] use std::{ffi::c_char,os::fd::{FromRawFd,IntoRawFd}};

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
            #[repr(C)] struct InitFd {fd:i32,role:*const c_char}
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
}
