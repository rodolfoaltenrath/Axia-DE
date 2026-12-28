//! C ABI (server/src/ui/winmodel_ffi.h): one call, JSON in and JSON out. Stateless; any thread.
use super::call;
use serde_json::Value;
use std::ffi::{c_char, CStr, CString};

/// Arguments larger than this are refused (a window's args are the app's data: room to spare).
pub const MAX_ARGS: usize = 16 << 20;

fn into_c(s: String) -> *mut c_char {
    // serde_json escapes NUL; our own messages have none
    CString::new(s).map_or(std::ptr::null_mut(), CString::into_raw)
}

/// Runs `op` with `json` (a JSON array of `len` bytes). 0 and the result's JSON in `*out`, or -1 and
/// why in `*out`. Free `*out` with axia_winmodel_free.
#[no_mangle]
pub unsafe extern "C" fn axia_winmodel_call(op: *const c_char, json: *const c_char, len: usize, out: *mut *mut c_char) -> i32 {
    let Some(out) = out.as_mut() else { return -1 };
    let result = (|| {
        if op.is_null() || json.is_null() {
            return Err("winmodel: missing op or arguments".to_string());
        }
        if len > MAX_ARGS {
            return Err("winmodel: arguments too large".to_string());
        }
        let op = CStr::from_ptr(op).to_str().map_err(|_| "winmodel: op is not UTF-8".to_string())?;
        let bytes = std::slice::from_raw_parts(json.cast::<u8>(), len);
        let args: Value = serde_json::from_slice(bytes).map_err(|e| format!("winmodel {op}: {e}"))?;
        let args = args.as_array().ok_or_else(|| format!("winmodel {op}: arguments are not a list"))?;
        call(op, args).map(|v| v.to_string())
    })();
    match result {
        Ok(s) => {
            *out = into_c(s);
            if out.is_null() { -1 } else { 0 }
        }
        Err(e) => {
            *out = into_c(e);
            -1
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn axia_winmodel_free(s: *mut c_char) {
    if !s.is_null() {
        drop(CString::from_raw(s));
    }
}

/// The session's windows (session.rs): one per JS context, owned by its finalizer. UI thread only.
#[no_mangle]
pub extern "C" fn axia_windows_new() -> *mut super::session::Session {
    Box::into_raw(Box::default())
}
/// Whether the session has a frame owner ready to control window visibility.
#[no_mangle]
pub unsafe extern "C" fn axia_windows_frame_visibility(s:*const super::Session)->i32 {
    s.as_ref().is_some_and(|session|session.desktop_service().borrow().frames.is_some()) as i32
}
#[no_mangle]
pub unsafe extern "C" fn axia_windows_frame_grips(s:*const super::Session)->i32 {
    s.as_ref().is_some_and(|session|session.desktop_service().borrow().frames.as_ref().is_some_and(|frames|frames.owns_grips())) as i32
}
#[no_mangle]
pub unsafe extern "C" fn axia_windows_frame_overview_input(s:*const super::Session)->i32 {
    s.as_ref().is_some_and(|session|session.desktop_service().borrow().frames.is_some()) as i32
}
#[no_mangle]
pub unsafe extern "C" fn axia_windows_frame_geometry(s:*const super::Session)->i32 {
    s.as_ref().is_some_and(|session|session.desktop_service().borrow().has_frame_geometry()) as i32
}
/// A current move plan, or null when the compatibility adapter must prepare it.
#[no_mangle]
pub unsafe extern "C" fn axia_windows_frame_move_plan(s:*const super::Session,id:*const c_char,allow_snap:i32)->*mut c_char {
    let Some(session)=s.as_ref() else {return std::ptr::null_mut()};
    if id.is_null() {return std::ptr::null_mut();}
    let Ok(id)=CStr::from_ptr(id).to_str() else {return std::ptr::null_mut()};
    if id.len()>512 {return std::ptr::null_mut();}
    let plan=session.desktop_service().borrow_mut().prepare_move(id,allow_snap!=0);
    plan.map_or(std::ptr::null_mut(),|plan|into_c(plan.to_string()))
}
/// Atomically validate the live binding and start a session-owned move.
#[no_mangle]
pub unsafe extern "C" fn axia_windows_start_frame_move(s:*const super::Session,id:*const c_char,stamp:*const c_char,len:usize,allow_snap:i32)->*mut c_char {
    let Some(session)=s.as_ref() else {return std::ptr::null_mut()};
    if id.is_null() || stamp.is_null() || len>16384 {return std::ptr::null_mut();}
    let Ok(id)=CStr::from_ptr(id).to_str() else {return std::ptr::null_mut()};
    if id.len()>512 {return std::ptr::null_mut();}
    let Ok(stamp)=serde_json::from_slice::<Value>(std::slice::from_raw_parts(stamp.cast::<u8>(),len)) else {return std::ptr::null_mut()};
    let service=session.desktop_service();
    let plan={let mut service=service.borrow_mut();service.discard_move();service.checked_move(id,allow_snap!=0,&stamp)};
    let Some(plan)=plan else {return std::ptr::null_mut()};
    let result=serde_json::json!({"node":plan["node"],"frame":plan["frame"]});
    if !crate::runtime::window_grab::begin_session_move(session,id,plan) {return into_c("false".into());}
    into_c(result.to_string())
}
/// Start the move only if the prepared plan still describes the current session.
#[no_mangle]
pub unsafe extern "C" fn axia_windows_begin_frame_move(s:*const super::Session,id:*const c_char)->i32 {
    let Some(session)=s.as_ref() else {return 0};
    if id.is_null() {return 0;}
    let Ok(id)=CStr::from_ptr(id).to_str() else {return 0};
    if id.len()>512 {return 0;}
    let plan=session.desktop_service().borrow_mut().take_move(id);
    plan.is_some_and(|plan|crate::runtime::window_grab::begin_session_move(session,id,plan)) as i32
}
/// Start a resize from the current session facts and bindings, on the UI thread.
#[no_mangle]
pub unsafe extern "C" fn axia_windows_begin_frame_resize(s:*const super::Session,id:*const c_char,edges:i32)->i32 {
    let Some(session)=s.as_ref() else {return 0};
    if id.is_null() {return 0;}
    let Ok(id)=CStr::from_ptr(id).to_str() else {return 0};
    if id.len()>512 {return 0;}
    let plan=session.desktop_service().borrow_mut().take_resize(id);
    plan.is_some_and(|plan|crate::runtime::window_grab::begin_session_resize(session,id,plan,edges)) as i32
}
/// Consume the press plan, validate the mirror and start a session-owned resize.
#[no_mangle]
pub unsafe extern "C" fn axia_windows_start_frame_resize(s:*const super::Session,id:*const c_char,edges:i32,stamp:*const c_char,len:usize)->*mut c_char {
    let Some(session)=s.as_ref() else {return std::ptr::null_mut()};
    if id.is_null() || stamp.is_null() || len>1048576 {return std::ptr::null_mut();}
    let Ok(id)=CStr::from_ptr(id).to_str() else {return std::ptr::null_mut()};
    if id.len()>512 {return std::ptr::null_mut();}
    let Ok(stamp)=serde_json::from_slice::<Value>(std::slice::from_raw_parts(stamp.cast::<u8>(),len)) else {return std::ptr::null_mut()};
    let Some(plan)=session.desktop_service().borrow_mut().take_checked_resize(id,&stamp) else {return std::ptr::null_mut()};
    let links:Vec<_>=plan["opts"]["links"].as_array().into_iter().flatten()
        .map(|link|serde_json::json!({"id":link["id"],"node":link["node"]})).collect();
    let result=serde_json::json!({"node":plan["node"],"frame":plan["frame"],"links":links});
    if !crate::runtime::window_grab::begin_session_resize(session,id,plan,edges) {return into_c("false".into());}
    into_c(result.to_string())
}
/// Bind a paint node to a window in this context; no window data crosses the ABI.
#[no_mangle]
pub unsafe extern "C" fn axia_windows_bind_fx(s:*const super::Session,id:*const c_char,node:i32,plan:i32)->i32 {
    let Some(session)=s.as_ref()else{return 0;};
    if id.is_null() || node<0 {return 0;}
    let Ok(id)=CStr::from_ptr(id).to_str()else{return 0;};
    if id.len()>512 {return 0;}
    let shared=session.desktop_service();
    let mut shared=shared.borrow_mut();
    let result=shared.animation.bind(id,node,crate::native_view::now_ms());
    // bit 0: own frame; 1: transparent; 2: session paints; 3: native placeholder;
    // 4: visibility; 5: minimize animation; 6: resize zones; 7: Overview input;
    // 8: native geometry; 9: resizable.
    if plan & 4 != 0 || node == 0 {
        if let Some(frames)=shared.frames.as_mut() {
            frames.bind(id,node,crate::window_frame::Plan { own: plan & 1 != 0, transparent: plan & 2 != 0 },plan & 8 != 0,plan & 16 != 0,plan & 32 != 0,plan & 64 != 0,plan & 128 != 0,plan & 256 != 0,plan & 512 != 0);
        }
    } else if let Some(frames)=shared.frames.as_mut() {
        frames.bind(id,0,crate::window_frame::Plan::default(),false,false,false,false,false,false,false);
    }
    result as i32
}

#[no_mangle]
pub unsafe extern "C" fn axia_windows_free(s: *mut super::session::Session) {
    if !s.is_null() {
        drop(Box::from_raw(s));
    }
}

/// Like axia_winmodel_call, on the session's windows: `json` is [facts, arguments…].
#[no_mangle]
pub unsafe extern "C" fn axia_windows_call(
    s: *mut super::session::Session,
    op: *const c_char,
    json: *const c_char,
    len: usize,
    out: *mut *mut c_char,
) -> i32 {
    let Some(out) = out.as_mut() else { return -1 };
    let result = (|| {
        let s = s.as_mut().ok_or("windows: no state")?;
        if op.is_null() || json.is_null() || len > MAX_ARGS {
            return Err("windows: missing or too large arguments".to_string());
        }
        let op = CStr::from_ptr(op).to_str().map_err(|_| "windows: op is not UTF-8".to_string())?;
        let args: Value = serde_json::from_slice(std::slice::from_raw_parts(json.cast::<u8>(), len)).map_err(|e| format!("windows {op}: {e}"))?;
        let args = args.as_array().ok_or_else(|| format!("windows {op}: arguments are not a list"))?;
        if op == "dockPreviewWindows" {
            let key = args.get(1).and_then(Value::as_str).filter(|key|key.len() <= 1024).unwrap_or("");
            let catalog = s.catalog_store();
            let metadata = catalog.read();
            return Ok(serde_json::to_string(&crate::dock_preview::window_ids(&s.reader().read(), &metadata, key)).unwrap());
        }
        if op == "overview" {
            // what the Overview shows, from the session's own state: [facts, app or null]
            let app = args.get(1).and_then(Value::as_str);
            let metadata = s.catalog_store().read().clone();
            return Ok(s.desktop_service().borrow().overview(&metadata, app).to_string());
        }
        if op == "overviewOpen" || op == "overviewClose" {
            // the windows' change, and the Overview as it is now, so JS needs no second call
            let mut reply = s.call(op, args)?;
            let metadata = s.catalog_store().read().clone();
            let service = s.desktop_service();
            reply["overview"] = service.borrow_mut().overview_now(s,&metadata);
            return Ok(reply.to_string());
        }
        s.call(op, args).map(|v| v.to_string())
    })();
    let rc = if result.is_ok() { 0 } else { -1 };
    *out = into_c(result.unwrap_or_else(|e| e));
    if out.is_null() { -1 } else { rc }
}
