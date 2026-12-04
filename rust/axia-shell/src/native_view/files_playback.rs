//! Start the Files preview player without the JavaScript media adapter.
use std::ffi::CString;
#[cfg(not(test))]
use std::ffi::{c_char,c_void,CStr};

#[cfg(not(test))]
extern "C" {
    fn media_open_input(path:*const c_char,real:*mut c_char,n:usize)->i32;
    fn media_src_new(kind:i32,app:*const c_char)->*mut c_void;
    fn media_src_close(source:*mut c_void);
    fn media_player_attach_audio(source:*mut c_void,audio:*mut c_void);
    fn media_player_attach_process(source:*mut c_void,sock:i32,pid:libc::pid_t);
    fn media_player_id(source:*const c_void)->i32;
    fn maudio_open(rec:i32,app:*const c_char,title:*const c_char,role:*const c_char,ring:*mut i32)->*mut c_void;
    fn maudio_volume(audio:*mut c_void,volume:f64);
    fn media_render_fd()->i32;
    fn media_hwaccel()->*const c_char;
    fn media_spawn(kind:i32,params:*const c_char,fds:*const i32,n:i32,pid:*mut libc::pid_t)->i32;
}

pub(super) trait Backend { fn play(&mut self,path:&str)->Result<i32,&'static str>; }
pub(super) struct System;
impl Backend for System {
    fn play(&mut self,path:&str)->Result<i32,&'static str> { play(path) }
}
fn play(path:&str)->Result<i32,&'static str> {
    if path.is_empty() || path.len()>=4096 || path.bytes().any(|byte|byte<0x20) { return Err("media.invalidArguments"); }
    let path=CString::new(path).map_err(|_|"media.invalidArguments")?;
    #[cfg(test)] { let _=path; Err("media.noHelper") }
    #[cfg(not(test))]
    unsafe {
        let mut real=[0 as c_char;4096];
        let input=media_open_input(path.as_ptr(),real.as_mut_ptr(),real.len());
        if input<0 { return Err("media.outsideHome"); }
        let source=media_src_new(1,c"files".as_ptr());
        if source.is_null() { libc::close(input); return Err("media.tooMany"); }
        let name=CStr::from_ptr(real.as_ptr()).to_bytes().rsplit(|b|*b==b'/').next().unwrap_or(b"");
        let title=CString::new(name).unwrap_or_default();
        let mut ring=-1;
        let audio=maudio_open(0,c"files".as_ptr(),title.as_ptr(),c"video".as_ptr(),&mut ring);
        media_player_attach_audio(source,audio);
        if !audio.is_null() { maudio_volume(audio,1.); }
        let render=media_render_fd();
        let accel=media_hwaccel();
        let accel=if accel.is_null() { "none".into() } else { CStr::from_ptr(accel).to_string_lossy() };
        let params=CString::new(format!("native=0\nloop=0\nautoplay=1\naudio={}\nhw={}\nhwaccel={}\n",i32::from(!audio.is_null()),i32::from(render>=0),accel)).unwrap();
        let fds=[input,ring,render]; let mut pid=0;
        let sock=media_spawn(1,params.as_ptr(),fds.as_ptr(),3,&mut pid);
        libc::close(input); if render>=0 { libc::close(render); }
        if sock<0 { media_src_close(source); return Err("media.noHelper"); }
        media_player_attach_process(source,sock,pid);
        Ok(media_player_id(source))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_invalid_paths_before_starting_a_source() {
        for path in ["", "bad\nname", "bad\0name"] { assert_eq!(play(path),Err("media.invalidArguments")); }
        assert_eq!(play(&"x".repeat(4096)),Err("media.invalidArguments"));
        assert_eq!(play("valid.mp4"),Err("media.noHelper"));
    }
}
