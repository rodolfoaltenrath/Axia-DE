//! Built-in applications open the session print scene without nativeAsync.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"] mod ui;

#[test]
#[ignore = "requires built axia-server, axia-doc and npm ci"]
fn built_in_apps_open_print_without_javascript_transport() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {for app in ["editor","notes","photos"] {
        let driver=DRIVER.replace("@APP@",app);
        let report=ui::run_ui_with_home_and_capture(repo,"native_app_print",&driver,mode,1000,"native-app-print.png",60,|home| {
            image::RgbImage::from_pixel(64,64,image::Rgb([230,20,20])).save(home.join("picture.png")).unwrap();
        },|_|{});
        for flag in ["ready","direct","busy","cancelled","savedFile","closed","saved"] {
            assert_eq!(report[flag],true,"{mode}/{app}/{flag}: {report}");
        }
    }}
}

const DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {nativeApp} from '@ROOT@/runtime/nativeapps.js';
import {configureWindows,wm,useWindows} from '@ROOT@/sdk/windows.js';
import {AppHost} from '@ROOT@/sdk/components.jsx';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {settings} from '@ROOT@/sdk/settings.js';
import {printBridge} from '@ROOT@/sdk/nativeprint.js';
import {pdf} from '@ROOT@/sdk/pdf.js';
import {media} from '@ROOT@/sdk/media.js';
const app='@APP@',sleep=ms=>new Promise(r=>setTimeout(r,ms)),home=lord.fs.home();
async function until(fn,label){for(let i=0;i<1200&&!fn();i++)await sleep(25);if(!fn())throw Error('timeout '+label+' '+JSON.stringify(status())+' '+(handle?lord.nativeViews.text(handle):''));}
settings.set({language:'en',mode:'@MODE@',effects:false});lord.fs.mkdir(home+'/Documents');lord.fs.write(home+'/editor.txt','Native editor printing');
let handle=0,printJobs=0,sdkOpen=0,sdkResults=0,printMounts=0;
const start=lord.nativeAsync.start;lord.nativeAsync.start=(owner,method,args)=>{if(method==='print.open'||method==='desktop.call'&&args?.[0]==='print.open')printJobs++;return start(owner,method,args);};
const request=lord.nativeApps.request;lord.nativeApps.request=raw=>{const q=JSON.parse(raw);if(q.cmd==='shellPrint'&&q.action==='open')sdkOpen++;return request.call(lord.nativeApps,raw);};
const perform=printBridge.perform;printBridge.perform=effect=>{sdkResults++;return perform?.(effect);};
const mount=lord.nativeViews.mount;lord.nativeViews.mount=(node,id,raw,...rest)=>{const h=mount(node,id,raw,...rest);if(id===app&&!JSON.parse(raw).icon)handle=h;if(id==='shell:print-dialog')printMounts++;return h;};
const status=()=>lord.nativeApps.request(JSON.stringify({cmd:'shellPrint',action:'status'}));
const manifest=lord.nativeApps.request(JSON.stringify({cmd:'catalog'})).find(m=>m.id===app);
configureWindows({apps:[nativeApp({...manifest,process:'session'})],workArea:{x:0,y:0,w:1000,h:700}});
const window=wm.open(app,{args:app==='editor'?{path:home+'/editor.txt'}:app==='photos'?{path:home+'/picture.png'}:{}});
function Harness(){useWindows();return h(ThemeProvider,{tokens:makeTheme({mode:'@MODE@',effects:false})},h(View,{style:{width:1000,height:700}},wm.get(window)?h(AppHost,{key:window,id:window,focused:true}):null));}
render(h(Harness));
function trigger(){lord.nativeViews.action(handle,{action:app==='editor'?['menu','print']:['print']});__lordNativeView();}
async function run(){
 await until(()=>handle&&lord.nativeViews.text(handle).length,'application');
 if(app==='editor')await until(()=>lord.nativeViews.text(handle).includes('Line 1, column 1'),'document');
 if(app==='photos')await until(()=>lord.nativeViews.text(handle).includes('picture.png'),'image');
 if(app==='notes'){await sleep(500);lord.nativeViews.action(handle,{action:['new']});__lordNativeView();await sleep(300);}
 trigger();await until(()=>status().handle>0&&lord.doc.stats().imageBytes>0&&lord.nativeViews.findText(status().handle,'Save as PDF'),'print preview');
 const first=status(),ready=true;trigger();const busy=status().key===first.key;
 const image=lord.media.screenshot('screenshots'),saved=!!(await media.saveImage(image,@IMAGE@))?.ok;media.close(image);
 lord.nativeViews.inputKey(1,1);lord.nativeViews.inputKey(1,0);await until(()=>!status().open,'cancel');const cancelled=true;
 trigger();await until(()=>status().handle>0&&status().key!==first.key&&lord.doc.stats().imageBytes>0,'reopen');
 lord.nativeViews.action(status().handle,{action:['go']});await until(()=>!status().open,'save');
 const entries=lord.fs.list(home+'/Documents').filter(e=>e.name.endsWith('.pdf'));
 const output=await pdf.open(home+'/Documents/'+entries[0].name),savedFile=output.info.pages>0;output.close();
 const direct=printJobs===0&&sdkOpen===0&&sdkResults===0&&printMounts===0,closed=!status().open&&!lord.nativeApps.request(JSON.stringify({cmd:'shellKeyboard'})).busy;
 console.log('native_app_print-observation '+JSON.stringify({ready,direct,busy,cancelled,savedFile,closed,saved}));
}
setTimeout(()=>run().catch(e=>console.error('native app print: '+e.message)),150);
"#;
