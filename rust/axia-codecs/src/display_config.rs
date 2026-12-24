//! Saved monitor configuration, preserving the existing strict JSON format and C ABI.
use crate::json::{self, Json};
use std::{
    ffi::{c_char, c_int, CStr, OsStr},
    fs::{self, OpenOptions},
    io::{Read, Write},
    os::unix::{ffi::OsStrExt, fs::OpenOptionsExt},
    path::{Path, PathBuf},
    ptr, slice,
    sync::atomic::{AtomicU64, Ordering},
};

const MAX_SAVED: usize = 16;
const ID_MAX: usize = 96;
const MAX_MONITORS: usize = 4;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Cfg {
    pub(crate) id: [c_char; ID_MAX],
    pub(crate) w: c_int,
    pub(crate) h: c_int,
    pub(crate) refresh: c_int,
    pub(crate) rot: c_int,
    pub(crate) scale: c_int,
    pub(crate) x: c_int,
    pub(crate) y: c_int,
    pub(crate) placed: c_int,
}
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Conf {
    pub(crate) c: [Cfg; MAX_SAVED],
    pub(crate) n: c_int,
    pub(crate) mirror: c_int,
    pub(crate) main_id: [c_char; ID_MAX],
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DisplaySync {
    pub(crate) dirty: c_int,
    pub(crate) retry: c_int,
    pub(crate) save_pending: c_int,
}

#[no_mangle]
pub(crate) unsafe extern "C" fn axia_display_sync_mark(s: *mut DisplaySync) {
    if let Some(s) = s.as_mut() {
        s.dirty = 1;
    }
}
#[no_mangle]
pub(crate) unsafe extern "C" fn axia_display_sync_dirty(s: *const DisplaySync) -> c_int {
    s.as_ref().map_or(0, |s| c_int::from(s.dirty != 0))
}
#[no_mangle]
pub(crate) unsafe extern "C" fn axia_display_sync_take(s: *mut DisplaySync) -> c_int {
    let Some(s) = s.as_mut() else {
        return 0;
    };
    if s.dirty == 0 {
        return 0;
    }
    s.dirty = 0;
    1
}
/// Record the result and roll back the live configuration on the first failure.
#[no_mangle]
unsafe extern "C" fn axia_display_sync_finish(
    s: *mut DisplaySync,
    ok: c_int,
    live: *mut Conf,
    undo: *const Conf,
) -> c_int {
    if s.is_null() || live.is_null() || undo.is_null() || std::ptr::eq(live, undo) {
        return -1;
    }
    let s = &mut *s;
    if ok == 0 && s.retry == 0 {
        *live = *undo;
        s.retry = 1;
        s.dirty = 1;
        1
    } else {
        s.retry = 0;
        0
    }
}
#[no_mangle]
unsafe extern "C" fn axia_display_sync_request_save(s: *mut DisplaySync) -> c_int {
    let Some(s) = s.as_mut() else {
        return 0;
    };
    if s.dirty == 0 {
        return 0;
    }
    s.save_pending = 1;
    1
}
#[no_mangle]
unsafe extern "C" fn axia_display_sync_take_save(s: *mut DisplaySync) -> c_int {
    let Some(s) = s.as_mut() else {
        return 0;
    };
    if s.save_pending == 0 || s.dirty != 0 {
        return 0;
    }
    s.save_pending = 0;
    1
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct MonitorSnapshot {
    pub(crate) id: [c_char; ID_MAX],
    pub(crate) w: c_int,
    pub(crate) h: c_int,
    pub(crate) refresh: c_int,
    pub(crate) rot: c_int,
    pub(crate) scale: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct PlacementSnapshot {
    pub(crate) id: [c_char; ID_MAX],
    pub(crate) x: c_int,
    pub(crate) y: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct OutputIdentity {
    pub(crate) id: [c_char; ID_MAX],
    pub(crate) available: c_int,
}

/// Select the configured main output first, followed by the other connected outputs.
#[no_mangle]
pub(crate) unsafe extern "C" fn axia_display_config_select_outputs(
    conf: *const Conf,
    outputs: *const OutputIdentity,
    n: c_int,
    indexes: *mut c_int,
) -> c_int {
    const MAX_OUTPUTS: c_int = 8;
    if conf.is_null()
        || indexes.is_null()
        || !(0..=MAX_OUTPUTS).contains(&n)
        || (n > 0 && outputs.is_null())
    {
        return -1;
    }
    let Some(main) = id_bytes(&(*conf).main_id) else {
        return -1;
    };
    let outputs = if n == 0 {
        &[]
    } else {
        slice::from_raw_parts(outputs, n as usize)
    };
    let mut available = Vec::new();
    for (i, output) in outputs.iter().enumerate() {
        if output.available == 0 {
            continue;
        }
        let Some(id) = id_bytes(&output.id) else {
            return -1;
        };
        available.push((i, id));
    }
    let Some(first) = available
        .iter()
        .position(|(_, id)| !main.is_empty() && *id == main)
        .or_else(|| (!available.is_empty()).then_some(0))
    else {
        return 0;
    };
    let mut selected = [0; MAX_MONITORS];
    selected[0] = available[first].0 as c_int;
    let mut count = 1;
    for (i, _) in available.iter().enumerate() {
        if i == first {
            continue;
        }
        if count == MAX_MONITORS {
            break;
        }
        selected[count] = available[i].0 as c_int;
        count += 1;
    }
    ptr::copy_nonoverlapping(selected.as_ptr(), indexes, count);
    count as c_int
}

fn copy_id(dest: &mut [c_char; ID_MAX], value: &[u8]) -> bool {
    if value.len() >= ID_MAX || value.contains(&0) {
        return false;
    }
    for (d, s) in dest.iter_mut().zip(value) {
        *d = *s as c_char;
    }
    dest[value.len()] = 0;
    true
}
fn id_bytes(id: &[c_char; ID_MAX]) -> Option<Vec<u8>> {
    let end = id.iter().position(|c| *c == 0)?;
    Some(id[..end].iter().map(|c| *c as u8).collect())
}
fn num(obj: &Json, name: &[u8]) -> i32 {
    match obj.get(name) {
        Some(Json::Num(n)) => *n as i32,
        _ => 0,
    }
}
fn boolean(obj: &Json, name: &[u8]) -> bool {
    matches!(obj.get(name), Some(Json::Bool(true)))
}

pub(crate) fn entry<'a>(
    conf: &'a mut Conf,
    name: &[u8],
    truncated: bool,
    create: bool,
) -> Option<&'a mut Cfg> {
    let count = usize::try_from(conf.n).ok().filter(|n| *n <= MAX_SAVED)?;
    if !truncated {
        if let Some(index) = conf.c[..count].iter().position(|item| {
            item.id.iter().position(|c| *c == 0).is_some_and(|end| {
                end == name.len() && item.id[..end].iter().zip(name).all(|(a, b)| *a as u8 == *b)
            })
        }) {
            return Some(&mut conf.c[index]);
        }
    }
    if !create {
        return None;
    }
    let index = if count < MAX_SAVED {
        conf.n += 1;
        count
    } else {
        conf.c.copy_within(1..MAX_SAVED, 0);
        MAX_SAVED - 1
    };
    let item = &mut conf.c[index];
    *item = unsafe { std::mem::zeroed() };
    copy_id(&mut item.id, name);
    Some(item)
}

/// Find or create a monitor entry. `id` may point into `conf`, including an entry that is
/// shifted or cleared when the bounded list is full.
#[no_mangle]
unsafe extern "C" fn axia_display_config_entry(
    conf: *mut Conf,
    id: *const c_char,
    create: c_int,
) -> *mut Cfg {
    if conf.is_null() || id.is_null() {
        return ptr::null_mut();
    }
    let input = CStr::from_ptr(id).to_bytes();
    let mut name = [0u8; ID_MAX - 1];
    let len = input.len().min(name.len());
    name[..len].copy_from_slice(&input[..len]);
    let truncated = input.len() > name.len();
    // The source may be inside the configuration; borrow it only after copying the name.
    entry(&mut *conf, &name[..len], truncated, create != 0).map_or(ptr::null_mut(), |item| item)
}

/// Stage a mode change and preserve the previous configuration for undo.
#[no_mangle]
pub(crate) unsafe extern "C" fn axia_display_config_set_mode(
    live: *mut Conf,
    undo: *mut Conf,
    id: *const c_char,
    w: c_int,
    h: c_int,
    refresh: c_int,
    rotation: c_int,
    scale: c_int,
) -> c_int {
    let scale = match scale {
        1 => 100,
        2 => 200,
        n => n,
    };
    if live.is_null()
        || undo.is_null()
        || live == undo
        || id.is_null()
        || !(0..=3).contains(&rotation)
        || !(100..=200).contains(&scale)
        || scale % 25 != 0
    {
        return -1;
    }
    // Copy the identifier first: callers may point it into either configuration.
    let input = CStr::from_ptr(id).to_bytes();
    let mut name = [0u8; ID_MAX - 1];
    let len = input.len().min(name.len());
    name[..len].copy_from_slice(&input[..len]);
    let old = *live;
    let mut next = old;
    let Some(item) = entry(&mut next, &name[..len], input.len() > len, true) else {
        return -1;
    };
    item.w = w;
    item.h = h;
    item.refresh = refresh;
    item.rot = rotation;
    item.scale = scale;
    *undo = old;
    *live = next;
    0
}

/// Stage a mirror change and preserve the previous configuration for undo.
#[no_mangle]
pub(crate) unsafe extern "C" fn axia_display_config_set_mirror(
    live: *mut Conf,
    undo: *mut Conf,
    on: c_int,
) -> c_int {
    if live.is_null()
        || undo.is_null()
        || live == undo
        || !(0..=MAX_SAVED as c_int).contains(&(*live).n)
    {
        return -1;
    }
    let old = *live;
    *undo = old;
    (*live).mirror = c_int::from(on != 0);
    0
}

/// Stage output positions relative to the main display, preserving undo atomically.
#[no_mangle]
pub(crate) unsafe extern "C" fn axia_display_config_set_positions(
    live: *mut Conf,
    undo: *mut Conf,
    outputs: *const PlacementSnapshot,
    n: c_int,
    main: c_int,
) -> c_int {
    if live.is_null()
        || undo.is_null()
        || live == undo
        || outputs.is_null()
        || !(1..=MAX_MONITORS as c_int).contains(&n)
        || !(0..n).contains(&main)
    {
        return -1;
    }
    let outputs = std::slice::from_raw_parts(outputs, n as usize).to_vec();
    let origin = &outputs[main as usize];
    let old = *live;
    let mut next = old;
    for output in &outputs {
        let Some(name) = id_bytes(&output.id) else {
            return -1;
        };
        let (Some(x), Some(y)) = (
            output.x.checked_sub(origin.x),
            output.y.checked_sub(origin.y),
        ) else {
            return -1;
        };
        let Some(item) = entry(&mut next, &name, false, true) else {
            return -1;
        };
        item.x = x;
        item.y = y;
        item.placed = 1;
    }
    *undo = old;
    *live = next;
    0
}

/// Stage a new main display and rebase existing positions, preserving undo.
#[no_mangle]
pub(crate) unsafe extern "C" fn axia_display_config_set_main(
    live: *mut Conf,
    undo: *mut Conf,
    id: *const c_char,
    outputs: *const PlacementSnapshot,
    n: c_int,
    old_main: c_int,
    new_main: c_int,
) -> c_int {
    if live.is_null()
        || undo.is_null()
        || live == undo
        || id.is_null()
        || !(0..=MAX_MONITORS as c_int).contains(&n)
        || (n > 0 && (outputs.is_null() || !(0..n).contains(&old_main)))
        || !(new_main == -1 || (0..n).contains(&new_main))
    {
        return -1;
    }
    let name = CStr::from_ptr(id).to_bytes();
    let name = name[..name.len().min(ID_MAX - 1)].to_vec();
    let outputs = if n == 0 {
        Vec::new()
    } else {
        std::slice::from_raw_parts(outputs, n as usize).to_vec()
    };
    let names = match outputs
        .iter()
        .map(|o| id_bytes(&o.id))
        .collect::<Option<Vec<_>>>()
    {
        Some(names) => names,
        None => return -1,
    };
    let old = *live;
    if !(0..=MAX_SAVED as c_int).contains(&old.n) {
        return -1;
    }
    let mut next = old;
    let (ox, oy) = if n == 0 {
        (0, 0)
    } else {
        (outputs[old_main as usize].x, outputs[old_main as usize].y)
    };
    for (output, name) in outputs.iter().zip(&names) {
        let (Some(x), Some(y)) = (output.x.checked_sub(ox), output.y.checked_sub(oy)) else {
            return -1;
        };
        let Some(item) = entry(&mut next, name, false, true) else {
            return -1;
        };
        item.x = x;
        item.y = y;
        item.placed = 1;
    }
    if new_main >= 0 {
        let target = &outputs[new_main as usize];
        let (Some(dx), Some(dy)) = (target.x.checked_sub(ox), target.y.checked_sub(oy)) else {
            return -1;
        };
        for name in &names {
            let Some(item) = entry(&mut next, name, false, true) else {
                return -1;
            };
            let (Some(x), Some(y)) = (item.x.checked_sub(dx), item.y.checked_sub(dy)) else {
                return -1;
            };
            item.x = x;
            item.y = y;
        }
    }
    if !copy_id(&mut next.main_id, &name) {
        return -1;
    }
    *undo = old;
    *live = next;
    0
}

fn keep_snapshot(
    saved: &mut Conf,
    live: &mut Conf,
    monitors: &[MonitorSnapshot],
    main: c_int,
) -> Result<(), ()> {
    let saved_count = usize::try_from(saved.n)
        .ok()
        .filter(|n| *n <= MAX_SAVED)
        .ok_or(())?;
    let live_count = usize::try_from(live.n)
        .ok()
        .filter(|n| *n <= MAX_SAVED)
        .ok_or(())?;
    if monitors.len() > MAX_MONITORS
        || (!monitors.is_empty() && (main < 0 || main as usize >= monitors.len()))
    {
        return Err(());
    }
    // Validate all names before updating either configuration.
    let names: Vec<Vec<u8>> = monitors
        .iter()
        .map(|m| id_bytes(&m.id))
        .collect::<Option<_>>()
        .ok_or(())?;
    if saved.c[..saved_count]
        .iter()
        .chain(&live.c[..live_count])
        .any(|c| id_bytes(&c.id).is_none())
        || id_bytes(&saved.main_id).is_none()
        || id_bytes(&live.main_id).is_none()
    {
        return Err(());
    }
    for (monitor, name) in monitors.iter().zip(&names) {
        let previous = entry(live, name, false, false).copied();
        let target = entry(saved, name, false, true).ok_or(())?;
        target.w = monitor.w;
        target.h = monitor.h;
        target.refresh = monitor.refresh;
        target.rot = monitor.rot;
        target.scale = if previous.is_some_and(|c| c.scale != 0) {
            monitor.scale
        } else {
            0
        };
        if let Some(old) = previous.filter(|c| c.placed != 0) {
            target.x = old.x;
            target.y = old.y;
            target.placed = 1;
        }
    }
    if !monitors.is_empty() {
        copy_id(&mut saved.main_id, &names[main as usize]);
    }
    saved.mirror = live.mirror;
    for source in &saved.c[..saved.n as usize] {
        let name = id_bytes(&source.id).ok_or(())?;
        *entry(live, &name, false, true).ok_or(())? = *source;
    }
    let main = id_bytes(&saved.main_id).ok_or(())?;
    copy_id(&mut live.main_id, &main);
    Ok(())
}

/// `saved` and `live` are distinct configurations; monitor records must be initialized.
#[no_mangle]
pub(crate) unsafe extern "C" fn axia_display_config_keep(
    saved: *mut Conf,
    live: *mut Conf,
    monitors: *const MonitorSnapshot,
    n: c_int,
    main: c_int,
) -> c_int {
    if saved.is_null()
        || live.is_null()
        || saved == live
        || !(0..=MAX_MONITORS as c_int).contains(&n)
        || (n > 0 && monitors.is_null())
    {
        return -1;
    }
    let snapshots = if n == 0 {
        Vec::new()
    } else {
        std::slice::from_raw_parts(monitors, n as usize).to_vec()
    };
    if keep_snapshot(&mut *saved, &mut *live, &snapshots, main).is_ok() {
        0
    } else {
        -1
    }
}

fn parse(text: &[u8]) -> Result<(Conf, c_int), ()> {
    let root = json::parse(text).map_err(|_| ())?;
    // All fields consist exclusively of integers and byte arrays.
    let mut conf: Conf = unsafe { std::mem::zeroed() };
    if let Some(Json::Str(main)) = root.get(b"main") {
        copy_id(&mut conf.main_id, main);
    }
    conf.mirror = c_int::from(boolean(&root, b"mirror"));
    let capture = c_int::from(boolean(&root, b"captureAll"));
    if let Some(Json::Obj(displays)) = root.get(b"displays") {
        for (id, value) in displays {
            if conf.n as usize == MAX_SAVED {
                break;
            }
            if !matches!(value, Json::Obj(_)) {
                continue;
            }
            let item = &mut conf.c[conf.n as usize];
            if !copy_id(&mut item.id, id) {
                continue;
            }
            conf.n += 1;
            item.w = num(value, b"w");
            item.h = num(value, b"h");
            item.refresh = num(value, b"refresh");
            item.rot = num(value, b"rotation") & 3;
            let scale = match num(value, b"scale") {
                1 => 100,
                2 => 200,
                n => n,
            };
            item.scale = if (100..=200).contains(&scale) && scale % 25 == 0 {
                scale
            } else {
                0
            };
            if matches!(value.get(b"x"), Some(Json::Num(_)))
                && matches!(value.get(b"y"), Some(Json::Num(_)))
            {
                item.x = num(value, b"x");
                item.y = num(value, b"y");
                item.placed = c_int::from(
                    (-65535..=65535).contains(&item.x) && (-65535..=65535).contains(&item.y),
                );
            }
            if !(0..=16384).contains(&item.w) || !(0..=16384).contains(&item.h) {
                item.w = 0;
                item.h = 0;
            }
        }
    }
    Ok((conf, capture))
}

fn encode(conf: &Conf, capture: c_int) -> Option<Vec<u8>> {
    let count = usize::try_from(conf.n).ok().filter(|n| *n <= MAX_SAVED)?;
    let mut out = b"{\n  \"main\": ".to_vec();
    json::quote(&id_bytes(&conf.main_id)?, &mut out);
    out.extend_from_slice(
        format!(
            ",\n  \"mirror\": {},\n  \"captureAll\": {},\n  \"displays\": {{",
            conf.mirror != 0,
            capture != 0
        )
        .as_bytes(),
    );
    for (i, s) in conf.c[..count].iter().enumerate() {
        out.extend_from_slice(if i == 0 { b"\n    " } else { b",\n    " });
        json::quote(&id_bytes(&s.id)?, &mut out);
        out.extend_from_slice(
            format!(
                ": {{ \"w\": {}, \"h\": {}, \"refresh\": {}, \"rotation\": {}, \"scale\": {}",
                s.w, s.h, s.refresh, s.rot, s.scale
            )
            .as_bytes(),
        );
        if s.placed != 0 {
            out.extend_from_slice(format!(", \"x\": {}, \"y\": {}", s.x, s.y).as_bytes());
        }
        out.extend_from_slice(b" }");
    }
    out.extend_from_slice(b"\n  }\n}\n");
    Some(out)
}

// An exclusive sibling prevents a stale or concurrent writer's temporary file being truncated.
struct TempFile(Option<PathBuf>);
impl Drop for TempFile {
    fn drop(&mut self) {
        if let Some(path) = self.0.take() {
            let _ = fs::remove_file(path);
        }
    }
}
static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

fn load_file(path: &Path) -> Result<Option<(Conf, c_int)>, ()> {
    let Ok(file) = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path)
    else {
        return Ok(None);
    };
    let mut bytes = Vec::new();
    if file.take(16383).read_to_end(&mut bytes).is_err() || bytes.is_empty() {
        return Ok(None);
    }
    parse(&bytes).map(Some)
}

fn store_file(path: &Path, conf: &Conf, capture: c_int) -> Result<(), ()> {
    let bytes = encode(conf, capture).ok_or(())?;
    for _ in 0..32 {
        let id = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let mut name = path.as_os_str().to_os_string();
        name.push(format!(".tmp.{}.{id}", std::process::id()));
        let temp = PathBuf::from(name);
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(&temp);
        let mut file = match file {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err(()),
        };
        let mut cleanup = TempFile(Some(temp.clone()));
        file.write_all(&bytes).map_err(|_| ())?;
        file.sync_all().map_err(|_| ())?;
        fs::rename(&temp, path).map_err(|_| ())?;
        cleanup.0 = None;
        return Ok(());
    }
    Err(())
}

/// 0: loaded, 1: absent/unreadable/empty, -1: invalid JSON or invalid arguments.
/// Outputs are unchanged unless a complete configuration was loaded.
#[no_mangle]
unsafe extern "C" fn axia_display_config_load(
    path: *const c_char,
    out: *mut Conf,
    capture: *mut c_int,
) -> c_int {
    if path.is_null() || out.is_null() || capture.is_null() {
        return -1;
    }
    let path = Path::new(OsStr::from_bytes(CStr::from_ptr(path).to_bytes()));
    match load_file(path) {
        Ok(Some((conf, flag))) => {
            ptr::write(out, conf);
            ptr::write(capture, flag);
            0
        }
        Ok(None) => 1,
        Err(()) => -1,
    }
}

/// Atomically replace the settings file; never follows a temporary-file symlink.
#[no_mangle]
pub(crate) unsafe extern "C" fn axia_display_config_store(
    path: *const c_char,
    conf: *const Conf,
    capture: c_int,
) -> c_int {
    if path.is_null() || conf.is_null() {
        return -1;
    }
    let path = Path::new(OsStr::from_bytes(CStr::from_ptr(path).to_bytes()));
    if path.as_os_str().is_empty() {
        return -1;
    }
    if store_file(path, &*conf, capture).is_ok() {
        0
    } else {
        -1
    }
}

/// Input and outputs must point to valid storage; outputs are changed only on success.
#[no_mangle]
unsafe extern "C" fn axia_display_config_parse(
    text: *const u8,
    len: usize,
    out: *mut Conf,
    capture: *mut c_int,
) -> c_int {
    if text.is_null() || out.is_null() || capture.is_null() || len > isize::MAX as usize {
        return -1;
    }
    let Ok((conf, flag)) = parse(std::slice::from_raw_parts(text, len)) else {
        return -1;
    };
    ptr::write(out, conf);
    ptr::write(capture, flag);
    0
}

/// Returns a C-owned allocation, freed with free(), or null on invalid input/allocation failure.
#[no_mangle]
unsafe extern "C" fn axia_display_config_json(conf: *const Conf, capture: c_int) -> *mut c_char {
    let Some(conf) = conf.as_ref() else {
        return ptr::null_mut();
    };
    let Some(bytes) = encode(conf, capture) else {
        return ptr::null_mut();
    };
    let Some(len) = bytes.len().checked_add(1) else {
        return ptr::null_mut();
    };
    let out = libc::malloc(len).cast::<u8>();
    if out.is_null() {
        return ptr::null_mut();
    }
    ptr::copy_nonoverlapping(bytes.as_ptr(), out, bytes.len());
    *out.add(bytes.len()) = 0;
    out.cast()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn monitor(id: &[u8], w: i32, h: i32, scale: i32) -> MonitorSnapshot {
        let mut result: MonitorSnapshot = unsafe { std::mem::zeroed() };
        assert!(copy_id(&mut result.id, id));
        result.w = w;
        result.h = h;
        result.scale = scale;
        result.refresh = 165000;
        result
    }

    #[test]
    fn sync_rolls_back_once_and_defers_save_until_applied() {
        let mut sync = DisplaySync::default();
        let mut live: Conf = unsafe { std::mem::zeroed() };
        let mut undo = live;
        live.mirror = 1;
        unsafe {
            assert_eq!(axia_display_sync_request_save(&mut sync), 0);
            axia_display_sync_mark(&mut sync);
            assert_eq!(axia_display_sync_request_save(&mut sync), 1);
            assert_eq!(axia_display_sync_take(&mut sync), 1);
            assert_eq!(axia_display_sync_take(&mut sync), 0);
            assert_eq!(axia_display_sync_finish(&mut sync, 0, &mut live, &undo), 1);
            assert_eq!((live.mirror, sync.retry, sync.dirty), (0, 1, 1));
            assert_eq!(axia_display_sync_take_save(&mut sync), 0);
            assert_eq!(axia_display_sync_take(&mut sync), 1);
            assert_eq!(axia_display_sync_finish(&mut sync, 1, &mut live, &undo), 0);
            assert_eq!(axia_display_sync_take_save(&mut sync), 1);
            assert_eq!(axia_display_sync_take_save(&mut sync), 0);
            undo.mirror = 1;
            assert_eq!(axia_display_sync_finish(&mut sync, 0, &mut live, &undo), 1);
            assert_eq!(axia_display_sync_take(&mut sync), 1);
            live.mirror = 2;
            assert_eq!(axia_display_sync_finish(&mut sync, 0, &mut live, &undo), 0);
            assert_eq!((live.mirror, sync.retry, sync.dirty), (2, 0, 0));
        }
    }

    #[test]
    fn sync_invalid_finish_does_not_change_state() {
        let mut sync = DisplaySync {
            dirty: 1,
            retry: 0,
            save_pending: 1,
        };
        let mut live: Conf = unsafe { std::mem::zeroed() };
        let before = sync;
        unsafe {
            assert_eq!(
                axia_display_sync_finish(&mut sync, 0, &mut live, ptr::null()),
                -1
            );
            let p = &mut live as *mut Conf;
            assert_eq!(axia_display_sync_finish(&mut sync, 0, p, p), -1);
        }
        assert_eq!(sync, before);
    }

    #[test]
    fn selection_uses_saved_main_then_connected_order_and_capacity() {
        let mut conf: Conf = unsafe { std::mem::zeroed() };
        let mut outputs: [OutputIdentity; 8] = unsafe { std::mem::zeroed() };
        for (i, output) in outputs.iter_mut().enumerate() {
            copy_id(&mut output.id, format!("screen-{i}").as_bytes());
            output.available = 1;
        }
        outputs[1].available = 0;
        copy_id(&mut conf.main_id, b"screen-5");
        let mut selected = [-1; 4];
        assert_eq!(
            unsafe {
                axia_display_config_select_outputs(
                    &conf,
                    outputs.as_ptr(),
                    8,
                    selected.as_mut_ptr(),
                )
            },
            4
        );
        assert_eq!(selected, [5, 0, 2, 3]);
        outputs[5].available = 0;
        assert_eq!(
            unsafe {
                axia_display_config_select_outputs(
                    &conf,
                    outputs.as_ptr(),
                    8,
                    selected.as_mut_ptr(),
                )
            },
            4
        );
        assert_eq!(selected, [0, 2, 3, 4]);
        for output in &mut outputs {
            output.available = 0;
        }
        assert_eq!(
            unsafe {
                axia_display_config_select_outputs(
                    &conf,
                    outputs.as_ptr(),
                    8,
                    selected.as_mut_ptr(),
                )
            },
            0
        );
        assert_eq!(selected, [0, 2, 3, 4]);
    }

    #[test]
    fn selection_rejects_invalid_data_without_publishing_indexes() {
        let mut conf: Conf = unsafe { std::mem::zeroed() };
        let mut outputs: [OutputIdentity; 2] = unsafe { std::mem::zeroed() };
        outputs[0].available = 1;
        outputs[1].available = 1;
        outputs[1].id.fill(65);
        let mut selected = [77; 4];
        assert_eq!(
            unsafe {
                axia_display_config_select_outputs(
                    &conf,
                    outputs.as_ptr(),
                    2,
                    selected.as_mut_ptr(),
                )
            },
            -1
        );
        assert_eq!(
            unsafe {
                axia_display_config_select_outputs(
                    &conf,
                    outputs.as_ptr(),
                    9,
                    selected.as_mut_ptr(),
                )
            },
            -1
        );
        conf.main_id.fill(65);
        assert_eq!(
            unsafe {
                axia_display_config_select_outputs(
                    &conf,
                    outputs.as_ptr(),
                    2,
                    selected.as_mut_ptr(),
                )
            },
            -1
        );
        assert_eq!(selected, [77; 4]);
    }

    #[test]
    fn main_change_rebases_positions_and_retains_undo() {
        let mut live: Conf = unsafe { std::mem::zeroed() };
        let mut undo = live;
        let mut outputs: [PlacementSnapshot; 2] = unsafe { std::mem::zeroed() };
        copy_id(&mut outputs[0].id, b"first");
        outputs[0].x = -200;
        outputs[0].y = 30;
        copy_id(&mut outputs[1].id, b"second");
        outputs[1].x = 800;
        outputs[1].y = 20;
        entry(&mut live, b"second", false, true).unwrap().w = 1200;
        let before = live;
        assert_eq!(
            unsafe {
                axia_display_config_set_main(
                    &mut live,
                    &mut undo,
                    c"second".as_ptr(),
                    outputs.as_ptr(),
                    2,
                    0,
                    1,
                )
            },
            0
        );
        assert_eq!(undo, before);
        assert_eq!(id_bytes(&live.main_id), Some(b"second".to_vec()));
        let first = entry(&mut live, b"first", false, false).unwrap();
        assert_eq!((first.x, first.y, first.placed), (-1000, 10, 1));
        let second = entry(&mut live, b"second", false, false).unwrap();
        assert_eq!((second.x, second.y, second.w), (0, 0, 1200));
        let old = live;
        assert_eq!(
            unsafe {
                axia_display_config_set_main(
                    &mut live,
                    &mut undo,
                    c"next".as_ptr(),
                    outputs.as_ptr(),
                    2,
                    0,
                    -1,
                )
            },
            0
        );
        assert_eq!(undo, old);
        assert_eq!(entry(&mut live, b"second", false, false).unwrap().x, 1000);
    }

    #[test]
    fn main_change_handles_empty_outputs_and_invalid_input_atomically() {
        let mut live: Conf = unsafe { std::mem::zeroed() };
        let mut undo = live;
        assert_eq!(
            unsafe {
                axia_display_config_set_main(
                    &mut live,
                    &mut undo,
                    c"new".as_ptr(),
                    ptr::null(),
                    0,
                    0,
                    -1,
                )
            },
            0
        );
        assert_eq!(id_bytes(&live.main_id), Some(b"new".to_vec()));
        let before = (live, undo);
        let mut outputs: [PlacementSnapshot; 2] = unsafe { std::mem::zeroed() };
        outputs[0].x = i32::MIN;
        outputs[1].x = i32::MAX;
        assert_eq!(
            unsafe {
                axia_display_config_set_main(
                    &mut live,
                    &mut undo,
                    c"new".as_ptr(),
                    outputs.as_ptr(),
                    2,
                    0,
                    1,
                )
            },
            -1
        );
        assert_eq!(
            unsafe {
                axia_display_config_set_main(
                    &mut live,
                    &mut undo,
                    c"new".as_ptr(),
                    outputs.as_ptr(),
                    2,
                    2,
                    1,
                )
            },
            -1
        );
        outputs[1].id.fill(65);
        assert_eq!(
            unsafe {
                axia_display_config_set_main(
                    &mut live,
                    &mut undo,
                    c"new".as_ptr(),
                    outputs.as_ptr(),
                    2,
                    0,
                    1,
                )
            },
            -1
        );
        assert_eq!((live, undo), before);
    }

    #[test]
    fn positions_are_relative_to_main_and_undo_is_preserved() {
        let mut live: Conf = unsafe { std::mem::zeroed() };
        let mut undo = live;
        entry(&mut live, b"b", false, true).unwrap().w = 123;
        let before = live;
        let mut outputs: [PlacementSnapshot; 3] = unsafe { std::mem::zeroed() };
        for (output, (id, x, y)) in outputs.iter_mut().zip([
            (b"a".as_slice(), -100, 20),
            (b"b".as_slice(), 50, 40),
            (b"c".as_slice(), 300, -60),
        ]) {
            copy_id(&mut output.id, id);
            output.x = x;
            output.y = y;
        }
        assert_eq!(
            unsafe {
                axia_display_config_set_positions(&mut live, &mut undo, outputs.as_ptr(), 3, 1)
            },
            0
        );
        assert_eq!(undo, before);
        let a = entry(&mut live, b"a", false, false).unwrap();
        assert_eq!((a.x, a.y, a.placed), (-150, -20, 1));
        let b = entry(&mut live, b"b", false, false).unwrap();
        assert_eq!((b.x, b.y, b.w), (0, 0, 123));
        let c = entry(&mut live, b"c", false, false).unwrap();
        assert_eq!((c.x, c.y), (250, -100));
    }

    #[test]
    fn positions_reject_invalid_input_atomically() {
        let mut live: Conf = unsafe { std::mem::zeroed() };
        let mut undo = live;
        undo.mirror = 9;
        let old = (live, undo);
        let mut outputs: [PlacementSnapshot; 2] = unsafe { std::mem::zeroed() };
        copy_id(&mut outputs[0].id, b"a");
        outputs[1].id.fill(65);
        assert_eq!(
            unsafe {
                axia_display_config_set_positions(&mut live, &mut undo, outputs.as_ptr(), 2, 0)
            },
            -1
        );
        assert_eq!((live, undo), old);
        outputs[1].id.fill(0);
        outputs[0].x = i32::MIN;
        outputs[1].x = 1;
        assert_eq!(
            unsafe {
                axia_display_config_set_positions(&mut live, &mut undo, outputs.as_ptr(), 2, 1)
            },
            -1
        );
        assert_eq!(
            unsafe {
                axia_display_config_set_positions(&mut live, &mut undo, outputs.as_ptr(), 2, 2)
            },
            -1
        );
        assert_eq!(
            unsafe { axia_display_config_set_positions(&mut live, &mut undo, ptr::null(), 0, 0) },
            -1
        );
        assert_eq!((live, undo), old);
    }

    #[test]
    fn mode_and_mirror_preserve_undo_and_existing_placement() {
        let mut live: Conf = unsafe { std::mem::zeroed() };
        let mut undo = live;
        let item = entry(&mut live, b"screen", false, true).unwrap();
        item.x = -42;
        item.placed = 1;
        let before = live;
        assert_eq!(
            unsafe {
                axia_display_config_set_mode(
                    &mut live,
                    &mut undo,
                    c"screen".as_ptr(),
                    1920,
                    1080,
                    165000,
                    1,
                    2,
                )
            },
            0
        );
        assert_eq!(undo, before);
        assert_eq!(
            (
                live.c[0].w,
                live.c[0].h,
                live.c[0].refresh,
                live.c[0].rot,
                live.c[0].scale,
                live.c[0].x,
                live.c[0].placed
            ),
            (1920, 1080, 165000, 1, 200, -42, 1)
        );
        let before = live;
        assert_eq!(
            unsafe { axia_display_config_set_mirror(&mut live, &mut undo, -7) },
            0
        );
        assert_eq!(undo, before);
        assert_eq!(live.mirror, 1);
        let before = live;
        assert_eq!(
            unsafe { axia_display_config_set_mirror(&mut live, &mut undo, 0) },
            0
        );
        assert_eq!(undo, before);
        assert_eq!(live.mirror, 0);
    }

    #[test]
    fn mode_rejects_invalid_changes_without_mutation() {
        let mut live: Conf = unsafe { std::mem::zeroed() };
        let mut undo = live;
        undo.mirror = 23;
        let old_live = live;
        let old_undo = undo;
        for (rotation, scale) in [(-1, 100), (4, 100), (0, 0), (0, 126), (0, 225)] {
            assert_eq!(
                unsafe {
                    axia_display_config_set_mode(
                        &mut live,
                        &mut undo,
                        c"a".as_ptr(),
                        1,
                        1,
                        1,
                        rotation,
                        scale,
                    )
                },
                -1
            );
            assert_eq!((live, undo), (old_live, old_undo));
        }
        assert_eq!(
            unsafe {
                axia_display_config_set_mode(&mut live, &mut undo, ptr::null(), 1, 1, 1, 0, 100)
            },
            -1
        );
        assert_eq!(
            unsafe { axia_display_config_set_mirror(&mut live, &mut live, 1) },
            -1
        );
        live.n = 17;
        let invalid = live;
        assert_eq!(
            unsafe {
                axia_display_config_set_mode(&mut live, &mut undo, c"a".as_ptr(), 1, 1, 1, 0, 100)
            },
            -1
        );
        assert_eq!(
            unsafe { axia_display_config_set_mirror(&mut live, &mut undo, 1) },
            -1
        );
        assert_eq!((live, undo), (invalid, old_undo));
    }

    #[test]
    fn mode_accepts_identifier_inside_full_configuration() {
        let mut live: Conf = unsafe { std::mem::zeroed() };
        let mut undo = live;
        for i in 0..MAX_SAVED {
            let name = format!("screen-{i}");
            entry(&mut live, name.as_bytes(), false, true).unwrap();
        }
        let before = live;
        let inside = unsafe { live.c[0].id.as_ptr().add(7) };
        assert_eq!(
            unsafe {
                axia_display_config_set_mode(&mut live, &mut undo, inside, 800, 600, 60000, 0, 1)
            },
            0
        );
        assert_eq!(undo, before);
        assert_eq!(live.n, 16);
        assert_eq!(id_bytes(&live.c[15].id), Some(b"0".to_vec()));
        assert_eq!((live.c[15].w, live.c[15].scale), (800, 100));
        assert_eq!(id_bytes(&live.c[0].id), Some(b"screen-1".to_vec()));
    }

    #[test]
    fn keep_snapshot_retains_automatic_scale_and_user_placement() {
        let mut saved: Conf = unsafe { std::mem::zeroed() };
        let mut live: Conf = unsafe { std::mem::zeroed() };
        live.mirror = 1;
        let a = entry(&mut live, b"a", false, true).unwrap();
        a.scale = 125;
        a.x = -100;
        a.y = 7;
        a.placed = 1;
        let b = entry(&mut saved, b"b", false, true).unwrap();
        b.x = 11;
        b.y = 22;
        b.placed = 1;
        let monitors = [
            monitor(b"a", 1920, 1080, 125),
            monitor(b"b", 2560, 1440, 150),
        ];
        assert_eq!(
            unsafe { axia_display_config_keep(&mut saved, &mut live, monitors.as_ptr(), 2, 1) },
            0
        );
        let a = entry(&mut saved, b"a", false, false).unwrap();
        assert_eq!(
            (a.w, a.h, a.refresh, a.scale, a.x, a.y, a.placed),
            (1920, 1080, 165000, 125, -100, 7, 1)
        );
        let b = entry(&mut saved, b"b", false, false).unwrap();
        assert_eq!(
            (b.w, b.h, b.scale, b.x, b.y, b.placed),
            (2560, 1440, 0, 11, 22, 1)
        );
        assert_eq!(
            (
                saved.mirror,
                id_bytes(&saved.main_id),
                id_bytes(&live.main_id)
            ),
            (1, Some(b"b".to_vec()), Some(b"b".to_vec()))
        );
        assert_eq!(entry(&mut live, b"a", false, false).unwrap().scale, 125);
        assert_eq!(entry(&mut live, b"b", false, false).unwrap().placed, 1);
    }

    #[test]
    fn keep_snapshot_bounds_capacity_and_rejects_invalid_input_without_mutation() {
        let mut saved: Conf = unsafe { std::mem::zeroed() };
        let mut live: Conf = unsafe { std::mem::zeroed() };
        for i in 0..MAX_SAVED {
            let name = format!("d{i:02}");
            entry(&mut saved, name.as_bytes(), false, true).unwrap().w = i as i32;
            entry(&mut live, name.as_bytes(), false, true).unwrap().w = i as i32;
        }
        let monitors = [monitor(b"new", 800, 600, 100)];
        assert_eq!(
            unsafe { axia_display_config_keep(&mut saved, &mut live, monitors.as_ptr(), 1, 0) },
            0
        );
        assert_eq!((saved.n, live.n), (16, 16));
        assert!(entry(&mut saved, b"d00", false, false).is_none());
        assert!(entry(&mut live, b"d00", false, false).is_none());
        assert_eq!(entry(&mut live, b"new", false, false).unwrap().w, 800);
        let before_saved = saved;
        let before_live = live;
        assert_eq!(
            unsafe { axia_display_config_keep(&mut saved, &mut live, monitors.as_ptr(), 1, 3) },
            -1
        );
        assert_eq!((saved, live), (before_saved, before_live));
        let mut invalid = monitors;
        invalid[0].id.fill(b'x' as c_char);
        assert_eq!(
            unsafe { axia_display_config_keep(&mut saved, &mut live, invalid.as_ptr(), 1, 0) },
            -1
        );
        assert_eq!((saved, live), (before_saved, before_live));
        assert_eq!(
            unsafe { axia_display_config_keep(&mut saved, &mut live, ptr::null(), 0, 0) },
            0
        );
        assert_eq!(id_bytes(&saved.main_id), Some(b"new".to_vec()));
    }

    #[test]
    fn entries_deduplicate_preserve_data_evict_oldest_and_accept_internal_names() {
        let mut conf: Conf = unsafe { std::mem::zeroed() };
        unsafe {
            let first = axia_display_config_entry(&mut conf, c"device00".as_ptr(), 1);
            assert!(!first.is_null());
            (*first).w = 1920;
            assert_eq!(
                axia_display_config_entry(&mut conf, c"device00".as_ptr(), 0),
                first
            );
            assert_eq!((*first).w, 1920);
            assert!(axia_display_config_entry(&mut conf, c"missing".as_ptr(), 0).is_null());
            for n in 1..MAX_SAVED {
                let id = std::ffi::CString::new(format!("device{n:02}")).unwrap();
                assert!(!axia_display_config_entry(&mut conf, id.as_ptr(), 1).is_null());
            }
            assert_eq!(conf.n, 16);
            let internal_suffix = conf.c[0].id.as_ptr().add(1);
            let added = axia_display_config_entry(&mut conf, internal_suffix, 1);
            assert_eq!(id_bytes(&(*added).id), Some(b"evice00".to_vec()));
            assert_eq!(id_bytes(&conf.c[0].id), Some(b"device01".to_vec()));
            assert_eq!(conf.n, 16);
            assert!(axia_display_config_entry(&mut conf, c"device00".as_ptr(), 0).is_null());
            conf.n = 17;
            assert!(axia_display_config_entry(&mut conf, c"new".as_ptr(), 1).is_null());
            let mut empty: Conf = std::mem::zeroed();
            let long = std::ffi::CString::new(vec![b'x'; ID_MAX + 5]).unwrap();
            let truncated = axia_display_config_entry(&mut empty, long.as_ptr(), 1);
            assert_eq!(id_bytes(&(*truncated).id).unwrap().len(), ID_MAX - 1);
            assert!(axia_display_config_entry(&mut empty, long.as_ptr(), 0).is_null());
            assert!(axia_display_config_entry(ptr::null_mut(), long.as_ptr(), 1).is_null());
        }
    }
    #[test]
    fn reads_legacy_scales_positions_and_validates_ranges() {
        let (c, capture) = parse(br#"{"main":"a","mirror":true,"captureAll":true,"displays":{"a":{"w":1920,"h":1080,"rotation":-1,"scale":2,"x":-65535,"y":65535},"b":{"w":-1,"h":700,"scale":130,"x":65536,"y":0},"c":{"scale":1,"x":1},"skip":3}}"#).unwrap();
        assert_eq!((c.n, c.mirror, capture), (3, 1, 1));
        assert_eq!(
            (c.c[0].w, c.c[0].h, c.c[0].rot, c.c[0].scale, c.c[0].placed),
            (1920, 1080, 3, 200, 1)
        );
        assert_eq!(
            (c.c[1].w, c.c[1].h, c.c[1].scale, c.c[1].placed),
            (0, 0, 0, 0)
        );
        assert_eq!((c.c[2].scale, c.c[2].placed), (100, 0));
    }
    #[test]
    fn serializes_escaped_names_and_round_trips_optional_positions() {
        let text = br#"{"main":"a\"b","mirror":true,"captureAll":false,"displays":{"a\"b":{"w":800,"h":600,"scale":125,"x":-2,"y":3},"a\\b":{"scale":150}}}"#;
        let (first, capture) = parse(text).unwrap();
        let encoded = encode(&first, capture).unwrap();
        assert!(encoded.windows(4).any(|w| w == b"a\\\"b"));
        let (second, flag) = parse(&encoded).unwrap();
        assert_eq!(
            (
                second.n,
                flag,
                second.c[0].x,
                second.c[0].y,
                second.c[0].placed,
                second.c[1].placed
            ),
            (2, 0, -2, 3, 1, 0)
        );
        assert_eq!(id_bytes(&second.main_id), Some(b"a\"b".to_vec()));
    }
    #[test]
    fn refuses_invalid_json_and_bounds_display_count_and_ids() {
        for s in [
            &b"{"[..],
            &b"{\"mirror\":true,\"mirror\":false}"[..],
            &b"{\"main\":\"\\u0000\"}"[..],
        ] {
            assert!(parse(s).is_err());
        }
        let mut text = b"{\"displays\":{".to_vec();
        for i in 0..20 {
            text.extend_from_slice(
                format!("{}\"d{i}\":{{}}", if i == 0 { "" } else { "," }).as_bytes(),
            );
        }
        text.extend_from_slice(b"}}");
        assert_eq!(parse(&text).unwrap().0.n, 16);
        let long = "x".repeat(ID_MAX);
        let short = "x".repeat(ID_MAX - 1);
        let text =
            format!("{{\"main\":\"{long}\",\"displays\":{{\"{long}\":{{}},\"{short}\":{{}}}}}}");
        let (bounded, _) = parse(text.as_bytes()).unwrap();
        assert_eq!(
            (bounded.n, id_bytes(&bounded.main_id)),
            (1, Some(Vec::new()))
        );
        assert_eq!(id_bytes(&bounded.c[0].id).unwrap().len(), ID_MAX - 1);
        let mut conf: Conf = unsafe { std::mem::zeroed() };
        conf.n = 17;
        assert!(encode(&conf, 0).is_none());
        conf.n = 0;
        conf.main_id.fill(b'x' as c_char);
        assert!(encode(&conf, 0).is_none());
    }
    #[test]
    fn ffi_failure_does_not_overwrite_outputs() {
        let mut conf: Conf = unsafe { std::mem::zeroed() };
        conf.n = 7;
        let mut capture = 9;
        assert_eq!(
            unsafe { axia_display_config_parse(b"{".as_ptr(), 1, &mut conf, &mut capture) },
            -1
        );
        assert_eq!((conf.n, capture), (7, 9));
        assert!(unsafe { axia_display_config_json(ptr::null(), 0) }.is_null());
    }

    #[test]
    fn file_io_is_atomic_private_and_does_not_follow_symlinks() {
        let dir = Scratch(std::env::temp_dir().join(format!(
            "axia-display-config-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        )));
        fs::create_dir(&dir.0).unwrap();
        let path = dir.0.join("displays.json");
        let target = dir.0.join("untouched");
        fs::write(&target, b"untouched").unwrap();
        let seq = NEXT_TEMP.load(Ordering::Relaxed);
        let stale = dir
            .0
            .join(format!("displays.json.tmp.{}.{seq}", std::process::id()));
        symlink(&target, &stale).unwrap();
        let (conf, capture) =
            parse(br#"{"main":"test","captureAll":true,"displays":{"test":{"scale":125}}}"#)
                .unwrap();
        store_file(&path, &conf, capture).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"untouched");
        assert!(fs::symlink_metadata(&stale)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
        let (loaded, flag) = load_file(&path).unwrap().unwrap();
        assert_eq!((loaded.n, loaded.c[0].scale, flag), (1, 125, 1));
        let previous = fs::read(&path).unwrap();
        let mut invalid = conf;
        invalid.n = 17;
        assert!(store_file(&path, &invalid, capture).is_err());
        assert_eq!(fs::read(&path).unwrap(), previous);

        let link = dir.0.join("link");
        symlink(&path, &link).unwrap();
        assert!(load_file(&link).unwrap().is_none());
        fs::write(&path, b"{").unwrap();
        let path_c = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
        let mut unchanged = conf;
        let mut unchanged_flag = 7;
        assert_eq!(
            unsafe {
                axia_display_config_load(path_c.as_ptr(), &mut unchanged, &mut unchanged_flag)
            },
            -1
        );
        assert_eq!((unchanged.n, unchanged_flag), (1, 7));

        let destination_dir = dir.0.join("directory");
        fs::create_dir(&destination_dir).unwrap();
        assert!(store_file(&destination_dir, &conf, capture).is_err());
        assert!(destination_dir.is_dir());
        assert!(!fs::read_dir(&dir.0).unwrap().any(|e| e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("directory.tmp.")));
    }
}
