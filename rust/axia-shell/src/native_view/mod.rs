//! Native views: compiled apps whose widget trees Rust mounts straight into the
//! runtime scene, with their own input, widgets, captions and refresh timer.
//! React is not involved: the shell only gives each view a mount node inside the
//! window manager's frame, its facts (settings, theme, services) and runs the
//! effects that belong to the shell (open an app, save settings, firewall calls,
//! clipboard). The compositor delivers pointer events here before JS sees them
//! (see `server/src/ui/js_nativeview.c`).
mod host;
#[path = "../session_runtime.rs"]
pub(crate) mod services;
#[cfg(test)]
pub(crate) use axia_native::retained;
pub use axia_native::icons;
pub use axia_native::i18n;
mod launcher;
mod menu;
pub(crate) use menu::measure as measure_text;
mod menubar;
mod desktop_hud;
mod display_identify;
mod modal_files;
mod files_effects;
mod files_disks;
mod files_documents;
mod files_thumbnails;
mod files_playback;
mod files_network;
mod display_confirm_view;
mod control_center;
mod control_center_live;
mod network_panel;
mod emoji_panel;
mod osk_panel;
mod print_options;
mod print_dialog;
mod print_document;
mod print_preview;
mod print_save;
mod dock_preview;
mod overview;
mod overview_backdrop;
pub(crate) mod overview_placeholder;
mod panel_nodes;
mod tray_panel;
mod notifications;
mod clock;
mod window_menu;
mod window_context;
#[cfg(test)]
mod window_menu_tests;
mod shell_icons;
mod titlebar;
mod switcher;
pub(crate) mod shell_scene;
mod shell_power;
mod shell_input;
#[cfg(test)]
mod switcher_tests;
#[cfg(test)]
mod titlebar_tests;
mod tree;
pub mod style;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod icon_tests;
pub use host::Host;
pub(crate) use host::now_ms;
use serde_json::Value;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    ffi::{c_char, CStr, CString},
};
/// Separate namespace from the shell adapter's tokens. Tokens are never reused:
/// a delayed URI result cannot be redirected to a recycled scene-node ID.
pub(crate) const DROP_TOKEN_FLAG:u32=0x4000_0000;
thread_local! { static NEXT_DROP:Cell<u32>=const { Cell::new(0) }; }
fn next_drop_token()->u32 {
    NEXT_DROP.with(|next| {
        // The all-ones value is reserved for an explicit drop barrier.
        let Some(id)=next.get().checked_add(1).filter(|id| *id<DROP_TOKEN_FLAG-1) else { return 0; };
        next.set(id); DROP_TOKEN_FLAG|id
    })
}
pub(crate) fn deliver_file_drop(token:u32, paths:&Value, internal_move:bool)->bool {
    for handle in handles() {
        if with_host(handle,|host| host.file_drop(token,paths,internal_move))==Some(true) { return true; }
    }
    false
}
pub(crate) fn file_drop_destination(token:u32) -> Option<Value> {
    for handle in handles() {
        if let Some(Some(action)) = with_host(handle, |host| host.file_drop_destination(token)) {
            return Some(action);
        }
    }
    None
}
pub(crate) fn file_drag_hover(token:u32, copy:bool) {
    thread_local! { static LAST:Cell<(u32,bool)> = const { Cell::new((0,false)) }; }
    LAST.with(|last| {
        let value = (token, token != 0 && copy);
        if last.replace(value) == value { return; }
        for handle in handles() { with_host(handle, |host| host.file_drag_hover(value.0, value.1)); }
    });
}
pub use axia_native::NativeApp;
pub(super) fn install_services() {
    axia_native::services::install(axia_native::services::Services {
        release_media, release_image,
        network: crate::network::request, winmodel: crate::winmodel::call,
        text_rtl: crate::runtime::native::text_rtl,
        app, manifests: crate::native_apps::manifests, measure_text,
        desktop_facts: crate::applications::desktop_facts,
        desktop_generation: crate::applications::desktop_generation,
        disk_health: axia_app_monitor::publish_disk_health,
    });
}
#[cfg(not(test))]
fn release_media(id: i32) {
    extern "C" {
        fn media_src_get(id: i32) -> *mut std::ffi::c_void;
        fn media_src_close(source: *mut std::ffi::c_void);
    }
    unsafe {
        let source = media_src_get(id);
        if !source.is_null() { media_src_close(source); }
    }
}
#[cfg(not(test))]
fn release_image(id: i32) {
    extern "C" { fn doc_image_release(id: i32); }
    unsafe { doc_image_release(id); }
}
#[cfg(test)]
thread_local! { static RELEASED_PREVIEWS: RefCell<Vec<(bool, i32)>> = const { RefCell::new(Vec::new()) }; }
#[cfg(test)]
fn release_media(id: i32) { RELEASED_PREVIEWS.with(|r| r.borrow_mut().push((true, id))); }
#[cfg(test)]
fn release_image(id: i32) { RELEASED_PREVIEWS.with(|r| r.borrow_mut().push((false, id))); }
pub(crate) fn app(id: &str) -> Option<Box<dyn NativeApp>> {
    install_services();
    match id {
        "screenshots" => Some(Box::new(axia_app_screenshots::auxiliary::App::default())),
        crate::native_apps::settings::ID=>Some(Box::new(crate::settings_app::App::default())),
        crate::native_apps::sysprobe::ID => Some(Box::new(crate::sysprobe_app::App::default())),
        crate::native_apps::reminders::ID => Some(Box::new(crate::reminders_app::App::default())),
        crate::native_apps::contacts::ID => Some(Box::new(crate::contacts_app::App::default())),
        crate::native_apps::disks::ID => Some(Box::new(crate::disks_app::App::default())),
        crate::native_apps::calendar::ID => Some(Box::new(crate::calendar_app::App::default())),
        crate::native_apps::forcequit::ID => Some(Box::new(crate::forcequit::App::default())),
        crate::native_apps::files::ID => Some(Box::new(crate::files::FilesView::default())),
        crate::native_apps::appabout::ID => Some(Box::new(crate::appabout::App::default())),
        crate::native_apps::help::ID => Some(Box::new(crate::help::App::default())),
        crate::native_apps::clock::ID => Some(Box::new(crate::clock_app::App::default())),
        crate::native_apps::characters::ID => Some(Box::new(crate::characters::App::default())),
        crate::native_apps::about::ID => Some(Box::new(crate::about::App::default())),
        crate::native_apps::monitor::ID => Some(Box::new(crate::monitor::App::default())),
        crate::native_apps::calculator::ID => Some(Box::new(crate::calculator::App::default())),
        crate::native_apps::sysinfo::ID => Some(Box::new(crate::sysinfo_model::App::default())),
        crate::native_apps::store::ID => Some(Box::new(crate::store::App::default())),
        crate::native_apps::logs::ID => Some(Box::new(crate::logs_app::App::default())),
        crate::native_apps::fonts::ID => Some(Box::new(crate::fonts_app::App::default())),
        crate::native_apps::scanner::ID => Some(Box::new(crate::scanner_app::App::default())),
        crate::native_apps::recorder::ID => Some(Box::new(crate::recorder_app::App::default())),
        crate::native_apps::backup::ID => Some(Box::new(crate::backup_app::App::default())),
        crate::native_apps::camera::ID => Some(Box::new(crate::camera_app::App::default())),
        crate::native_apps::photos::ID => Some(Box::new(crate::photos_app::App::default())),
        crate::native_apps::notes::ID => Some(Box::new(crate::notes_app::App::default())),
        // runs in its own isolated process (js_nativeview_register_isolated); the shell only draws its icon
        crate::passwords_app::ID => Some(Box::new(crate::passwords_app::App::default())),
        crate::native_apps::pdf::ID => Some(Box::new(crate::pdf_app::App::default())),
        crate::native_apps::terminal::ID => Some(Box::new(crate::terminal_model::App::default())),
        crate::native_apps::player::ID => Some(Box::new(crate::player_app::App::default())),
        crate::native_apps::editor::ID => Some(Box::new(crate::editor_app::App::default())),
        crate::native_apps::mail::ID => Some(Box::new(crate::mail_app::App::default())),
        "shell:tree" => Some(Box::new(tree::Tree::default())),
        "shell:dock-preview" => Some(Box::new(dock_preview::DockPreview::default())),
        "shell:osk" => Some(Box::new(osk_panel::Panel::default())),
        "shell:print-options" => Some(Box::new(print_options::Options::default())),
        "shell:print-preview" => Some(Box::new(print_preview::Preview::default())),
        "shell:print-dialog" => Some(Box::new(print_dialog::Dialog::default())),
        "shell:overview" => Some(Box::new(overview::Overview::default())),
        "shell:launcher" => Some(Box::new(launcher::LauncherView::default())),
        "shell:titlebar" => Some(Box::new(titlebar::TitleBar::default())),
        "shell:menubar" => Some(Box::new(menubar::MenuBar::default())),
        "shell:dock-launcher" => Some(Box::new(shell_icons::Icon::Launcher)),
        "shell:dock-trash" => Some(Box::new(shell_icons::Icon::Trash)),
        _ => None,
    }
}
/// The icon tree a native-view app draws for itself (another app can show it).
#[cfg(test)]
pub fn icon_tree(id: &str, size: f64) -> Option<Value> {
    let mut app = app(id)?;
    let tree = app.request(&serde_json::json!({"cmd":"icon","size":size}));
    (!tree.is_null()).then_some(tree)
}
#[derive(Default)]
struct Registry {
    assets: String,
    home: Option<String>,
    next: u32,
    hosts: BTreeMap<u32, Host>,
    owned: BTreeMap<u32, crate::winmodel::WeakSession>,
}
thread_local! { static VIEWS: RefCell<Registry> = RefCell::new(Registry::default()); }
static MODIFIERS: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
/// The modifiers held (shift 1, ctrl 2, alt 4, altgr 8, meta 16), set by the compositor after each key.
#[no_mangle]
pub extern "C" fn axia_view_set_modifiers(flags: i32) {
    MODIFIERS.store(flags & 31, std::sync::atomic::Ordering::Relaxed);
}
pub(crate) fn modifiers() -> i32 {
    MODIFIERS.load(std::sync::atomic::Ordering::Relaxed)
}
#[no_mangle]
pub extern "C" fn axia_view_get_modifiers() -> i32 { modifiers() }
/// Bit 0: the native session consumed the physical key. Bit 1: its modifier
/// state must still be delivered to a client that currently has keyboard focus.
#[no_mangle]
pub unsafe extern "C" fn axia_session_key(code: i32, value: i32, key: *const c_char, flags: i32) -> i32 {
    if !(1..256).contains(&code) || !(0..=2).contains(&value) { return 0; }
    services::key(code,value,text(key),flags & 31)
}
#[no_mangle]
pub extern "C" fn axia_session_swipe(phase: i32, fingers: i32, dx: f64, dy: f64) -> i32 {
    i32::from(services::swipe(phase,fingers,dx,dy))
}
fn with<T>(f: impl FnOnce(&mut Registry) -> T) -> T {
    VIEWS.with(|r| f(&mut r.borrow_mut()))
}
pub(crate) fn resource_roots() -> (String, Option<String>) {
    with(|r| (r.assets.clone(), r.home.clone()))
}
fn with_host<T>(handle: u32, f: impl FnOnce(&mut Host) -> T) -> Option<T> {
    // A host is taken out while it runs: an app request cannot reach the registry.
    let mut host = with(|r| r.hosts.remove(&handle))?;
    if !host.mount_alive() {
        with(|r| r.owned.remove(&handle));
        return None;
    }
    let out = f(&mut host);
    host.flush_session_ops();
    let owner = with(|r| r.owned.get(&handle).and_then(crate::winmodel::WeakSession::upgrade));
    if let Some(owner) = owner {
        if let Some(Value::Array(effects)) = host.take() { owner.queue_service_effects(effects); }
    }
    with(|r| r.hosts.insert(handle, host));
    Some(out)
}
pub(crate) fn reset_compositions() {
    for handle in handles() { with_host(handle, |host| host.reset_composition()); }
}
pub(crate) fn register_host(mut host: Host, owner: Option<crate::winmodel::WeakSession>) -> u32 {
    if owner.is_some() { host.bind_session_clipboard(); }
    let handle = with(|r| {
        r.next = r.next.checked_add(1).expect("native view handle exhausted");
        let handle = r.next;
        r.hosts.insert(handle, host);
        if let Some(owner) = owner { r.owned.insert(handle, owner); }
        handle
    });
    with_host(handle, |_| ()); // Drain effects produced by the first native sync.
    handle
}
unsafe fn text<'a>(p: *const c_char) -> &'a str {
    if p.is_null() {
        ""
    } else {
        CStr::from_ptr(p).to_str().unwrap_or("")
    }
}
unsafe fn json(p: *const c_char) -> Value {
    // Facts and results are bounded like native app requests.
    let s = text(p);
    if s.len() > 4 << 20 {
        return Value::Null;
    }
    serde_json::from_str(s).unwrap_or(Value::Null)
}
fn owned(s: String) -> *mut c_char {
    CString::new(s.replace('\0', "")).map_or(std::ptr::null_mut(), CString::into_raw)
}
#[no_mangle]
pub unsafe extern "C" fn axia_view_init(assets: *const c_char, home: *const c_char) {
    let (assets, home) = (text(assets).to_owned(), text(home).to_owned());
    with(|r| {
        r.assets = assets;
        r.home = (!home.is_empty()).then_some(home);
    });
}
/// Mounts app `id` under the JS node `node`; 0 if the app has no native view.
#[no_mangle]
pub unsafe extern "C" fn axia_view_mount(
    node: i32,
    id: *const c_char,
    facts: *const c_char,
) -> u32 {
    mount(node, text(id), facts, None, false)
}

/// A context-owned window list is borrowed only for this call. The title bar
/// retains a safe Rust reader, never the opaque C/QuickJS object or pointer.
#[no_mangle]
pub unsafe extern "C" fn axia_view_mount_windows(
    node: i32, id: *const c_char, facts: *const c_char,
    windows: *const crate::winmodel::Session,
) -> u32 {
    mount(node, text(id), facts, windows.as_ref().cloned(), false)
}

/// Only the shell adapter selects this entry point, after validating its context owner.
#[no_mangle]
pub unsafe extern "C" fn axia_view_mount_session(
    node: i32, id: *const c_char, facts: *const c_char,
    windows: *const crate::winmodel::Session,
) -> u32 {
    let Some(owner) = windows.as_ref() else { return 0; };
    mount(node, text(id), facts, Some(owner.clone()), true)
}
unsafe fn mount(node: i32, id: &str, facts: *const c_char,
    owner: Option<crate::winmodel::Session>, native_locale: bool) -> u32 {
    let facts = json(facts);
    let windows=owner.as_ref().map(crate::winmodel::Session::reader);
    let (assets, home) = with(|r| (r.assets.clone(), r.home.clone()));
    if matches!(id, "clock" | "shell:clock-status") && owner.is_some() {
        crate::clock_settings::bind(home.as_deref().unwrap_or(""));
    }
    if id == "shell:notifications" {
        if let Some(session) = &owner {
            session.notification_service().borrow_mut().bind_settings(home.as_deref().unwrap_or(""));
        }
    }
    let app = if id == "files" && facts["args"]["dialog"]["nativeFrame"] == true {
        let files: Box<dyn NativeApp> = if native_locale && owner.is_some() {
            Box::new(files_effects::FilesEffects::new(Box::new(crate::files::FilesView::default())).with_session(owner.as_ref().unwrap()))
        } else { Box::new(crate::files::FilesView::default()) };
        let mut dialog = modal_files::ModalFiles::new(files);
        if native_locale && owner.is_some() {
            if let Some(key) = facts["args"]["dialog"]["powerboxKey"].as_u64().filter(|key|crate::launcher::powerbox::is_visible(*key)) {
                dialog = dialog.with_powerbox(key);
            }
        }
        Some(Box::new(dialog) as Box<dyn NativeApp>)
    } else if id == "files" && native_locale && owner.is_some() && facts["icon"].is_null() {
        Some(Box::new(files_effects::FilesEffects::new(Box::new(crate::files::FilesView::default())).with_session(owner.as_ref().unwrap())) as Box<dyn NativeApp>)
    } else if id == "shell:overview-placeholder" && native_locale && owner.is_some() {
        owner.as_ref().map(|session| Box::new(overview_placeholder::Placeholder::new(session)) as Box<dyn NativeApp>)
    } else if id == "shell:overview-backdrop" && native_locale && owner.is_some() {
        owner.as_ref().map(|session| Box::new(overview_backdrop::Backdrop::new(session)) as Box<dyn NativeApp>)
    } else if id == "shell:overview" && native_locale && owner.is_some() {
        owner.clone().map(|session| Box::new(overview::Overview::with_session(session)) as Box<dyn NativeApp>)
    } else if id == "shell:dock-preview" && native_locale && owner.is_some() {
        owner.as_ref().map(|session| Box::new(dock_preview::DockPreview::with_session(session)) as Box<dyn NativeApp>)
    } else if id == "shell:titlebar" {
        owner.clone().map(|session| Box::new(if native_locale {
            titlebar::TitleBar::with_session(session)
        } else { titlebar::TitleBar::with_windows(session.reader()) }) as Box<dyn NativeApp>).or_else(|| app(id))
    } else if id == "forcequit" {
        owner.clone().map(|session| {
            let source = std::rc::Rc::new(crate::winmodel::WindowReader(session.reader()));
            Box::new(if native_locale { crate::forcequit::App::with_window_metadata(source,session.catalog_store()) }
                else { crate::forcequit::App::with_windows(source) }) as Box<dyn NativeApp>
        }).or_else(|| app(id))
    } else if id == "shell:window-context" {
        owner.clone().map(|session| Box::new(window_context::WindowContext::new(session)) as Box<dyn NativeApp>)
    } else if id == "shell:menubar" {
        owner.clone().map(|session| Box::new(if native_locale {
            menubar::MenuBar::with_session(session,&assets,home.as_deref())
        } else { menubar::MenuBar::with_windows(session.reader(),&assets,home.as_deref()) }) as Box<dyn NativeApp>).or_else(||app(id))
    } else if id == "shell:switcher" {
        owner.clone().map(|session| Box::new(if native_locale {
            switcher::Switcher::with_session(session)
        } else { switcher::Switcher::new(session.reader()) }) as Box<dyn NativeApp>)
    } else if id == "shell:desktop-hud" {
        windows.clone().map(|reader| Box::new(if native_locale {
            desktop_hud::DesktopHud::with_displays(reader, services::displays::reader())
        } else { desktop_hud::DesktopHud::new(reader) }) as Box<dyn NativeApp>)
    } else if id == "shell:notifications" {
        owner.clone().map(|session| Box::new(if native_locale {
            notifications::Banners::with_displays(session.notification_service(), services::displays::reader())
        } else { notifications::Banners::new(session.notification_service()) }) as Box<dyn NativeApp>)
    } else if id == "shell:clock-status" {
        owner.as_ref().map(|_| Box::new(clock::Status::default()) as Box<dyn NativeApp>)
    } else if id == "shell:power" {
        owner.as_ref().map(|session| Box::new(if native_locale {
            crate::power::dialog::View::with_displays(session, services::displays::reader())
        } else { crate::power::dialog::View::default() }) as Box<dyn NativeApp>)
    } else if id == "shell:restore" {
        owner.as_ref().cloned().map(|session| Box::new(crate::session_restore::View::new(session)) as Box<dyn NativeApp>)
    } else { app(id) };
    let Some(app) = app else {
        return 0;
    };
    if !crate::runtime::native::exists(node) {
        return 0;
    }
    let mut host = Host::new(node, app, &assets, home.as_deref());
    if id == "shell:dock-preview" { host.enable_preview_bindings(); }
    if native_locale && owner.is_some() { host.bind_session_clipboard(); }
    if native_locale && facts["icon"].is_null() && matches!(id,"editor"|"notes"|"photos"|"scanner"|"settings") {
        if let Some(owner)=owner.as_ref() {host.bind_print_action(owner);}
    }
    if native_locale && id == "settings" && facts["icon"].is_null() {
        if let Some(owner) = owner.as_ref() { host.bind_display_identify(owner); host.bind_display_apply(owner); host.bind_night_action(owner); }
    }
    if native_locale && facts["icon"].is_null() { host.bind_locale(home.as_deref().unwrap_or(""), &assets); }
    if facts["windowId"].as_str().is_some_and(|id| !id.is_empty()) && facts["icon"].is_null() {
        if let Some(reader) = windows { host.bind_window(reader); }
    }
    host.facts(facts);
    register_host(host, None)
}
#[no_mangle]
pub extern "C" fn axia_view_unmount(handle: u32) {
    let host = with(|r| { r.owned.remove(&handle); r.hosts.remove(&handle) });
    // Dropped outside the registry: the app and its nodes go now.
    drop(host);
}
pub(crate) fn unmount_if_alive(handle: u32) {
    if VIEWS.try_with(|_|()).is_ok() { axia_view_unmount(handle); }
}
/// Close native apps while their services, scene and media owners are alive.
/// Leaving hosts in TLS until process exit can run app callbacks after the
/// app's own thread-local service has already been destroyed.
#[no_mangle]
pub extern "C" fn axia_view_shutdown() {
    crate::launcher::powerbox::reset();
    let hosts = with(|r| { r.owned.clear(); std::mem::take(&mut r.hosts) });
    // App close callbacks must run outside the registry borrow, as on unmount.
    // Keep the handle sequence: a stale JS callback must never target a new host.
    drop(hosts);
}
#[no_mangle]
pub unsafe extern "C" fn axia_view_facts(handle: u32, facts: *const c_char) {
    if with(|r| r.owned.contains_key(&handle)) { return; }
    let facts = json(facts);
    with_host(handle, |h| h.facts(facts));
}
#[no_mangle]
pub extern "C" fn axia_view_focus(handle: u32, focused: i32) {
    with_host(handle, |h| h.window_focus(focused != 0));
}
/// The effects waiting for the shell, as a JSON array (free with `axia_view_free`).
#[no_mangle]
pub extern "C" fn axia_view_take(handle: u32) -> *mut c_char {
    with_host(handle, |h| h.take())
        .flatten()
        .map_or(std::ptr::null_mut(), |v| owned(v.to_string()))
}
#[no_mangle]
pub unsafe extern "C" fn axia_view_free(p: *mut c_char) {
    if !p.is_null() {
        drop(CString::from_raw(p));
    }
}
/// The result of an app effect run by the shell; the app may answer with another.
#[no_mangle]
pub unsafe extern "C" fn axia_view_result(handle: u32, result: *const c_char) {
    let mut result = Some(json(result));
    with_host(handle, |h| h.result(result.take().unwrap()));
    if let Some(result)=result {crate::files::discard_native_result(&result);}
}
/// An action for the view's app from the shell's glue: `{"action": [cmd, key], "extra": {…}}`.
#[no_mangle]
pub unsafe extern "C" fn axia_view_action(handle: u32, action: *const c_char) {
    let action = json(action);
    with_host(handle, |h| h.action(&action));
}
#[no_mangle]
pub unsafe extern "C" fn axia_view_paste(handle: u32, value: *const c_char) {
    let value = text(value).to_owned();
    with_host(handle, |h| h.paste(&value));
}
/// The view that has the text holds it for a shell overlay that will type there; 0 when none has.
#[no_mangle]
pub extern "C" fn axia_view_hold_text() -> u32 {
    handles().into_iter().rev().find(|&handle| with_host(handle, |h| h.hold_text()) == Some(true)).unwrap_or(0)
}
/// Types into the text a view held: 1 when it did.
#[no_mangle]
pub unsafe extern "C" fn axia_view_insert_text(handle: u32, value: *const c_char) -> i32 {
    let value = text(value).to_owned();
    i32::from(with_host(handle, |h| h.insert_held(&value)) == Some(true))
}
#[no_mangle]
pub extern "C" fn axia_view_release_text(handle: u32) {
    with_host(handle, |h| h.release_text());
}
/// Text shown by the view (tests and accessibility).
#[no_mangle]
pub extern "C" fn axia_view_text(handle: u32) -> *mut c_char {
    with_host(handle, |h| owned(h.text())).unwrap_or(std::ptr::null_mut())
}
/// A mounted caption's node, bounded to this view (0 if absent).
#[no_mangle]
pub unsafe extern "C" fn axia_view_find_text(handle: u32, label: *const c_char) -> i32 {
    let label = text(label);
    if label.len() > 65536 { return 0; }
    with_host(handle, |h|h.find_text(label)).unwrap_or(0)
}
fn handles() -> Vec<u32> {
    with(|r| r.hosts.keys().copied().collect())
}
/// A pointer event on `target`. Views handle it when it belongs to one of them (or
/// a press/drag they started); JS still receives it, on the view's mount node, so
/// window focus and the shell's listeners keep working. Returns JS's target.
#[no_mangle]
pub unsafe extern "C" fn axia_view_pointer(
    kind: *const c_char,
    target: i32,
    x: f32,
    y: f32,
    button: i32,
) -> i32 {
    let kind = text(kind).to_owned();
    let grip = crate::window_frame::grip_pointer(&kind,target);
    let mut out = target;
    for handle in handles() {
        if let Some(Some(js)) = with_host(handle, |h| h.pointer(&kind, target, x, y, button)) {
            out = js;
        }
    }
    // A negative parent tells the event adapter to deliver the queued resize
    // first and suppress the parent's down handler. Other events bubble from
    // the parent, as they did through the former React grip.
    if grip { let parent=crate::runtime::native::parent(target); if kind == "down" { -parent } else { parent } } else { out }
}
/// Touchpad gestures: a native scroll view takes `scroll`; JS gets the mount node.
#[no_mangle]
pub unsafe extern "C" fn axia_view_gesture(
    kind: *const c_char,
    phase: *const c_char,
    target: i32,
    dx: f64,
    dy: f64,
) -> i32 {
    let (kind, phase) = (text(kind).to_owned(), text(phase).to_owned());
    let mut out = target;
    for handle in handles() {
        if let Some(Some(js)) = with_host(handle, |h| h.gesture(&kind, &phase, target, dx, dy)) {
            out = js;
        }
    }
    out
}
/// A key after the shell's shortcuts: the focused native text field takes it.
#[no_mangle]
pub unsafe extern "C" fn axia_view_key(key: *const c_char, chr: *const c_char, flags: i32) -> i32 {
    route_key(text(key).to_owned(), text(chr).to_owned(), flags, -1, String::new(), false, false)
}
/// The same key with its physical code, its base key and whether it repeats (what a terminal needs).
#[no_mangle]
pub unsafe extern "C" fn axia_view_key_event(
    key: *const c_char,
    chr: *const c_char,
    flags: i32,
    code: i32,
    base: *const c_char,
    repeat: i32,
    shift: i32,
) -> i32 {
    route_key(text(key).to_owned(), text(chr).to_owned(), flags, code, text(base).to_owned(), repeat != 0, shift != 0)
}
fn route_key(key: String, chr: String, flags: i32, code: i32, base: String, repeat: bool, shift: bool) -> i32 {
    let facts = axia_native::KeyFacts { code, base: &base, repeat, shift };
    let handles: Vec<_> = handles().into_iter().rev().collect();
    // An overlay's field wins over an application's keyboard controller. If it
    // declines a key, give it back to the shell, never to a window underneath.
    for &handle in &handles {
        if with_host(handle, |h| h.owns_text_input()) == Some(true) {
            return i32::from(with_host(handle, |h| h.key_event(&key, &chr, flags, &facts)) == Some(true));
        }
    }
    for handle in handles {
        if with_host(handle, |h| h.key_event(&key, &chr, flags, &facts)) == Some(true) {
            return 1;
        }
    }
    0
}
/// 0: no native field, 1: consumed, 2: native field passed the key through.
/// A native field uses its own composition and must not also run the legacy IME.
#[no_mangle]
pub unsafe extern "C" fn axia_view_ime_key(key: *const crate::keyboard::KeyInfo) -> i32 {
    let Some(key) = key.as_ref() else { return 0; };
    for handle in handles().into_iter().rev() {
        if with_host(handle, |h| h.owns_text_input()) == Some(true) {
            return match with_host(handle, |h| h.ime_key(key)).flatten() {
                Some(true) => 1,
                Some(false) => 2,
                None => 0,
            };
        }
    }
    0
}
#[no_mangle]
pub extern "C" fn axia_view_tick(now: f64) {
    crate::dock_preview::hover_tick(now);
    crate::doc_events::reap();
    files_documents::pump();
    crate::settings::tick();
    crate::locale::tick();
    crate::notes_app::store::background_tick(axia_native::clock::now());
    services::tick(std::time::Instant::now());
    for handle in handles() {
        if !with(|r| r.owned.contains_key(&handle)) { with_host(handle, |h| h.tick(now)); }
    }
}
/// Request rollback before the compositor releases its display devices.
/// # Safety
/// The callback context is borrowed from the live compositor for this call.
#[no_mangle]
pub unsafe extern "C" fn axia_session_prepare_display_shutdown(
    context: *mut libc::c_void, fd: libc::c_int,
    pending: Option<unsafe extern "C" fn(*mut libc::c_void) -> libc::c_int>,
    dispatch: Option<unsafe extern "C" fn(*mut libc::c_void)>,
    resync: Option<unsafe extern "C" fn(*mut libc::c_void)>,
) -> i32 {
    crate::display_shutdown::prepare(context, fd, pending, dispatch, resync)
}
/// Milliseconds until a view or resident settings need a tick, or -1.
#[no_mangle]
pub extern "C" fn axia_view_timeout(now: f64) -> f64 {
    if crate::locale::pending() {return 0.;}
    let preferences = [crate::settings::timeout(), services::timeout(std::time::Instant::now()), crate::notes_app::store::background_wait(axia_native::clock::now()),files_documents::fallback(),crate::doc_events::fallback(),axia_print::tasks::native_fallback(),crate::dock_preview::hover_delay(now)]
        .into_iter().flatten().reduce(f64::min).unwrap_or(-1.);
    let views = with(|r| {
        r.hosts
            .values()
            .filter_map(|h| h.deadline())
            .map(|d| (d - now).max(0.))
            .reduce(f64::min)
            .unwrap_or(-1.)
    });
    if preferences < 0. {
        views
    } else if views < 0. {
        preferences
    } else {
        preferences.min(views)
    }
}
/// Wake the compatibility widget mount only when Notes changes or its worker completes.
#[no_mangle]
pub extern "C" fn axia_notes_background_fd() -> i32 { crate::notes_app::store::background_fd() }
#[no_mangle]
pub extern "C" fn axia_notes_background_ack() { crate::notes_app::store::background_ack(); }
#[no_mangle]
pub extern "C" fn axia_volume_jobs_fd() -> i32 { crate::files::volume_wake_fd() }
#[no_mangle]
pub extern "C" fn axia_volume_jobs_ack() { crate::files::volume_wake_ack(); }
#[no_mangle]
pub extern "C" fn axia_files_network_fd() -> i32 { files_network::fd() }
#[no_mangle]
pub extern "C" fn axia_files_network_ack() { files_network::ack(); }
#[no_mangle]
pub extern "C" fn axia_files_doc_fd() -> i32 { files_documents::fd() }
#[no_mangle]
pub extern "C" fn axia_files_doc_ack() { files_documents::ack(); }
/// Effects are waiting for the shell (it calls `__lordNativeView`).
#[no_mangle]
pub extern "C" fn axia_view_pending() -> i32 {
    i32::from(crate::dock_preview::hover_pending() || crate::launcher::powerbox::pending() || services::pending() || with(|r| r.hosts.values().any(Host::pending)))
}

#[cfg(test)]
mod logs_tests;

#[cfg(test)]
mod fonts_tests;

#[cfg(test)]
mod scanner_tests;

#[cfg(test)]
mod recorder_tests;

#[cfg(test)]
mod backup_tests;

#[cfg(test)]
mod reminders_tests;

#[cfg(test)]
mod contacts_tests;

#[cfg(test)]
mod calendar_tests;

#[cfg(test)]
mod settings_tests;

#[cfg(test)]
mod photos_tests;
#[cfg(test)]
mod pdf_window_tests;

#[cfg(test)]
mod files_tests;

#[cfg(test)]
mod forcequit_tests;

#[cfg(test)]
mod appabout_tests;

#[cfg(test)]
mod sysprobe_tests;

#[cfg(test)]
mod revision_tests;
