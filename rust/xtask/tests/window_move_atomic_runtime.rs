//! Atomic move start validates the compatibility binding without exporting its limits.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires built axia-server/axia-media and npm ci"]
fn atomic_move_start_validates_live_state_and_keeps_fallbacks() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
        let report=ui::run_ui(repo,"window_move_atomic",DRIVER,mode,1000,"move-atomic.png");
        for flag in ["drawn","capability","noButton","invalidStamps","staleWindow","atomicPath",
            "snapDisabled","fallback","denied","reentrant","completion","nativeEndClears","saved"] {
            assert_eq!(report[flag],true,"{mode}/{flag}: {report}");
        }
    }
}

const DRIVER:&str=r#"
import {createElement as h} from 'react';
import {render,View} from '@lordos/runtime';
import {Window} from '@ROOT@/themes/default/components/Window.jsx';
import {configureWindows,wm,useWindows,getApp} from '@ROOT@/sdk/windows.js';
import {settings,useSettings} from '@ROOT@/sdk/settings.js';
import {ThemeProvider} from '@ROOT@/sdk/theme.js';
import {makeTheme} from '@ROOT@/themes/default/tokens.js';
import {media} from '@ROOT@/sdk/media.js';
const sleep=ms=>new Promise(resolve=>setTimeout(resolve,ms));
async function until(fn){for(let i=0;i<150&&!fn();i++)await sleep(20);return!!fn();}
const Body=()=>null;
configureWindows({apps:[{id:'probe',name:'Probe',Component:Body,minSize:[180,120]}],workArea:{x:10,y:28,w:980,h:650},
 chrome:{w:2,h:43},snap:true,nativeSnap:true});
settings.set({language:'en',nativeAppearance:'axia',effects:false,reduceMotion:true,mode:'@MODE@'});
const theme=makeTheme({mode:'@MODE@',accent:'azul',effects:false});
const id=wm.open('probe',{new:true,frame:{x:100,y:80,w:300,h:260}});
const start=lord.windowList.startFrameMove?.bind(lord.windowList),plan=lord.windowList.frameMovePlan.bind(lord.windowList);
const capability=typeof start==='function';
function App(){useSettings();const{mounted,focused}=useWindows();return h(ThemeProvider,{tokens:theme},
 h(View,{style:{width:1000,height:700,backgroundColor:theme.windowBg}},mounted.map(win=>h(Window,{key:win.id,win,app:getApp(win.id),t:theme,focused:win.id===focused}))));}
render(h(App));
async function run(){
 const drawn=await until(()=>wm.previewNode(id));await sleep(200);
 const p=plan(id,true),stamp={node:p.node,inset:p.opts.inset,revision:p.revision,factsRevision:p.factsRevision,raw:p.raw,maximized:p.maximized};
 const encoded=JSON.stringify(stamp),noButton=start(id,encoded,true)===false;
 const checks=['node','inset','revision','factsRevision','maximized'].map(key=>start(id,JSON.stringify({...stamp,[key]:null}),true)===null);
 checks.push(start(id,JSON.stringify({...stamp,raw:{...stamp.raw,x:stamp.raw.x+1}}),true)===null);
 checks.push(start(id,'{',true)===null,start(id,'x'.repeat(17000),true)===null);
 const invalidStamps=checks.every(Boolean);
 wm.setTitle(id,'Changed');const staleWindow=start(id,encoded,true)===null;
 let calls=0,plans=0,begin=0,mode='accept',snapValues=[],fallbackCalls=0;
 lord.windowList.frameMovePlan=()=>{plans++;throw Error('unexpected plan request');};
 lord.windowList.beginFrameMove=()=>{begin++;return false;};
 lord.wm.grab=()=>{fallbackCalls++;return false;};
 lord.windowList.startFrameMove=(win,json,snap)=>{calls++;snapValues.push(snap);const state=JSON.parse(json);
   if(mode==='fallback')return null;if(mode==='denied')return false;
   return {node:state.node,frame:wm.frame(wm.get(win))};};
 const first=wm.beginMove(id),atomicPath=first&&calls===1&&plans===0&&begin===0&&fallbackCalls===0;
 const initial=wm.frame(wm.get(id));globalThis.__lordWm('nativeEnd',{node:wm.previewNode(id)});
 globalThis.__lordWm('end',{node:wm.previewNode(id),dx:90,dy:80,dw:0,dh:0,links:[]});
 const nativeEndClears=wm.get(id)?.x===initial.x&&wm.get(id)?.y===initial.y;
 const savedSnap=lord.snap;lord.snap=null;wm.beginMove(id);lord.snap=savedSnap;
 const snapDisabled=snapValues[1]===false;
 globalThis.__lordWm('end',{node:wm.previewNode(id),dx:30,dy:20,dw:0,dh:0,links:[]});
 const completion=await until(()=>wm.get(id)?.x===initial.x+30&&wm.get(id)?.y===initial.y+20);
 mode='fallback';const before=fallbackCalls;wm.beginMove(id);const fallback=fallbackCalls===before+1;
 mode='denied';const deniedBefore=fallbackCalls;const denied=wm.beginMove(id)===false&&fallbackCalls===deniedBefore;
 const prior=fallbackCalls;lord.windowList.startFrameMove=(win,json,snap)=>{wm.setTitle(win,'Changed during start');return start(win,json,snap);};
 wm.beginMove(id);const reentrant=fallbackCalls===prior+1&&wm.get(id)?.title==='Changed during start';
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('window_move_atomic-observation '+JSON.stringify({drawn:!!drawn,capability,noButton,invalidStamps,staleWindow,atomicPath,
 snapDisabled,fallback,denied,reentrant,completion,nativeEndClears,saved:!!saved?.ok,checks}));
}
setTimeout(()=>run().catch(error=>console.error('atomic move: '+(error.stack||error))),200);
"#;
