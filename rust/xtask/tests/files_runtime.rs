//! Native Files through the production mount, services and real compositor.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;
use std::path::Path;

#[test]
#[ignore = "requires built axia-server/axia-media/axia-doc and npm ci; required by GPU=1 desktop CI"]
fn files_browser_is_native_with_old_preferences_and_uses_real_private_files() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    for appearance in ["axia", "adwaita"] {
        let kind = format!("files_{appearance}");
        let driver = DRIVER
            .replace("@APPEARANCE@", appearance)
            .replace("@KIND@", &kind)
            .replace("@VIDEO@", &include_bytes!("fixtures/files-thumbnail.mp4").iter().map(u8::to_string).collect::<Vec<_>>().join(","));
        for mode in ["light", "dark"] {
            for width in [640u32, 1000] {
                let report = ui::run_ui_with_home_and_capture(
                    repo,
                    &kind,
                    &driver,
                    mode,
                    width,
                    "files.png",
                    24,
                    |home| {
                        std::fs::write(home.join(".config/mimeapps.list"), "[Default Applications]\ntext/plain=lordos-editor.desktop;\n").unwrap();
                    },
                    |path| {
                        let video=image::open(format!("{}.video.png",path.display())).unwrap().into_rgb8();
                        let video_red=video.enumerate_pixels().filter(|(x,y,p)|*x>width/3 && (210..480).contains(y) && p[0]>180 && p[1]<80 && p[2]<80).count();
                        assert!(video_red>5000,"video preview was not painted: {appearance}/{mode}/{width}, {video_red} red pixels");
                        let pixels = image::open(path).unwrap().into_rgb8();
                        let ink = pixels
                            .enumerate_pixels()
                            .filter(|(x, y, p)| {
                                *x > width / 3
                                    && (210..480).contains(y)
                                    && p[0] > 180
                                    && p[1] < 80
                                    && p[2] < 80
                            })
                            .count();
                        assert!(ink > 1000, "PDF marker was not painted: {appearance}/{mode}/{width}, {ink} red pixels");
                        for (channel, label) in [(1, "bottom"), (2, "top")] {
                            let edge = pixels
                                .enumerate_pixels()
                                .filter(|(x, y, p)| {
                                    *x > width / 3
                                        && (195..500).contains(y)
                                        && p[channel] > 180
                                        && p[0] < 80
                                        && p[3 - channel] < 100
                                })
                                .count();
                            assert!(edge > 100, "PDF {label} was cropped: {appearance}/{mode}/{width}, {edge} pixels");
                        }
                    },
                );
                for flag in [
                    "nativeBrowser",
                    "noReactBrowser",
                    "iconNative",
                    "listed",
                    "navigated",
                    "back",
                    "filtered",
                    "menuOpened",
                    "menuEscaped",
                    "created",
                    "renamed",
                    "bytesKept",
                    "pathCopiedNatively",
                    "listView",
                    "pdfThumbnail",
                    "pdfPreview",
                    "nativeDocuments",
                    "nativeArchiveList",
                    "nativeArchiveExtract",
                    "nativeArchiveCreate",
                    "nativeArchivePreview",
                    "nativeVideoThumbnail",
                    "nativeVideoPreview",
                    "nativeFileOpener",
                    "previewClosed",
                    "zoomCached",
                    "preferencesMigrated",
                    "appearanceCached",
                    "appearanceBounded",
                    "shellThemeNative",
                    "shellThemeCached",
                    "shellThemeBounded",
                    "pickerOpen","nativeDialogs",
                    "transferOpened",
                    "transferDone",
                    "transferDismissed",
                    "pickerSave",
                    "pickerFolder",
                    "hotplug",
                    "nativeDiskWatch",
                    "mountRejected",
                    "menusPublished",
                    "menusStable",
                    "closed",
                    "saved",
                ] {
                    assert_eq!(
                        report[flag], true,
                        "{appearance}/{mode}/{width}/{flag}: {report}"
                    );
                }
                assert_eq!(
                    report["volumeCalls"],
                    serde_json::json!([])
                );
                let rect = report["fileRect"].as_array().unwrap();
                assert!(
                    rect[2].as_f64().unwrap() > 0. && rect[3].as_f64().unwrap() > 0.,
                    "{report}"
                );
                assert!(
                    rect[0].as_f64().unwrap() >= 0.
                        && rect[0].as_f64().unwrap() + rect[2].as_f64().unwrap() <= width as f64,
                    "{report}"
                );
            }
        }
    }
}

const DRIVER: &str = r#"
import {createElement as h,useState} from 'react';
import {render,View} from '@lordos/runtime';
import {nativeApp} from '@ROOT@/sdk/nativeapps.js';
import {configureWindows,wm} from '@ROOT@/sdk/windows.js';
import {AppWindowContext} from '@ROOT@/sdk/components.jsx';
import {settings,migrateSettings} from '@ROOT@/sdk/settings.js';
import {ThemeProvider,appAppearance} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {enableShellLayers} from '@ROOT@/sdk/layers.js';
import {FilePicker} from '@ROOT@/sdk/filepicker.jsx';
import {t} from '@ROOT@/sdk/i18n.js';
import {media} from '@ROOT@/sdk/media.js';
import {archive} from '@ROOT@/sdk/archive.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(fn){for(let i=0;i<150&&!fn();i++)await sleep(20);return!!fn();}
const home=lord.fs.home(),base=home+'/files-integration',devicePath=home+'/files-device';
let handle=0,iconHandle=0,transferId=0,transferWindow=null,setTransfer,show,facts=[],legacyCreates=0,menuUpdates=0,setPicker,pickerId=0,reactDialogs=0,clipboardCalls=0,diskWatchCalls=0;const results=[],volumeCalls=[],choices=[],openedFiles=[];
const mount=lord.nativeViews.mount,unmount=lord.nativeViews.unmount,result=lord.nativeViews.result,request=lord.files.request,setMenus=wm.setMenus;
const docUtil=lord.doc.util,docCalls=[];lord.doc.util=(op,...args)=>{if(op==='pdfthumb'||op==='fontrender')docCalls.push(op);return docUtil(op,...args);};
 const mediaThumb=lord.media.thumb;let thumbCalls=0;lord.media.thumb=(...args)=>{thumbCalls++;return mediaThumb(...args);};
 const mediaPlay=lord.media.play;let playCalls=0;lord.media.play=(...args)=>{playCalls++;return mediaPlay(...args);};
const setClipboard=lord.clipboard.set;lord.clipboard.set=(...args)=>{clipboardCalls++;return setClipboard(...args);};
// the browser, its icon, the dialogs and the transfer window are all native Files views, told apart by their arguments
lord.nativeViews.mount=(node,app,text,...source)=>{const id=mount(node,app,text,...source);if(app==='files'){const facts=JSON.parse(text);if(facts.icon)iconHandle=id;else if(facts.args?.transferOwner)transferId=id;else if(facts.args?.dialog)pickerId=id;else handle=id;}return id;};
lord.nativeViews.unmount=id=>{if(id===handle)handle=0;if(id===iconHandle)iconHandle=0;if(id===pickerId)pickerId=0;if(id===transferId)transferId=0;return unmount(id);};
lord.nativeViews.result=(id,value)=>{results.push(value);return result(id,value);};
// Only disk facts are simulated. The deliberately nonexistent device cannot name a real disk.
// Any legacy JavaScript volume request is recorded and fails the test.
lord.files.request=raw=>{const input=JSON.parse(raw);if(input.op==='create'){if(input.mode==='browser')legacyCreates++;else reactDialogs++;}
 if(input.op==='volumeStart'){volumeCalls.push(input.action);return{error:'files.deviceUnavailable'};}
 return request(raw);};
lord.disks.list=()=>facts;
const diskWatch=lord.disks.watch;lord.disks.watch=(...args)=>{diskWatchCalls++;return diskWatch(...args);};
wm.setMenus=(...args)=>{menuUpdates++;return setMenus(...args);};
const open=wm.open;wm.open=(id,options)=>{if(id==='editor'){openedFiles.push(options?.args?.path);return 'editor-test';}const win=open.call(wm,id,options);if(options?.args?.transferOwner)transferWindow={id:win,args:options.args};return win;};
const fakeDisk='axia-test-'+('x'.repeat(100));
const disk=mounted=>[{name:fakeDisk,removable:true,transport:'usb',system:false,partitions:[{name:fakeDisk,fstype:'exfat',label:'USB integration',mountpoint:mounted?devicePath:''}]}];
const app=nativeApp(lord.nativeApps.request(JSON.stringify({cmd:'catalog'})).find(app=>app.id==='files'));
configureWindows({apps:[app,{id:'editor',name:'Editor',Component:()=>null}],workArea:{x:0,y:0,w:@WIDTH@,h:700}});
settings.set({language:'en',mode:'@MODE@',nativeAppearance:'@APPEARANCE@',effects:false,filesNativeView:false,reduceMotion:true});
const theme=makeTheme({mode:'@MODE@',accent:'azul',effects:false});
const winId=wm.open('files',{args:{path:base}});
const find=text=>handle?lord.nativeViews.findText(handle,text):0;
const visible=text=>{const node=find(text);return!!node&&lord.getLayout(node)[2]>0;};
const text=()=>handle?lord.nativeViews.text(handle)||'':'';
const act=(action,extra={})=>{lord.nativeViews.action(handle,{action,extra});globalThis.__lordNativeView();};
const key=(name,char='',mods=0)=>{__lordKey(0,1,name,char,name,mods);__lordKey(0,0,name,'',name,mods);globalThis.__lordNativeView();};
const click=(label,button=0)=>{const node=find(label),[x,y,w,h]=lord.getLayout(node);for(const type of ['down','up']){const target=lord.nativeViews.pointer(type,lord.nativeViews.hitTest(x+w/2,y+h/2),x+w/2,y+h/2,button);__lordEvent(type,target,x+w/2,y+h/2,button);globalThis.__lordNativeView();}};
function App(){const[shown,setShown]=useState(false),[picker,updatePicker]=useState(null),[transfer,updateTransfer]=useState(null);show=setShown;setPicker=updatePicker;setTransfer=updateTransfer;return h(ThemeProvider,{tokens:theme},h(View,{style:{width:@WIDTH@,height:700,backgroundColor:theme.windowBg}},
 shown?h(AppWindowContext.Provider,{value:{id:winId,args:{path:base},focused:true}},
 h(View,{style:{position:'absolute',left:8,top:8,width:@WIDTH@-16,height:684}},h(app.Component))):null,
 shown?h(View,{style:{position:'absolute',left:0,top:0,width:1,height:1,pointerEvents:'none'}},h(app.Icon,{size:1})):null,
 picker?h(FilePicker,{...picker,onPick:path=>{choices.push(path);updatePicker(null);},onClose:()=>updatePicker(null)}):null,
 transfer?h(AppWindowContext.Provider,{value:{id:transfer.id,args:transfer.args,focused:true}},
 h(View,{style:{position:'absolute',left:40,top:60,width:540,height:460}},h(app.Component))):null));}
enableShellLayers();render(h(App));
async function run(){
 const old={schema:1,externalWindowStyle:true,filesAppearance:'axia',mode:'light',files:{zoom:1.5}},migrated=migrateSettings(old);
 const retired=migrateSettings({schema:2,motion:{'*':'earth-spin'},motionUser:[],remoteDesks:[{host:'pc'}],loginWallpaper:'x',wallpaper:'event-horizon'});
 const preferencesMigrated=migrated.schema===3&&migrated.externalWindowStyle===false&&migrated.files===old.files&&migrated.filesAppearance==='axia'
  &&migrateSettings({...migrated,externalWindowStyle:true}).externalWindowStyle===true&&retired.schema===3&&!('motion'in retired)&&!('motionUser'in retired)&&!('remoteDesks'in retired)&&!('loginWallpaper'in retired)&&retired.wallpaper==='event-horizon';
 settings.set({nativeAppearance:'adwaita'});const appearance=lord.appearance.request;let styleCalls=0,appearanceBounded=true;lord.appearance.request=raw=>{styleCalls++;appearanceBounded&&=raw.length<512&&!raw.includes('wallpapers');return appearance(raw);};
 const styleSource={mode:'dark',accent:'#3584e4',effects:true,blur:24,panelBg:'rgba(36,36,42,0.72)',wallpapers:new Array(1000).fill('catalog')};
 const shared=appAppearance(styleSource);let same=true;for(let i=0;i<1000;i++)same&&=appAppearance(styleSource)===shared;
 const equal=appAppearance({...styleSource}),firstCalls=styleCalls,next=appAppearance({...styleSource,mode:'light'});
 const appearanceCached=same&&firstCalls===1&&styleCalls===2&&equal.chrome===shared.chrome&&shared.tokens.nativeStyle==='adwaita'&&shared.tokens.effects===true&&shared.tokens.blur===24&&shared.tokens.panelBg===styleSource.panelBg&&next.tokens.mode==='light';lord.appearance.request=appearance;settings.set({nativeAppearance:'@APPEARANCE@'});
 // The shell palette uses Rust too. Equivalent settings and unrelated large
 // catalogs must neither rebuild a plan nor enter the native request.
 const themeRequest=lord.appearance.request,glass=lord.settings.glassMaterial;
 let themeCalls=0,shellThemeBounded=true;
 lord.appearance.request=raw=>{const input=JSON.parse(raw);if(input.op==='shellTheme'){themeCalls++;shellThemeBounded&&=raw.length<128&&Object.keys(input).every(k=>['op','mode','accent','effects'].includes(k));}return themeRequest(raw);};
 lord.settings.glassMaterial=()=>{throw new Error('Legacy JS material path');};
 let shellThemeNative=false,shellThemeCached=false;
 try{
   const source={mode:'@MODE@',accent:'violeta',effects:true,wallpapers:new Array(10000).fill('not transported'),windows:[{id:99}]};
   const first=makeTheme(source);let stable=true;
   for(let i=0;i<1000;i++)stable&&=makeTheme({...source,unrelated:i})===first;
   const opaque=makeTheme({...source,effects:false});
   const next=makeTheme({...source,accent:'verde',effects:false});
   shellThemeCached=stable&&themeCalls===3&&first.wallpapers===opaque.wallpapers&&opaque.wallpapers===next.wallpapers;
   shellThemeNative=first.accent==='#bf5af2'&&first.blur===24&&opaque.blur===0&&next.accent==='#30d158'
     &&Object.keys(first.accents).join(',')==='azul,violeta,rosa,naranja,verde,grafito'
     &&first.dockBg===('@MODE@'==='dark'?'rgba(46,46,56,0.3765)':'rgba(255,255,255,0.3412)')
     &&opaque.dockBg===('@MODE@'==='dark'?'rgba(42,42,48,1.0000)':'rgba(242,242,245,1.0000)');
 }finally{lord.appearance.request=themeRequest;lord.settings.glassMaterial=glass;}
 lord.fs.mkdir('files-integration');lord.fs.mkdir('files-integration/Folder');lord.fs.write('files-integration/Folder/inner.txt','inner bytes');
 lord.fs.write('files-integration/report.txt','preserved report bytes');lord.fs.mkdir('files-device');lord.fs.write('files-device/note.txt','Private simulated USB contents');
 lord.fs.write('files-integration/video.mp4',new Uint8Array([@VIDEO@]).buffer);
 await archive.create([base+'/Folder/inner.txt'],base+'/sample.zip');
 const arcList=lord.doc.arcList,arcExtract=lord.doc.arcExtract,arcCreate=lord.doc.arcCreate;let archiveCalls=0,extractCalls=0,createCalls=0;
 lord.doc.arcList=(...args)=>{archiveCalls++;return arcList(...args);};lord.doc.arcExtract=(...args)=>{extractCalls++;return arcExtract(...args);};
 lord.doc.arcCreate=(...args)=>{createCalls++;return arcCreate(...args);};
 // A known visible mark proves that the document pixels reached the scene.
 // This fixture needs neither fonts nor a second PDF generation service.
 const stream='0.85 0.1 0.1 rg 50 150 300 300 re f\n0.1 0.2 0.85 rg 150 540 100 40 re f\n0.1 0.8 0.2 rg 150 20 100 40 re f\n';
 const objects=['<</Type/Catalog/Pages 2 0 R>>','<</Type/Pages/Kids[3 0 R]/Count 1>>','<</Type/Page/Parent 2 0 R/MediaBox[0 0 400 600]/Contents 4 0 R>>','<</Length '+stream.length+'>>\nstream\n'+stream+'endstream'];
 let pdf='%PDF-1.4\n';const offsets=[0];for(let i=0;i<objects.length;i++){offsets.push(pdf.length);pdf+=(i+1)+' 0 obj\n'+objects[i]+'\nendobj\n';}
 const xref=pdf.length;pdf+='xref\n0 5\n0000000000 65535 f \n'+offsets.slice(1).map(offset=>String(offset).padStart(10,'0')+' 00000 n \n').join('')+'trailer\n<</Size 5/Root 1 0 R>>\nstartxref\n'+xref+'\n%%EOF\n';lord.fs.write('files-integration/preview.pdf',pdf);
 show(true);await until(()=>visible('report.txt'));await sleep(100);
 const nativeBrowser=!!handle,noReactBrowser=legacyCreates===0,iconNative=!!iconHandle,listed=visible('report.txt')&&visible('Folder');
 const nativeVideoThumbnail=await until(()=>{try{return lord.fs.list('.cache/axia/thumbs').some(e=>e.name.endsWith('.png'));}catch{return false;}})&&thumbCalls===0&&!results.some(value=>value.kind==='videoThumbnail');
 click('video.mp4');act(['preview']);await sleep(700);
 const videoImage=lord.media.screenshot('screenshots');const videoSaved=await media.saveImage(videoImage,@IMAGE@+'.video.png');media.close(videoImage);
 const nativeVideoPreview=!!videoSaved?.ok&&playCalls===0&&!results.some(value=>value.kind==='mediaPreview');
 act(['cancelDialog']);await sleep(100);
 const fileRect=lord.getLayout(find('report.txt'));
 click('report.txt');act(['compress']);
 const archiveCreated=await until(()=>visible('Archive.zip'));await sleep(100);
 click('Archive.zip');await sleep(40);click('Archive.zip');
 const nativeArchiveCreate=archiveCreated&&await until(()=>visible('report.txt')&&!visible('sample.zip'))&&createCalls===0&&!results.some(value=>value.kind==='archiveCreate');
 act(['back']);await until(()=>visible('sample.zip'));
 click('sample.zip');act(['extract']);
 const nativeArchiveExtract=await until(()=>{try{return lord.fs.read('files-integration/sample/inner.txt')==='inner bytes';}catch{return false;}})&&extractCalls===0&&!results.some(value=>value.kind==='archiveExtract');
 click('sample.zip');await sleep(40);click('sample.zip');
 const nativeArchiveList=await until(()=>visible('inner.txt')&&!visible('report.txt'))&&archiveCalls===0&&!results.some(value=>value.kind==='archiveList');
 click('inner.txt');act(['preview']);
 const nativeArchivePreview=await until(()=>text().includes('inner bytes'))&&extractCalls===0&&!results.some(value=>value.kind==='archivePreview');
 act(['cancelDialog']);
 act(['back']);await until(()=>visible('report.txt'));
 click('Folder');await sleep(40);click('Folder');const navigated=await until(()=>visible('inner.txt')&&!find('report.txt'));
 act(['back']);const back=await until(()=>visible('report.txt'));
 act(['query'],{value:'report'});await until(()=>visible('report.txt')&&!find('preview.pdf'));const filtered=visible('report.txt')&&!find('preview.pdf');act(['query'],{value:''});await until(()=>visible('preview.pdf'));
 // Menus live in the popover layer, outside the mount's gathered scene text.
 // Caption lookup follows logical ownership and includes those portal nodes.
 await sleep(100);click('report.txt',2);const menuOpened=await until(()=>visible(t('files.menu.rename')));key('Escape');await sleep(100);const menuEscaped=!!handle&&!find(t('files.menu.rename'));
 act(['newFolder']);act(['dialogText'],{value:'Created folder'});act(['submit']);const created=await until(()=>visible('Created folder'));
 click('report.txt');await sleep(100);act(['rename']);act(['dialogText'],{value:'renamed.txt'});act(['submit']);const renamed=await until(()=>visible('renamed.txt')&&!find('report.txt'));
 const bytesKept=lord.fs.read('files-integration/renamed.txt')==='preserved report bytes';
 act(['view','list']);await sleep(130);const listView=visible('renamed.txt')&&lord.getLayout(find('renamed.txt'))[3]<fileRect[3];act(['view','icons']);await until(()=>visible('preview.pdf'));
 const pdfThumbnail=await until(()=>lord.doc.stats().imageBytes>0);
 const thumbnailBytes=lord.doc.stats().imageBytes;act(['zoom',1.5]);await sleep(130);act(['zoom',1]);await sleep(130);const zoomCached=lord.doc.stats().imageBytes===thumbnailBytes;
 click('preview.pdf');await sleep(100);act(['preview']);const pdfPreview=await until(()=>lord.doc.stats().imageBytes>thumbnailBytes);await sleep(100);
 const nativeDocuments=docCalls.length===0&&!results.some(value=>value.kind==='pdfThumbnail'||value.kind==='documentPreview');
 const image=lord.media.screenshot('screenshots');const saved=await media.saveImage(image,@IMAGE@);media.close(image);
 act(['cancelDialog']);await sleep(100);const previewClosed=visible('preview.pdf')&&!find('Cancel');
 const menuCount=menuUpdates;act(['scroll',20]);await sleep(120);act(['scroll',0]);await sleep(120);const menusPublished=menuCount>0,menusStable=menuCount===menuUpdates;
 const mimeGuess=lord.mime.guess;let mimeCalls=0;lord.mime.guess=(...args)=>{mimeCalls++;return mimeGuess(...args);};
 click('renamed.txt');await sleep(40);click('renamed.txt');
 const nativeFileOpener=await until(()=>openedFiles.includes(base+'/renamed.txt'))&&mimeCalls===0;lord.mime.guess=mimeGuess;
 // each dialog: wait for its listing, answer it as the user would, and see it go away with the choice
 // (a folder dialog lists folders only)
 const dialog=async(props,action,expected)=>{setPicker(props);const listed=props.mode==='folder'?'Created folder':'renamed.txt';
  const shown=await until(()=>!!pickerId&&(lord.nativeViews.text(pickerId)||'').includes(listed));
  if(!shown)return false;lord.nativeViews.action(pickerId,{action});globalThis.__lordNativeView();
  const answered=await until(()=>choices.at(-1)===expected);return await until(()=>!pickerId)&&answered;};
 const pickerOpen=await dialog({mode:'open',start:base},['openRaw',base+'/renamed.txt'],base+'/renamed.txt');
 const pickerSave=await dialog({mode:'save',start:base,name:'saved.txt'},['choose'],base+'/saved.txt');
 const pickerFolder=await dialog({mode:'folder',start:base},['choose'],base);
 const nativeDialogs=reactDialogs===0;
 // copy and paste: the shell opens the transfer window, which shows the job and dismisses it
 click('renamed.txt');await sleep(100);act(['copyPath']);const pathCopiedNatively=lord.clipboard.get()===base+'/renamed.txt'&&clipboardCalls===0&&lord.clipboard.state().origin==='lordos'&&!lord.clipboard.state().sensitive;
 act(['copy']);click('Folder');await sleep(40);click('Folder');await until(()=>visible('inner.txt'));act(['paste']);
 const transferOpened=await until(()=>!!transferWindow);if(transferOpened)setTransfer(transferWindow);
 const transferText=()=>transferId?lord.nativeViews.text(transferId)||'':'';
 const transferDone=await until(()=>transferText().includes('100%'))&&wm.get(transferWindow?.id)?.title===t('files.transfer.title')
  &&lord.fs.read('files-integration/Folder/renamed.txt')==='preserved report bytes';
 let transferDismissed=false;
 if(transferDone){await sleep(100);const node=lord.nativeViews.findText(transferId,t('files.rust.dismiss')),[x,y,w,height]=lord.getLayout(node);
  for(const type of ['down','up']){const target=lord.nativeViews.pointer(type,lord.nativeViews.hitTest(x+w/2,y+height/2),x+w/2,y+height/2,0);__lordEvent(type,target,x+w/2,y+height/2,0);globalThis.__lordNativeView();}
  transferDismissed=await until(()=>transferText().includes(t('files.transfer.empty')));}
 setTransfer(null);await until(()=>!transferId);act(['back']);await until(()=>visible('renamed.txt'));
 facts=disk(false);lord.nativeViews.action(handle,{action:['disks'],extra:{disks:facts}});const hotplug=await until(()=>text().includes('USB integration'));const nativeDiskWatch=diskWatchCalls===0;
 const failed=()=>['The drive is no longer available.', 'Could not complete the drive operation.', 'Access to the drive was not authorized.'].some(message=>text().includes(message));
 act(['volumeOpen',fakeDisk]);const mountRejected=await until(failed);
 show(false);await until(()=>!handle);const closed=!handle&&!iconHandle;
 console.log('@KIND@-observation '+JSON.stringify({nativeBrowser,noReactBrowser,iconNative,listed,fileRect,navigated,back,filtered,menuOpened,menuEscaped,created,renamed,bytesKept,pathCopiedNatively,listView,pdfThumbnail,pdfPreview,nativeDocuments,nativeArchiveList,nativeArchiveExtract,nativeArchiveCreate,nativeArchivePreview,nativeVideoThumbnail,nativeVideoPreview,nativeFileOpener,mimeCalls,openedFiles,previewClosed,zoomCached,preferencesMigrated,appearanceCached,appearanceBounded,shellThemeNative,shellThemeCached,shellThemeBounded,pickerOpen,pickerSave,pickerFolder,nativeDialogs,transferOpened,transferDone,transferDismissed,hotplug,nativeDiskWatch,mountRejected,volumeCalls,menusPublished,menusStable,closed,saved:!!saved?.ok}));
}
setTimeout(()=>run().catch(error=>console.error('@KIND@ driver: '+(error.stack||error))),200);
"#;
