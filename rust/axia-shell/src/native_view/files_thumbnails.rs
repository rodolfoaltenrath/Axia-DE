//! Video thumbnails requested by Files views through the confined media worker.
use std::{cell::RefCell, collections::HashMap, path::Path, time::{Duration,Instant}};

struct Job { source:String, result:Option<Option<String>>, deadline:Instant }
#[derive(Default)]
struct Manager { next:u64, jobs:HashMap<u64,Job> }
impl Manager {
    fn start(&mut self, source:String, result:Option<String>, now:Instant)->u64 {
        self.next=self.next.checked_add(1).expect("thumbnail token exhausted");
        self.jobs.insert(self.next,Job { source,result:result.map(Some),deadline:now+Duration::from_secs(15) });
        self.next
    }
    fn event(&mut self,source:&str,result:Option<&str>) {
        for job in self.jobs.values_mut().filter(|job|job.source==source && job.result.is_none()) {
            job.result=Some(result.map(str::to_owned));
        }
    }
    fn ready(&self,id:u64,now:Instant)->bool { self.jobs.get(&id).is_none_or(|job|job.result.is_some() || now>=job.deadline) }
    fn take(&mut self,id:u64)->Option<String> { self.jobs.remove(&id).and_then(|job|job.result.flatten()) }
    fn wait(&self,id:u64,now:Instant)->Option<f64> {
        self.jobs.get(&id).map(|job|if job.result.is_some() {0.} else {job.deadline.saturating_duration_since(now).as_secs_f64()*1000.})
    }
}
thread_local! { static MANAGER:RefCell<Manager>=RefCell::new(Manager::default()); }

#[cfg(not(test))]
extern "C" { fn media_thumb(path:*const libc::c_char,size:i32,out:*mut libc::c_char,n:usize)->*const libc::c_char; }

pub(super) fn start(path:&str)->u64 {
    let source=std::fs::canonicalize(Path::new(path)).ok().and_then(|path|path.to_str().map(str::to_owned)).unwrap_or_else(||path.to_owned());
    #[cfg(test)] let result=None;
    #[cfg(not(test))]
    let result=std::ffi::CString::new(source.as_str()).ok().and_then(|path| {
        let mut out=[0 as libc::c_char;8192];
        let found=unsafe { media_thumb(path.as_ptr(),320,out.as_mut_ptr(),out.len()) };
        if found.is_null() { None } else { unsafe { std::ffi::CStr::from_ptr(found) }.to_str().ok().map(str::to_owned) }
    });
    MANAGER.with(|m|m.borrow_mut().start(source,result,Instant::now()))
}
pub(super) fn ready(id:u64)->bool { MANAGER.with(|m|m.borrow().ready(id,Instant::now())) }
pub(super) fn take(id:u64)->Option<String> { MANAGER.with(|m|m.borrow_mut().take(id)) }
pub(super) fn abandon(id:u64) { MANAGER.with(|m|{ m.borrow_mut().jobs.remove(&id); }); }
pub(super) fn wait(id:u64)->Option<f64> { MANAGER.with(|m|m.borrow().wait(id,Instant::now())) }

/// The media transport calls this on the compositor thread after a thumbnail job.
#[no_mangle]
pub unsafe extern "C" fn axia_files_thumbnail_done(source:*const libc::c_char,output:*const libc::c_char) {
    if source.is_null() || output.is_null() { return; }
    let (Ok(source),Ok(output))=(std::ffi::CStr::from_ptr(source).to_str(),std::ffi::CStr::from_ptr(output).to_str()) else { return; };
    MANAGER.with(|m|m.borrow_mut().event(source,(!output.is_empty()).then_some(output)));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn simultaneous_views_share_completion_and_keep_separate_ownership() {
        let now=Instant::now(); let mut manager=Manager::default();
        let a=manager.start("/video".into(),None,now); let b=manager.start("/video".into(),None,now);
        let other=manager.start("/other".into(),None,now);
        manager.event("/video",Some("/cache/image.png"));
        assert!(manager.ready(a,now) && manager.ready(b,now)); assert!(!manager.ready(other,now));
        assert_eq!(manager.take(a).as_deref(),Some("/cache/image.png"));
        assert_eq!(manager.take(b).as_deref(),Some("/cache/image.png"));
        assert!(manager.ready(other,now+Duration::from_secs(15))); assert_eq!(manager.take(other),None);
    }
    #[test]
    fn failure_and_cached_thumbnail_complete_without_polling() {
        let now=Instant::now(); let mut manager=Manager::default();
        let cached=manager.start("/cached".into(),Some("/cached.png".into()),now);
        let failed=manager.start("/bad".into(),None,now); manager.event("/bad",None);
        assert_eq!(manager.wait(cached,now),Some(0.)); assert!(manager.ready(failed,now));
        assert_eq!(manager.take(failed),None);
    }
}
