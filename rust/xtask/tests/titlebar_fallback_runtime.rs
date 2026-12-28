//! The native title bar owns the fallback drag when synchronized facts are available.
#![cfg(target_os = "linux")]
#[path = "support/ui.rs"]
mod ui;

#[test]
#[ignore = "requires built axia-server/axia-media and npm ci"]
fn native_titlebar_fallback_tracks_pointer_and_hands_off() {
    let repo=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).unwrap();
    for mode in ["light","dark"] {
        for variant in ["native","legacy","old"] {
            let report=ui::run_ui(repo,"titlebar_fallback",&DRIVER.replace("@VARIANT@",variant),mode,1000,"titlebar-fallback.png");
            for flag in ["drawn","capability","failedGrab","moved","correctOwner","released","handoff","saved"] {
                assert_eq!(report[flag],true,"{mode}/{variant}/{flag}: {report}");
            }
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
function configure(nativeSnap){configureWindows({apps:[{id:'probe',name:'Probe',Component:Body,minSize:[180,120]}],
 workArea:{x:10,y:28,w:980,h:650},chrome:{w:2,h:43},snap:true,nativeSnap});}
const capability=typeof lord.windowList.frameFallbackMove==='function';
if('@VARIANT@'==='old')lord.windowList.frameFallbackMove=undefined;
configure('@VARIANT@'!=='legacy');
settings.set({language:'en',nativeAppearance:'axia',effects:false,reduceMotion:true,mode:'@MODE@'});
const theme=makeTheme({mode:'@MODE@',accent:'azul',effects:false});
const id=wm.open('probe',{new:true,frame:{x:200,y:160,w:320,h:240}});wm.setTitle(id,'Fallback probe');
let handle=0;const mount=lord.nativeViews.mount;
lord.nativeViews.mount=(node,app,json,...rest)=>{const h=mount(node,app,json,...rest);if(app==='shell:titlebar'&&JSON.parse(json).args.id===id)handle=h;return h;};
let begins=0,legacyMoves=0;const begin=wm.beginMove,move=wm.move;
wm.beginMove=win=>{begins++;return begin(win);};wm.move=(...args)=>{legacyMoves++;return move(...args);};
function App(){useSettings();const{mounted,focused}=useWindows();return h(ThemeProvider,{tokens:theme},
 h(View,{style:{width:1000,height:700,backgroundColor:theme.windowBg}},mounted.map(win=>h(Window,{key:win.id,win,app:getApp(win.id),t:theme,focused:win.id===focused}))));}
render(h(App));
const pointer=(type,node,x,y)=>{const target=lord.nativeViews.pointer(type,node,x,y,0);__lordEvent(type,target,x,y,0);globalThis.__lordNativeView();};
async function run(){
 const drawn=await until(()=>handle&&lord.nativeViews.findText(handle,'Fallback probe'));await sleep(250);
 const text=lord.nativeViews.findText(handle,'Fallback probe'),box=lord.getLayout(text),x=box[0]+box[2]/2,y=box[1]+box[3]/2;
 const initial=wm.frame(wm.get(id));
 pointer('down',lord.nativeViews.hitTest(x,y),x,y);const failedGrab=begins===1;
 pointer('move',0,x+30,y+20);const moved=await until(()=>wm.get(id)?.x===initial.x+30&&wm.get(id)?.y===initial.y+20);
 const correctOwner='@VARIANT@'==='native'?legacyMoves===0:legacyMoves>0;
 let handoff=true;
 if('@VARIANT@'==='native'){
   configure(false);
   pointer('move',0,x+50,y+35);
   handoff=await until(()=>legacyMoves>0&&wm.get(id)?.x===initial.x+50&&wm.get(id)?.y===initial.y+35);
 }
 pointer('up',0,x+50,y+35);const stopped=wm.frame(wm.get(id)),movesBefore=legacyMoves;
 pointer('move',0,x+90,y+60);await sleep(80);
 const released=wm.get(id)?.x===stopped.x&&wm.get(id)?.y===stopped.y&&legacyMoves===movesBefore;
 const image=lord.media.screenshot('screenshots'),saved=await media.saveImage(image,@IMAGE@);media.close(image);
 console.log('titlebar_fallback-observation '+JSON.stringify({drawn:!!drawn,capability,
 failedGrab,moved,correctOwner,released,handoff,saved:!!saved?.ok,legacyMoves,initial,after:wm.get(id)}));
}
setTimeout(()=>run().catch(error=>console.error('titlebar fallback: '+(error.stack||error))),200);
"#;
