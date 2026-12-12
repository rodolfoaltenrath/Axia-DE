//! A real GTK application asks the desktop's file portal for a file, as PhotoCraft does: `zenity`
//! with a very large filter list, once to open and once to save. The dialog has to appear, and the
//! chosen path has to come back to the application.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;
use std::{
    fs,
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

/// The bus and the application, stopped when the test ends however it ends.
#[derive(Default)]
struct Processes(Vec<Child>);
impl Drop for Processes {
    fn drop(&mut self) {
        for child in &mut self.0 {
            unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL) };
            let _ = child.wait();
        }
    }
}

/// The compositor runs as nobody when the test runs as root: so do the bus and the application.
fn as_session_user(command: &mut Command) {
    command.process_group(0);
    if unsafe { libc::geteuid() } == 0 {
        unsafe {
            command.pre_exec(|| {
                if libc::setgroups(0, std::ptr::null()) != 0 || libc::setgid(65534) != 0 || libc::setuid(65534) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
}
fn own(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    if unsafe { libc::geteuid() } == 0 {
        let path = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).unwrap();
        assert_eq!(unsafe { libc::chown(path.as_ptr(), 65534, 65534) }, 0);
    }
}

/// 35 filters, the first with 213 patterns: three spellings of 71 formats, PNG among them.
fn filters() -> Vec<String> {
    let mut formats = vec!["png".to_owned(), "pcraft".to_owned(), "pdf".to_owned(), "ttf".to_owned()];
    formats.extend((0..67).map(|i| format!("fmt{i}")));
    let spellings = |e: &str| {
        let classes: String = e.chars().map(|c| if c.is_ascii_alphabetic() { format!("[{c}{}]", c.to_ascii_uppercase()) } else { c.to_string() }).collect();
        format!("*.{e} *.{} *.{classes}", e.to_uppercase())
    };
    let mut out = vec![format!("All Formats | {}", formats.iter().map(|e| spellings(e)).collect::<Vec<_>>().join(" "))];
    out.extend(formats.iter().take(34).map(|e| format!("{} | {}", e.to_uppercase(), spellings(e))));
    out
}

/// Waits for the desktop's portal, then runs one dialog after the other, keeping what each answers.
fn application(home: &Path) -> Child {
    let quote = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
    let filters = filters().iter().map(|f| format!("--file-filter {}", quote(f))).collect::<Vec<_>>().join(" ");
    let folder = home.join("Documentos");
    let script = format!(
        "for i in $(seq 200); do grep -q 'portal: org.freedesktop.portal' {log} 2>/dev/null && break; sleep 0.1; done\n\
         zenity --file-selection --filename={open} {filters} > {home}/open.out 2> {home}/open.err; echo $? > {home}/open.status\n\
         zenity --file-selection --save --filename={save} {filters} > {home}/save.out 2> {home}/save.err; echo $? > {home}/save.status\n",
        log = quote(&home.join(".cache/axia/session.log").to_string_lossy()),
        open = quote(&format!("{}/", folder.to_string_lossy())),
        save = quote(&folder.join("novo.pcraft").to_string_lossy()),
        home = quote(&home.to_string_lossy()),
    );
    let runtime = home.join("runtime");
    let mut command = Command::new("sh");
    command
        .args(["-c", &script])
        .env("HOME", home)
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={}", runtime.join("bus").display()))
        .env("WAYLAND_DISPLAY", "wayland-0")
        .env("GDK_BACKEND", "wayland")
        .env("GTK_USE_PORTAL", "1")
        .env("GSETTINGS_BACKEND", "keyfile")
        // software drawing and no accessibility bus: neither exists in a headless session
        .env("GSK_RENDERER", "cairo")
        .env("GDK_DISABLE", "gl,vulkan")
        .env("GTK_A11Y", "none")
        .env("GDK_DEBUG", "portals")
        .env_remove("DISPLAY")
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    as_session_user(&mut command);
    command.spawn().unwrap()
}

fn start(home: &Path, processes: &mut Processes) {
    let folder = home.join("Documentos");
    fs::create_dir_all(&folder).unwrap();
    own(&folder, 0o755);
    let picture = folder.join("foto.png");
    fs::write(&picture, b"not really a picture").unwrap();
    own(&picture, 0o644);
    let objects = ["<</Type/Catalog/Pages 2 0 R>>", "<</Type/Pages/Kids[3 0 R]/Count 1>>",
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 100]/Contents 4 0 R>>", "<</Length 0>>\nstream\n\nendstream"];
    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (i,object) in objects.iter().enumerate() { offsets.push(pdf.len()); pdf.push_str(&format!("{} 0 obj\n{}\nendobj\n", i+1, object)); }
    let xref = pdf.len();
    pdf.push_str("xref\n0 5\n0000000000 65535 f \n");
    for offset in offsets { pdf.push_str(&format!("{offset:010} 00000 n \n")); }
    pdf.push_str(&format!("trailer\n<</Size 5/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF\n"));
    let preview = folder.join("preview.pdf");
    fs::write(&preview, pdf).unwrap();
    own(&preview, 0o644);
    let font = folder.join("preview.ttf");
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    fs::copy(repo.join("assets/fonts/Inter-Regular.ttf"), &font).unwrap();
    own(&font, 0o644);
    own(&home.join("runtime"), 0o700);
    let socket: PathBuf = home.join("runtime/bus");
    let mut bus = Command::new("dbus-daemon");
    bus.args(["--session", "--nofork", &format!("--address=unix:path={}", socket.display())]).stdout(Stdio::null()).stderr(Stdio::null());
    as_session_user(&mut bus);
    processes.0.push(bus.spawn().expect("dbus-daemon"));
    let deadline = Instant::now() + Duration::from_secs(5);
    while !socket.exists() {
        assert!(Instant::now() < deadline, "the bus did not start");
        std::thread::sleep(Duration::from_millis(20));
    }
    processes.0.push(application(home));
}

#[test]
#[ignore = "requires built desktop, npm ci, dbus-daemon and zenity; headless compositor integration"]
fn a_gtk_application_with_a_huge_filter_list_opens_and_saves_files() {
    assert!(Command::new("zenity").arg("--version").output().is_ok_and(|o| o.status.success()), "this test needs zenity");
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for width in [640, 1000] {
        let mut processes = Processes::default();
        let report = ui::run_ui_with_home_and_capture(repo, "portal_chooser", DRIVER, "light", width, "chooser.png", 24, |home| start(home, &mut processes), |path| {
            let font=path.parent().unwrap().join("font.png");
            let image=image::open(&font).expect("font preview screenshot").into_rgb8();
            assert_eq!((image.width(),image.height()),(width,700));
            let white=|pixel:&image::Rgb<u8>| pixel.0.iter().all(|&c|c>235);
            let light=image.pixels().filter(|pixel|white(pixel)).count();
            let mut ink=0;
            for y in 180..500 { for x in 8..width-8 {
                let pixel=image.get_pixel(x,y);
                if pixel.0.iter().all(|&c|c<45) && (white(image.get_pixel(x-5,y)) || white(image.get_pixel(x+5,y))) { ink+=1; }
            } }
            assert!(light>10_000 && ink>30,"font sample needs dark text on a light background: {width}, light={light}, ink={ink}");
            if let Some(dir)=std::env::var_os("AXIA_PORTAL_FONT_OUTPUT") {
                let dir=PathBuf::from(dir);fs::create_dir_all(&dir).unwrap();
                fs::copy(font,dir.join(format!("font-{width}.png"))).unwrap();
            }
        });
        for flag in ["openShown", "openListed", "thumbnailDelivered", "fontPreview", "nativeDocuments", "legacyDocument", "openAnswered", "saveShown", "saveAnswered", "nativeAnswers", "nativeMounts", "keyboardHeld", "keyboardReleased", "clipboardNative"] {
            assert_eq!(report[flag], true, "{width}/{flag}: {report}");
        }
        assert_eq!(report["opened"].as_str().map(|s| s.trim().ends_with("/Documentos/foto.png")), Some(true), "{width}: {report}");
        assert_eq!(report["saved"].as_str().map(|s| s.trim().ends_with("/Documentos/colar.pcraft")), Some(true), "{width}: {report}");
    }
}

const DRIVER: &str = r#"
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(fn,steps=300){for(let i=0;i<steps&&!fn();i++)await sleep(20);return!!fn();}
let jsAnswers=0;
const launcherRequest=lord.launcher.request;
lord.launcher.request=raw=>{const input=JSON.parse(raw);if(input.op==='powerbox'&&input.cmd==='effect')jsAnswers++;return launcherRequest.call(lord.launcher,raw);};
// Session-owned mounts are observed through the native scene, not React's mount API.
const dialogs=[],reactMounts=[];
const mount=lord.nativeViews.mount;
lord.nativeViews.mount=(node,id,raw,...sources)=>{const handle=mount(node,id,raw,...sources);const args=JSON.parse(raw).args;
 if(id==='files'&&args?.dialog)reactMounts.push(handle);return handle;};
const results=[];const nativeResult=lord.nativeViews.result;
lord.nativeViews.result=(handle,value)=>{results.push({handle,value});return nativeResult(handle,value);};
let manualDocument=false;const docUtil=lord.doc.util,docCalls=[];lord.doc.util=(op,...args)=>{if(!manualDocument&&(op==='pdfthumb'||op==='fontrender'))docCalls.push(op);return docUtil(op,...args);};
let copyBridge=0,pasteBridge=0;const clipboardSet=lord.clipboard.set,nativePaste=lord.nativeViews.paste;
lord.clipboard.set=(...args)=>{copyBridge++;return clipboardSet(...args);};
lord.nativeViews.paste=(...args)=>{pasteBridge++;return nativePaste(...args);};
const observe=()=>{const status=lord.nativeApps.request('{"cmd":"powerboxStatus"}');
 if(status?.handle&&!dialogs.some(d=>d.handle===status.handle))dialogs.push({handle:status.handle,key:status.key});};
const shows=(index,text)=>(lord.nativeViews.text(dialogs[index].handle)||'').includes(text);
async function run(){
 const [{createElement:h},{render,View},{configureWindows},{media},{pdfThumb,releaseImage}]=await Promise.all([
  import('react'),import('@lordos/runtime'),import('@ROOT@/sdk/windows.js'),import('@ROOT@/sdk/media.js'),import('@ROOT@/sdk/doc.js'),import('@ROOT@/sdk/wayland.js'),import('@ROOT@/sdk/nativeview.js')]);
 configureWindows({apps:[],workArea:{x:0,y:0,w:@WIDTH@,h:700}});
 render(h(View,{style:{width:@WIDTH@,height:700,backgroundColor:'#d8d8dd'}}));
 const report={};
 const read=name=>{try{return lord.fs.read(name);}catch{return'';}};
 const key=name=>{__lordKey(0,1,name,'',name,0);__lordKey(0,0,name,'',name,0);};
 const ctrl=name=>{__lordKey(0,1,name,name,name,2);__lordKey(0,0,name,'',name,2);};
 // what went wrong is reported as soon as a step fails: the session has little time left then
 const capture=async()=>{const source=lord.media.screenshot('screenshots');await media.saveImage(source,@IMAGE@);media.close(source);};
 const give=async()=>{for(const [name,file] of [['openError','open'],['saveError','save']])report[name]=read(file+'.status')+read(file+'.err').slice(-1500);
  report.asked=dialogs.map(d=>d.mode);await capture();console.log('portal_chooser-observation '+JSON.stringify(report));};
 report.openShown=await until(()=>(observe(),dialogs.length===1),500);
 if(!report.openShown){await give();return;}
 report.keyboardHeld=lord.nativeApps.request('{"cmd":"shellKeyboard"}').busy===true;
 manualDocument=true;const legacy=pdfThumb(lord.fs.home()+'/Documentos/preview.pdf',{width:48,height:48});manualDocument=false;
 report.openListed=await until(()=>shows(0,'foto.png'));
 const legacyImage=await legacy;report.legacyDocument=!!legacyImage.image;releaseImage(legacyImage.image);
 report.thumbnailDelivered=await until(()=>lord.doc.stats().imageBytes>0);
 const beforeFont=lord.doc.stats().imageBytes;
 lord.nativeViews.action(dialogs[0].handle,{action:['select',2]});lord.nativeViews.action(dialogs[0].handle,{action:['preview']});
 report.fontPreview=await until(()=>lord.doc.stats().imageBytes>beforeFont);
 const fontImage=lord.media.screenshot('screenshots');const fontSaved=await media.saveImage(fontImage,lord.fs.home()+'/font.png');media.close(fontImage);
 report.fontPreview=report.fontPreview&&!!fontSaved?.ok;
 lord.nativeViews.action(dialogs[0].handle,{action:['cancelDialog']});lord.nativeViews.action(dialogs[0].handle,{action:['select',0]});
 report.nativeDocuments=docCalls.length===0&&!results.some(result=>result.value.kind==='pdfThumbnail'||result.value.kind==='documentPreview');
 await sleep(300);
 key('Enter');
 report.openAnswered=await until(()=>read('open.status').trim()==='0');
 report.opened=read('open.out');report.openError=read('open.status')+read('open.err').slice(0,400);
 report.saveShown=await until(()=>(observe(),dialogs.length===2));
 await sleep(500);
 await capture();
 clipboardSet('sentinel');ctrl('c');const copied=lord.clipboard.get()==='novo.pcraft';
 clipboardSet('colar.pcraft');ctrl('v');report.clipboardNative=copied&&copyBridge===0&&pasteBridge===0;
 key('Enter');
 report.saveAnswered=await until(()=>read('save.status').trim()==='0');
 report.saved=read('save.out');report.saveError=read('save.status')+read('save.err').slice(0,400);
 report.nativeAnswers=jsAnswers===0;
 report.nativeMounts=reactMounts.length===0;
 report.keyboardReleased=await until(()=>lord.nativeApps.request('{"cmd":"shellKeyboard"}').busy===false);
 console.log('portal_chooser-observation '+JSON.stringify(report));
}
setTimeout(()=>run().catch(error=>console.error('portal_chooser driver: '+(error.stack||error))),20);
"#;
